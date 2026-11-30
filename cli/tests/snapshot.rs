//! Tests of `webdiff snapshot`, and of `snapshot:DIR` in `webdiff site`
//! (f0013), against the fixture sites.

use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::FixtureServer;

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

/// The JSON report of `webdiff site OLD NEW` with the mapping rule of the
/// fixture sites.
fn report(old: &str, new: &str) -> Value {
    let output = webdiff(&[
        "site",
        old,
        new,
        "--map",
        "/de/produkte/=/de/products/",
        "--format",
        "json",
        "--fail-on",
        "none",
    ]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_snapshot_of_the_old_site_gives_the_report_of_the_live_site() {
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("old");

    let output = webdiff(&[
        "snapshot",
        &old.url_for("/"),
        "--output",
        path.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("has 8 requested URLs"), "{stderr}");
    let snapshot = format!("snapshot:{}", path.display());
    assert_eq!(
        report(&snapshot, &new.url_for("/")),
        report(&old.url_for("/"), &new.url_for("/"))
    );
}

#[test]
fn a_new_snapshot_replaces_an_old_one_and_not_other_files() {
    let site = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("snap");
    let snapshot = |path: &str| webdiff(&["snapshot", &site.url_for("/"), "--output", path]);

    assert_eq!(snapshot(path.to_str().unwrap()).status.code(), Some(0));
    // The directory holds a snapshot, so a new one replaces it.
    assert_eq!(snapshot(path.to_str().unwrap()).status.code(), Some(0));

    let other = dir.path().join("other");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(other.join("notes.txt"), "mine").unwrap();
    let requests = site.requests().len();
    let output = snapshot(other.to_str().unwrap());
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    // The check of the directory comes before the crawl.
    assert_eq!(site.requests().len(), requests);
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("it is not a snapshot"),
        "{output:?}"
    );
    assert_eq!(
        std::fs::read_to_string(other.join("notes.txt")).unwrap(),
        "mine"
    );
}

#[test]
fn a_snapshot_that_cannot_be_read_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let missing = format!("snapshot:{}", dir.path().join("missing").display());

    let output = webdiff(&["site", &missing, "http://127.0.0.1:9/"]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("manifest.json"), "{stderr}");

    let output = webdiff(&["site", "snapshot:", "http://127.0.0.1:9/"]);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
}

#[test]
fn a_snapshot_keeps_no_credentials() {
    // The staging site needs Basic Auth (`review` and `fixture`).
    let server = FixtureServer::start("staging").unwrap();
    let password = ["fix", "ture"].concat();
    let url = server
        .url()
        .replacen("http://", &format!("http://review:{password}@"), 1);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("staging");

    let output = webdiff(&["snapshot", &url, "--output", path.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let mut stack = vec![path.clone()];
    let mut files = 0;
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            files += 1;
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                !text.contains(&password) && !text.contains("review@"),
                "{}: {text}",
                path.display()
            );
        }
    }
    // The manifest and the three pages of the staging site.
    assert!(files >= 4, "{files}");
}

#[test]
fn the_cookie_and_the_header_are_for_the_saved_site() {
    let site = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snap");
    let out = out.to_str().unwrap();

    let output = webdiff(&[
        "--cookie",
        "session=abc",
        "snapshot",
        &site.url_for("/"),
        "--output",
        out,
    ]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let first = &site.requests()[0];
    assert!(
        first
            .headers
            .iter()
            .any(|(name, value)| name == "cookie" && value.contains("session=abc")),
        "{:?}",
        first.headers
    );
    // Both kinds of flags, and an old flag for the new site, are errors.
    for args in [
        vec![
            "--cookie",
            "a=1",
            "--old-cookie",
            "b=2",
            "snapshot",
            "http://127.0.0.1:9/",
            "--output",
            out,
        ],
        vec![
            "--old-cookie",
            "b=2",
            "snapshot",
            "http://127.0.0.1:9/",
            "--output",
            out,
            "--site",
            "new",
        ],
        vec!["snapshot", "staging.example:8080/", "--output", out],
    ] {
        let output = webdiff(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}: {output:?}");
    }
}

#[test]
fn a_snapshot_directory_keeps_each_character_of_its_name() {
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let dir = tempfile::tempdir().unwrap();
    // `%41`, `#`, and a space are no URL syntax here.
    let path = dir.path().join("a%41 b#x");

    let output = webdiff(&[
        "snapshot",
        &old.url_for("/"),
        "--output",
        path.to_str().unwrap(),
    ]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    assert!(path.join("manifest.json").is_file());

    let snapshot = format!("snapshot:{}", path.display());
    assert_eq!(
        report(&snapshot, &new.url_for("/")),
        report(&old.url_for("/"), &new.url_for("/"))
    );
}
