//! Tests of `webdiff site` on generated sites of 1,000 articles.
//!
//! A crawl of the small fixture sites cannot show the problems of a fast
//! crawl of many pages: a page channel that overflows (b0012), and a new
//! TCP connection for each request (b0013).

use std::process::{Command, Output};

use webdiff_fixture_server::generated::{self, Expected, MAP_RULE, NEW, OLD};
use webdiff_fixture_server::{FixtureServer, Options};

/// The crawl concurrency of the CLI (`crawl::CONCURRENCY`).
const CONCURRENCY: usize = 16;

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

/// Runs `webdiff site` on the two servers, with the page channel capacity
/// `capacity` when it is given.
fn site(old: &FixtureServer, new: &FixtureServer, capacity: Option<usize>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_webdiff"));
    command.args(["site", &old.url(), &new.url(), "--map", MAP_RULE]);
    if let Some(capacity) = capacity {
        command.env("WEBDIFF_PAGE_CHANNEL_CAPACITY", capacity.to_string());
    }
    command.output().expect("run webdiff")
}

/// Asserts the counts of the generated sites, and that no page got lost.
fn assert_complete(output: &Output, expected: Expected, old: &FixtureServer, new: &FixtureServer) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(!stderr.contains("lost"), "{stderr}");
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

    assert_complete(&site(&old, &new, None), expected, &old, &new);
}

#[test]
fn a_channel_as_large_as_the_concurrency_loses_no_page() {
    // At most CONCURRENCY pages wait in the channel, so this capacity must
    // be enough. Without the concurrency limit, spider sends 20 to 144
    // requests at the same time, and this run loses pages.
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let (expected, old, new) = servers(dir.path());

    assert_complete(&site(&old, &new, Some(CONCURRENCY)), expected, &old, &new);
}

#[test]
fn the_crawl_reuses_its_connections() {
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let (expected, old, new) = servers(dir.path());

    assert_complete(&site(&old, &new, None), expected, &old, &new);

    // Each crawl task keeps its connection, so a crawl of about 1,000 pages
    // needs about CONCURRENCY connections, not one for each request.
    for server in [&old, &new] {
        let requests = server.requests().len();
        let connections = server.connections();
        assert!(
            connections <= 2 * CONCURRENCY,
            "{connections} connections for {requests} requests"
        );
    }
}
