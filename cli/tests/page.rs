//! Tests of `webdiff page`, and of a run without a subcommand.
//!
//! Before b0003, `page` panicked in a debug build, so it had no test.

use std::process::{Command, Output, Stdio};

use webdiff_fixture_server::FixtureServer;

/// Runs `webdiff` with `args`.
fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

#[test]
fn page_shows_its_help() {
    let output = webdiff(&["page", "--help"]);

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("-u, --url1"), "{stdout}");
    assert!(stdout.contains("--url2"), "{stdout}");
}

#[test]
fn page_prints_the_links_of_the_first_site() {
    let server = FixtureServer::start("site-a").expect("start site-a");

    let output = webdiff(&["page", "-u", &server.url(), "--url2", &server.url()]);

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("/about.html"), "{stdout}");
    assert!(server.requested_paths().iter().any(|p| p == "/about.html"));
}

#[test]
fn page_with_a_url_that_cannot_be_parsed_exits_with_status_2() {
    let output = webdiff(&["page", "-u", "not a url", "--url2", "x"]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("spider cannot parse the URL"), "{stderr}");
}

#[test]
fn page_with_a_closed_stdout_ends_normally() {
    let server = FixtureServer::start("site-a").expect("start site-a");

    let mut child = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["page", "-u", &server.url(), "--url2", &server.url()])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start webdiff");
    // Close the read end of stdout, as `webdiff page ... | head -c 0` does.
    drop(child.stdout.take());
    let output = child.wait_with_output().expect("wait for webdiff");

    // Before b0007, the write panicked with exit status 101.
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_run_without_a_subcommand_prints_the_help_with_status_2() {
    let output = webdiff(&[]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Usage: webdiff"), "{stderr}");
    assert!(stderr.contains("site"), "{stderr}");
}
