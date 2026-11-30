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
    #[cfg(feature = "content")]
    let summary = "Matched: 7. Missing: 1. New: 1. SEO: 11. Content: 7. Links: 2.\n";
    #[cfg(not(feature = "content"))]
    let summary = "Matched: 7. Missing: 1. New: 1. SEO: 11. Links: 2.\n";
    assert!(text.ends_with(summary), "{text}");
    // Each start page links to /private/, which robots.txt disallows. So
    // each crawl gives one notice, and the files give none.
    let notices = notices.lock().unwrap().clone();
    assert_eq!(notices.len(), 2, "{notices:?}");
    assert!(
        notices
            .iter()
            .all(|notice| notice.contains("disallows 1 URLs that the crawl found")),
        "{notices:?}"
    );
}

/// The paths of the old pages of `pairs`.
#[cfg(feature = "content")]
fn old_paths(pairs: &[webdiff::site::content::PairChange]) -> Vec<&str> {
    pairs.iter().map(|pair| pair.old.path()).collect()
}

#[cfg(feature = "content")]
#[tokio::test]
async fn the_content_check_finds_the_changed_text_and_the_mojibake() {
    use webdiff::content::LineKind;

    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let report = Check::new(site(&old), site(&new), options(vec![FailClass::Content]))
        .run()
        .await
        .expect("compare the sites");
    let content = report.content();

    // Each matched pair has a text: each page has a `main` element.
    assert_eq!(content.compared, 7);
    assert_eq!(content.fallback, 0);
    // The fixture differences (`fixture-server/sites/README.md`), by score.
    assert_eq!(
        old_paths(&content.changed),
        [
            "/news/2024.html",
            "/about.html",
            "/legal.html",
            "/contact.html",
            "/faq.html",
            "/"
        ]
    );
    assert!(content.edited.is_empty());
    // The same text in other markup has the score 1, so it is no result.
    assert!(!old_paths(&content.changed).contains(&"/de/produkte/"));

    // The removed paragraph is one removed line, all of it changed.
    let about = &content.changed[1];
    let lines: Vec<_> = about
        .comparison
        .diff
        .hunks
        .iter()
        .flat_map(|hunk| &hunk.lines)
        .filter(|line| line.kind != LineKind::Same)
        .collect();
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].kind, LineKind::Removed);
    assert_eq!(lines[0].spans.len(), 1);
    assert_eq!(lines[0].spans[0].text, "We answer each mail in one day.");
    assert!(lines[0].spans[0].changed);

    // The mojibake of the new FAQ page, which the old page does not have.
    assert_eq!(content.mojibake.len(), 1);
    let faq = &content.mojibake[0];
    assert_eq!(faq.url.path(), "/faq.html");
    assert!(!faq.on_old_page);
    assert_eq!(faq.findings[0].text, "Ã¶ÃŸ");
    assert_eq!(faq.findings[0].repaired.as_deref(), Some("öß"));

    assert_eq!(report.count(FailClass::Content), 7);
    assert_eq!(report.failing(), [FailClass::Content]);
    let json: serde_json::Value = serde_json::from_str(&report.to_json()).unwrap();
    assert_eq!(json["summary"]["content"], 7);
    assert_eq!(json["fail_on"], serde_json::json!(["content"]));
    let changed = &json["results"]["content"]["changed"][1];
    assert_eq!(changed["old_source"], "main");
    assert_eq!(
        changed["diff"]["hunks"][0][2]["spans"][0]["text"],
        "We answer each mail in one day."
    );
    assert!(
        report
            .text()
            .contains("/faq.html: mojibake \"Ã¶ÃŸ\" in place of \"öß\"\n")
    );
}

#[cfg(feature = "html")]
#[tokio::test]
async fn the_content_diff_page_marks_the_changed_words() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let report = Check::new(site(&old), site(&new), options(Vec::new()))
        .run()
        .await
        .expect("compare the sites");

    let page = report.content_html().expect("render the page");
    assert!(page.starts_with("<!doctype html>"), "{page}");
    // The changed word of the contact page, as removed and as added text.
    assert!(page.contains("<del>Friday.</del>"), "{page}");
    assert!(page.contains("<ins>Saturday.</ins>"), "{page}");
    // The removed paragraph of the about page, with its label.
    assert!(
        page.contains(
            "<td class=\"kind\">removed</td><td class=\"text\"><del>We answer each mail in one day.</del></td>"
        ),
        "{page}"
    );
    // The mojibake of the FAQ page, marked in its line.
    assert!(page.contains("Which size (Gr<mark>Ã¶ÃŸ</mark>e)"), "{page}");
    // The page loads nothing: no script, no style sheet, no image, and no
    // other resource. A link to a page of a site is no resource.
    for resource in [
        "<script", "<link", "<img", "<iframe", " src=", "url(", "@import",
    ] {
        assert!(!page.contains(resource), "{resource}: {page}");
    }
    // One article for each changed pair: the same text in other markup is
    // no result. The page escapes `/` as `&#x2f;`, so a check for a path
    // would not find it.
    assert_eq!(page.matches("<article id=\"changed-").count(), 6, "{page}");
    assert!(!page.contains("produkte"), "{page}");
    // A start URL is text, not a link, so a password placeholder is never
    // sent.
    assert!(
        page.contains("Old site: http:&#x2f;&#x2f;127.0.0.1"),
        "{page}"
    );
    assert!(
        page.contains("New site: http:&#x2f;&#x2f;127.0.0.1"),
        "{page}"
    );
}

#[cfg(feature = "html")]
#[tokio::test]
async fn the_html_report_has_each_result_class() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let report = Check::new(
        site(&old),
        site(&new),
        options(vec![FailClass::Missing, FailClass::Seo]),
    )
    .run()
    .await
    .expect("compare the sites");

    let page = report.to_html().expect("render the report");
    assert!(page.starts_with("<!doctype html>"), "{page}");
    // A section and a filter for each result class of the JSON report.
    for id in [
        "summary",
        "missing",
        "new",
        "seo",
        "seo-problems",
        "changed",
        "edited",
        "mojibake",
        "matched",
    ] {
        assert!(page.contains(&format!("<section id=\"{id}\"")), "{id}");
    }
    for class in ["missing", "new", "seo", "content", "matched"] {
        assert!(
            page.contains(&format!(
                "<input type=\"checkbox\" id=\"show-{class}\" checked>"
            )),
            "{class}"
        );
    }
    // The class of each section, which the filter hides. The style block
    // names each class too, so the test looks at the sections.
    for (id, class) in [
        ("missing", "missing"),
        ("new", "new"),
        ("seo", "seo"),
        ("seo-problems", "seo"),
        ("changed", "content"),
        ("edited", "content"),
        ("mojibake", "content"),
        ("matched", "matched"),
    ] {
        assert!(
            page.contains(&format!("<section id=\"{id}\" class=\"class-{class}\"")),
            "{id}"
        );
    }
    // Each ID is unique, also the ID of the SEO field `title` and of the SEO
    // section.
    let ids: Vec<&str> = page
        .split(" id=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(ids.len(), unique.len(), "{ids:?}");
    assert!(page.contains("id=\"seo-field-title\""), "{page}");
    // A status text for each class that can fail.
    assert!(page.contains(">fails</td>"), "{page}");
    assert!(page.contains(">no effect</td>"), "{page}");
    // The results of the fixture sites (`fixture-server/sites/README.md`).
    // MiniJinja escapes `/` as `&#x2f;`.
    assert!(page.contains("team.html"), "{page}");
    assert!(page.contains("not found in the crawl"), "{page}");
    assert!(page.contains("blog&#x2f;"), "{page}");
    assert!(page.contains("About Example Shop"), "{page}");
    assert!(page.contains("canonical other host"), "{page}");
    assert!(page.contains("<del>Friday.</del>"), "{page}");
    assert!(page.contains("<mark>Ã¶ÃŸ</mark>"), "{page}");
    // The summary says that the check fails, and why.
    assert!(page.contains("The check fails"), "{page}");
    assert!(
        page.contains("Missing pages</a></td><td class=\"count\">1</td><td>yes</td>"),
        "{page}"
    );
    // The report loads nothing, so it opens with no network access.
    for resource in [
        "<script", "<link", "<img", "<iframe", " src=", "url(", "@import",
    ] {
        assert!(!page.contains(resource), "{resource}");
    }
}

#[cfg(feature = "content")]
#[tokio::test]
async fn a_higher_score_than_the_threshold_is_an_edit() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let report = Check::new(site(&old), site(&new), options(vec![FailClass::Content]))
        .with_content_threshold(0.85)
        .run()
        .await
        .expect("compare the sites");
    let content = report.content();

    assert_eq!(
        old_paths(&content.changed),
        ["/news/2024.html", "/about.html", "/legal.html"]
    );
    assert_eq!(
        old_paths(&content.edited),
        ["/contact.html", "/faq.html", "/"]
    );
    // The changed pairs and the mojibake count. The edited pairs do not.
    assert_eq!(report.count(FailClass::Content), 4);
    let text = report.text();
    assert!(
        text.contains(
            "content  3 page pairs with a score of 0.85 or more have small text changes."
        ),
        "{text}"
    );
}

#[cfg(feature = "content")]
#[tokio::test]
async fn a_main_selector_that_matches_nothing_uses_the_whole_page() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let notices = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&notices);
    let selectors = webdiff::content::Selectors::new("#content").unwrap();

    let report = Check::new(site(&old), site(&new), options(Vec::new()))
        .with_selectors(webdiff::content::Selectors::default(), selectors)
        .on_notice(move |notice: &Notice| sink.lock().unwrap().push(notice.to_string()))
        .run()
        .await
        .expect("compare the sites");
    let content = report.content();

    // Each new page has no `#content`. Its text comes from the whole page,
    // with no `nav`, so it is the same as the text of its `main`.
    assert_eq!(content.fallback, 7);
    assert_eq!(content.changed.len(), 6);
    assert_eq!(
        content.changed[0].new_source,
        webdiff::content::Source::Body
    );
    let notices = notices.lock().unwrap();
    assert!(
        notices.iter().any(|notice| notice
            .starts_with("in 7 of 7 compared page pairs, no element matched the main selector")),
        "{notices:?}"
    );
}

#[cfg(feature = "content")]
#[tokio::test]
async fn a_threshold_out_of_range_is_an_error() {
    // The check refuses the options before a request, so the sites need no
    // server.
    let start = Url::parse("http://127.0.0.1:9/").unwrap();
    for threshold in [-0.1, 1.5, f64::NAN] {
        let result = Check::new(
            Site::new(start.clone()),
            Site::new(start.clone()),
            Options::default(),
        )
        .with_content_threshold(threshold)
        .run()
        .await;
        assert!(
            matches!(result, Err(Error::Threshold { .. })),
            "{threshold}: {result:?}"
        );
    }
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
    // The port of a stopped server: the crawl finds no page.
    let stopped = FixtureServer::start("site-b").expect("start site-b");
    let closed = site(&stopped);
    drop(stopped);
    let expected = closed.start.to_string();

    let error = Check::new(site(&old), closed, options(Vec::new()))
        .run()
        .await
        .unwrap_err();

    assert!(
        matches!(&error, Error::NoPage { url, .. } if *url == expected),
        "{error:?}"
    );
}

#[tokio::test]
async fn a_start_url_that_is_not_http_is_an_error_with_no_password() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    // `review` is the scheme of this URL, so the password is not one for
    // the parser.
    let new = Site::new(Url::parse("review:secret@staging.example/").unwrap());

    let error = Check::new(site(&old), new, options(Vec::new()))
        .run()
        .await
        .unwrap_err();

    assert!(
        matches!(&error, Error::NotHttp { url } if url == "***@staging.example/"),
        "{error:?}"
    );
    assert!(old.requests().is_empty(), "no crawl starts");
}

#[test]
fn the_debug_forms_show_no_password() {
    let mut site = Site::new(Url::parse("https://review:secret@staging.example/").unwrap());
    site.options.cookies = vec!["session=cookie-1".to_owned()];

    let text = format!("{site:?}");

    assert!(text.contains("review:***@staging.example"), "{text}");
    assert!(
        !text.contains("secret") && !text.contains("cookie-1"),
        "{text}"
    );

    // A URL with no host: `review` is its scheme.
    let site = Site::new(Url::parse("review:secret@staging.example/").unwrap());
    let text = format!("{site:?}");
    assert!(text.contains("***@staging.example/"), "{text}");
    assert!(!text.contains("secret"), "{text}");
}
