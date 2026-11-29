//! Tests of the JSON report and of the exit status of `webdiff site`.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::FixtureServer;

/// The golden file of the report of site-a and site-b with the rule for the
/// moved path. Write it again with `WEBDIFF_UPDATE_GOLDEN=1`.
const GOLDEN: &str = "tests/data/site-report.json";

/// Runs `webdiff` with `args`.
fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

/// The stdout of `output`, with the origins of the servers replaced by
/// `http://old.test` and `http://new.test`, so the random ports do not
/// change it.
fn stdout_text(output: &Output, old: &FixtureServer, new: &FixtureServer) -> String {
    String::from_utf8(output.stdout.clone())
        .expect("UTF-8 stdout")
        .replace(&old.url(), "http://old.test")
        .replace(&new.url(), "http://new.test")
}

/// The JSON report of `output`, as by [`stdout_text`].
fn report(output: &Output, old: &FixtureServer, new: &FixtureServer) -> Value {
    let text = stdout_text(output, old, new);
    serde_json::from_str(&text).unwrap_or_else(|error| panic!("{error}: {text}"))
}

#[test]
fn the_report_of_the_fixture_sites_matches_the_golden_file() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");

    let output = webdiff(&[
        "site",
        &old.url(),
        &new.url(),
        "--map",
        "/de/produkte/=/de/products/",
        "--format",
        "json",
    ]);
    // The version changes with each release, so it is not in the golden file.
    let version = format!("\"version\": \"{}\"", env!("CARGO_PKG_VERSION"));
    let text = stdout_text(&output, &old, &new);
    assert!(text.contains(&version), "{text}");
    let text = text.replace(&version, "\"version\": \"VERSION\"");

    let golden = Path::new(env!("CARGO_MANIFEST_DIR")).join(GOLDEN);
    if std::env::var_os("WEBDIFF_UPDATE_GOLDEN").is_some() {
        std::fs::write(&golden, &text).expect("write the golden file");
    }
    let actual: Value = serde_json::from_str(&text).expect("parse the report");
    let expected: Value =
        serde_json::from_str(&std::fs::read_to_string(&golden).expect("read the golden file"))
            .expect("parse the golden file");
    assert_eq!(actual, expected);
    // The missing page gives exit status 1, also with JSON.
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn stdout_holds_only_the_json_also_with_verbose() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");

    let output = webdiff(&[
        "--verbose",
        "site",
        &old.url(),
        &new.url(),
        "--format",
        "json",
        "--fail-on",
        "none",
    ]);

    assert_eq!(output.status.code(), Some(0));
    let report = report(&output, &old, &new);
    assert_eq!(report["schema_version"], 1);
    // The logs of --verbose go to stderr. With --fail-on none, no other
    // line goes there.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("INFO"), "{stderr}");
}

#[test]
fn output_writes_the_report_into_a_file() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let file = dir.path().join("report.json");

    let output = webdiff(&[
        "site",
        &old.url(),
        &old.url(),
        "--format",
        "json",
        "--output",
        file.to_str().expect("a UTF-8 path"),
    ]);

    assert_eq!(output.status.code(), Some(0));
    assert!(output.stdout.is_empty());
    let report: Value =
        serde_json::from_str(&std::fs::read_to_string(&file).expect("read the report"))
            .expect("parse the report");
    assert_eq!(report["summary"]["missing"], 0);
    assert_eq!(report["failed"], false);
}

#[test]
fn format_html_writes_the_html_report() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let file = dir.path().join("report.html");

    let output = webdiff(&[
        "site",
        &old.url(),
        &new.url(),
        "--map",
        "/de/produkte/=/de/products/",
        "--format",
        "html",
        "--output",
        file.to_str().expect("a UTF-8 path"),
    ]);

    // The missing page gives exit status 1, also with HTML.
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    let page = std::fs::read_to_string(&file).expect("read the report");
    assert!(page.starts_with("<!doctype html>"), "{page}");
    assert!(page.contains("<h1>Site comparison</h1>"), "{page}");
    assert!(page.contains("The check fails"), "{page}");
    assert!(page.contains("<del>Friday.</del>"), "{page}");
    assert!(!page.contains("<script"), "{page}");
}

#[test]
fn output_into_a_missing_directory_fails_before_the_crawl() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let file = dir.path().join("none").join("report.json");

    let output = webdiff(&[
        "site",
        &old.url(),
        &old.url(),
        "--output",
        file.to_str().expect("a UTF-8 path"),
    ]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("does not exist"), "{stderr}");
    assert!(old.requests().is_empty(), "the crawl started");
}

#[test]
fn a_class_of_fail_on_counts_one_time() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");

    let output = webdiff(&[
        "site",
        &old.url(),
        &new.url(),
        "--fail-on",
        "missing,new,missing",
        "--format",
        "json",
    ]);

    let report = report(&output, &old, &new);
    assert_eq!(report["fail_on"], serde_json::json!(["missing", "new"]));
}

#[test]
fn exit_status_0_when_no_class_of_fail_on_has_an_entry() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");

    // The same site has no missing page and no new page.
    assert_eq!(
        webdiff(&["site", &old.url(), &old.url()]).status.code(),
        Some(0)
    );
    // --fail-on none gives 0 also with a missing page.
    let output = webdiff(&["site", &old.url(), &new.url(), "--fail-on", "none"]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn exit_status_1_for_each_class_of_fail_on() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let rule = "/de/produkte/=/de/products/";

    // The default class is `missing`.
    let output = webdiff(&["site", &old.url(), &new.url(), "--map", rule]);
    assert_eq!(output.status.code(), Some(1));

    // /blog/ is new on site-b.
    let output = webdiff(&[
        "site",
        &old.url(),
        &new.url(),
        "--map",
        rule,
        "--fail-on",
        "new",
    ]);
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("found 1 new page. The exit status is 1, because of --fail-on new."),
        "{stderr}"
    );

    // A site compared with itself has no new page.
    let output = webdiff(&["site", &old.url(), &old.url(), "--fail-on", "new"]);
    assert_eq!(output.status.code(), Some(0));
}

#[test]
fn exit_status_2_for_a_failed_run() {
    // An invalid combination of --fail-on.
    let output = webdiff(&[
        "site",
        "http://127.0.0.1:9",
        "http://127.0.0.1:9",
        "--fail-on",
        "none,new",
    ]);
    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Do not use --fail-on none with an other class."),
        "{stderr}"
    );

    // An unknown class is a usage error of clap.
    let output = webdiff(&[
        "site",
        "http://a.test",
        "http://b.test",
        "--fail-on",
        "broken",
    ]);
    assert_eq!(output.status.code(), Some(2));
}
