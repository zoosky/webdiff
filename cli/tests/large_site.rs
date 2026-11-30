//! Tests of `webdiff site` on generated sites of 1,000 articles.
//!
//! A crawl of the small fixture sites cannot show the problems of a fast
//! crawl of many pages: lost pages (b0012), and a new TCP connection for
//! each request (b0013).

use std::process::{Command, Output};

use webdiff_fixture_server::generated::{self, Expected, MAP_RULE, NEW, OLD};
use webdiff_fixture_server::{FixtureServer, Options};

// The crawl concurrency of the CLI.
use webdiff::crawl::CONCURRENCY;

/// Generates the two sites and starts a server for each.
fn servers(dir: &std::path::Path) -> (Expected, FixtureServer, FixtureServer) {
    let expected = generated::generate(dir, 1_000).expect("generate the sites");
    let options = Options {
        sites_dir: dir.to_path_buf(),
        ..Options::default()
    };
    let old = FixtureServer::start_with(OLD, options.clone()).expect("start the old site");
    let new = FixtureServer::start_with(NEW, options).expect("start the new site");
    (expected, old, new)
}

/// Runs `webdiff site` on the two servers, with `extra` arguments. The
/// generated sites have missing pages, so `--fail-on none` keeps the exit
/// status at 0.
fn site_with(old: &FixtureServer, new: &FixtureServer, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site", &old.url(), &new.url(), "--fail-on", "none"])
        .args(extra)
        .output()
        .expect("run webdiff")
}

/// Runs `webdiff site` on the two servers, with the mapping rule of the
/// generated sites.
fn site(old: &FixtureServer, new: &FixtureServer) -> Output {
    site_with(old, new, &["--map", MAP_RULE])
}

/// Asserts the counts of the generated sites. A lost page changes them.
fn assert_complete(output: &Output, expected: Expected, old: &FixtureServer, new: &FixtureServer) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout: {stdout}\nstderr: {stderr}"
    );
    let header = format!(
        "Compared {} pages of {}/ with {} pages of {}/.",
        expected.old_pages,
        old.url(),
        expected.new_pages,
        new.url()
    );
    let counts = format!(
        "Matched: {}. Missing: {}. New: {}.",
        expected.matched, expected.missing, expected.new
    );
    assert!(stdout.starts_with(&header), "expected {header}\n{stdout}");
    assert!(stdout.contains(&counts), "expected {counts}\n{stdout}");
}

#[test]
fn a_crawl_of_1000_articles_loses_no_page() {
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let (expected, old, new) = servers(dir.path());

    assert_complete(&site(&old, &new), expected, &old, &new);
}

#[test]
fn the_crawl_reuses_its_connections() {
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let (expected, old, new) = servers(dir.path());

    assert_complete(&site(&old, &new), expected, &old, &new);

    // With a limit of N requests at the same time, the crawl opened about N
    // connections. Without the limit, it opened about one for each request.
    for server in [&old, &new] {
        let requests = server.requests();
        assert!(requests.iter().all(|r| r.connection.is_some()));
        let connections = server.connections();
        assert!(
            (1..=2 * CONCURRENCY).contains(&connections),
            "{connections} connections for {} requests",
            requests.len()
        );
    }
}

#[test]
fn the_text_lists_the_first_20_entries_of_a_class() {
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let (expected, old, new) = servers(dir.path());

    // Without the rule, the 51 pages of the moved section are missing and
    // new. One of them on each side is a known difference already, so each
    // class gets 50 more entries.
    let output = site_with(&old, &new, &[]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success(), "{stdout}");
    let missing = expected.missing + 50;
    let new_pages = expected.new + 50;
    assert_eq!(
        stdout.lines().filter(|l| l.starts_with("missing ")).count(),
        20
    );
    assert_eq!(stdout.lines().filter(|l| l.starts_with("new ")).count(), 20);
    assert!(
        stdout.contains(&format!(
            "... and {} other missing pages. The JSON report lists all of them.",
            missing - 20
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!("... and {} other new pages.", new_pages - 20)),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "Matched: {}. Missing: {missing}. New: {new_pages}.",
            expected.matched - 50
        )),
        "{stdout}"
    );
}

/// `webdiff <global> site OLD NEW --map MAP_RULE --fail-on none`.
fn site_with_global(old: &FixtureServer, new: &FixtureServer, global: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(global)
        .args([
            "site",
            &old.url(),
            &new.url(),
            "--map",
            MAP_RULE,
            "--fail-on",
            "none",
        ])
        .output()
        .expect("run webdiff")
}

#[test]
fn concurrency_4_uses_at_most_8_connections_for_each_site() {
    let dir = tempfile::tempdir().unwrap();
    let (expected, old, new) = servers(dir.path());

    let output = site_with_global(&old, &new, &["--concurrency", "4"]);

    assert_complete(&output, expected, &old, &new);
    for server in [&old, &new] {
        assert!(
            server.connections() <= 8,
            "{} connections",
            server.connections()
        );
    }
}

#[test]
fn concurrency_1_sends_1_request_at_a_time_to_each_site() {
    let dir = tempfile::tempdir().unwrap();
    let (expected, old, new) = servers(dir.path());

    let output = site_with_global(&old, &new, &["--concurrency", "1"]);

    assert_complete(&output, expected, &old, &new);
    for server in [&old, &new] {
        assert_eq!(server.most_in_flight(), 1, "{}", server.url());
    }
}

#[test]
fn concurrency_256_loses_no_page() {
    let dir = tempfile::tempdir().unwrap();
    let (expected, old, new) = servers(dir.path());

    let output = site_with_global(&old, &new, &["--concurrency", "256"]);

    assert_complete(&output, expected, &old, &new);
}
