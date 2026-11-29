//! Tests of `webdiff::site` against the fixture sites `site-a` and `site-b`
//! (`fixture-server/sites/README.md`).
#![cfg(all(feature = "crawl", feature = "seo"))]

use std::sync::{Arc, Mutex};

use webdiff::Error;
use webdiff::site::{Check, FailClass, Notice, Options, Site};
use webdiff::url::Url;
use webdiff_fixture_server::FixtureServer;

/// The site at the root of `server`.
fn site(server: &FixtureServer) -> Site {
    Site::new(Url::parse(&server.url_for("/")).unwrap())
}

/// The options of the comparison of `site-a` with `site-b`.
fn options(fail_on: Vec<FailClass>) -> Options {
    Options {
        rules: vec!["/de/produkte/=/de/products/".parse().unwrap()],
        fail_on,
        ..Options::default()
    }
}

#[tokio::test]
async fn the_check_compares_the_fixture_sites() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let notices = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&notices);

    let report = Check::new(
        site(&old),
        site(&new),
        options(vec![FailClass::Missing, FailClass::Missing, FailClass::Seo]),
    )
    .on_notice(move |notice: &Notice| sink.lock().unwrap().push(notice.to_string()))
    .run()
    .await
    .expect("compare the sites");

    // The counts of the golden report (`cli/tests/data/site-report.json`).
    assert_eq!(report.comparison().matched.len(), 7);
    assert_eq!(report.count(FailClass::Missing), 1);
    assert_eq!(report.count(FailClass::New), 1);
    assert_eq!(report.count(FailClass::Seo), 11);
    // Each class one time, in the order of the options.
    assert_eq!(report.failing(), [FailClass::Missing, FailClass::Seo]);
    assert!(report.failed());

    let json: serde_json::Value = serde_json::from_str(&report.to_json()).unwrap();
    assert_eq!(json["schema_version"], 1);
    assert_eq!(json["fail_on"], serde_json::json!(["missing", "seo"]));
    assert_eq!(json["failed"], true);
    let text = report.text();
    assert!(text.starts_with("Compared "), "{text}");
    assert!(
        text.ends_with("Matched: 7. Missing: 1. New: 1. SEO: 11.\n"),
        "{text}"
    );
    // Both sites have their robots.txt and their sitemap, and the crawls
    // find each page that robots.txt allows.
    let notices = notices.lock().unwrap().clone();
    assert!(
        notices.iter().all(|notice| notice.contains("robots.txt")),
        "{notices:?}"
    );
}

#[tokio::test]
async fn a_comparison_with_no_fail_class_does_not_fail() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");

    let report = Check::new(site(&old), site(&new), options(Vec::new()))
        .run()
        .await
        .expect("compare the sites");

    assert!(!report.failed());
    assert!(report.failing().is_empty());
}

#[tokio::test]
async fn a_site_with_no_page_is_an_error() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    // A port with no server: the crawl finds no page.
    let new = Site::new(Url::parse("http://127.0.0.1:9/").unwrap());

    let error = Check::new(site(&old), new, options(Vec::new()))
        .run()
        .await
        .unwrap_err();

    assert!(
        matches!(&error, Error::NoPage { url, .. } if url == "http://127.0.0.1:9/"),
        "{error:?}"
    );
}
