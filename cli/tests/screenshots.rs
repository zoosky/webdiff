//! Tests of `--screenshots` (f0012) against the fixture sites. A test that
//! needs Chrome prints that it skips on a machine with no Chrome. In CI (the
//! variable `CI` is set), a missing Chrome is a failure.

use std::path::Path;
use std::process::{Command, Output};

use webdiff_fixture_server::FixtureServer;

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `webdiff snapshot URL --output DIR --screenshots` with `extra`, or
/// `None` with a message when Chrome does not start on a machine that is
/// not CI. CI starts Chrome with no sandbox, because a runner can have no
/// user namespaces.
fn snapshot(url: &str, dir: &Path, extra: &[&str]) -> Option<Output> {
    let ci = std::env::var_os("CI").is_some();
    let dir = dir.to_str().unwrap();
    let mut args = vec!["snapshot", url, "--output", dir, "--screenshots"];
    if ci {
        args.push("--no-chrome-sandbox");
    }
    args.extend(extra);
    let output = webdiff(&args);
    if !ci && stderr(&output).contains("Chrome cannot start") {
        eprintln!("no Chrome, so the test does not run: {}", stderr(&output));
        return None;
    }
    Some(output)
}

/// The names of the files in `dir/screenshots`, sorted.
fn files(dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(dir.join("screenshots"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    files
}

#[test]
fn a_flag_of_the_screenshots_needs_screenshots() {
    let output = webdiff(&[
        "snapshot",
        "http://127.0.0.1:9/",
        "--output",
        "unused",
        "--widths",
        "375",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--screenshots"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_missing_chrome_stops_the_snapshot_before_the_crawl() {
    let server = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snapshot");

    let output = webdiff(&[
        "snapshot",
        &server.url(),
        "--output",
        out.to_str().unwrap(),
        "--screenshots",
        "--chrome",
        "/no/chrome",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Chrome cannot start"),
        "{}",
        stderr(&output)
    );
    assert!(
        server.requested_paths().is_empty(),
        "{:?}",
        server.requested_paths()
    );
    assert!(!out.exists());
}

#[test]
fn a_snapshot_keeps_the_screenshots_of_the_first_pages() {
    let server = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snapshot");
    let Some(output) = snapshot(
        &server.url(),
        &out,
        &["--widths", "375,768", "--screenshot-limit", "2"],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("webdiff: it has 4 of 4 screenshots."),
        "{}",
        stderr(&output)
    );
    let files = files(&out);
    assert_eq!(files.len(), 4, "{files:?}");
    assert!(
        files
            .iter()
            .all(|file| file.ends_with("_375.png") || file.ends_with("_768.png"))
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["screenshots"]["widths"],
        serde_json::json!([375, 768])
    );
    assert_eq!(
        manifest["screenshots"]["shots"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn the_screenshots_of_a_staging_site_get_its_basic_auth() {
    // Basic Auth protects each path of the staging site. Chrome gets the
    // credentials of the URL as an Authorization header.
    let server = FixtureServer::start("staging").unwrap();
    let url = server.url().replace("http://", "http://review:fixture@");
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snapshot");
    let Some(output) = snapshot(&url, &out, &["--widths", "375", "--screenshot-limit", "1"]) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("webdiff: it has 1 of 1 screenshots."),
        "{}",
        stderr(&output)
    );
    // The manifest keeps no credentials.
    let manifest = std::fs::read_to_string(out.join("manifest.json")).unwrap();
    assert!(!manifest.contains("fixture@"), "{manifest}");
}

#[test]
fn a_width_that_comes_again_counts_once() {
    let server = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snapshot");
    let Some(output) = snapshot(
        &server.url(),
        &out,
        &["--widths", "375,375", "--screenshot-limit", "1"],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("webdiff: it has 1 of 1 screenshots."),
        "{}",
        stderr(&output)
    );
    assert_eq!(files(&out).len(), 1);
}
