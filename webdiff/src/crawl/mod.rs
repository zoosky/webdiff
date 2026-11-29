//! The crawl of one site, as a list of crawled pages (f0015). The feature
//! `crawl`, on by default, gives this module.
//!
//! A crawl starts at a URL and follows the links of each page on the site.
//! The guard ([`guard`]) keeps it away from internal services: a page of a
//! site must not send the crawl to a cloud metadata service, for example.
//! The crawl obeys `robots.txt`, and it can read the sitemap too.
//!
//! The crawler is `spider`. No type of `spider` is in this API, so the
//! crawler can change with no API break.
//!
//! # Example
//!
//! ```no_run
//! use webdiff::crawl::{Crawler, Options};
//!
//! # async fn run() -> webdiff::Result<()> {
//! let options = Options {
//!     limit: Some(100),
//!     ..Options::default()
//! };
//! let crawl = Crawler::new("https://www.example.com/", &options)?
//!     .on_notice(|notice| eprintln!("{notice}"))
//!     .run()
//!     .await;
//! for page in &crawl.pages {
//!     println!("{} {}", page.status, page.url);
//! }
//! # Ok(())
//! # }
//! ```

pub mod credentials;
mod from_sitemap;
pub mod guard;
mod options;
mod outcome;
mod robots;
pub mod sitemap;

use std::borrow::Cow;
use std::sync::{Arc, Mutex, PoisonError};

use spider::compact_str::CompactString;
use spider::page::Page;
use spider::website::Website;
use url::Url;

use crate::Error;
#[cfg(feature = "content")]
use crate::content::{Selectors, Text};
use crate::inventory::CrawledPage;
#[cfg(feature = "seo")]
use crate::seo::Metadata;
use crate::utils::shown_text;
use from_sitemap::Sitemap;
pub use options::{CONCURRENCY, Header, MIN_CONCURRENCY, Options, Resolve, USER_AGENT};
use outcome::OFF_ORIGIN_HINT;
pub use outcome::{Crawl, NotStarted, Notice};

/// A callback of the notices of a crawl (see [`Crawler::on_notice`]).
type Callback = Arc<dyn Fn(&Notice) + Send + Sync>;

/// The callback of the notices of a crawl, or none.
#[derive(Clone, Default)]
struct Notify(Option<Callback>);

impl Notify {
    /// Gives `notice` to the callback.
    fn send(&self, notice: Notice) {
        if let Some(callback) = &self.0 {
            callback(&notice);
        }
    }
}

/// A crawl that is ready to start: the website of `spider`, with the client
/// of webdiff, and the guard of that client.
pub struct Crawler {
    /// The website of `spider`.
    website: Website,
    /// The guard of the client (b0011, b0014).
    guard: guard::Guard,
    /// The patterns of [`Options::exclude`]. The crawl adds them to the
    /// patterns of the guard (see [`refuse_links`]).
    blacklist: Vec<String>,
    /// The limit of [`Options::limit`].
    limit: Option<u32>,
    /// The sitemap of [`Options::from_sitemap`], or `None` without it.
    from_sitemap: Option<Sitemap>,
    /// The client of `website`, for the request of `robots.txt`, or `None`
    /// with no respect for `robots.txt`.
    robots: Option<spider::Client>,
    /// True when the client sends credentials with each request: the Basic
    /// Auth of the start URL, a cookie, or an `Authorization` header (b0021).
    credentials: bool,
    /// True when the crawl reads the SEO metadata of each page.
    #[cfg(feature = "seo")]
    metadata: bool,
    /// The selectors of the main text of each page, or `None` when the crawl
    /// does not read the text.
    #[cfg(feature = "content")]
    content: Option<Selectors>,
    /// The callback of the notices.
    notify: Notify,
}

impl Crawler {
    /// Builds the crawl of the site at `url` with `options`. A user name and
    /// a password in `url` go with each request of the crawl, as Basic Auth,
    /// and the crawl then stays on the origin of `url` (b0021). A `url` with
    /// no `://` gets `https://` at the start, for example
    /// `staging.example/`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::NotStarted`] when the crawler cannot parse `url`, or
    /// when an option is not valid for a crawl, for example a
    /// [`Options::concurrency`] below [`MIN_CONCURRENCY`]. The URL of the
    /// error hides its password.
    pub fn new(url: &str, options: &Options) -> Result<Self, Error> {
        let url = with_scheme(url);
        Self::with_proxies(&url, options, guard::proxy_hosts()).map_err(|reason| {
            Error::NotStarted {
                url: shown_text(&url),
                reason,
            }
        })
    }

    /// Makes the crawl read the SEO metadata of each HTML page with a 2xx
    /// status, from the HTML that it has already, with no extra request
    /// (f0009). The metadata is in [`Crawl::metadata`].
    #[cfg(feature = "seo")]
    pub fn with_metadata(mut self) -> Self {
        self.metadata = true;
        self
    }

    /// Makes the crawl read the main text of each HTML page with a 2xx
    /// status, with `selectors`, from the HTML that it has already, with no
    /// extra request (f0010). The text is in [`Crawl::content`].
    #[cfg(feature = "content")]
    pub fn with_content(mut self, selectors: Selectors) -> Self {
        self.content = Some(selectors);
        self
    }

    /// Gives each notice of the crawl to `callback`, at the time that it
    /// occurs. See [`Notice`]. Without a callback, the crawl gives no notice.
    pub fn on_notice(mut self, callback: impl Fn(&Notice) + Send + Sync + 'static) -> Self {
        self.notify = Notify(Some(Arc::new(callback)));
        self
    }

    /// [`Crawler::new`] with given proxy hosts, so a test does not read the
    /// proxy settings of the machine.
    fn with_proxies(
        url: &str,
        options: &Options,
        proxy_hosts: Vec<String>,
    ) -> Result<Self, NotStarted> {
        if options.concurrency < MIN_CONCURRENCY {
            return Err(NotStarted::Concurrency {
                min: MIN_CONCURRENCY,
            });
        }
        // spider takes a limit of 0 as no limit, but the result would say
        // that the crawl stopped at it.
        if options.limit == Some(0) {
            return Err(NotStarted::ZeroLimit);
        }
        // The credentials of the start URL go to the client as a header, not
        // to spider (b0021, see `credentials`). Without a scheme, the user
        // name would be the scheme, and the URL would keep the credentials.
        let url = with_scheme(url);
        let (plain, auth) = credentials::split(&url);
        let access = credentials::Access::new(&options.headers, &options.cookies, auth)?;
        if access.has_credentials() && options.tld {
            return Err(NotStarted::CredentialsWithTld);
        }
        let mut website = Website::new(&plain);

        website.with_tld(options.tld);
        website.with_concurrency_limit(Some(options.concurrency));
        // `configure_http_client_builder` below reads these settings. With no
        // user agent, spider sends a random user agent of a browser.
        website.with_danger_accept_invalid_certs(options.accept_invalid_certs);
        website.with_user_agent(Some(&options.user_agent));
        // `run` reads robots.txt before the first page (see `robots`).
        website.with_respect_robots_txt(options.respect_robots);

        if let Some(delay) = options.delay {
            website.with_delay(delay);
        }
        if let Some(limit) = options.limit {
            website.with_limit(limit);
        }
        if let Some(depth) = options.depth {
            website.with_depth(depth);
        }

        // `Website::build` fails only for a URL that it cannot parse, and its
        // error value is the `Website` itself, with no detail.
        let mut website = website.build().map_err(|_| NotStarted::Url)?;

        // The client of spider, with the guard of webdiff (b0011, b0014).
        // `configure_headers` comes first, as in the setup of spider, so the
        // client has the same headers. The start URL is the URL that spider
        // parsed: spider adds `https://` to a URL with no scheme.
        let start = website
            .get_url_parsed()
            .as_deref()
            .cloned()
            .ok_or(NotStarted::Url)?;
        // The patterns of `exclude` apply to the links (see `refuse_links`)
        // and to the redirects (the policy of the guard).
        let user = regex::RegexSet::new(&options.exclude).map_err(NotStarted::Exclude)?;
        // `start` has no path (spider clears it), so check the start URL that
        // spider got. spider checks the same text.
        if let Some(index) = user.matches(&plain).iter().next() {
            return Err(NotStarted::StartExcluded {
                pattern: options.exclude[index].clone(),
            });
        }
        if !options.include.is_empty() {
            // The crawl always requests its start URL, in the form that spider
            // stores. spider 2.54.2 compiles the list only after the first
            // page, so this pattern keeps the start URL if a later version
            // does not.
            let mut include = options.include.clone();
            include.push(format!(
                "^{}$",
                regex::escape(website.get_base_link().inner())
            ));
            regex::RegexSet::new(&include).map_err(NotStarted::Include)?;
            let include: Vec<CompactString> =
                include.into_iter().map(CompactString::from).collect();
            website.with_whitelist_url(Some(include));
        }
        let sitemap = if options.from_sitemap {
            // The sitemap reader has its own client, so its start URL keeps
            // the credentials.
            let mut start =
                Url::parse(website.get_base_link().inner()).map_err(|_| NotStarted::Url)?;
            if let Ok(given) = Url::parse(&url)
                && given.origin() == start.origin()
            {
                credentials::with_credentials_of(&mut start, &given);
            }
            // The start URL has the credentials of the user, so the headers
            // of the reader have no Basic Auth.
            let headers = credentials::Access::new(&options.headers, &options.cookies, None)?;
            Some(Sitemap {
                start,
                exclude: user.clone(),
                fetch: sitemap::Fetch::of(options, headers),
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
            &options.resolve,
        );
        if access.has_credentials() {
            guard.with_credentials();
        }
        let client = builder.build().map_err(NotStarted::Client)?;
        let robots = options.respect_robots.then(|| client.clone());
        website.set_http_client(client);
        Ok(Self {
            website,
            guard,
            blacklist: options.exclude.clone(),
            limit: options.limit,
            from_sitemap: sitemap,
            robots,
            credentials: access.has_credentials(),
            #[cfg(feature = "seo")]
            metadata: false,
            #[cfg(feature = "content")]
            content: None,
            notify: Notify::default(),
        })
    }

    /// Crawls the site and collects each page that the crawl requested.
    /// First, the guard resolves the start host and the proxy names (see
    /// [`guard::Guard::learn`]), and gives the crawler the links that the
    /// crawl must not follow (see [`guard::Guard::link_blacklist`]). Then the
    /// crawl reads `robots.txt`: a start URL that the file disallows gives a
    /// crawl that did not start ([`Crawl::not_started`]).
    ///
    /// The collector is a callback of `spider` that runs in the crawl task of
    /// each page, before the crawl follows the links of the page. There is no
    /// queue between the crawl and the collector, so no page can get lost, as
    /// with the earlier page channel (b0012). Also, `spider` holds no page
    /// for a subscriber.
    pub async fn run(self) -> Crawl {
        let Self {
            mut website,
            guard,
            blacklist,
            limit,
            from_sitemap,
            robots,
            credentials,
            #[cfg(feature = "seo")]
            metadata,
            #[cfg(feature = "content")]
            content,
            notify,
        } = self;
        guard.learn().await;
        if let Err(reason) = refuse_links(&mut website, &guard, blacklist) {
            return Crawl {
                not_started: Some(reason),
                ..Crawl::default()
            };
        }
        if let Some(client) = &robots
            && let Err(reason) = robots::prepare(&mut website, client, &notify).await
        {
            return Crawl {
                not_started: Some(reason),
                ..Crawl::default()
            };
        }
        let blocked = robots::collect_blocked(&mut website);

        let collected = Arc::new(Mutex::new(Crawl::default()));
        let sink = Arc::clone(&collected);
        // True when the crawl reads the HTML of each page: for the metadata,
        // for the text, or for both.
        #[cfg(any(feature = "seo", feature = "content"))]
        let reads_html = {
            #[cfg_attr(not(all(feature = "seo", feature = "content")), allow(unused_mut))]
            let mut reads = false;
            #[cfg(feature = "seo")]
            {
                reads |= metadata;
            }
            #[cfg(feature = "content")]
            {
                reads |= content.is_some();
            }
            reads
        };
        website.with_on_should_crawl_callback_closure(Some(move |page: &Page| {
            let crawled = crawled_page(page);
            // The HTML of the page, one time for both parsers.
            // `get_html_cow` gives the text in the charset of the page, also
            // for a page that is not UTF-8, so it can decode the whole page.
            #[cfg(any(feature = "seo", feature = "content"))]
            let html = crawled
                .as_ref()
                .filter(|crawled| reads_html && crawled.is_success() && is_html(crawled))
                .map(|crawled| (crawled.location().clone(), page.get_html_cow()));
            // The parses run before the lock, so they do not block the other
            // crawl tasks.
            #[cfg(feature = "seo")]
            let fields = html.as_ref().filter(|_| metadata).map(|(location, html)| {
                (location.clone(), Metadata::parse(html.as_bytes(), location))
            });
            // The main text of the page (f0010).
            #[cfg(feature = "content")]
            let text = html
                .as_ref()
                .zip(content.as_ref())
                .map(|((location, html), selectors)| {
                    (location.clone(), Text::extract(html.as_bytes(), selectors))
                });
            let mut crawl = sink.lock().unwrap_or_else(PoisonError::into_inner);
            if crawl.first_error.is_none() {
                crawl.first_error = page.error_status.as_ref().map(ToString::to_string);
            }
            #[cfg(feature = "seo")]
            if let Some((location, fields)) = fields {
                crawl.metadata.insert(location, fields);
            }
            #[cfg(feature = "content")]
            if let Some((location, text)) = text {
                crawl.content.insert(location, text);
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
            from_sitemap::crawl(&mut website, sitemap, limit, crawled, &notify).await;
        }
        robots::report_blocked(&website, &blocked, &notify);

        // `website` holds the callback, and with it the other `Arc`.
        drop(website);
        let mut crawl =
            std::mem::take(&mut *collected.lock().unwrap_or_else(PoisonError::into_inner));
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
}

/// `url` with `https://` at the start when it has no `://`, as spider
/// prepares a URL with no scheme. So `review:secret@staging.example/` is a
/// URL with credentials, not a URL with the scheme `review`.
fn with_scheme(url: &str) -> Cow<'_, str> {
    if url.contains("://") {
        Cow::Borrowed(url)
    } else {
        Cow::Owned(format!("https://{url}"))
    }
}

/// Gives `website` the blacklist of the links that the crawl must not
/// follow: the patterns of the guard (b0019, see
/// [`guard::Guard::link_blacklist`]) and the patterns of
/// [`Options::exclude`] in `user` (b0005). Call it after
/// [`guard::Guard::learn`]. `spider` compiles the blacklist when the crawl
/// starts.
///
/// # Errors
///
/// Returns [`NotStarted::Blacklist`] when a pattern is not a valid regular
/// expression. `spider` uses an empty blacklist in that case, with no error,
/// so the crawl must not start.
fn refuse_links(
    website: &mut Website,
    guard: &guard::Guard,
    user: Vec<String>,
) -> Result<(), NotStarted> {
    let mut patterns = guard.link_blacklist();
    patterns.extend(user);
    regex::RegexSet::new(&patterns).map_err(NotStarted::Blacklist)?;
    let blacklist: Vec<CompactString> = patterns.into_iter().map(CompactString::from).collect();
    website.with_blacklist_url(Some(blacklist));
    Ok(())
}

/// True when the content type of `crawled` is HTML, so the crawl reads its
/// metadata and its text.
#[cfg(any(feature = "seo", feature = "content"))]
fn is_html(crawled: &CrawledPage) -> bool {
    crawled
        .content_type
        .as_deref()
        .is_some_and(|kind| kind.to_ascii_lowercase().contains("html"))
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
    use reqwest::header::{HeaderName, HeaderValue};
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

    /// The options of a crawl, with `tld` or not.
    fn options(tld: bool) -> Options {
        Options {
            tld,
            ..Options::default()
        }
    }

    #[tokio::test]
    async fn spider_refuses_the_links_of_the_guard() {
        // The start host is internal by its URL, so `learn` needs no lookup.
        let crawler =
            Crawler::with_proxies("http://10.0.0.5/", &options(false), Vec::new()).unwrap();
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
            // A pattern of `exclude`.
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
            } = Crawler::with_proxies(start, &options(false), Vec::new()).unwrap();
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
    async fn a_start_url_with_no_scheme_keeps_its_credentials_out_of_the_crawler() {
        let Crawler { website, guard, .. } =
            Crawler::with_proxies("review:secret@93.184.215.14/", &options(false), Vec::new())
                .unwrap();
        guard.learn().await;

        assert_eq!(website.get_base_link().inner(), "https://93.184.215.14/");
        // The guard knows of the credentials, so the crawl stays on its
        // origin.
        assert!(
            guard
                .check_redirect(&Url::parse("https://93.184.215.15/").unwrap(), 1)
                .is_err()
        );
        let tld =
            Crawler::with_proxies("review:secret@staging.example/", &options(true), Vec::new());
        assert!(matches!(tld, Err(NotStarted::CredentialsWithTld)));
    }

    #[test]
    fn a_limit_of_0_does_not_start() {
        let options = Options {
            limit: Some(0),
            ..Options::default()
        };
        assert!(matches!(
            Crawler::with_proxies("https://staging.example/", &options, Vec::new()),
            Err(NotStarted::ZeroLimit)
        ));
    }

    #[tokio::test]
    async fn a_credential_header_keeps_the_crawl_on_its_origin() {
        // The user decided on 2026-11-29: only `Authorization`, `Cookie`, and
        // `--cookie` keep the crawl on its origin.
        let other_scheme = "https://93.184.215.14/a";
        let header = |name: &'static str, value: &'static str| Header {
            name: HeaderName::from_static(name),
            value: HeaderValue::from_static(value),
        };
        for (option, expected) in [
            (vec![header("authorization", "Bearer token")], true),
            (vec![header("cookie", "a=1")], true),
            (Vec::new(), true),
            (vec![header("x-debug", "1")], false),
        ] {
            // The third case has the cookie of `cookies`.
            let cookies = if option.is_empty() {
                vec!["a=1".to_owned()]
            } else {
                Vec::new()
            };
            let options = Options {
                headers: option.clone(),
                cookies,
                ..Options::default()
            };
            let Crawler {
                mut website, guard, ..
            } = Crawler::with_proxies("http://93.184.215.14/", &options, Vec::new()).unwrap();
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
        let served = webdiff_fixture_server::Options {
            sites_dir: dir.path().to_path_buf(),
            ..Default::default()
        };
        let server = webdiff_fixture_server::FixtureServer::start_with("start", served).unwrap();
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
        let crawl = Crawler::with_proxies(&start, &options(true), Vec::new())
            .unwrap()
            .run()
            .await;

        let urls: Vec<&str> = crawl.pages.iter().map(|page| page.url.as_str()).collect();
        assert!(
            urls.iter().any(|url| url.ends_with("/same.html")),
            "{urls:?}"
        );
        assert!(urls.iter().all(|url| !url.contains("0.0.0.1")), "{urls:?}");
    }
}
