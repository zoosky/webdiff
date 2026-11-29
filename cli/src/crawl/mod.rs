//! The crawl of one site with `spider`, as a list of crawled pages.

pub mod credentials;
mod from_sitemap;
mod robots;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use spider::compact_str::CompactString;
use spider::page::Page;
use spider::website::Website;
use webdiff::inventory::CrawledPage;
use webdiff::seo::Metadata;
use webdiff::url::Url;

use crate::guard;
use crate::options::Cli;
use from_sitemap::Sitemap;

/// The maximum number of requests that the crawl of one site sends at the
/// same time.
///
/// Without a limit, the crawl opened a new TCP connection for almost each
/// request (b0013). With a limit of N, it opens about N connections. A fixed
/// limit also gives the same load on each machine, which is polite to the
/// site.
///
/// `cli/tests/large_site.rs` has a copy of this value. Change both.
pub const CONCURRENCY: usize = 16;

/// The smallest value of `--concurrency` for a crawl. With less, a crawl of
/// `spider` 2.54.2 loses pages (b0020). The redirect check of
/// `webdiff redirects` has no such limit.
pub const MIN_CONCURRENCY: usize = 4;

/// The concurrency limit of each crawl: `--concurrency`, else
/// [`CONCURRENCY`].
pub fn concurrency(cli: &Cli) -> usize {
    cli.concurrency.map_or(CONCURRENCY, usize::from)
}

/// The `User-Agent` header of each request: `--user-agent`, else
/// `webdiff/<version>`.
pub fn user_agent(cli: &Cli) -> &str {
    cli.user_agent
        .as_deref()
        .unwrap_or(concat!("webdiff/", env!("CARGO_PKG_VERSION")))
}

/// The result of one crawl.
#[derive(Debug, Default)]
pub struct Crawl {
    /// One entry for each URL that the crawl requested.
    pub pages: Vec<CrawledPage>,
    /// The first request error of the crawl, for example "connection
    /// refused".
    pub first_error: Option<String>,
    /// Why the crawl did not start, for example a blacklist that is not
    /// valid. Then `pages` is empty.
    pub not_started: Option<String>,
    /// The limit of `--limit`, when the crawl stopped at it. Then a page
    /// that the crawl did not reach is not in `pages`, so a comparison with
    /// an other site is partial.
    pub limit_reached: Option<u32>,
    /// Advice for a crawl that found no page, when webdiff knows a likely
    /// cause, for example a start URL with credentials that redirects to an
    /// other origin (b0021).
    pub hint: Option<&'static str>,
    /// The SEO metadata of each HTML page with a 2xx status, by the URL where
    /// the page is ([`CrawledPage::location`]). The crawl reads it only after
    /// [`Crawler::with_metadata`] (f0009).
    pub metadata: HashMap<Url, Metadata>,
}

/// The advice for a crawl with credentials whose start page redirects. The crawl follows no redirect to an other origin.
const OFF_ORIGIN_HINT: &str = "The crawl has credentials: a user name or a password in the URL, a cookie, or an Authorization header. So it follows no redirect to an other origin. Give the start URL on its final origin, for example with https";

impl Crawl {
    /// True when the crawl found a page with a 2xx status.
    pub fn found_a_page(&self) -> bool {
        self.pages.iter().any(CrawledPage::is_success)
    }

    /// The reason why the crawl found no page: the first request error, or
    /// the status of the start URL.
    pub fn failure_reason(&self) -> String {
        match (&self.first_error, self.pages.first()) {
            (Some(error), _) => error.clone(),
            (None, Some(page)) => format!("the start URL gave HTTP {}", page.status),
            (None, None) => "the crawl sent no request".to_owned(),
        }
    }
}

impl Crawl {
    /// The message for a crawl of `start` that found no page. A crawl that
    /// did not start gives its reason, and no advice about the URL.
    pub fn failure_message(&self, start: &str) -> String {
        match &self.not_started {
            Some(reason) => format!("The crawl of {start} cannot start: {reason}."),
            None => format!(
                "The crawl of {start} found no page: {}. {}.",
                self.failure_reason(),
                self.hint
                    .unwrap_or("Make sure that the URL is correct and that the site is available")
            ),
        }
    }
}

/// `text` for a message or for the output, with `***` in place of a
/// password when `text` is a URL.
pub fn shown_text(text: &str) -> String {
    Url::parse(text).map_or_else(|_| text.to_owned(), |url| shown(&url))
}

/// `url` for a message or for the output, with `***` in place of a
/// password. A CI log must not show the credentials of a staging site.
pub fn shown(url: &Url) -> String {
    let mut url = url.clone();
    if url.password().is_some() {
        // This call fails only for a URL that cannot have credentials.
        let _ = url.set_password(Some("***"));
    }
    url.into()
}

/// A crawl that is ready to start: the website of `spider`, with the client
/// of webdiff, and the guard of that client.
pub struct Crawler {
    /// The website of `spider`.
    website: Website,
    /// The guard of the client (b0011, b0014).
    guard: guard::Guard,
    /// The patterns of `--exclude`. The crawl adds them to the patterns of
    /// the guard (see [`refuse_links`]).
    blacklist: Vec<String>,
    /// The limit of `--limit`.
    limit: Option<u32>,
    /// The sitemap of `--from-sitemap`, or `None` without the option.
    from_sitemap: Option<Sitemap>,
    /// The client of `website`, for the request of `robots.txt`, or `None`
    /// with `--ignore-robots`.
    robots: Option<spider::Client>,
    /// True when the client sends credentials with each request: the Basic
    /// Auth of the start URL, a cookie, or an `Authorization` header (b0021).
    credentials: bool,
    /// True when the crawl reads the SEO metadata of each page.
    metadata: bool,
}

impl Crawler {
    /// Makes the crawl read the SEO metadata of each HTML page with a 2xx
    /// status, from the HTML that it has already, with no extra request
    /// (f0009). `webdiff site` compares the metadata of each page pair.
    pub fn with_metadata(mut self) -> Self {
        self.metadata = true;
        self
    }
}

/// Builds the crawl of the site at `url` with the global crawl options.
///
/// # Errors
///
/// Returns a message for the user when `spider` cannot parse `url`, or when
/// an option is not valid for a crawl, for example a `--concurrency` below
/// [`MIN_CONCURRENCY`]. `Website::build` fails only for a URL that it cannot
/// parse, and its error value is the `Website` itself, with no detail.
pub fn prepare(url: &str, cli: &Cli) -> Result<Crawler, String> {
    prepare_with(url, cli, guard::proxy_hosts())
}

/// [`prepare`] with given proxy hosts, so a test does not read the proxy
/// settings of the machine.
fn prepare_with(url: &str, cli: &Cli, proxy_hosts: Vec<String>) -> Result<Crawler, String> {
    if concurrency(cli) < MIN_CONCURRENCY {
        return Err(format!(
            "The crawl of {} cannot start: --concurrency must be {MIN_CONCURRENCY} or more for a crawl. With less, a crawl loses pages (b0020).",
            shown_text(url)
        ));
    }
    // The credentials of the start URL go to the client as a header, not to
    // spider (b0021, see `credentials`).
    let (plain, auth) = credentials::split(url);
    let access = credentials::access(cli, auth)
        .map_err(|reason| format!("The crawl of {} cannot start: {reason}.", shown_text(url)))?;
    if access.has_credentials() && cli.tld {
        return Err(format!(
            "The crawl of {} cannot start: credentials do not permit --tld or `crawl.tld` of the project file. The crawl would send them to the other top-level domains. Credentials are a user name or a password in the URL, a cookie, or an Authorization header.",
            shown_text(url)
        ));
    }
    let mut website = Website::new(&plain);

    website.with_tld(cli.tld);
    website.with_concurrency_limit(Some(concurrency(cli)));
    // `configure_http_client_builder` below reads these settings. With no
    // user agent, spider sends a random user agent of a browser.
    website.with_danger_accept_invalid_certs(cli.accept_invalid_certs);
    website.with_user_agent(Some(user_agent(cli)));
    // `crawl` reads robots.txt before the first page (see `robots`).
    website.with_respect_robots_txt(!cli.ignore_robots);

    if let Some(delay) = cli.delay {
        website.with_delay(delay);
    }
    if let Some(limit) = cli.limit {
        website.with_limit(limit);
    }
    if let Some(depth) = cli.depth {
        website.with_depth(depth);
    }

    let mut website = website.build().map_err(|_| {
        format!(
            "The crawl of {} cannot start: spider cannot parse the URL.",
            shown_text(url)
        )
    })?;

    // The client of spider, with the guard of webdiff (b0011, b0014).
    // `configure_headers` comes first, as in the setup of spider, so the
    // client has the same headers. The start URL is the URL that spider
    // parsed: spider adds `https://` to a URL with no scheme.
    let start = website
        .get_url_parsed()
        .as_deref()
        .cloned()
        .ok_or_else(|| {
            format!(
                "The crawl of {} cannot start: spider cannot parse the URL.",
                shown_text(url)
            )
        })?;
    // The patterns of `--exclude` apply to the links (see `refuse_links`)
    // and to the redirects (the policy of the guard).
    let user = regex::RegexSet::new(&cli.exclude).map_err(|error| {
        format!(
            "The crawl of {} cannot start: the patterns of --exclude are not valid: {error}.",
            shown_text(url)
        )
    })?;
    // `start` has no path (spider clears it), so check the start URL that
    // spider got. spider checks the same text.
    if let Some(index) = user.matches(&plain).iter().next() {
        return Err(format!(
            "The crawl of {} cannot start: its start URL matches the pattern `{}` of --exclude.",
            shown_text(url),
            cli.exclude[index]
        ));
    }
    if !cli.include.is_empty() {
        // The crawl always requests its start URL, in the form that spider
        // stores. spider 2.54.2 compiles the list only after the first page,
        // so this pattern keeps the start URL if a later version does not.
        let mut include = cli.include.clone();
        include.push(format!(
            "^{}$",
            regex::escape(website.get_base_link().inner())
        ));
        regex::RegexSet::new(&include).map_err(|error| {
            format!(
                "The crawl of {} cannot start: the patterns of --include are not valid: {error}.",
                shown_text(url)
            )
        })?;
        let include: Vec<CompactString> = include.into_iter().map(CompactString::from).collect();
        website.with_whitelist_url(Some(include));
    }
    let sitemap = if cli.from_sitemap {
        // The sitemap reader has its own client, so its start URL keeps the
        // credentials.
        let mut start = Url::parse(website.get_base_link().inner())
            .map_err(|error| format!("The crawl of {} cannot start: {error}.", shown_text(url)))?;
        if let Ok(given) = Url::parse(url)
            && given.origin() == start.origin()
        {
            credentials::with_credentials_of(&mut start, &given);
        }
        // The start URL has the credentials of the user, so the headers of
        // the reader have no Basic Auth.
        let headers = credentials::access(cli, None).map_err(|reason| {
            format!("The crawl of {} cannot start: {reason}.", shown_text(url))
        })?;
        Some(Sitemap {
            start,
            exclude: user.clone(),
            fetch: crate::sitemap::Fetch::of(cli, headers),
        })
    } else {
        None
    };
    website.configure_headers();
    let redirect_limit = website.configuration.redirect_limit;
    let builder = website
        .configure_http_client_builder()
        .default_headers(access.all());
    let (builder, guard) = guard::apply(
        builder,
        &start,
        None,
        redirect_limit,
        proxy_hosts,
        user,
        &cli.resolve,
    );
    if access.has_credentials() {
        guard.with_credentials();
    }
    let client = builder
        .build()
        .map_err(|error| format!("The crawl of {} cannot start: {error}.", shown_text(url)))?;
    let robots = (!cli.ignore_robots).then(|| client.clone());
    website.set_http_client(client);
    Ok(Crawler {
        website,
        guard,
        blacklist: cli.exclude.clone(),
        limit: cli.limit,
        from_sitemap: sitemap,
        robots,
        credentials: access.has_credentials(),
        metadata: false,
    })
}

/// Crawls the site of `crawler` and collects each page that the crawl
/// requested. First, the guard resolves the start host and the proxy names
/// (see [`guard::Guard::learn`]), and gives spider the links that the crawl
/// must not follow (see [`guard::Guard::link_blacklist`]). Then the crawl
/// reads `robots.txt` (see [`robots::prepare`]): a start URL that the file
/// disallows gives a crawl that did not start.
///
/// The collector is a callback of `spider` that runs in the crawl task of
/// each page, before the crawl follows the links of the page. There is no
/// queue between the crawl and the collector, so no page can get lost, as
/// with the earlier page channel (b0012). Also, `spider` holds no page for a
/// subscriber.
pub async fn crawl(crawler: Crawler) -> Crawl {
    let Crawler {
        mut website,
        guard,
        blacklist,
        limit,
        from_sitemap,
        robots,
        credentials,
        metadata,
    } = crawler;
    guard.learn().await;
    if let Err(error) = refuse_links(&mut website, &guard, blacklist) {
        return Crawl {
            not_started: Some(error),
            ..Crawl::default()
        };
    }
    if let Some(client) = &robots
        && let Err(reason) = robots::prepare(&mut website, client).await
    {
        return Crawl {
            not_started: Some(reason),
            ..Crawl::default()
        };
    }
    let blocked = robots::collect_blocked(&mut website);

    let collected = Arc::new(Mutex::new(Crawl::default()));
    let sink = Arc::clone(&collected);
    website.with_on_should_crawl_callback_closure(Some(move |page: &Page| {
        let crawled = crawled_page(page);
        // The parse runs before the lock, so it does not block the other
        // crawl tasks. `get_html_cow` gives the text in the charset of the
        // page, also for a page that is not UTF-8.
        let fields = crawled
            .as_ref()
            .filter(|crawled| {
                metadata
                    && crawled.is_success()
                    && crawled
                        .content_type
                        .as_deref()
                        .is_some_and(|kind| kind.to_ascii_lowercase().contains("html"))
            })
            .map(|crawled| {
                let location = crawled.location().clone();
                let fields = Metadata::parse(page.get_html_cow().as_bytes(), &location);
                (location, fields)
            });
        let mut crawl = sink.lock().unwrap_or_else(PoisonError::into_inner);
        if crawl.first_error.is_none() {
            crawl.first_error = page.error_status.as_ref().map(ToString::to_string);
        }
        if let Some((location, fields)) = fields {
            crawl.metadata.insert(location, fields);
        }
        crawl.pages.extend(crawled);
        // True: follow the links of the page.
        true
    }));

    website.crawl().await;
    if let Some(sitemap) = &from_sitemap {
        let crawled = collected
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pages
            .len();
        from_sitemap::crawl(&mut website, sitemap, limit, crawled).await;
    }
    robots::report_blocked(&website, &blocked);

    // `website` holds the callback, and with it the other `Arc`.
    drop(website);
    let mut crawl = std::mem::take(&mut *collected.lock().unwrap_or_else(PoisonError::into_inner));
    crawl.limit_reached = limit.filter(|limit| crawl.pages.len() >= *limit as usize);
    let start_redirects = crawl
        .pages
        .first()
        .is_some_and(|page| (300..400).contains(&page.status))
        || crawl
            .first_error
            .as_deref()
            .is_some_and(|error| error.contains("redirect"));
    if credentials && !crawl.found_a_page() && start_redirects {
        crawl.hint = Some(OFF_ORIGIN_HINT);
    }
    crawl
}

/// Gives `website` the blacklist of the links that the crawl must not
/// follow: the patterns of the guard (b0019, see
/// [`guard::Guard::link_blacklist`]) and the patterns of `--exclude`
/// in `user` (b0005). Call it after [`guard::Guard::learn`]. `spider`
/// compiles the blacklist when the crawl starts.
///
/// # Errors
///
/// Returns a message when a pattern is not a valid regular expression.
/// `spider` uses an empty blacklist in that case, with no error, so the
/// crawl must not start.
fn refuse_links(
    website: &mut Website,
    guard: &guard::Guard,
    user: Vec<String>,
) -> Result<(), String> {
    let mut patterns = guard.link_blacklist();
    patterns.extend(user);
    regex::RegexSet::new(&patterns)
        .map_err(|error| format!("the link blacklist is not valid: {error}"))?;
    let blacklist: Vec<CompactString> = patterns.into_iter().map(CompactString::from).collect();
    website.with_blacklist_url(Some(blacklist));
    Ok(())
}

/// The crawled page of a `spider` page, or `None` when its URL is not
/// valid.
fn crawled_page(page: &Page) -> Option<CrawledPage> {
    let url = Url::parse(page.get_url()).ok()?;
    let status = page.status_code.as_u16();
    // A redirect response is a page only when the redirect policy stopped
    // at it: a crawl with Basic Auth stops at a redirect to an other origin
    // (b0021). Its `Location` is the final URL.
    let location = (300..400)
        .contains(&status)
        .then(|| page.headers.as_ref()?.get("location")?.to_str().ok())
        .flatten()
        .and_then(|location| url.join(location).ok());
    let redirect = page
        .final_redirect_destination
        .as_deref()
        .and_then(|target| Url::parse(target).ok())
        .or(location)
        .filter(|target| *target != url);
    let content_type = page
        .headers
        .as_ref()
        .and_then(|headers| headers.get("content-type"))
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    Some(CrawledPage {
        url,
        status,
        redirect,
        content_type,
    })
}

#[cfg(test)]
mod tests {
    use clap::Parser;
    use spider::CaseInsensitiveString;
    use spider::website::ProcessLinkStatus;

    use super::*;

    /// True when `spider` refuses `link` in the crawl of `website`.
    fn refused(website: &Website, link: &str) -> bool {
        matches!(
            website.is_allowed_default(&CaseInsensitiveString::from(link)),
            ProcessLinkStatus::Blocked
        )
    }

    /// The command line of a crawl, with `--tld` or not.
    fn cli(tld: bool) -> Cli {
        let mut args = vec!["webdiff"];
        if tld {
            args.push("--tld");
        }
        args.extend(["site", "http://a.example/", "http://b.example/"]);
        Cli::parse_from(args)
    }

    #[tokio::test]
    async fn spider_refuses_the_links_of_the_guard() {
        // The start host is internal by its URL, so `learn` needs no lookup.
        let crawler = prepare_with("http://10.0.0.5/", &cli(false), Vec::new()).unwrap();
        let Crawler {
            mut website, guard, ..
        } = crawler;
        guard.learn().await;
        refuse_links(&mut website, &guard, vec!["/private/".to_owned()]).unwrap();
        // `spider` does this step when the crawl starts.
        website.configuration.configure_allowlist();

        assert!(!refused(&website, "http://10.0.0.5/a"));
        for link in [
            "http://10.0.0.5:2375/containers/json",
            "http://169.254.169.254/latest/meta-data/",
            // A pattern of `--exclude`.
            "http://10.0.0.5/private/a",
        ] {
            assert!(refused(&website, link), "{link}");
        }
    }

    #[tokio::test]
    async fn a_start_url_with_credentials_keeps_the_crawl_on_its_origin() {
        // A public start host. The IP address needs no lookup in `learn`.
        let other_scheme = "https://93.184.215.14/a";
        for (start, expected) in [
            ("http://93.184.215.14/", false),
            ("http://review:secret@93.184.215.14/", true),
        ] {
            let Crawler {
                mut website, guard, ..
            } = prepare_with(start, &cli(false), Vec::new()).unwrap();
            guard.learn().await;
            refuse_links(&mut website, &guard, Vec::new()).unwrap();
            website.configuration.configure_allowlist();

            assert_eq!(refused(&website, other_scheme), expected, "{start}");
            assert!(!refused(&website, "http://93.184.215.14/a"), "{start}");
            // spider has the start URL with no credentials (b0021).
            assert_eq!(website.get_base_link().inner(), "http://93.184.215.14/");
        }
    }

    #[tokio::test]
    async fn a_credential_header_keeps_the_crawl_on_its_origin() {
        // The user decided on 2026-11-29: only `Authorization`, `Cookie`, and
        // `--cookie` keep the crawl on its origin.
        let other_scheme = "https://93.184.215.14/a";
        for (option, expected) in [
            (["-H", "Authorization: Bearer token"], true),
            (["-H", "cookie: a=1"], true),
            (["--cookie", "a=1"], true),
            (["-H", "X-Debug: 1"], false),
        ] {
            let mut args = vec!["webdiff"];
            args.extend(option);
            args.extend(["site", "http://a.example/", "http://b.example/"]);
            let cli = Cli::parse_from(args);
            let Crawler {
                mut website, guard, ..
            } = prepare_with("http://93.184.215.14/", &cli, Vec::new()).unwrap();
            guard.learn().await;
            refuse_links(&mut website, &guard, Vec::new()).unwrap();
            website.configuration.configure_allowlist();

            assert_eq!(refused(&website, other_scheme), expected, "{option:?}");
        }
    }

    #[tokio::test]
    async fn the_crawl_does_not_follow_a_link_of_the_blacklist() {
        // With `--tld`, `spider` gives `127.0.0.1:PORT` and `0.0.0.1:PORT`
        // the same root domain, `0.1:PORT`. So it follows a link from one
        // to the other. The guard refuses an IP address other than the start
        // host.
        let dir = tempfile::tempdir().unwrap();
        let site = dir.path().join("start");
        std::fs::create_dir_all(&site).unwrap();
        std::fs::write(site.join("same.html"), "<html><body>same</body></html>").unwrap();
        std::fs::write(site.join("index.html"), "<html><body></body></html>").unwrap();
        let options = webdiff_fixture_server::Options {
            sites_dir: dir.path().to_path_buf(),
            ..Default::default()
        };
        let server = webdiff_fixture_server::FixtureServer::start_with("start", options).unwrap();
        let port = server.addr().port();
        // The server reads each file at each request.
        std::fs::write(
            site.join("index.html"),
            format!(
                r#"<html><body><a href="/same.html">same</a>
                   <a href="http://0.0.0.1:{port}/other.html">other</a></body></html>"#
            ),
        )
        .unwrap();

        let start = format!("http://127.0.0.1:{port}/");
        let crawl = crawl(prepare_with(&start, &cli(true), Vec::new()).unwrap()).await;

        let urls: Vec<&str> = crawl.pages.iter().map(|page| page.url.as_str()).collect();
        assert!(
            urls.iter().any(|url| url.ends_with("/same.html")),
            "{urls:?}"
        );
        assert!(urls.iter().all(|url| !url.contains("0.0.0.1")), "{urls:?}");
    }
}
