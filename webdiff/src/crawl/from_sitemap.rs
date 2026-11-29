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
    adopt_landed_url(website);
    website.set_extra_links(links);
    website.persist_links();
    website.crawl().await;
}

/// Gives `website` the URL where its start page landed, before a chained
/// run (b0023). After a redirect of the start page to an other origin,
/// `spider` 2.54.2 moves its base URL (`get_url_parsed`) to the redirect
/// target, but it keeps its start URL (`get_url`). The first run takes its
/// scope from the redirect target. A chained run builds its scope from the
/// start URL again (`setup_selectors`), so it refuses each link on the
/// landed host, and it gives each link the scheme of the start URL.
///
/// The URL of `spider` has no credentials (b0021), so the base URL is used
/// as it is. A link back to the start host is then out of the scope of the
/// chained run. The first run kept such a link, but the start host only
/// redirects to the landed host.
fn adopt_landed_url(website: &mut Website) {
    let Some(landed) = website.get_url_parsed().as_deref().cloned() else {
        return;
    };
    let start = Url::parse(website.get_url().inner()).ok();
    if start.is_some_and(|start| start.origin() != landed.origin()) {
        website.set_url_only(landed.as_str());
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
        std::fs::write(
            root.join("orphan.html"),
            r#"<a href="/b.html">b</a> <a href="{{origin}}/d.html">d</a>"#,
        )
        .unwrap();
        for page in ["a", "b", "d"] {
            std::fs::write(root.join(format!("{page}.html")), "no links").unwrap();
        }
        let served = webdiff_fixture_server::Options {
            sites_dir: dir.to_path_buf(),
            ..Default::default()
        };
        webdiff_fixture_server::FixtureServer::start_with("redirect", served).unwrap()
    }

    /// The paths that `server` got on the host `127.0.0.1`, after a first
    /// run from `localhost` and a chained run with the orphan page.
    /// `adopt` gives spider the landed URL before the chained run.
    async fn chained_run(adopt: bool) -> Vec<String> {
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

        if adopt {
            adopt_landed_url(&mut website);
        }
        let mut orphan = HashSet::new();
        orphan.insert(CaseInsensitiveString::from(format!(
            "http://127.0.0.1:{port}/orphan.html"
        )));
        website.set_extra_links(orphan);
        website.persist_links();
        website.crawl().await;

        let landed = format!("127.0.0.1:{port}");
        let mut paths: Vec<String> = server
            .requests()
            .into_iter()
            .filter(|request| request.header("host") == Some(landed.as_str()))
            .map(|request| request.path)
            .collect();
        paths.sort();
        paths
    }

    #[tokio::test]
    async fn a_chained_run_after_a_redirect_crawls_the_links_on_the_landed_host() {
        // b0023: without the landed URL, spider refuses the links of the
        // orphan page, because their host is not the start host. When a
        // release of spider fixes this, this check fails, and
        // `adopt_landed_url` can go.
        assert_eq!(
            chained_run(false).await,
            ["/a.html", "/home.html", "/orphan.html"]
        );
        // With it, the chained run requests them on the landed host.
        assert_eq!(
            chained_run(true).await,
            [
                "/a.html",
                "/b.html",
                "/d.html",
                "/home.html",
                "/orphan.html"
            ]
        );
    }

    #[test]
    fn the_landed_url_changes_only_after_a_redirect_to_an_other_origin() {
        let mut website = Website::new("http://old.example/").build().unwrap();
        adopt_landed_url(&mut website);
        assert_eq!(website.get_url().inner(), "http://old.example/");
    }
}
