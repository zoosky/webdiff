//! Tests of `webdiff page A B`, the comparison of two single pages (f0020),
//! against the fixture sites. `fixture-server/sites/README.md` lists their
//! differences.

use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::FixtureServer;

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The JSON report of `webdiff page OLD NEW`, and its exit status.
fn report(old: &str, new: &str) -> (Option<i32>, Value) {
    let output = webdiff(&["page", old, new, "--format", "json"]);
    let json = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stderr(&output)));
    (output.status.code(), json)
}

/// The kinds of the differences of a JSON report, with the field of an SEO
/// difference: `seo:title`, `content`.
fn kinds(report: &Value) -> Vec<String> {
    report["differences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| match entry["field"].as_str() {
            Some(field) => format!("{}:{field}", entry["kind"].as_str().unwrap()),
            None => entry["kind"].as_str().unwrap().to_owned(),
        })
        .collect()
}

#[test]
fn the_about_pages_differ_in_title_description_and_text() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );

    let (code, json) = report(&a.url_for("/about.html"), &b.url_for("/about.html"));

    assert_eq!(code, Some(1), "{json}");
    assert_eq!(
        kinds(&json),
        ["seo:title", "seo:description", "content"],
        "{json}"
    );
    assert_eq!(json["failed"], true);
    assert_eq!(json["pages"]["old"]["status"], 200);
    let removed = json["differences"][2]["diff"]["hunks"].to_string();
    assert!(
        removed.contains("We answer each mail in one day."),
        "{removed}"
    );

    // The text summary names each difference.
    let output = webdiff(&["page", &a.url_for("/about.html"), &b.url_for("/about.html")]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains("title changed from \"About us\" to \"About Example Shop\""),
        "{text}"
    );
    assert!(text.contains("content  the text changed, score"), "{text}");
    assert!(text.contains("Differences: 3."), "{text}");
    assert!(
        stderr(&output).contains("the comparison found 3 differences"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_contact_pages_differ_in_their_paragraph_and_description() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );

    let (code, json) = report(&a.url_for("/contact.html"), &b.url_for("/contact.html"));

    assert_eq!(code, Some(1), "{json}");
    assert_eq!(kinds(&json), ["seo:description", "content"], "{json}");
    assert_eq!(json["differences"][0]["change"], "missing_on_new");
    let diff = json["differences"][1]["diff"]["hunks"].to_string();
    assert!(diff.contains("Saturday"), "{diff}");
}

#[test]
fn a_missing_page_differs_in_its_status() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );

    let (code, json) = report(&a.url_for("/team.html"), &b.url_for("/team.html"));

    assert_eq!(code, Some(1), "{json}");
    assert_eq!(kinds(&json), ["status"], "{json}");
    assert_eq!(json["differences"][0]["old"], 200);
    assert_eq!(json["differences"][0]["new"], 404);
}

#[test]
fn a_page_that_redirects_on_one_side_is_a_difference() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );

    // site-b moved /de/produkte/ to /de/products/, with a redirect.
    let (code, json) = report(&a.url_for("/de/produkte/"), &b.url_for("/de/produkte/"));

    assert_eq!(code, Some(1), "{json}");
    assert!(kinds(&json).contains(&"redirect".to_owned()), "{json}");
    assert_eq!(json["pages"]["new"]["location"], b.url_for("/de/products/"));
}

#[test]
fn two_equal_pages_give_exit_status_0_and_no_entry() {
    let a = FixtureServer::start("site-a").unwrap();

    let (code, json) = report(&a.url_for("/about.html"), &a.url_for("/about.html"));

    assert_eq!(code, Some(0), "{json}");
    assert_eq!(json["differences"], serde_json::json!([]));
    assert_eq!(json["failed"], false);
    let output = webdiff(&["page", &a.url_for("/about.html"), &a.url_for("/about.html")]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("No difference."),
        "{}",
        stdout(&output)
    );
}

#[test]
fn each_page_gets_the_basic_auth_of_its_url() {
    // Basic Auth protects each path of the staging site.
    let staging = FixtureServer::start("staging").unwrap();
    let url = format!("http://review:fixture@{}/about.html", staging.addr());

    let output = webdiff(&["page", &url, &url, "--format", "json"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains("fixture"), "{text}");
    assert!(
        staging
            .requests()
            .iter()
            .all(|request| request.header("authorization").is_some())
    );
}

#[test]
fn a_page_that_cannot_be_reached_is_an_error() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .unwrap();
    let url = format!("http://{closed}/");

    let output = webdiff(&["page", &url, &url]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
}

#[test]
fn the_old_flags_are_gone() {
    let output = webdiff(&[
        "page",
        "--url1",
        "http://a.example/",
        "--url2",
        "http://b.example/",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--url1"), "{}", stderr(&output));
}
