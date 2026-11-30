//! The global crawl options: `--limit`, `--depth`, `--blacklist-url`, and
//! `--accept-invalid-certs` (b0005).
//!
//! Each test starts two fixture servers, one for the old site and one for
//! the new site, so the requests of each crawl are on one server.

use std::path::Path;
use std::process::{Command, Output};

use webdiff_fixture_server::{FixtureServer, Options};

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

/// Writes the site `name` into `dir`, with nested paths. `/` links to
/// `/a/one.html`, which links to `/a/b/two.html`, which links to
/// `/a/b/c/three.html`. Each page has 1 path segment more.
fn nested_site(dir: &Path, name: &str) {
    let site = dir.join(name);
    for (path, next) in [
        ("index.html", "/a/one.html"),
        ("a/one.html", "/a/b/two.html"),
        ("a/b/two.html", "/a/b/c/three.html"),
        ("a/b/c/three.html", ""),
    ] {
        let file = site.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        let link = if next.is_empty() {
            String::new()
        } else {
            format!(r#"<a href="{next}">next</a>"#)
        };
        std::fs::write(file, format!("<html><body>{link}</body></html>")).unwrap();
    }
}

/// The old site and the new site, each a copy of the nested site, on two
/// servers. With `tls`, both serve HTTPS with a self-signed certificate.
struct Sites {
    _dir: tempfile::TempDir,
    old: FixtureServer,
    new: FixtureServer,
}

impl Sites {
    fn start(tls: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        nested_site(dir.path(), "old");
        nested_site(dir.path(), "new");
        let options = Options {
            sites_dir: dir.path().to_path_buf(),
            tls,
            ..Default::default()
        };
        let old = FixtureServer::start_with("old", options.clone()).unwrap();
        let new = FixtureServer::start_with("new", options).unwrap();
        Self {
            _dir: dir,
            old,
            new,
        }
    }

    /// Runs `webdiff` with the global options `options`, then `site OLD NEW`.
    fn compare(&self, options: &[&str]) -> Output {
        self.compare_with(options, &[])
    }

    /// Runs `webdiff` with the global options `options`, then `site OLD NEW`
    /// with the options `site_options`.
    fn compare_with(&self, options: &[&str], site_options: &[&str]) -> Output {
        let (old, new) = (
            format!("{}/", self.old.url()),
            format!("{}/", self.new.url()),
        );
        let mut args = options.to_vec();
        args.extend(["site", &old, &new]);
        args.extend(site_options);
        webdiff(&args)
    }
}

/// The paths that `server` received, sorted, each one time, with no
/// `/robots.txt`, which the crawl reads first.
fn paths(server: &FixtureServer) -> Vec<String> {
    let mut paths = requests(server);
    paths.sort();
    paths.dedup();
    paths
}

/// The paths that `server` received, in order, with no `/robots.txt` and no
/// `/sitemap.xml`. The crawl reads `robots.txt`, and `webdiff site` reads
/// both files for the SEO results (f0023).
fn requests(server: &FixtureServer) -> Vec<String> {
    server
        .requested_paths()
        .into_iter()
        .filter(|path| path != "/robots.txt" && path != "/sitemap.xml")
        .collect()
}

#[test]
fn limit_stops_the_crawl_of_each_site_after_that_number_of_pages() {
    let sites = Sites::start(false);

    let output = sites.compare_with(&["--limit", "2"], &["--format", "json"]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    // The pages are a chain, so each crawl reaches `/` and `/a/one.html`,
    // and the two crawls match.
    assert_eq!(output.status.code(), Some(0), "{stderr}");
    for server in [&sites.old, &sites.new] {
        // robots.txt is no page, so the limit does not count it.
        assert_eq!(requests(server), ["/", "/a/one.html"], "{stderr}");
    }
    assert!(
        stderr.contains("stopped at the limit of 2 pages (--limit). The comparison is partial."),
        "{stderr}"
    );
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["options"]["limit"], 2);
    assert_eq!(report["sites"]["old"]["limit_reached"], true);
    assert_eq!(report["sites"]["new"]["limit_reached"], true);
}

#[test]
fn a_limit_that_the_crawl_does_not_reach_gives_no_note() {
    let sites = Sites::start(false);

    let output = sites.compare(&["--limit", "10"]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("--limit"), "{stderr}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("--limit"), "{stdout}");
}

#[test]
fn limit_zero_is_a_usage_error() {
    let output = webdiff(&[
        "--limit",
        "0",
        "site",
        "http://a.example/",
        "http://b.example/",
    ]);
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn depth_limits_the_path_segments_of_the_urls() {
    let sites = Sites::start(false);

    let output = sites.compare(&["--depth", "2"]);

    // `/a/one.html` has 2 path segments, and `/a/b/two.html` has 3.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(paths(&sites.old), ["/", "/a/one.html"], "{stderr}");
    assert_eq!(paths(&sites.new), ["/", "/a/one.html"], "{stderr}");
}

#[test]
fn without_depth_the_crawl_requests_each_page() {
    let sites = Sites::start(false);

    sites.compare(&[]);

    assert_eq!(
        paths(&sites.old),
        ["/", "/a/b/c/three.html", "/a/b/two.html", "/a/one.html"]
    );
}

#[test]
fn blacklist_url_refuses_the_urls_that_match() {
    let sites = Sites::start(false);

    let output = sites.compare(&["--blacklist-url", "/nothing/", "-b", "/a/b/"]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(paths(&sites.old), ["/", "/a/one.html"], "{stderr}");
    assert_eq!(paths(&sites.new), ["/", "/a/one.html"], "{stderr}");
}

#[test]
fn blacklist_url_refuses_a_redirect_to_a_url_that_matches() {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join("session");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(
        site.join("index.html"),
        r#"<html><body><a href="/signout">sign out</a></body></html>"#,
    )
    .unwrap();
    std::fs::write(
        site.join("_routes.toml"),
        "[[redirect]]\nfrom = \"/signout\"\nto = \"/logout\"\nstatus = 302\n",
    )
    .unwrap();
    let options = Options {
        sites_dir: dir.path().to_path_buf(),
        ..Default::default()
    };
    let server = FixtureServer::start_with("session", options).unwrap();
    let url = format!("{}/", server.url());

    let output = webdiff(&["-b", "/logout", "site", &url, &url]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        server
            .requested_paths()
            .iter()
            .any(|path| path == "/signout"),
        "{stderr}"
    );
    assert!(
        !server
            .requested_paths()
            .iter()
            .any(|path| path == "/logout"),
        "{:?}\n{stderr}",
        server.requested_paths()
    );
}

#[test]
fn a_blacklist_url_that_matches_the_start_url_is_an_error() {
    let output = webdiff(&[
        "-b",
        "/de/",
        "site",
        "http://127.0.0.1:9/de/",
        "http://127.0.0.1:9/",
    ]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("its start URL matches the pattern `/de/` of --exclude"),
        "{stderr}"
    );
}

#[test]
fn a_blacklist_url_that_is_not_a_regular_expression_is_a_usage_error() {
    let output = webdiff(&["-b", "(", "site", "http://a.example/", "http://b.example/"]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("not a valid regular expression"),
        "{stderr}"
    );
}

#[test]
fn a_certificate_that_is_not_valid_stops_the_crawl() {
    let sites = Sites::start(true);

    let output = sites.compare(&[]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{stderr}");
    assert!(stderr.contains("found no page"), "{stderr}");
    assert!(sites.old.requested_paths().is_empty());
    // The client refused the certificate in the TLS handshake.
    assert!(sites.old.connections() > 0);
}

#[test]
fn accept_invalid_certs_crawls_a_site_with_a_self_signed_certificate() {
    let sites = Sites::start(true);

    let output = sites.compare(&["--accept-invalid-certs"]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        paths(&sites.old),
        ["/", "/a/b/c/three.html", "/a/b/two.html", "/a/one.html"],
        "{stderr}"
    );
}

#[test]
fn depth_does_not_stop_the_start_url() {
    let sites = Sites::start(false);
    let (old, new) = (
        sites.old.url_for("/a/b/two.html"),
        sites.new.url_for("/a/b/two.html"),
    );

    let output = webdiff(&["--depth", "1", "site", &old, &new]);

    // The start URL has 3 path segments, and its link has 4.
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(paths(&sites.old), ["/a/b/two.html"], "{stderr}");
}

#[test]
fn the_version_names_the_command() {
    // The package is `webdiff_cli`, but the command is `webdiff` (f0016).
    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .arg("--version")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("webdiff {}\n", env!("CARGO_PKG_VERSION"))
    );
}
