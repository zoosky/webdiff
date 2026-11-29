//! A crawl of a site behind Basic Auth, with the credentials in the start URL
//! (b0021). The client sends them as a header, so the crawl stays on the
//! origin of the start URL.

use std::path::Path;
use std::process::{Command, Output};

use webdiff_fixture_server::{FixtureServer, Options};

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// A server for the site `name` in `dir`, with the files `files`.
fn site(dir: &Path, name: &str, files: &[(&str, &str)]) -> FixtureServer {
    for (path, text) in files {
        let file = dir.join(name).join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let options = Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with(name, options).unwrap()
}

/// The Basic Auth of the staging fixture, and a redirect from `from` to
/// `to`.
fn routes(from: &str, to: &str) -> String {
    format!(
        "[basic_auth]\nuser = \"review\"\npassword = \"fixture\"\n\n\
         [[redirect]]\nfrom = \"{from}\"\nto = \"{to}\"\nstatus = 301\n"
    )
}

#[test]
fn a_page_that_redirects_to_an_other_origin_is_a_page_on_an_other_host() {
    let dir = tempfile::tempdir().unwrap();
    let other = site(dir.path(), "other", &[("index.html", "<html></html>")]);
    let routes = routes("/moved", &format!("{}/", other.url()));
    let staging = site(
        dir.path(),
        "staging",
        &[
            ("_routes.toml", &routes),
            ("index.html", r#"<a href="/moved">moved</a>"#),
        ],
    );
    let start = format!("http://review:fixture@{}/", staging.addr());

    let output = webdiff(&[
        "site",
        &start,
        &start,
        "--format",
        "json",
        "--fail-on",
        "none",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    // The redirect response is the page, as without credentials. It is not
    // an error of the start origin.
    assert_eq!(report["sites"]["old"]["other_hosts"], 1, "{report}");
    assert_eq!(report["summary"]["missing"], 0, "{report}");
    // No request goes to the other origin, so it gets no credentials.
    assert!(other.requests().is_empty(), "{:?}", other.requested_paths());
}

#[test]
fn a_start_url_that_redirects_to_an_other_origin_gives_a_hint() {
    let dir = tempfile::tempdir().unwrap();
    let other = site(dir.path(), "other", &[("index.html", "<html></html>")]);
    let routes = routes("/", &format!("{}/", other.url()));
    let staging = site(
        dir.path(),
        "staging",
        &[("_routes.toml", &routes), ("index.html", "<html></html>")],
    );
    let start = format!("http://review:fixture@{}/", staging.addr());

    let output = webdiff(&["page", "-u", &start, "--url2", &start]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Give the start URL on its final origin"),
        "{}",
        stderr(&output)
    );
    assert!(!stderr(&output).contains("fixture@"), "{}", stderr(&output));
    assert!(other.requests().is_empty(), "{:?}", other.requested_paths());
}
