//! The second run of a crawl with `from_sitemap` (f0008): the crawl also
//! requests the URLs of `/sitemap.xml` that no link reaches.

use crate::url::Url;
use spider::CaseInsensitiveString;
use spider::hashbrown::HashSet;
use spider::website::Website;

use super::credentials::with_credentials_of;
use super::{Notice, Notify};
use crate::utils::shown;

/// The settings of [`Options::from_sitemap`](super::Options::from_sitemap)
/// for one crawl.
pub struct Sitemap {
    /// The start URL, in the form that spider stores, with the credentials
    /// that the user gave.
    pub start: Url,
    /// The patterns of [`Options::exclude`](super::Options::exclude).
    pub exclude: regex::RegexSet,
    /// The settings of the client of the sitemap reader.
    pub fetch: crate::crawl::sitemap::Fetch,
}

/// The second run of a crawl with `from_sitemap`: `website` crawls the
/// URLs of the sitemap that the first run did not reach, and the links of
/// their pages. So the crawl finds the pages that no link reaches. `crawled`
/// is the number of pages of the first run.
///
/// The sitemap is `/sitemap.xml` of the origin where the start page landed,
/// so a start URL that redirects, for example from `http://` to
/// `https://www.`, gets the sitemap of the site that the first run crawled.
///
/// The run uses the chained crawl of `spider` (`persist_links`): it keeps
/// the visited URLs, and it does not request the start URL again. Each URL
/// passes the checks of `spider`, so `robots.txt`, `exclude`, `include`,
/// `depth`, and the guard apply. With a `limit`, the two runs together
/// request no more pages than the limit.
///
/// A sitemap that cannot be read, or that lists no URL on the origin of the
/// crawl, gives a notice. Then the crawl keeps the pages of the first run.
pub async fn crawl(
    website: &mut Website,
    sitemap: &Sitemap,
    limit: Option<u32>,
    crawled: usize,
    notify: &Notify,
) {
    let remaining = limit.map(|limit| (limit as usize).saturating_sub(crawled));
    if remaining == Some(0) {
        return;
    }
    let base = landed(website.get_url_parsed().as_deref(), &sitemap.start);
    let Ok(location) = base.join("/sitemap.xml") else {
        return;
    };
    // The guard of the sitemap has the start URL of the user as its start, so
    // the landed origin gets no trust of its own.
    let urls = match crate::crawl::sitemap::urls(
        &location,
        &sitemap.start,
        &sitemap.fetch,
        &sitemap.exclude,
    )
    .await
    {
        Ok(urls) => urls,
        Err(error) => {
            notify.send(Notice::SitemapUnreadable {
                reason: error.to_string(),
            });
            return;
        }
    };
    let listed = urls.len();
    let (links, other_origins) = links(urls, &base, &website.get_links());
    if listed > 0 && other_origins == listed {
        notify.send(Notice::SitemapOffOrigin {
            sitemap: shown(&location),
            origin: base.origin().ascii_serialization(),
            listed,
        });
    }
    // With no extra links, `spider` would crawl the start URL again.
    if links.is_empty() {
        return;
    }
    if let Some(remaining) = remaining {
        // The budget of `spider` counts the start URL of a run, and this run
        // has none, so it needs one more.
        website.with_limit(u32::try_from(remaining + 1).unwrap_or(u32::MAX));
    }
    chained_run(website, links).await;
}

/// The chained run of `spider` with `links`: it keeps the visited URLs, and
/// it does not request the start URL again. It gets the scope of the landed
/// URL first (see [`adopt_landed_url`]).
async fn chained_run(website: &mut Website, links: HashSet<CaseInsensitiveString>) {
    adopt_landed_url(website);
    website.set_extra_links(links);
    website.persist_links();
    website.crawl().await;
}

/// Gives `website` the URL where its start page landed, before a chained
/// run (b0023).
///
/// After a redirect of the start page to an other origin, `spider` 2.54.2
/// moves its base URL (`get_url_parsed`) to the redirect target. But it
/// keeps its start URL (`get_url`). The first run takes its scope from the
/// redirect target. A chained run builds its scope from the start URL again
/// (`setup_selectors`). So it refuses each link on the landed host, and it
/// gives each link the scheme of the start URL.
///
/// - The landed URL comes from a `Location` header, so it can have
///   credentials and a fragment. The URL of `spider` has none (b0021).
/// - The first run also kept the links back to the start host. The host of
///   the start URL becomes an external domain of the crawl, so the chained
///   run keeps them too.
fn adopt_landed_url(website: &mut Website) {
    let Some(mut landed) = website.get_url_parsed().as_deref().cloned() else {
        return;
    };
    let Ok(start) = Url::parse(website.get_url().inner()) else {
        return;
    };
    if start.origin() == landed.origin() {
        return;
    }
    // A URL with a host can have credentials, so these calls do not fail.
    let _ = landed.set_username("");
    let _ = landed.set_password(None);
    landed.set_fragment(None);
    website.set_url_only(landed.as_str());
    // `validate_link` of spider compares an external domain with the host
    // of a link, with no port.
    if let Some(host) = start.host_str() {
        website.with_external_domains(Some(std::iter::once(host.to_owned())));
    }
}

/// The base of the sitemap: `landed`, the start URL of `spider` after the
/// first run, or `start` when spider has none. On the origin of `start`, it
/// gets the credentials of `start`, so a staging site behind Basic Auth gets
/// them. On an other origin, it gets no credentials: they belong to the
/// start host.
fn landed(landed: Option<&Url>, start: &Url) -> Url {
    let mut base = landed.cloned().unwrap_or_else(|| start.clone());
    base.set_path("/");
    base.set_query(None);
    base.set_fragment(None);
    if base.origin() == start.origin() {
        with_credentials_of(&mut base, start);
    }
    base
}

/// The links of the second run: the URLs of the sitemap on the origin of
/// `base` that are not in `visited`, with no credentials. Also gives the
/// number of URLs on other origins.
///
/// `spider` has each URL with no credentials, also the start URL. Its client
/// sends the Basic Auth of the start URL with each request (b0021).
fn links(
    urls: Vec<Url>,
    base: &Url,
    visited: &HashSet<CaseInsensitiveString>,
) -> (HashSet<CaseInsensitiveString>, usize) {
    let mut other_origins = 0;
    let mut links = HashSet::new();
    for mut url in urls {
        if url.origin() != base.origin() {
            other_origins += 1;
            continue;
        }
        let _ = url.set_username("");
        let _ = url.set_password(None);
        let link = CaseInsensitiveString::from(url.as_str());
        if !visited.contains(&link) {
            links.insert(link);
        }
    }
    (links, other_origins)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn the_base_is_the_origin_where_the_start_page_landed() {
        let start = url("http://new.example/");
        let landed_url = url("https://www.new.example/");

        assert_eq!(
            landed(Some(&landed_url), &start).as_str(),
            "https://www.new.example/"
        );
        assert_eq!(landed(None, &start).as_str(), "http://new.example/");
    }

    #[test]
    fn the_base_gets_the_credentials_only_on_the_start_origin() {
        let start = url("https://review:secret@staging.example/de/");

        assert_eq!(
            landed(Some(&url("https://staging.example/")), &start).as_str(),
            "https://review:secret@staging.example/"
        );
        assert_eq!(
            landed(Some(&url("https://www.staging.example/")), &start).as_str(),
            "https://www.staging.example/"
        );
    }

    #[test]
    fn the_links_have_no_credentials_and_skip_the_visited_urls() {
        let base = url("https://review:secret@staging.example/");
        let mut visited = HashSet::new();
        visited.insert(CaseInsensitiveString::from("https://staging.example/"));
        visited.insert(CaseInsensitiveString::from(
            "https://staging.example/about.html",
        ));

        let urls = vec![
            url("https://staging.example/"),
            url("https://staging.example/about.html"),
            url("https://staging.example/orphan.html"),
            url("https://other.example/away.html"),
        ];

        let (links, other_origins) = links(urls, &base, &visited);

        let links: Vec<&str> = links.iter().map(|link| link.inner().as_str()).collect();
        assert_eq!(links, ["https://staging.example/orphan.html"]);
        assert_eq!(other_origins, 1);
    }

    /// A site whose start page `/` redirects to an other host: from
    /// `localhost` to `127.0.0.1`, on the same fixture server. Its orphan
    /// page links to `/b.html` and to `{{origin}}/d.html`.
    fn redirect_site(dir: &std::path::Path) -> webdiff_fixture_server::FixtureServer {
        let root = dir.join("redirect");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("_routes.toml"),
            "[[redirect]]\nfrom = \"/\"\nto = \"http://127.0.0.1:{{port}}/home.html\"\nstatus = 301\n",
        )
        .unwrap();
        std::fs::write(root.join("home.html"), r#"<a href="/a.html">a</a>"#).unwrap();
        for page in ["a", "b", "d", "e"] {
            std::fs::write(root.join(format!("{page}.html")), "no links").unwrap();
        }
        let served = webdiff_fixture_server::Options {
            sites_dir: dir.to_path_buf(),
            ..Default::default()
        };
        let server = webdiff_fixture_server::FixtureServer::start_with("redirect", served).unwrap();
        // `/b.html` and `{{origin}}/d.html` are on the landed host, and
        // `e.html` is on the start host `localhost`. The server reads each
        // file at each request, and it fills in no port in a file.
        let port = server.addr().port();
        std::fs::write(
            root.join("orphan.html"),
            format!(
                r#"<a href="/b.html">b</a> <a href="{{{{origin}}}}/d.html">d</a>
                   <a href="http://localhost:{port}/e.html">e</a>"#
            ),
        )
        .unwrap();
        server
    }

    /// The requests of the chained run with the orphan page, as `host path`,
    /// after a first run from `localhost`. The host is `start` or `landed`.
    /// With `fixed`, the chained run is [`chained_run`] of the sitemap run,
    /// else the plain chained run of `spider`.
    async fn chained_requests(fixed: bool) -> Vec<String> {
        let dir = tempfile::tempdir().unwrap();
        let server = redirect_site(dir.path());
        let port = server.addr().port();
        // No guard here: it refuses a redirect to an other loopback name.
        // The client of reqwest follows the redirect.
        let mut website = Website::new(&format!("http://localhost:{port}/"))
            .build()
            .unwrap();
        website.set_http_client(spider::reqwest::Client::new());
        website.crawl().await;
        assert_eq!(
            website.get_url_parsed().as_deref().map(Url::as_str),
            Some(format!("http://127.0.0.1:{port}/").as_str()),
            "spider moves its base URL to the redirect target"
        );
        let first = server.requests().len();

        let mut orphan = HashSet::new();
        orphan.insert(CaseInsensitiveString::from(format!(
            "http://127.0.0.1:{port}/orphan.html"
        )));
        if fixed {
            chained_run(&mut website, orphan).await;
        } else {
            website.set_extra_links(orphan);
            website.persist_links();
            website.crawl().await;
        }

        let mut requests: Vec<String> = server
            .requests()
            .into_iter()
            .skip(first)
            .map(|request| {
                let host = request.header("host").unwrap_or_default();
                let host = if host.starts_with("localhost") {
                    "start"
                } else {
                    "landed"
                };
                format!("{host} {}", request.path)
            })
            .collect();
        requests.sort();
        requests
    }

    #[tokio::test]
    async fn a_chained_run_after_a_redirect_crawls_the_links_on_the_landed_host() {
        // b0023: the plain chained run of spider refuses the links of the
        // orphan page on the landed host, because it builds its scope from
        // the start URL. When a release of spider fixes this, this check
        // fails, and `adopt_landed_url` can go.
        assert_eq!(
            chained_requests(false).await,
            ["landed /orphan.html", "start /e.html"]
        );
        // The chained run of the sitemap run requests the links on the
        // landed host, and keeps the link back to the start host.
        assert_eq!(
            chained_requests(true).await,
            [
                "landed /b.html",
                "landed /d.html",
                "landed /orphan.html",
                "start /e.html"
            ]
        );
    }

    #[test]
    fn the_landed_url_changes_only_after_a_redirect_to_an_other_origin() {
        // `set_url` sets the base URL and the URL of spider, and
        // `set_url_only` only the URL, as a redirect of the start page does.
        let website = |landed: &str, start: &str| {
            let mut website = Website::new(start).build().unwrap();
            website.set_url(landed);
            website.set_url_only(start);
            website
        };

        // No redirect.
        let mut same = Website::new("http://old.example/").build().unwrap();
        adopt_landed_url(&mut same);
        assert_eq!(same.get_url().inner(), "http://old.example/");

        // The same origin, and a start URL with a path: no change.
        let mut path = website("http://old.example/", "http://old.example/de/");
        adopt_landed_url(&mut path);
        assert_eq!(path.get_url().inner(), "http://old.example/de/");

        // An other scheme: the chained run gets the scheme of the landed URL.
        let mut scheme = website("https://old.example/", "http://old.example/");
        adopt_landed_url(&mut scheme);
        assert_eq!(scheme.get_url().inner(), "https://old.example/");
        assert_eq!(scheme.setup_selectors().1[1], "https");

        // A landed URL with credentials and a fragment: neither goes to
        // spider.
        let mut secret = website(
            "https://review:secret@www.old.example/#top",
            "http://old.example/",
        );
        adopt_landed_url(&mut secret);
        assert_eq!(secret.get_url().inner(), "https://www.old.example/");
    }
}
