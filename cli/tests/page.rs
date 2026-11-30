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
    // The command does not use --url2 yet, and says so (b0024).
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("does not use --url2 yet"), "{stderr}");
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
    // The status line names the URL of the user. The crawled URLs have no
    // credentials: the client sends them as a header (b0021).
    assert!(stderr.contains("review:***@"), "{stderr}");
    assert!(!stdout.contains("fixture"), "{stdout}");
    assert!(!stderr.contains("fixture"), "{stderr}");
}

/// The paths that `server` received, each with its count.
fn counts(server: &FixtureServer) -> std::collections::BTreeMap<String, usize> {
    let mut counts = std::collections::BTreeMap::new();
    for path in server.requested_paths() {
        *counts.entry(path).or_insert(0) += 1;
    }
    counts
}

#[test]
fn a_crawl_with_basic_auth_requests_each_page_one_time() {
    // b0021: the staging site has relative links and absolute paths.
    let staging = FixtureServer::start("staging").expect("start staging");
    let url = format!("http://review:fixture@{}/", staging.addr());

    let output = webdiff(&["page", "-u", &url, "--url2", &url]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let counts = counts(&staging);
    let expected: std::collections::BTreeMap<String, usize> = [
        ("/", 1),
        ("/about.html", 1),
        ("/robots.txt", 1),
        ("/team.html", 1),
    ]
    .into_iter()
    .map(|(path, count)| (path.to_owned(), count))
    .collect();
    assert_eq!(counts, expected);
    for request in staging.requests() {
        assert!(
            request
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("authorization")),
            "{} had no Basic Auth",
            request.path
        );
    }
}

#[test]
fn exclude_with_a_full_url_applies_to_a_relative_link_with_basic_auth() {
    // about.html links to team.html with a relative link.
    let staging = FixtureServer::start("staging").expect("start staging");
    let url = format!("http://review:fixture@{}/", staging.addr());
    let pattern = format!(
        "^http://{}/team\\.html$",
        staging.addr().to_string().replace('.', "\\.")
    );

    let output = webdiff(&["--exclude", &pattern, "page", "-u", &url, "--url2", &url]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let paths = staging.requested_paths();
    assert!(paths.contains(&"/about.html".to_owned()), "{paths:?}");
    assert!(!paths.contains(&"/team.html".to_owned()), "{paths:?}");
}

#[test]
fn the_log_of_a_crawl_with_basic_auth_has_no_password() {
    let staging = FixtureServer::start("staging").expect("start staging");
    let url = format!("http://review:fixture@{}/", staging.addr());

    let output = webdiff(&["--verbose", "page", "-u", &url, "--url2", &url]);

    assert_eq!(output.status.code(), Some(0));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("team.html"),
        "the log names no page: {stderr}"
    );
    assert!(!stderr.contains("fixture"), "{stderr}");
}

#[test]
fn tld_with_a_start_url_with_credentials_is_an_error() {
    let output = webdiff(&[
        "--tld",
        "page",
        "-u",
        "http://review:fixture@127.0.0.1:9/",
        "--url2",
        "http://127.0.0.1:9/",
    ]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("do not permit --tld"), "{stderr}");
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

#[test]
fn the_help_of_the_crawl_options_has_no_typo() {
    let output = webdiff(&["--help"]);

    assert_eq!(output.status.code(), Some(0));
    let stdout = String::from_utf8_lossy(&output.stdout);
    // b0017: "milli seconds", "seperated", "certficates", and "tlds".
    for typo in ["milli seconds", "seperated", "certficates", "tlds"] {
        assert!(!stdout.contains(typo), "{typo}: {stdout}");
    }
    // `--help` writes the help of an option on the line after the option.
    let lines: Vec<&str> = stdout.lines().collect();
    let option = lines
        .iter()
        .position(|line| line.trim_end().ends_with("--delay <MS>"))
        .expect("the option --delay");
    let help = lines.get(option + 1).copied().unwrap_or_default();
    assert!(help.trim_end().ends_with("in milliseconds"), "{help}");
}

#[test]
fn page_needs_no_url2_and_lists_the_pages_one_on_each_line() {
    // site-b has a page with HTTP 404 (`/news/2023.html`) and a URL that
    // redirects (`/old-contact.html` to `/contact.html`), b0024.
    let server = FixtureServer::start("site-b").expect("start site-b");

    let output = webdiff(&["page", "-u", &server.url()]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("webdiff: the crawl starts at {}", server.url())),
        "{stderr}"
    );
    assert!(!stderr.contains("Comparing"), "{stderr}");
    assert!(!stderr.contains("--url2"), "{stderr}");
    let lines: Vec<&str> = stdout.lines().collect();
    for line in &lines {
        assert!(line.starts_with("http://"), "{line}");
        assert!(!line.contains(['"', '[', ']', ',']), "{line}");
    }
    assert!(lines.iter().any(|line| line.ends_with("/contact.html")));
    assert!(!stdout.contains("/news/2023.html"), "{stdout}");
    assert!(!stdout.contains("/old-contact.html"), "{stdout}");
    let mut sorted = lines.clone();
    sorted.sort_unstable();
    assert_eq!(lines, sorted);

    // `webdiff site` counts the same pages.
    let site = webdiff(&["site", &server.url(), &server.url(), "--fail-on", "none"]);
    let summary = String::from_utf8_lossy(&site.stdout);
    let expected = format!("Compared {} pages of", lines.len());
    assert!(summary.contains(&expected), "{expected}: {summary}");
}
