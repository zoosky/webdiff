//! Tests of `webdiff site` against the fixture sites.
//!
//! The tests run the binary that cargo builds for this package
//! (`CARGO_BIN_EXE_webdiff`). `fixture-server/sites/README.md` lists the
//! known differences between `site-a` (the old site) and `site-b` (the new
//! site) that these tests expect.

use std::process::{Command, Output};
use std::time::Duration;

use webdiff_fixture_server::{FixtureServer, Options};

/// Runs `webdiff site <old> <new>` with the extra arguments.
fn site(old: &FixtureServer, new: &FixtureServer, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .arg("site")
        .arg(old.url())
        .arg(new.url())
        .args(extra)
        .output()
        .expect("run webdiff")
}

/// The result lines of one kind (`missing` or `new`), with the origins of
/// the two servers replaced by `old:` and `new:`.
fn lines(output: &Output, kind: &str, old: &FixtureServer, new: &FixtureServer) -> Vec<String> {
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter_map(|line| line.strip_prefix(kind))
        .map(|line| {
            line.trim_start()
                .replace(&old.url(), "old:")
                .replace(&new.url(), "new:")
        })
        .collect()
}

/// Asserts exit status 1: the default `--fail-on missing` and a missing
/// page.
fn assert_missing_fails(output: &Output) {
    assert_eq!(
        output.status.code(),
        Some(1),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("The exit status is 1, because of --fail-on missing."),
        "{stderr}"
    );
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Asserts the result of a run with a rule for the moved path: only the
/// known missing page and the known new page.
fn assert_known_differences(output: &Output, old: &FixtureServer, new: &FixtureServer) {
    assert_missing_fails(output);
    assert_eq!(
        lines(output, "missing", old, new),
        ["old:/team.html -> new:/team.html (not found in the crawl)"]
    );
    assert_eq!(lines(output, "new", old, new), ["new:/blog/"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "Compared 8 pages of {}/ with 8 pages of {}/.",
            old.url(),
            new.url()
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains("Matched: 7. Missing: 1. New: 1."),
        "{stdout}"
    );
}

#[test]
fn a_prefix_rule_leaves_only_the_known_differences() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");

    let output = site(&old, &new, &["--map", "/de/produkte/=/de/products/"]);

    assert_known_differences(&output, &old, &new);
}

#[test]
fn a_regex_rule_leaves_only_the_known_differences() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");

    let output = site(
        &old,
        &new,
        &["--map", r"^/de/produkte/(.*)$=/de/products/$1"],
    );

    assert_known_differences(&output, &old, &new);
}

#[test]
fn without_a_rule_the_moved_path_is_missing_and_new() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");

    let output = site(&old, &new, &[]);

    assert_missing_fails(&output);
    assert_eq!(
        lines(&output, "missing", &old, &new),
        [
            "old:/de/produkte/ -> new:/de/produkte/ (not found in the crawl)",
            "old:/team.html -> new:/team.html (not found in the crawl)",
        ]
    );
    assert_eq!(
        lines(&output, "new", &old, &new),
        ["new:/blog/", "new:/de/products/"]
    );
}

#[test]
fn the_crawls_of_the_two_sites_overlap() {
    // With a delay on each response, the crawl of each site takes at least
    // two delays: the start page, then its links. When the crawls run one
    // after the other, in either order, the second site receives its first
    // request after the last request of the first site.
    let options = Options {
        delay: Duration::from_millis(150),
        ..Options::default()
    };
    let old = FixtureServer::start_with("site-a", options.clone()).expect("start site-a");
    let new = FixtureServer::start_with("site-b", options).expect("start site-b");

    let output = site(&old, &new, &["--fail-on", "none"]);

    assert_success(&output);
    let span = |server: &FixtureServer| {
        let times: Vec<_> = server.requests().iter().map(|r| r.received).collect();
        let first = *times.iter().min().expect("a request");
        let last = *times.iter().max().expect("a request");
        (first, last)
    };
    let (old_first, old_last) = span(&old);
    let (new_first, new_last) = span(&new);
    assert!(
        new_first < old_last && old_first < new_last,
        "the crawls of site-a and site-b did not overlap"
    );
}

#[test]
fn an_invalid_rule_is_a_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args([
            "site",
            "http://127.0.0.1:9",
            "http://127.0.0.1:9",
            "--map",
            "de/produkte/=/de/products/",
        ])
        .output()
        .expect("run webdiff");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("must start with `/` (a path prefix) or `^` (a regular expression)"),
        "{stderr}"
    );
}

#[test]
fn a_rule_with_a_group_that_does_not_exist_is_a_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args([
            "site",
            "http://127.0.0.1:9",
            "http://127.0.0.1:9",
            "--map",
            r"^/de/produkte/(.*)$=/de/products/$1x",
        ])
        .output()
        .expect("run webdiff");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("refers to `$1x`, but its regular expression has no such group"),
        "{stderr}"
    );
    assert!(
        stderr.contains("To refer to the group in the braces, write `${1}x`"),
        "{stderr}"
    );
}

#[test]
fn a_start_url_must_use_http_or_https() {
    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site", "ftp://old.example/", "http://127.0.0.1:9"])
        .output()
        .expect("run webdiff");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("the scheme `ftp` is not supported"),
        "{stderr}"
    );
}

#[test]
fn a_site_that_cannot_be_reached_is_an_error() {
    let new = FixtureServer::start("site-b").expect("start site-b");
    // A port that was free a moment ago, so no server listens on it.
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("find a free port");

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site", &format!("http://{closed}/"), &new.url()])
        .output()
        .expect("run webdiff");

    assert_eq!(output.status.code(), Some(2));
    assert!(
        output.stdout.is_empty(),
        "no result for an unreachable site"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("The crawl of http://{closed}/ found no page")),
        "{stderr}"
    );
}

#[test]
fn the_output_hides_the_password_of_a_start_url() {
    // The staging site needs Basic Auth (`review` / `fixture`).
    let staging = FixtureServer::start("staging").expect("start staging");
    let start = format!("http://review:fixture@{}/", staging.addr());

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site", &start, &start])
        .output()
        .expect("run webdiff");

    assert_success(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("fixture"), "{stdout}");
    assert!(
        stdout.contains(&format!("of http://review:***@{}/", staging.addr())),
        "{stdout}"
    );
    assert!(
        stdout.contains("Matched: 2. Missing: 0. New: 0."),
        "{stdout}"
    );
}

#[test]
fn a_crawl_sends_basic_auth_to_each_page_of_the_start_origin() {
    // b0021: spider removes the credentials from the links that it finds.
    let staging = FixtureServer::start("staging").expect("start staging");
    let start = format!("http://review:fixture@{}/", staging.addr());

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site", &start, &start, "--format", "json"])
        .output()
        .expect("run webdiff");

    assert_success(&output);
    let requests = staging.requests();
    assert!(
        requests.iter().any(|request| request.path == "/about.html"),
        "{:?}",
        staging.requested_paths()
    );
    for request in &requests {
        assert!(
            request
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("authorization")),
            "{} had no Basic Auth",
            request.path
        );
    }
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).expect("JSON report");
    assert_eq!(report["summary"]["matched"], 2, "{report}");
    // The report hides the password of each page.
    assert!(!String::from_utf8_lossy(&output.stdout).contains("fixture@"));
}
