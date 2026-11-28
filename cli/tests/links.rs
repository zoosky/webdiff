//! The links that the crawl must not follow (b0019).
//!
//! With a start URL with no port, `spider` follows a link to each port of
//! the start host. A test cannot bind the default port, so the unit tests of
//! `guard::links` and `crawl` check the blacklist itself. This test checks
//! that the blacklist leaves the start service alone in a real crawl.

use std::process::{Command, Output};

use webdiff_fixture_server::{FixtureServer, Options};

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

/// A server for a site with one page, `index.html`, with `body` in it.
fn server(dir: &std::path::Path, name: &str, body: &str) -> FixtureServer {
    let site = dir.join(name);
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(
        site.join("index.html"),
        format!("<html><body>{body}</body></html>"),
    )
    .unwrap();
    std::fs::write(site.join("secret.html"), "<html><body>secret</body></html>").unwrap();
    let options = Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with(name, options).unwrap()
}

#[test]
fn a_link_to_an_other_port_of_an_internal_start_host_is_not_followed() {
    let dir = tempfile::tempdir().unwrap();
    // An other service on the same host, for example the Docker API.
    let other = server(dir.path(), "other", "other service");
    let other_port = other.addr().port();
    let start = server(
        dir.path(),
        "start",
        &format!(
            r#"<a href="/secret.html">same site</a>
               <a href="http://localhost:{other_port}/secret.html">other port</a>"#
        ),
    );
    let start_url = format!("http://localhost:{}/", start.addr().port());

    let output = webdiff(&["--tld", "site", &start_url, &start_url]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        start
            .requested_paths()
            .iter()
            .any(|path| path == "/secret.html"),
        "the crawl follows the link on its own port: {:?}\n{stderr}",
        start.requested_paths()
    );
    assert!(
        other.requested_paths().is_empty(),
        "the crawl requested the other port: {:?}\n{stderr}",
        other.requested_paths()
    );
}
