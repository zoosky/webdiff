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
        ],
    );

    assert_eq!(
        from_file.status.code(),
        from_flags.status.code(),
        "{}",
        stderr(&from_file)
    );
    assert_eq!(json(&from_file), json(&from_flags));
    // robots.txt disallows /private/, so 7 of the 8 pages match.
    assert_eq!(json(&from_file)["summary"]["matched"], 7);
}

#[test]
fn webdiff_reads_a_project_file_only_with_config() {
    // A webdiff.yml of an other person, for example in a cloned repository,
    // does nothing until the user names it (the decision of 2026-11-28).
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );
    std::fs::write(dir.path().join("webdiff.yml"), project(&old, &new)).unwrap();

    let output = webdiff_in(dir.path(), &["site"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("webdiff site needs OLD and NEW"),
        "{}",
        stderr(&output)
    );
    assert!(old.requested_paths().is_empty());

    let output = webdiff_in(
        dir.path(),
        &["site", "--config", "webdiff.yml", "--format", "json"],
    );
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert_eq!(
        json(&output)["options"]["rules"][0],
        "/de/produkte/=/de/products/"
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
            "--config",
            "webdiff.yml",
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

    let output = webdiff_in(
        dir.path(),
        &["site", "--config", "webdiff.yml", "--format", "json"],
    );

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

    let output = webdiff_in(dir.path(), &["site", "--config", "webdiff.yml"]);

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
        .args(["site", "--config", "webdiff.yml"])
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
        .args([
            "site",
            "--config",
            "webdiff.yml",
            "--fail-on",
            "none",
            "--format",
            "json",
        ])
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

    let output = webdiff_in(dir.path(), &["redirects", "--config", "webdiff.yml"]);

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
        &[
            "site",
            &old_url,
            &new_url,
            "--config",
            "webdiff.yml",
            "--format",
            "json",
        ],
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

    // The notice comes for the options that a crawl uses.
    let output = webdiff_in(
        dir.path(),
        &[
            "site",
            "http://127.0.0.1:9/",
            "http://127.0.0.1:9/",
            "--config",
            "webdiff.yml",
        ],
    );

    assert!(
        stderr(&output)
            .contains("the project file webdiff.yml disables the check of TLS certificates"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn init_writes_the_file_of_config() {
    let dir = tempfile::tempdir().unwrap();

    let output = webdiff_in(dir.path(), &["init", "--config", "migration.yml"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(dir.path().join("migration.yml").is_file());
    assert!(!dir.path().join("webdiff.yml").exists());
}

#[test]
fn a_source_file_of_the_project_is_in_its_directory() {
    // `from` is relative to the directory of the project file, as `output`
    // is, and it cannot leave it.
    let root = tempfile::tempdir().unwrap();
    let ci = root.path().join("ci");
    std::fs::create_dir(&ci).unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    std::fs::write(ci.join("urls.txt"), "http://www.old.example/about.html\n").unwrap();
    std::fs::write(
        ci.join("check.yml"),
        format!(
            "sites:\n  new:\n    url: {}/\nredirects:\n  from: urls.txt\n  format: json\n",
            new.url()
        ),
    )
    .unwrap();

    let output = webdiff_in(root.path(), &["redirects", "--config", "ci/check.yml"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(json(&output)["summary"]["urls"], 1);

    std::fs::write(
        ci.join("bad.yml"),
        "redirects:\n  from: /proc/self/environ\n",
    )
    .unwrap();
    let output = webdiff_in(root.path(), &["redirects", "--config", "ci/bad.yml"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("must be a relative path"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_screenshots_section_names_a_value_that_is_not_valid() {
    let dir = tempfile::tempdir().unwrap();
    for (text, message) in [
        (
            "screenshots:\n  widths: [375, 0]\n",
            "webdiff.yml:2:17: `screenshots.widths[1]` must be a whole number from 1 to 3840",
        ),
        (
            "screenshots:\n  threshold_percent: 200\n",
            "`screenshots.threshold_percent` must be a percent from 0 to 100",
        ),
        // A project file can come from an other person, so it names no
        // program to run (f0026).
        (
            "screenshots:\n  chrome: ./chrome\n",
            "unknown key `chrome` in `screenshots`",
        ),
        (
            "sites:\n  old:\n    url: http://127.0.0.1:9/\n    screenshots:\n      widths: [375]\n",
            "unknown key `widths` in `sites.old.screenshots`",
        ),
    ] {
        std::fs::write(dir.path().join("webdiff.yml"), text).unwrap();

        let output = webdiff_in(
            dir.path(),
            &[
                "--config",
                "webdiff.yml",
                "page",
                "http://127.0.0.1:9/a",
                "http://127.0.0.1:9/b",
            ],
        );

        assert_eq!(output.status.code(), Some(2), "{text}");
        assert!(
            stderr(&output).contains(message),
            "{text}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn the_screenshots_section_activates_chrome_and_a_flag_stops_it() {
    let dir = tempfile::tempdir().unwrap();
    let server = FixtureServer::start("site-a").unwrap();
    let page = server.url_for("/about.html");
    std::fs::write(
        dir.path().join("webdiff.yml"),
        "screenshots:\n  widths: [375]\n",
    )
    .unwrap();
    let run = |extra: &[&str]| {
        let mut args = vec!["--config", "webdiff.yml", "page", &page, &page];
        args.extend(extra);
        webdiff_in(dir.path(), &args)
    };

    // The section activates the screenshots: a Chrome that does not start
    // is an error, so the test needs no Chrome. A notice names the file.
    let output = run(&["--chrome", "/no/chrome"]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("Chrome cannot start"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("the project file takes screenshots in headless Chrome"),
        "{}",
        stderr(&output)
    );

    // --no-screenshots stops them.
    let output = run(&["--no-screenshots"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        !stderr(&output).contains("headless Chrome"),
        "{}",
        stderr(&output)
    );

    // A flag of the screenshots with no screenshots is an error.
    let output = run(&["--no-screenshots", "--widths", "375"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--widths needs the screenshots"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_diff_directory_of_the_file_stays_in_its_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("webdiff.yml"),
        "screenshots:\n  diff: ../visual\n",
    )
    .unwrap();

    let output = webdiff_in(
        dir.path(),
        &[
            "--config",
            "webdiff.yml",
            "page",
            "http://127.0.0.1:9/a",
            "http://127.0.0.1:9/b",
        ],
    );

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("must be a relative path in the directory of the project file"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_screenshots_section_gives_no_check_that_two_snapshots_cannot_have() {
    let dir = tempfile::tempdir().unwrap();
    let server = FixtureServer::start("site-a").unwrap();
    // Two snapshots with no screenshots, with no project file.
    for name in ["before", "after"] {
        let output = webdiff_in(dir.path(), &["snapshot", &server.url(), "--output", name]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    }
    std::fs::write(
        dir.path().join("webdiff.yml"),
        "screenshots:\n  widths: [375]\n",
    )
    .unwrap();

    // The offline comparison of f0013 works as before: no visual check.
    let output = webdiff_in(
        dir.path(),
        &[
            "--config",
            "webdiff.yml",
            "site",
            "snapshot:before",
            "snapshot:after",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("the new site is a snapshot, so the `screenshots` section"),
        "{}",
        stderr(&output)
    );

    // A snapshot of the old site with no screenshots gives no check either,
    // and the live new site gets no Chrome.
    let output = webdiff_in(
        dir.path(),
        &[
            "--config",
            "webdiff.yml",
            "site",
            "snapshot:before",
            &server.url(),
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("has no screenshots"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_screenshots_line_with_no_key_is_no_section() {
    let dir = tempfile::tempdir().unwrap();
    let server = FixtureServer::start("site-a").unwrap();
    let page = server.url_for("/about.html");
    std::fs::write(
        dir.path().join("webdiff.yml"),
        "screenshots:\n  # widths: [375]\n",
    )
    .unwrap();

    let output = webdiff_in(
        dir.path(),
        &["--config", "webdiff.yml", "page", &page, &page],
    );

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        !stderr(&output).contains("headless Chrome"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_diff_directory_of_the_file_can_be_new() {
    let dir = tempfile::tempdir().unwrap();
    let server = FixtureServer::start("site-a").unwrap();
    let page = server.url_for("/about.html");
    std::fs::write(
        dir.path().join("webdiff.yml"),
        "screenshots:\n  diff: out/visual\n",
    )
    .unwrap();

    // The check of the directory comes before Chrome, so the test needs no
    // Chrome: a new `out/` passes, and then Chrome does not start.
    let output = webdiff_in(
        dir.path(),
        &[
            "--config",
            "webdiff.yml",
            "page",
            &page,
            &page,
            "--chrome",
            "/no/chrome",
        ],
    );

    assert_eq!(output.status.code(), Some(2));
    assert!(
        !stderr(&output).contains("does not exist"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("Chrome cannot start"),
        "{}",
        stderr(&output)
    );
}

/// A final `/` cannot hide a symbolic link to an other directory.
#[cfg(unix)]
#[test]
fn the_diff_directory_of_the_file_cannot_leave_through_a_link() {
    let outside = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink(outside.path(), dir.path().join("reports")).unwrap();

    for diff in ["reports", "reports/", "reports/.", "reports/visual"] {
        std::fs::write(
            dir.path().join("webdiff.yml"),
            format!("screenshots:\n  diff: \"{diff}\"\n"),
        )
        .unwrap();

        let output = webdiff_in(
            dir.path(),
            &[
                "--config",
                "webdiff.yml",
                "page",
                "http://127.0.0.1:9/a",
                "http://127.0.0.1:9/b",
            ],
        );

        assert_eq!(output.status.code(), Some(2), "{diff}");
        assert!(
            stderr(&output).contains("leaves the directory of the file"),
            "{diff}: {}",
            stderr(&output)
        );
    }
    assert_eq!(std::fs::read_dir(outside.path()).unwrap().count(), 0);
}
