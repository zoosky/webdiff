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
}

#[test]
fn a_crawl_with_a_low_concurrency_does_not_start() {
    let options = Options {
        concurrency: 2,
        ..Options::default()
    };

    let error = Crawler::new("https://review:secret@staging.example/", &options)
        .err()
        .unwrap();

    match error {
        Error::NotStarted { url, reason } => {
            // The URL of the error hides the password.
            assert_eq!(url, "https://review:***@staging.example/");
            assert!(matches!(reason, NotStarted::Concurrency { min: 4 }));
        }
        other => panic!("{other:?}"),
    }
}
