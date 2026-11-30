//! Tests of the examples against the fixture sites. `cargo test` builds the
//! examples before the tests, into `target/<profile>/examples/`.

use std::path::PathBuf;
use std::process::{Command, Output};

use webdiff_fixture_server::FixtureServer;

/// Runs the built example `name` with `args` in the directory `dir`.
fn run(name: &str, args: &[&str], dir: &std::path::Path) -> Output {
    // The examples are in `target/<profile>/examples/`, a parent directory
    // of the test: `target/<profile>/deps/`, or a directory of the build
    // directory of cargo.
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let test = std::env::current_exe().expect("the path of the test");
    let path: PathBuf = test
        .ancestors()
        .map(|dir| dir.join("examples").join(&file))
        .find(|path| path.is_file())
        .unwrap_or_else(|| panic!("no example {file} above {}", test.display()));
    Command::new(&path)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap_or_else(|error| panic!("run {}: {error}", path.display()))
}

#[test]
fn the_site_example_compares_the_fixture_sites() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    let dir = tempfile::tempdir().unwrap();
    let args = [
        &old.url_for("/") as &str,
        &new.url_for("/"),
        "/de/produkte/=/de/products/",
    ];

    let output = run("site", &args, dir.path());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.ends_with("Matched: 7. Missing: 1. New: 1. SEO: 11. Content: 7. Links: 2.\n"),
        "{stdout}"
    );
    // A missing page gives exit status 1.
    assert_eq!(output.status.code(), Some(1));
}

#[test]
fn an_error_of_the_site_example_gives_exit_status_2_and_a_message() {
    let dir = tempfile::tempdir().unwrap();

    let output = run("site", &["https://www.old.example/"], dir.path());

    assert_eq!(output.status.code(), Some(2));
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "webdiff: usage: site <OLD> <NEW> [FROM=TO ...]\n"
    );
}

#[test]
fn the_crawl_example_writes_a_file_with_no_password() {
    let site = FixtureServer::start("site-a").expect("start site-a");
    let dir = tempfile::tempdir().unwrap();
    let port = site.addr().port();
    let url = format!("http://review:secret@127.0.0.1:{port}/");

    let output = run("crawl", &[&url], dir.path());

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(String::from_utf8_lossy(&output.stdout).ends_with("\n8 paths\n"));
    // The `:` of the port is `_`, so the name is valid on each system.
    let file = dir.path().join(format!("http_127.0.0.1_{port}.txt"));
    let text = std::fs::read_to_string(&file).expect("read the file of the crawl");
    assert_eq!(text.lines().count(), 8);
    assert!(!text.contains("secret"));
}

#[test]
fn a_crawl_with_no_page_is_an_error_with_no_password() {
    // The port of a stopped server: the crawl finds no page.
    let stopped = FixtureServer::start("site-a").expect("start site-a");
    let port = stopped.addr().port();
    drop(stopped);
    let dir = tempfile::tempdir().unwrap();
    // No scheme: the crawl adds `https://`.
    let url = format!("review:secret@127.0.0.1:{port}/");

    let output = run("crawl", &[&url], dir.path());

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("found no page"), "{stderr}");
    assert!(!stderr.contains("secret"), "{stderr}");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}
