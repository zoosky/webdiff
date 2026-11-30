//! Tests of `webdiff::crawl` against a fixture site in a temporary
//! directory.
#![cfg(feature = "crawl")]

use std::sync::{Arc, Mutex};

use webdiff::Error;
use webdiff::crawl::{Crawler, NotStarted, Notice, Options};
use webdiff_fixture_server::FixtureServer;

/// A site with a page that `robots.txt` disallows, and no sitemap.
fn site(dir: &std::path::Path) -> FixtureServer {
    let root = dir.join("site");
    std::fs::create_dir_all(root.join("private")).unwrap();
    std::fs::write(
        root.join("index.html"),
        r#"<html><body><a href="/b.html">b</a> <a href="/private/a.html">a</a></body></html>"#,
    )
    .unwrap();
    std::fs::write(root.join("b.html"), "<html><body>b</body></html>").unwrap();
    std::fs::write(root.join("private/a.html"), "<html><body>a</body></html>").unwrap();
    std::fs::write(
        root.join("robots.txt"),
        "User-agent: *\nDisallow: /private/\n",
    )
    .unwrap();
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with("site", options).unwrap()
}

#[tokio::test]
async fn a_crawl_gives_its_notices_to_the_callback() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(dir.path());
    let options = Options {
        from_sitemap: true,
        ..Options::default()
    };
    let notices = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&notices);

    let crawl = Crawler::new(&server.url_for("/"), &options)
        .unwrap()
        .on_notice(move |notice| {
            let kind = match notice {
                Notice::RobotsBlocked { count, .. } => format!("blocked {count}"),
                Notice::SitemapUnreadable { reason } => format!("sitemap: {reason}"),
                other => format!("other: {other}"),
            };
            sink.lock().unwrap().push(kind);
        })
        .run()
        .await;

    let mut paths: Vec<&str> = crawl.pages.iter().map(|page| page.url.path()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["/", "/b.html"]);
    let notices = notices.lock().unwrap().clone();
    assert!(
        notices.iter().any(|notice| notice.starts_with("sitemap: ")
            && notice.ends_with("cannot be read: HTTP 404")),
        "{notices:?}"
    );
    assert!(notices.contains(&"blocked 1".to_owned()), "{notices:?}");
    assert!(
        !server
            .requested_paths()
            .iter()
            .any(|path| path.starts_with("/private/"))
    );
    // f0022: the crawl gives the URL that robots.txt disallowed.
    let disallowed: Vec<&str> = crawl
        .robots_disallowed
        .iter()
        .map(|url| url.path())
        .collect();
    assert_eq!(disallowed, ["/private/a.html"]);
}

#[tokio::test]
async fn a_crawl_that_ignores_robots_txt_has_no_disallowed_url() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(dir.path());
    let options = Options {
        respect_robots: false,
        ..Options::default()
    };

    let crawl = Crawler::new(&server.url_for("/"), &options)
        .unwrap()
        .run()
        .await;

    assert!(crawl.robots_disallowed.is_empty());
    assert!(
        crawl
            .pages
            .iter()
            .any(|page| page.url.path() == "/private/a.html")
    );
}

#[test]
fn a_crawl_with_a_concurrency_of_0_does_not_start() {
    let options = Options {
        concurrency: 0,
        ..Options::default()
    };

    let error = Crawler::new("https://review:secret@staging.example/", &options)
        .err()
        .unwrap();

    match error {
        Error::NotStarted { url, reason } => {
            // The URL of the error hides the password.
            assert_eq!(url, "https://review:***@staging.example/");
            assert!(matches!(reason, NotStarted::Concurrency { min: 1 }));
        }
        other => panic!("{other:?}"),
    }
}

/// A site whose start page links to ten pages with no links (b0020). Each
/// response waits 30 ms, so the requests of a crawl with no limit overlap.
fn leaves(dir: &std::path::Path) -> FixtureServer {
    let root = dir.join("leaves");
    std::fs::create_dir_all(&root).unwrap();
    let mut index = String::from("<html><body>");
    for page in 0..10 {
        index.push_str(&format!("<a href=\"/p{page}.html\">p{page}</a> "));
        std::fs::write(
            root.join(format!("p{page}.html")),
            "<html><body>no links</body></html>",
        )
        .unwrap();
    }
    index.push_str("</body></html>");
    std::fs::write(root.join("index.html"), index).unwrap();
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.to_path_buf(),
        delay: std::time::Duration::from_millis(30),
        ..Default::default()
    };
    FixtureServer::start_with("leaves", options).unwrap()
}

#[tokio::test]
async fn a_crawl_with_a_concurrency_limit_of_1_requests_each_page() {
    // With 1, spider 2.54.2 ended the crawl after the first page with no
    // links, and lost the other links of the batch (b0020,
    // spider-rs/spider#460). spider 2.54.3 keeps them. A limit of 4 shows
    // that the count of the requests at the same time works.
    let dir = tempfile::tempdir().unwrap();
    let server = leaves(dir.path());

    for concurrency in [1, 1, 1, 4] {
        server.clear_requests();
        let options = Options {
            concurrency,
            ..Options::default()
        };
        let crawl = Crawler::new(&server.url_for("/"), &options)
            .unwrap()
            .run()
            .await;

        let mut paths: Vec<&str> = crawl.pages.iter().map(|page| page.url.path()).collect();
        paths.sort_unstable();
        let expected: Vec<String> = std::iter::once("/".to_owned())
            .chain((0..10).map(|page| format!("/p{page}.html")))
            .collect();
        assert_eq!(paths, expected, "concurrency {concurrency}");
        if concurrency == 1 {
            assert_eq!(server.most_in_flight(), 1);
        } else {
            assert!(server.most_in_flight() > 1, "{}", server.most_in_flight());
        }
    }
}

#[tokio::test]
async fn a_large_crawl_with_a_concurrency_limit_of_1_is_complete() {
    use webdiff_fixture_server::generated::{self, OLD};

    let dir = tempfile::tempdir().unwrap();
    let expected = generated::generate(dir.path(), 1_000).unwrap();
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.path().to_path_buf(),
        ..Default::default()
    };
    let old = FixtureServer::start_with(OLD, options).unwrap();
    // The URLs of a crawl with `concurrency`, sorted.
    let urls = async |concurrency| {
        let options = Options {
            concurrency,
            ..Options::default()
        };
        let crawl = Crawler::new(&old.url(), &options).unwrap().run().await;
        let mut urls: Vec<String> = crawl
            .pages
            .iter()
            .map(|page| page.url.to_string())
            .collect();
        urls.sort_unstable();
        urls
    };

    let one = urls(1).await;
    let in_flight = old.most_in_flight();
    let default = urls(16).await;

    assert!(one.len() >= expected.old_pages, "{}", one.len());
    assert_eq!(one, default);
    assert_eq!(in_flight, 1);
}
