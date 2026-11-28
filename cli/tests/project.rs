//! Tests of the project file `webdiff.yml` (f0007).

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::FixtureServer;

/// Runs `webdiff` with `args` in the directory `dir`.
fn webdiff_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .current_dir(dir)
        .output()
        .expect("run webdiff")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn json(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stderr(output)))
}

/// A project file for site-a and site-b, with the rule for the moved path.
fn project(old: &FixtureServer, new: &FixtureServer) -> String {
    format!(
        "sites:\n  old:\n    url: {}/\n  new:\n    url: {}/\n\
         map:\n  - prefix: /de/produkte/\n    to: /de/products/\n\
         site:\n  fail_on: [missing]\n",
        old.url(),
        new.url()
    )
}

#[test]
fn the_project_file_runs_the_same_check_as_the_command_line() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );
    let file = dir.path().join("check.yml");
    std::fs::write(&file, project(&old, &new)).unwrap();
    let (old_url, new_url) = (format!("{}/", old.url()), format!("{}/", new.url()));

    let from_file = webdiff_in(
        dir.path(),
        &[
            "site",
            "--config",
            file.to_str().unwrap(),
            "--format",
            "json",
        ],
    );
    let from_flags = webdiff_in(
        dir.path(),
        &[
            "site",
            &old_url,
            &new_url,
            "--map",
            "/de/produkte/=/de/products/",
            "--format",
            "json",
            "--no-config",
        ],
    );

    assert_eq!(
        from_file.status.code(),
        from_flags.status.code(),
        "{}",
        stderr(&from_file)
    );
    assert_eq!(json(&from_file), json(&from_flags));
    assert_eq!(json(&from_file)["summary"]["matched"], 8);
}

#[test]
fn webdiff_yml_in_the_current_directory_is_the_default() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );
    std::fs::write(dir.path().join("webdiff.yml"), project(&old, &new)).unwrap();

    let output = webdiff_in(dir.path(), &["site", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        json(&output)["options"]["rules"][0],
        "/de/produkte/=/de/products/"
    );

    // --no-config ignores the file, so the sites are missing.
    let output = webdiff_in(dir.path(), &["site", "--no-config"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("webdiff site needs OLD and NEW"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_flag_overrides_the_value_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );
    std::fs::write(dir.path().join("webdiff.yml"), project(&old, &new)).unwrap();

    let output = webdiff_in(
        dir.path(),
        &[
            "site",
            "--map",
            "/news/=/archive/",
            "--fail-on",
            "none",
            "--format",
            "json",
        ],
    );

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(
        report["options"]["rules"],
        serde_json::json!(["/news/=/archive/"])
    );
    assert_eq!(report["fail_on"], serde_json::json!([]));
}

#[test]
fn the_crawl_section_applies_to_the_crawls() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );
    let text = format!("{}crawl:\n  exclude: [/about]\n", project(&old, &new));
    std::fs::write(dir.path().join("webdiff.yml"), text).unwrap();

    let output = webdiff_in(dir.path(), &["site", "--format", "json"]);

    assert_ne!(output.status.code(), Some(2), "{}", stderr(&output));
    for server in [&old, &new] {
        assert!(
            !server
                .requested_paths()
                .iter()
                .any(|path| path.starts_with("/about")),
            "{:?}",
            server.requested_paths()
        );
    }
}

#[test]
fn an_unknown_key_names_the_key_and_its_line() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("webdiff.yml"),
        "crawl:\n  limit: 10\n  limt: 5\n",
    )
    .unwrap();

    let output = webdiff_in(dir.path(), &["site"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output)
            .contains("webdiff.yml:3:3: unknown key `limt` in `crawl`. The keys are: limit,"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_placeholder_with_no_variable_names_the_variable() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("webdiff.yml"),
        "sites:\n  new:\n    url: https://staging.new.example/\n    basic_auth:\n      user: review\n      password: ${WEBDIFF_TEST_UNSET_PASSWORD}\n",
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site"])
        .current_dir(dir.path())
        .env_remove("WEBDIFF_TEST_UNSET_PASSWORD")
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output)
            .contains("webdiff.yml:6:17: the environment variable `WEBDIFF_TEST_UNSET_PASSWORD`"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn basic_auth_reaches_a_staging_site() {
    let dir = tempfile::tempdir().unwrap();
    let (old, staging) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("staging").unwrap(),
    );
    std::fs::write(
        dir.path().join("webdiff.yml"),
        format!(
            "sites:\n  old:\n    url: {}/\n  new:\n    url: {}/\n    basic_auth:\n      user: review\n      password: ${{WEBDIFF_TEST_STAGING_PASSWORD}}\n",
            old.url(),
            staging.url()
        ),
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site", "--fail-on", "none", "--format", "json"])
        .current_dir(dir.path())
        .env("WEBDIFF_TEST_STAGING_PASSWORD", "fixture")
        .output()
        .unwrap();

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    assert!(report["sites"]["new"]["pages"].as_u64().unwrap() > 0);
    // The report hides the password.
    let start = report["sites"]["new"]["start"].as_str().unwrap();
    assert!(start.contains("review:***@"), "{start}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("fixture@"));
}

#[test]
fn the_redirects_command_reads_its_section() {
    let dir = tempfile::tempdir().unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    std::fs::write(
        dir.path().join("urls.txt"),
        "http://www.old.example/de/produkte/\nhttp://www.old.example/loop-a\n",
    )
    .unwrap();
    std::fs::write(
        dir.path().join("webdiff.yml"),
        format!(
            "sites:\n  new:\n    url: {}/\n\
             map:\n  - prefix: /de/produkte/\n    to: /de/products/\n\
             redirects:\n  from: urls.txt\n  fail_on: [broken]\n  format: json\n",
            new.url()
        ),
    )
    .unwrap();

    let output = webdiff_in(dir.path(), &["redirects"]);

    // The loop is not in fail_on, so the exit status is 0.
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report = json(&output);
    assert_eq!(report["summary"]["ok"], 1);
    assert_eq!(report["summary"]["loop"], 1);
    assert_eq!(report["options"]["host"], format!("{}/", new.url()));
}

#[test]
fn init_writes_a_file_that_site_accepts() {
    let dir = tempfile::tempdir().unwrap();

    let output = webdiff_in(dir.path(), &["init"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(dir.path().join("webdiff.yml").is_file());

    // The file is valid: the sites of the command line override those of
    // the example, so the check runs against the fixture sites.
    let (old, new) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );
    let (old_url, new_url) = (format!("{}/", old.url()), format!("{}/", new.url()));
    let output = webdiff_in(
        dir.path(),
        &["site", &old_url, &new_url, "--format", "json"],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        json(&output)["options"]["rules"][0],
        "/de/produkte/=/de/products/"
    );

    // A second init does not change the file.
    let output = webdiff_in(dir.path(), &["init"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("exists"), "{}", stderr(&output));
}

#[test]
fn a_config_file_that_does_not_exist_is_an_error() {
    let dir = tempfile::tempdir().unwrap();

    let output = webdiff_in(dir.path(), &["site", "--config", "missing.yml"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("The project file missing.yml cannot be read"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_file_cannot_disable_the_certificate_check_with_no_sign() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("webdiff.yml"),
        "crawl:\n  accept_invalid_certs: true\n",
    )
    .unwrap();

    let output = webdiff_in(dir.path(), &["site"]);

    assert!(
        stderr(&output)
            .contains("the project file webdiff.yml disables the check of TLS certificates"),
        "{}",
        stderr(&output)
    );
}
