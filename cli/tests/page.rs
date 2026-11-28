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
    let output = webdiff(&["page", "-u", "not a url", "--url2", "http://b.example/"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("invalid value 'not a url' for '--url1"),
        "{stderr}"
    );
}

#[test]
fn page_needs_a_url_with_http_or_https() {
    // spider adds https:// to a URL with no scheme, but webdiff asks for
    // the scheme, as `webdiff site` does.
    for (url, reason) in [
        ("a.example", "not a valid URL"),
        ("ftp://a.example/", "the scheme `ftp` is not supported"),
    ] {
        let output = webdiff(&["page", "-u", url, "--url2", "http://b.example/"]);

        assert_eq!(output.status.code(), Some(2), "{url}");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(reason), "{url}: {stderr}");
    }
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
fn a_run_with_no_arguments_prints_the_help_with_status_2() {
    let output = webdiff(&[]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    // The full help, not the usage error of a missing subcommand.
    assert!(stderr.contains("Commands:"), "{stderr}");
    assert!(stderr.contains("Options:"), "{stderr}");
    assert!(!stderr.contains("error:"), "{stderr}");
}

#[test]
fn an_option_with_no_subcommand_is_a_usage_error() {
    let output = webdiff(&["--verbose"]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("requires a subcommand"), "{stderr}");
}

#[test]
fn page_of_a_site_that_cannot_be_reached_exits_with_status_2() {
    // A port that was free a moment ago, so no server listens on it.
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("find a free port");
    let url = format!("http://{closed}/");

    let output = webdiff(&["page", "-u", &url, "--url2", &url]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("The crawl of {url} found no page")),
        "{stderr}"
    );
}

#[test]
fn page_hides_the_password_of_a_url() {
    // The staging site needs Basic Auth (`review` / `fixture`).
    let staging = FixtureServer::start("staging").expect("start staging");
    let url = format!("http://review:fixture@{}/", staging.addr());

    let output = webdiff(&["page", "-u", &url, "--url2", &url]);

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stdout.contains("review:***@"), "{stdout}");
    assert!(!stdout.contains("fixture"), "{stdout}");
    assert!(!stderr.contains("fixture"), "{stderr}");
}

/// `/dev/full` refuses each write with "No space left on device". Only
/// Linux has it, and CI runs the tests on Linux.
#[cfg(target_os = "linux")]
#[test]
fn page_with_a_full_stdout_exits_with_status_2() {
    let server = FixtureServer::start("site-a").expect("start site-a");
    let full = std::fs::OpenOptions::new()
        .write(true)
        .open("/dev/full")
        .expect("open /dev/full");

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["page", "-u", &server.url(), "--url2", &server.url()])
        .stdout(full)
        .output()
        .expect("run webdiff");

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("The result cannot be written"), "{stderr}");
}
