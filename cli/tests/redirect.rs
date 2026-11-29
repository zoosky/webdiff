//! Tests of redirects on a loopback host (b0011).
//!
//! The default redirect policy of `spider` refuses each redirect to a
//! loopback or private address, also inside the host of the crawl. So before
//! b0011, no crawl of a fixture server could follow a redirect.

use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::{FixtureServer, Options};

/// Runs `webdiff` with `args`.
fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

/// The JSON report on stdout.
fn report(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "{error}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

#[test]
fn a_start_url_that_redirects_on_the_same_host_is_followed() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    // /de/produkte/ on site-b gives 301 to /de/products/.
    let start = new.url_for("/de/produkte/");

    let output = webdiff(&["site", &old.url(), &start, "--format", "json"]);

    let report = report(&output);
    // robots.txt disallows /private/.
    assert_eq!(report["sites"]["new"]["pages"], 8);
    assert_eq!(report["summary"]["missing"], 1);
    assert_eq!(report["summary"]["new"], 1);
    // With no mapping rule, the old /de/produkte/ matches through the
    // redirect of the new site.
    let matched = report["results"]["matched"]
        .as_array()
        .expect("a list")
        .iter()
        .find(|entry| entry["old"] == format!("{}/de/produkte/", old.url()))
        .expect("a match of /de/produkte/");
    assert_eq!(matched["new"], format!("{}/de/produkte/", new.url()));
    assert_eq!(matched["redirect"], format!("{}/de/products/", new.url()));
}

#[test]
fn a_link_that_redirects_on_the_same_host_is_followed() {
    // A site with a link to /moved, which redirects to /target.html. No page
    // links to /target.html.
    let dir = tempfile::tempdir().expect("create a temporary directory");
    let site = dir.path().join("hop");
    std::fs::create_dir_all(&site).expect("create the site");
    std::fs::write(
        site.join("index.html"),
        "<html><body><a href=\"/moved\">moved</a></body></html>",
    )
    .expect("write the index");
    std::fs::write(site.join("target.html"), "<html><body>target</body></html>")
        .expect("write the target");
    std::fs::write(
        site.join("_routes.toml"),
        "[[redirect]]\nfrom = \"/moved\"\nto = \"/target.html\"\nstatus = 301\n",
    )
    .expect("write the routes");
    let options = Options {
        sites_dir: dir.path().to_path_buf(),
        ..Options::default()
    };
    let server = FixtureServer::start_with("hop", options).expect("start the site");

    let output = webdiff(&[
        "site",
        &server.url(),
        &server.url(),
        "--format",
        "json",
        "--fail-on",
        "none",
    ]);

    let report = report(&output);
    // Only the redirect of /moved reaches /target.html. A refused redirect
    // leaves /moved as an error, and /target.html is not in the report.
    let target = server.url_for("/target.html");
    let matched = report["results"]["matched"].as_array().expect("a list");
    assert!(
        matched.iter().any(|entry| entry["old"] == target),
        "{matched:?}"
    );
    assert!(
        server
            .requested_paths()
            .iter()
            .any(|path| path == "/target.html"),
        "{:?}",
        server.requested_paths()
    );
}

#[test]
fn a_start_host_name_that_resolves_to_loopback_is_crawled() {
    // `localhost` is a host name, so the DNS resolver of the guard checks
    // it (b0014). The start host can be internal.
    let site = FixtureServer::start("site-a").expect("start site-a");
    let start = format!("http://localhost:{}/", site.addr().port());

    let output = webdiff(&[
        "site",
        &start,
        &start,
        "--format",
        "json",
        "--fail-on",
        "none",
    ]);

    let report = report(&output);
    assert_eq!(report["sites"]["old"]["pages"], 8);
    assert_eq!(report["summary"]["missing"], 0);
}
