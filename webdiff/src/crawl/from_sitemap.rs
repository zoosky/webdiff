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
/// The sitemap is `/sitemap.xml` of the base URL of `spider` after the first
/// run. `spider` 2.54.2 keeps its start URL there, also after a redirect of
/// the start page (b0023). So a start URL that redirects, for example from
/// `http://` to `https://www.`, gives the sitemap of the start origin, and
/// the reader follows its redirect. Both runs resolve the links against the
/// start origin, so they have the same scope.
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
    website.set_extra_links(links);
    website.persist_links();
    website.crawl().await;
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_chained_run_of_spider_keeps_the_scope_of_the_start_url() {
        // b0023: the start page redirects to an other host. spider 2.54.2
        // keeps the start URL for both runs, so the chained run resolves
        // the links of a page on the redirect target against the start
        // host, and requests them. If a release of spider moves
        // `get_url_parsed` but not `get_url`, the sitemap run gets an other
        // scope than the first run, and this test fails.
        use webdiff_fixture_server::{FixtureServer, Options as Served};

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("redirect");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(
            root.join("_routes.toml"),
            "[[redirect]]\nfrom = \"/\"\nto = \"{{origin}}/home.html\"\nstatus = 301\n",
        )
        .unwrap();
        std::fs::write(root.join("home.html"), r#"<a href="/a.html">a</a>"#).unwrap();
        std::fs::write(root.join("a.html"), "no links").unwrap();
        std::fs::write(root.join("orphan.html"), r#"<a href="/b.html">b</a>"#).unwrap();
        std::fs::write(root.join("b.html"), "no links").unwrap();
        let served = Served {
            sites_dir: dir.path().to_path_buf(),
            ..Served::default()
        };
        let server = FixtureServer::start_with("redirect", served).unwrap();
        let port = server.addr().port();

        // The start host is `localhost`, and the redirect target is
        // `127.0.0.1`. The client of reqwest follows the redirect.
        let start = format!("http://localhost:{port}/");
        let mut website = Website::new(&start).build().unwrap();
        website.set_http_client(spider::reqwest::Client::new());
        website.crawl().await;

        assert_eq!(website.get_url().inner(), &start);
        assert_eq!(
            website.get_url_parsed().as_deref().map(Url::as_str),
            Some(start.as_str())
        );

        // The chained run, as `crawl` starts it.
        let mut orphan = HashSet::new();
        orphan.insert(CaseInsensitiveString::from(format!(
            "http://127.0.0.1:{port}/orphan.html"
        )));
        website.set_extra_links(orphan);
        website.persist_links();
        website.crawl().await;

        let visited = website.get_links();
        let expected = format!("http://localhost:{port}/b.html");
        assert!(
            visited.contains(&CaseInsensitiveString::from(expected.as_str())),
            "{visited:?}"
        );
    }
}
