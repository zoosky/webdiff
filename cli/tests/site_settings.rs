//! The settings of one site (f0008, step 2b): `--old-header`,
//! `--old-cookie`, and the sections `sites.old.crawl` and `sites.new.crawl`
//! of the project file. The old site and the new site of a CMS migration
//! have different credentials.

use std::process::{Command, Output};

use webdiff_fixture_server::{FixtureServer, RecordedRequest};

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The value of the header `name` of `request`, if it has one.
fn header<'a>(request: &'a RecordedRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

/// Asserts that each request of `server` has `value` (or no header for
/// `None`) in the header `name`.
fn each(server: &FixtureServer, name: &str, value: Option<&str>) {
    let requests = server.requests();
    assert!(!requests.is_empty());
    for request in &requests {
        assert_eq!(header(request, name), value, "{name} of {}", request.path);
    }
}

#[test]
fn each_site_gets_its_own_credentials_from_the_command_line() {
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();

    let output = webdiff(&[
        "-H",
        "X-Debug: 1",
        "-H",
        "X-Env: new",
        "-H",
        "Authorization: Bearer new-token",
        "--cookie",
        "new=1",
        "--old-header",
        "Authorization: Bearer old-token",
        "--old-header",
        "X-Env: old",
        "--old-cookie",
        "old=1",
        "site",
        &format!("{}/", old.url()),
        &format!("{}/", new.url()),
        "--fail-on",
        "none",
    ]);

    assert!(output.status.success(), "{}", stderr(&output));
    each(&old, "authorization", Some("Bearer old-token"));
    each(&old, "cookie", Some("old=1"));
    // --old-header replaces the --header with the same name.
    each(&old, "x-env", Some("old"));
    each(&old, "x-debug", Some("1"));
    each(&new, "authorization", Some("Bearer new-token"));
    each(&new, "cookie", Some("new=1"));
    each(&new, "x-env", Some("new"));
    each(&new, "x-debug", Some("1"));
}

#[test]
fn each_site_gets_its_own_section_of_the_project_file() {
    let dir = tempfile::tempdir().unwrap();
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(
        &file,
        format!(
            "sites:\n  old:\n    url: {}/\n    crawl:\n      limit: 2\n      headers:\n        Authorization: Bearer ${{WEBDIFF_TEST_OLD_TOKEN}}\n\
             \x20 new:\n    url: {}/\n    crawl:\n      cookie: [\"session=${{WEBDIFF_TEST_NEW_SESSION}}\"]\n\
             crawl:\n  headers:\n    X-Debug: \"1\"\n\
             site:\n  fail_on: [none]\n",
            old.url(),
            new.url()
        ),
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args([
            "site",
            "--config",
            file.to_str().unwrap(),
            "--format",
            "json",
        ])
        .env("WEBDIFF_TEST_OLD_TOKEN", "old-token")
        .env("WEBDIFF_TEST_NEW_SESSION", "new-session")
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", stderr(&output));
    each(&old, "authorization", Some("Bearer old-token"));
    each(&old, "cookie", None);
    each(&old, "x-debug", Some("1"));
    each(&new, "authorization", None);
    each(&new, "cookie", Some("session=new-session"));
    each(&new, "x-debug", Some("1"));
    // The limit of sites.old.crawl applies to the old site only.
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["sites"]["old"]["limit_reached"], true, "{report}");
    assert_eq!(report["sites"]["new"]["limit_reached"], false, "{report}");
}

#[test]
fn the_source_of_the_redirect_check_gets_the_credentials_of_the_old_site() {
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let from = format!("{}/", old.url());

    let output = webdiff(&[
        "--cookie",
        "new=1",
        "--old-cookie",
        "old=1",
        "--ignore-robots",
        "redirects",
        "--from",
        &from,
        "--host",
        &new.url(),
        "--fail-on",
        "none",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    each(&old, "cookie", Some("old=1"));
    each(&new, "cookie", Some("new=1"));
}

#[test]
fn page_refuses_the_options_of_the_old_site() {
    let output = webdiff(&[
        "--old-cookie",
        "old=1",
        "page",
        "--url1",
        "http://127.0.0.1:9/",
        "--url2",
        "http://127.0.0.1:9/",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("use --header and --cookie"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_section_of_a_site_that_disables_a_check_gives_a_message() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(
        &file,
        "sites:\n  new:\n    url: http://127.0.0.1:9/\n    crawl:\n      accept_invalid_certs: true\n      resolve: [\"staging.invalid:443:127.0.0.1\"]\n",
    )
    .unwrap();

    let output = webdiff(&[
        "site",
        "http://127.0.0.1:9/",
        "--config",
        file.to_str().unwrap(),
    ]);

    assert!(
        stderr(&output).contains("(sites.new.crawl.accept_invalid_certs)"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("(sites.new.crawl.resolve)"),
        "{}",
        stderr(&output)
    );
}
