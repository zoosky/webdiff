//! Tests of the `webdiff` binary against the fixture sites.
//!
//! The tests run the binary that cargo builds for this package
//! (`CARGO_BIN_EXE_webdiff`). The `page` command cannot run in a debug build
//! yet (bug b0003), so these tests use `website`.

use std::process::Command;

use webdiff_fixture_server::FixtureServer;

#[test]
fn website_crawls_the_old_site() {
    let old = FixtureServer::start("site-a").expect("start site-a");
    let new = FixtureServer::start("site-b").expect("start site-b");
    // `website` creates a directory in the current directory (bug b0006),
    // so the test runs it in a temporary directory.
    let workdir = tempfile::tempdir().expect("create a temporary directory");

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .current_dir(workdir.path())
        .args(["website", "--domain1", &old.url(), "--domain2", &new.url()])
        .output()
        .expect("run webdiff");

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "stdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains(&format!(
            "Comparing website: {} and {}",
            old.url(),
            new.url()
        )),
        "{stdout}"
    );

    // The crawl reached the old site and followed its links.
    let paths = old.requested_paths();
    for expected in ["/", "/about.html", "/de/produkte/"] {
        assert!(
            paths.iter().any(|p| p == expected),
            "{expected} was not requested: {paths:?}"
        );
    }
}
