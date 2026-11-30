//! Tests of the link check of `webdiff site` (f0011) against the fixture
//! sites. `fixture-server/sites/README.md` lists the link problems of site-b.

use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::{FixtureServer, Options};

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

/// The old site-a as `http://old.example:PORT/`, the name of the old host in
/// the links of site-b, and site-b over HTTPS, so its `http://` image is
/// mixed content.
struct Sites {
    old: FixtureServer,
    new: FixtureServer,
}

impl Sites {
    fn start() -> Self {
        let new = FixtureServer::start_with(
            "site-b",
            Options {
                tls: true,
                ..Options::default()
            },
        )
        .unwrap();
        Self {
            old: FixtureServer::start("site-a").unwrap(),
            new,
        }
    }

    /// `webdiff site` of the two sites, with `args` after the URLs.
    fn run(&self, args: &[&str]) -> Output {
        let port = self.old.addr().port();
        let resolve = format!("old.example:{port}:127.0.0.1");
        let old = format!("http://old.example:{port}/");
        let new = self.new.url_for("/");
        let mut all = vec![
            "--resolve",
            &resolve,
            "--accept-invalid-certs",
            "site",
            &old,
            &new,
            "--map",
            "/de/produkte/=/de/products/",
        ];
        all.extend_from_slice(args);
        webdiff(&all)
    }

    fn new_url(&self, path: &str) -> String {
        self.new.url_for(path)
    }
}

/// The problems of the JSON report as (result, kind, URL, pages).
fn problems(report: &Value) -> Vec<(String, String, String, Vec<String>)> {
    report["results"]["links"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| {
            let text = |key: &str| problem[key].as_str().unwrap().to_owned();
            let pages = problem["pages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|page| page.as_str().unwrap().to_owned())
                .collect();
            (text("result"), text("kind"), text("url"), pages)
        })
        .collect()
}

#[test]
fn each_result_class_of_site_b_is_reported_with_its_source_page() {
    let sites = Sites::start();

    let output = sites.run(&[
        "--staging-host",
        "staging.new.example",
        "--format",
        "json",
        "--fail-on",
        "links",
    ]);

    // Five problems count for --fail-on links. The redirected link does not.
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["summary"]["links"], 5, "{report}");
    let about = vec![sites.new_url("/about.html")];
    let entry = |result: &str, kind: &str, url: String, pages: Vec<String>| {
        (result.to_owned(), kind.to_owned(), url, pages)
    };
    assert_eq!(
        problems(&report),
        [
            entry(
                "broken",
                "asset",
                sites.new_url("/missing.js"),
                about.clone()
            ),
            entry(
                "broken",
                "link",
                sites.new_url("/news/2023.html"),
                vec![sites.new_url("/news/2024.html")]
            ),
            entry(
                "to_old_host",
                "link",
                "http://old.example/legal.html".to_owned(),
                vec![sites.new_url("/legal.html")]
            ),
            entry(
                "to_staging",
                "link",
                "http://staging.new.example/about.html".to_owned(),
                about.clone()
            ),
            entry(
                "mixed_content",
                "asset",
                "http://cdn.example/logo.png".to_owned(),
                about.clone()
            ),
            entry(
                "redirected",
                "link",
                sites.new_url("/old-contact.html"),
                about
            ),
        ]
    );
    let links = &report["results"]["links"];
    // The assets of site-b: /style.css and /missing.js.
    assert_eq!(links["requested"], 2, "{links}");
    // The index page links to /private/, which robots.txt disallows.
    assert_eq!(links["unchecked"], 1, "{links}");
}

#[test]
fn the_link_check_sends_no_request_to_an_other_host() {
    let sites = Sites::start();

    let output = sites.run(&["--format", "json", "--fail-on", "none"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    // A request to an other host would fail, and give a broken URL there.
    let origin = sites.new_url("/");
    for (result, _, url, _) in problems(&report) {
        assert!(
            result != "broken" || url.starts_with(&origin),
            "{result} {url}"
        );
    }
    // The link check requests only the assets: one HEAD request each.
    let heads: Vec<String> = sites
        .new
        .requests()
        .into_iter()
        .filter(|request| request.method == "HEAD")
        .map(|request| request.path)
        .collect();
    let mut heads = heads;
    heads.sort();
    assert_eq!(heads, ["/missing.js", "/style.css"]);
    // With no --staging-host, no URL is on a staging host.
    assert!(
        !problems(&report)
            .iter()
            .any(|(result, ..)| result == "to_staging")
    );
}

#[test]
fn the_text_report_names_the_page_of_each_result() {
    let sites = Sites::start();

    let output = sites.run(&["--staging-host", "staging.new.example"]);

    let stdout = String::from_utf8_lossy(&output.stdout);
    for line in [
        format!(
            "links    broken asset {} (HTTP 404) on {}",
            sites.new_url("/missing.js"),
            sites.new_url("/about.html")
        ),
        format!(
            "links    to_old_host link http://old.example/legal.html on {}",
            sites.new_url("/legal.html")
        ),
        format!(
            "links    redirected link {} (redirects to {}) on {}",
            sites.new_url("/old-contact.html"),
            sites.new_url("/contact.html"),
            sites.new_url("/about.html")
        ),
    ] {
        assert!(stdout.contains(&format!("{line}\n")), "{line}\n{stdout}");
    }
    assert!(stdout.ends_with(" Links: 5.\n"), "{stdout}");
    // The default --fail-on is missing: the link results do not count.
    assert_eq!(output.status.code(), Some(1));
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("link result"),
        "{output:?}"
    );
}

#[test]
fn the_project_file_gives_the_staging_hosts() {
    let sites = Sites::start();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(
        &file,
        "site:\n  staging_hosts: [staging.new.example]\n  fail_on: [none]\n",
    )
    .unwrap();

    let output = sites.run(&["--format", "json"]);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        !problems(&report)
            .iter()
            .any(|(result, ..)| result == "to_staging")
    );

    let port = sites.old.addr().port();
    let output = webdiff(&[
        "--config",
        file.to_str().unwrap(),
        "--resolve",
        &format!("old.example:{port}:127.0.0.1"),
        "--accept-invalid-certs",
        "site",
        &format!("http://old.example:{port}/"),
        &sites.new_url("/"),
        "--format",
        "json",
    ]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(
        problems(&report)
            .iter()
            .any(|(result, _, url, _)| result == "to_staging"
                && url == "http://staging.new.example/about.html"),
        "{report}"
    );
}

/// A server for the site `name` in `dir`, with the files `files`.
fn temp_site(dir: &std::path::Path, name: &str, files: &[(&str, &str)]) -> FixtureServer {
    for (path, text) in files {
        let file = dir.join(name).join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    let options = Options {
        sites_dir: dir.to_path_buf(),
        ..Options::default()
    };
    FixtureServer::start_with(name, options).unwrap()
}

#[test]
fn a_redirect_off_the_origin_or_out_of_the_guard_gets_no_request() {
    let dir = tempfile::tempdir().unwrap();
    let page = r#"<html><body>
        <img src="/logo.png">
        <embed src="/files/report.pdf">
        <a href="/img/big.jpg"><img src="/img/big.jpg"></a>
        <img srcset="data:image/gif;base64,R0lGOD,lh 1x">
        </body></html>"#;
    let old = temp_site(dir.path(), "old", &[("index.html", page)]);
    let routes = r#"
[[redirect]]
from = "/logo.png"
to = "https://cdn.example/logo.png"
status = 301

[[redirect]]
from = "/files/report.pdf"
to = "/login"
status = 302
"#;
    let new = temp_site(
        dir.path(),
        "new",
        &[("index.html", page), ("_routes.toml", routes)],
    );

    let output = webdiff(&[
        "--include",
        "/blog/",
        "--exclude",
        "/login",
        "site",
        &old.url_for("/"),
        &new.url_for("/"),
        "--format",
        "json",
        "--fail-on",
        "links",
    ]);

    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let entry = |result: &str, kind: &str, url: String| {
        (
            result.to_owned(),
            kind.to_owned(),
            url,
            vec![new.url_for("/")],
        )
    };
    assert_eq!(
        problems(&report),
        [
            // The link to /img/big.jpg is outside --include, but the image
            // is an asset: one result for the URL.
            entry("broken", "asset", new.url_for("/img/big.jpg")),
            // The guard refuses the redirect to /login of --exclude.
            entry("redirected", "asset", new.url_for("/files/report.pdf")),
            // A redirect to an other host gets no request.
            entry("redirected", "asset", new.url_for("/logo.png")),
        ],
        "{report}"
    );
    let details: Vec<&str> = report["results"]["links"]["problems"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|problem| problem["detail"].as_str())
        .collect();
    assert_eq!(
        details,
        [
            new.url_for("/login"),
            "https://cdn.example/logo.png".to_owned()
        ]
    );
    // One broken URL counts one time.
    assert_eq!(report["summary"]["links"], 1);
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    // No request for /login, and none for the pieces of the data URL.
    let paths = new.requested_paths();
    assert!(!paths.iter().any(|path| path == "/login"), "{paths:?}");
    assert!(!paths.iter().any(|path| path.contains("R0lG")), "{paths:?}");
}

#[test]
fn a_staging_host_with_a_scheme_is_an_error_before_the_crawl() {
    let output = webdiff(&[
        "site",
        "http://127.0.0.1:9/",
        "http://127.0.0.1:9/",
        "--staging-host",
        "https://staging.new.example",
    ]);

    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("staging host `https://staging.new.example` is not valid"),
        "{stderr}"
    );
}

#[test]
fn the_external_check_sends_no_request_that_the_guard_refuses() {
    // The three other hosts of site-b resolve to loopback with --resolve, so
    // the test needs no DNS. The guard refuses each one: a host that is not
    // the start host must not resolve to an internal address.
    let sites = Sites::start();
    let port = sites.old.addr().port();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(&file, "site:\n  check_external: true\n").unwrap();
    let config = file.to_str().unwrap();
    let old = format!("http://old.example:{port}/");
    let new = sites.new_url("/");
    let resolve = [
        format!("old.example:{port}:127.0.0.1"),
        "cdn.example:80:127.0.0.1".to_owned(),
        "staging.new.example:80:127.0.0.1".to_owned(),
    ];
    let run = |global: &[&str], site: &[&str]| {
        let mut args: Vec<&str> = Vec::new();
        for entry in &resolve {
            args.extend(["--resolve", entry]);
        }
        args.extend(global);
        args.extend(["--accept-invalid-certs", "site", &old, &new]);
        args.extend(["--format", "json", "--fail-on", "none"]);
        args.extend(site);
        webdiff(&args)
    };

    for output in [
        run(&[], &["--check-external"]),
        // The project file gives the same setting as --check-external.
        run(&["--config", config], &[]),
    ] {
        assert_eq!(output.status.code(), Some(0), "{output:?}");
        let report: Value = serde_json::from_slice(&output.stdout).unwrap();
        let links = &report["results"]["links"];
        // /private/ of the new site, and the three URLs on other hosts.
        assert_eq!(links["unchecked"], 1, "{links}");
        assert_eq!(links["external_unchecked"], 3, "{links}");
        // The resolver refused each request, so none left the machine.
        assert_eq!(links["external"], 0, "{links}");
        assert!(
            !problems(&report)
                .iter()
                .any(|(result, _, url, _)| result == "broken" && !url.starts_with(&new)),
            "{links}"
        );
    }
    // Without the external check, the URLs on other hosts are not counted.
    let report: Value = serde_json::from_slice(&run(&[], &[]).stdout).unwrap();
    assert_eq!(report["results"]["links"]["external_unchecked"], 0);

    // The text report names the URLs on other hosts with no status.
    let mut args: Vec<&str> = Vec::new();
    for entry in &resolve {
        args.extend(["--resolve", entry]);
    }
    args.extend([
        "--accept-invalid-certs",
        "site",
        &old,
        &new,
        "--check-external",
    ]);
    let stdout = String::from_utf8_lossy(&webdiff(&args).stdout).into_owned();
    assert!(
        stdout.contains("It has no status for 3 URLs on other hosts."),
        "{stdout}"
    );
}
