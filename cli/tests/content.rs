//! The content check of `webdiff site` (f0010): the class `content` of
//! `--fail-on`, the content diff page, and the `content` keys of the project
//! file, on the fixture sites. `fixture-server/sites/README.md` lists each
//! known difference.

use std::path::Path;
use std::process::{Command, Output};

use webdiff_fixture_server::FixtureServer;

/// Runs `webdiff` with `args` in `dir`.
fn webdiff_in(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .current_dir(dir)
        .args(args)
        .output()
        .expect("run webdiff")
}

/// The stderr of `output`, as text.
fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `webdiff site` of site-a and site-b in `dir`, with the rule of the moved
/// path and `extra`.
fn site(dir: &Path, extra: &[&str]) -> Output {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let mut args = vec![
        "site".to_owned(),
        old.url_for("/"),
        new.url_for("/"),
        "--map".to_owned(),
        "/de/produkte/=/de/products/".to_owned(),
    ];
    args.extend(extra.iter().map(|arg| (*arg).to_owned()));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    webdiff_in(dir, &args)
}

#[test]
fn the_content_diff_page_marks_the_changed_words() {
    let dir = tempfile::tempdir().unwrap();
    let output = site(
        dir.path(),
        &["--content-diff", "diff.html", "--fail-on", "none"],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));

    let page = std::fs::read_to_string(dir.path().join("diff.html")).expect("read the page");
    assert!(page.starts_with("<!doctype html>"), "{page}");
    assert!(page.contains("<del>Friday.</del>"), "{page}");
    assert!(page.contains("<ins>Saturday.</ins>"), "{page}");
    assert!(page.contains("<mark>Ã¶ÃŸ</mark>"), "{page}");
    // The page loads nothing, so it opens with no network access.
    for resource in ["<script", "<link", "<img", " src=", "url(", "@import"] {
        assert!(!page.contains(resource), "{resource}");
    }
    // The text result goes to stdout as before.
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Content: 7."), "{stdout}");
}

#[test]
fn fail_on_content_gives_exit_status_1() {
    let dir = tempfile::tempdir().unwrap();
    let output = site(dir.path(), &["--fail-on", "content"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains(
            "the comparison found 7 content results. The exit status is 1, because of --fail-on content."
        ),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_directory_of_the_content_diff_that_does_not_exist_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let output = site(dir.path(), &["--content-diff", "missing/diff.html"]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output)
            .contains("The directory of --content-diff missing/diff.html does not exist."),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_content_diff_that_is_a_directory_is_an_error_before_the_crawl() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("reports")).unwrap();
    let output = webdiff_in(
        dir.path(),
        &[
            "site",
            "http://127.0.0.1:9/",
            "http://127.0.0.1:9/",
            "--content-diff",
            "reports",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--content-diff reports is a directory. Give a file."),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_report_and_the_page_cannot_be_the_same_file() {
    let dir = tempfile::tempdir().unwrap();
    let output = webdiff_in(
        dir.path(),
        &[
            "site",
            "http://127.0.0.1:9/",
            "http://127.0.0.1:9/",
            "--output",
            "report.json",
            "--content-diff",
            "./report.json",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--output and --content-diff name the same file"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_report_and_the_page_cannot_be_the_same_file_through_a_parent_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let output = webdiff_in(
        dir.path(),
        &[
            "site",
            "http://127.0.0.1:9/",
            "http://127.0.0.1:9/",
            "--output",
            "report.json",
            "--content-diff",
            "sub/../report.json",
        ],
    );
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--output and --content-diff name the same file"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_project_file_gives_the_selectors_and_the_threshold() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let dir = tempfile::tempdir().unwrap();
    // The new site has no `#content`, so its text comes from the whole page.
    // With the threshold 0.85, three pairs are `changed` and three `edited`.
    let file = format!(
        "sites:\n  old:\n    url: {}\n  new:\n    url: {}\n    content:\n      main_selector: \"#content\"\n\
         map:\n  - prefix: /de/produkte/\n    to: /de/products/\n\
         content:\n  threshold: 0.85\n\
         site:\n  format: json\n  content_diff: diff.html\n  fail_on: [none]\n",
        old.url_for("/"),
        new.url_for("/")
    );
    std::fs::write(dir.path().join("webdiff.yml"), file).unwrap();

    let output = webdiff_in(dir.path(), &["--config", "webdiff.yml", "site"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let content = &report["results"]["content"];
    assert_eq!(content["threshold"], 0.85);
    assert_eq!(content["fallback"], 7);
    assert_eq!(content["changed"].as_array().unwrap().len(), 3);
    assert_eq!(content["edited"].as_array().unwrap().len(), 3);
    assert!(dir.path().join("diff.html").is_file());
    // The notice names the key of the project file that gives the selector.
    assert!(
        stderr(&output).contains(
            "In 7 of 7 compared page pairs, no element matched the main selector on a site."
        ) && stderr(&output).contains("`main_selector` in `sites.old.content`"),
        "{}",
        stderr(&output)
    );
}
