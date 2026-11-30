//! Tests of the marks of `robots.txt` in the report of `webdiff site`
//! (f0022): a site pair with different `robots.txt` files.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::{FixtureServer, Options};

/// The pages of each site: the index page links to each other page.
const PAGES: [&str; 3] = ["a.html", "b.html", "c.html"];

/// A site `name` in `dir` whose `robots.txt` disallows `disallow`.
fn site(dir: &Path, name: &str, disallow: &str) -> FixtureServer {
    let root = dir.join(name);
    std::fs::create_dir_all(&root).unwrap();
    let links: String = PAGES
        .iter()
        .map(|page| format!(r#"<a href="/{page}">{page}</a> "#))
        .collect();
    std::fs::write(
        root.join("index.html"),
        format!("<html><body>{links}</body></html>"),
    )
    .unwrap();
    for page in PAGES {
        std::fs::write(root.join(page), format!("<html><body>{page}</body></html>")).unwrap();
    }
    std::fs::write(
        root.join("robots.txt"),
        format!("User-agent: *\nDisallow: {disallow}\n"),
    )
    .unwrap();
    let options = Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with(name, options).unwrap()
}

/// The old site disallows `/b.html`, and the new site disallows `/a.html`.
fn sites(dir: &Path) -> (FixtureServer, FixtureServer) {
    (site(dir, "old", "/b.html"), site(dir, "new", "/a.html"))
}

fn webdiff(old: &FixtureServer, new: &FixtureServer, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site", &old.url_for("/"), &new.url_for("/")])
        .args(args)
        .output()
        .expect("run webdiff")
}

#[test]
fn the_text_report_names_robots_txt_for_each_concerned_page() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = sites(dir.path());

    let output = webdiff(&old, &new, &[]);

    // The missing page still counts for --fail-on missing.
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains(&format!(
            "missing  {} -> {} (robots.txt of the new site disallows it)\n",
            old.url_for("/a.html"),
            new.url_for("/a.html")
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "new      {} (robots.txt of the old site disallows {})\n",
            new.url_for("/b.html"),
            old.url_for("/b.html")
        )),
        "{stdout}"
    );
    assert!(
        stdout.contains("Matched: 2. Missing: 1. New: 1."),
        "{stdout}"
    );
}

#[test]
fn the_json_report_has_the_marks_and_the_count_of_each_site() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = sites(dir.path());

    let output = webdiff(&old, &new, &["--format", "json", "--fail-on", "none"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["sites"]["old"]["robots_disallowed"], 1);
    assert_eq!(report["sites"]["new"]["robots_disallowed"], 1);
    let missing = &report["results"]["missing"];
    assert_eq!(missing.as_array().unwrap().len(), 1, "{missing}");
    assert_eq!(missing[0]["expected"], new.url_for("/a.html"));
    assert_eq!(missing[0]["robots_disallowed"], true);
    let added = &report["results"]["new"];
    assert_eq!(added.as_array().unwrap().len(), 1, "{added}");
    assert_eq!(added[0]["url"], new.url_for("/b.html"));
    assert_eq!(added[0]["robots_disallowed"], true);
    assert_eq!(added[0]["old"], old.url_for("/b.html"));
}

#[test]
fn the_html_report_names_robots_txt_for_each_concerned_page() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = sites(dir.path());

    let output = webdiff(&old, &new, &["--format", "html", "--fail-on", "none"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let html = String::from_utf8_lossy(&output.stdout);
    assert!(
        html.contains("robots.txt of the new site disallows it</td>"),
        "{html}"
    );
    assert!(
        html.contains(&format!(
            " (robots.txt of the old site disallows {})</td>",
            // The HTML escapes the slashes of a URL.
            old.url_for("/b.html").replace('/', "&#x2f;")
        )),
        "{html}"
    );
    assert!(
        html.contains("robots.txt of the old site disallowed 1\nlink that the crawl found, so the crawl did not follow\nit."),
        "{html}"
    );
}

#[test]
fn a_crawl_that_ignores_robots_txt_marks_no_page() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = sites(dir.path());

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args([
            "--ignore-robots",
            "site",
            &old.url_for("/"),
            &new.url_for("/"),
        ])
        .args(["--format", "json"])
        .output()
        .unwrap();

    // Both crawls request each page, so each page matches.
    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["sites"]["old"]["robots_disallowed"], 0);
    assert_eq!(report["sites"]["new"]["robots_disallowed"], 0);
    assert_eq!(report["summary"]["missing"], 0);
    assert_eq!(report["summary"]["new"], 0);
}

#[test]
fn each_page_below_a_disallowed_directory_gets_a_mark() {
    // The pages below /de/ link only to each other. The new site disallows
    // /de/, so its crawl finds only the link to /de/.
    let dir = tempfile::tempdir().unwrap();
    let write = |name: &str, path: &str, body: &str| {
        let file = dir.path().join(name).join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, body).unwrap();
    };
    for (name, robots) in [("old", ""), ("new", "Disallow: /de/\n")] {
        write(name, "index.html", r#"<a href="/de/">de</a>"#);
        write(name, "de/index.html", r#"<a href="/de/a.html">a</a>"#);
        write(name, "de/a.html", r#"<a href="/de/b.html">b</a>"#);
        write(name, "de/b.html", "b");
        write(name, "robots.txt", &format!("User-agent: *\n{robots}"));
    }
    let start = |name: &str| {
        let options = Options {
            sites_dir: dir.path().to_path_buf(),
            ..Default::default()
        };
        FixtureServer::start_with(name, options).unwrap()
    };
    let (old, new) = (start("old"), start("new"));

    let output = webdiff(&old, &new, &["--format", "json", "--fail-on", "none"]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    // The crawl found one disallowed link.
    assert_eq!(report["sites"]["new"]["robots_disallowed"], 1);
    let missing = report["results"]["missing"].as_array().unwrap();
    let marked: Vec<&str> = missing
        .iter()
        .filter(|entry| entry["robots_disallowed"] == true)
        .map(|entry| entry["expected"].as_str().unwrap())
        .collect();
    assert_eq!(
        marked,
        [
            new.url_for("/de/"),
            new.url_for("/de/a.html"),
            new.url_for("/de/b.html")
        ],
        "{missing:?}"
    );
}
