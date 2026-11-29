//! The SEO metadata of the matched pages of `webdiff site` (f0009), on the
//! fixture sites. `fixture-server/sites/README.md` lists each known
//! difference.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::{FixtureServer, Options};

/// `webdiff site` of site-a and site-b, with the rule of the moved path.
fn site(extra: &[&str]) -> (Output, FixtureServer, FixtureServer) {
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args([
            "site",
            &format!("{}/", old.url()),
            &format!("{}/", new.url()),
        ])
        .args(["--map", "/de/produkte/=/de/products/"])
        .args(extra)
        .output()
        .unwrap();
    (output, old, new)
}

/// `url` with the origins of the two servers replaced by `old:` and `new:`.
fn short(url: &str, old: &FixtureServer, new: &FixtureServer) -> String {
    url.replace(&old.url(), "old:").replace(&new.url(), "new:")
}

#[test]
fn each_known_difference_of_the_metadata_is_reported_and_no_other() {
    let (output, old, new) = site(&["--format", "json", "--fail-on", "none"]);
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    let seo = &report["results"]["seo"];

    let mut differences: Vec<String> = Vec::new();
    for (field, entries) in seo.as_object().unwrap() {
        if field == "checks" {
            continue;
        }
        for entry in entries.as_array().unwrap() {
            differences.push(format!(
                "{field} {} {} -> {}",
                entry["change"].as_str().unwrap(),
                short(entry["old"].as_str().unwrap(), &old, &new),
                short(entry["new"].as_str().unwrap(), &old, &new),
            ));
        }
    }
    differences.sort();
    assert_eq!(
        differences,
        [
            "canonical changed old:/legal.html -> new:/legal.html",
            "description changed old:/about.html -> new:/about.html",
            "description missing_on_new old:/contact.html -> new:/contact.html",
            "json_ld missing_on_new old:/ -> new:/",
            "robots new_on_new old:/faq.html -> new:/faq.html",
            "title changed old:/about.html -> new:/about.html",
        ]
    );
    // One list for each field, also an empty one.
    for field in [
        "title",
        "description",
        "robots",
        "canonical",
        "hreflang",
        "h1",
        "og_title",
        "og_description",
        "og_image",
        "json_ld",
    ] {
        assert!(seo[field].is_array(), "{field}");
    }

    let mut checks: Vec<String> = seo["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| {
            let pages: Vec<String> = check["pages"]
                .as_array()
                .unwrap()
                .iter()
                .map(|page| short(page.as_str().unwrap(), &old, &new))
                .collect();
            format!(
                "{} {} {}",
                check["check"].as_str().unwrap(),
                pages.join(" "),
                short(check["detail"].as_str().unwrap(), &old, &new)
            )
        })
        .collect();
    checks.sort();
    assert_eq!(
        checks,
        [
            // The canonical link to an other host is an error of the new site.
            "canonical_other_host new:/legal.html http://old.example/legal.html",
            "duplicate_title new:/ new:/blog/ Example Shop",
            "noindex new:/faq.html noindex",
            // f0023: the sitemaps.
            "sitemap_broken new:/news/2023.html HTTP 404",
            "sitemap_missing new:/team.html old:/team.html",
        ]
    );
    assert_eq!(report["summary"]["seo"], 11);
}

#[test]
fn fail_on_seo_gives_exit_status_1() {
    let (output, ..) = site(&["--fail-on", "seo"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("11 SEO results"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    // The default --fail-on is missing: the SEO results do not count.
    let (output, ..) = site(&["--fail-on", "new"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("SEO"));
}

#[test]
fn the_text_output_lists_the_seo_results() {
    let (output, old, new) = site(&["--fail-on", "none"]);
    let stdout = short(&String::from_utf8_lossy(&output.stdout), &old, &new);

    assert!(
        stdout.contains("seo      old:/about.html -> new:/about.html: title changed from \"About us\" to \"About Example Shop\""),
        "{stdout}"
    );
    assert!(
        stdout.contains("seo      new:/legal.html: the canonical link points to an other host: http://old.example/legal.html"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Matched: 7. Missing: 1. New: 1. SEO: 11."),
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "seo      new:/team.html: the new sitemap does not list this page of old:/team.html of the old sitemap"
        ),
        "{stdout}"
    );
}

/// A server for the site `name` in `dir`, with the files `files`.
fn temp_site(dir: &Path, name: &str, files: &[(&str, &[u8])]) -> FixtureServer {
    for (path, bytes) in files {
        let file = dir.join(name).join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, bytes).unwrap();
    }
    let options = Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with(name, options).unwrap()
}

/// The JSON report of `webdiff site` of `old` and `new`.
fn report(old: &FixtureServer, new: &FixtureServer, extra: &[&str]) -> Value {
    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args([
            "--ignore-robots",
            "site",
            &format!("{}/", old.url()),
            &format!("{}/", new.url()),
        ])
        .args(["--format", "json", "--fail-on", "none"])
        .args(extra)
        .output()
        .unwrap();
    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_new_page_of_two_old_pages_gets_its_checks_one_time() {
    // Two old pages map to the one new page /c.html.
    let dir = tempfile::tempdir().unwrap();
    let old = temp_site(
        dir.path(),
        "old",
        &[
            (
                "index.html",
                br#"<a href="/a.html">a</a> <a href="/b.html">b</a>"#,
            ),
            ("a.html", b"<title>A</title>"),
            ("b.html", b"<title>B</title>"),
        ],
    );
    let new = temp_site(
        dir.path(),
        "new",
        &[
            ("index.html", br#"<a href="/c.html">c</a>"#),
            ("c.html", br#"<title>C</title><meta name="robots" content="noindex"><link rel="canonical" href="https://other.example/c.html">"#),
        ],
    );

    let report = report(
        &old,
        &new,
        &["--map", "/a.html=/c.html", "--map", "/b.html=/c.html"],
    );

    let checks: Vec<&str> = report["results"]["seo"]["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| check["check"].as_str().unwrap())
        .collect();
    assert_eq!(checks, ["canonical_other_host", "noindex"], "{report}");
}

#[test]
fn a_page_with_two_forms_of_its_url_is_one_page_for_a_duplicate_title() {
    let dir = tempfile::tempdir().unwrap();
    let old = temp_site(dir.path(), "old", &[("index.html", b"<title>Home</title>")]);
    let new = temp_site(
        dir.path(),
        "new",
        &[
            (
                "index.html",
                br#"<title>Home</title><a href="/blog">a</a> <a href="/blog/">b</a>"#,
            ),
            ("blog/index.html", b"<title>Blog</title>"),
        ],
    );

    let report = report(&old, &new, &[]);

    assert_eq!(
        report["results"]["seo"]["checks"],
        serde_json::json!([]),
        "{report}"
    );
}

#[test]
fn a_page_in_an_other_charset_gives_the_same_text() {
    // The old page is ISO-8859-1, the new page UTF-8, with the same title.
    let dir = tempfile::tempdir().unwrap();
    let old = temp_site(
        dir.path(),
        "old",
        &[(
            "index.html",
            b"<meta charset=\"iso-8859-1\"><title>Gr\xf6\xdfe &amp; Caf&eacute;</title>",
        )],
    );
    let new = temp_site(
        dir.path(),
        "new",
        &[(
            "index.html",
            "<meta charset=\"utf-8\"><title>Größe &amp; Café</title>".as_bytes(),
        )],
    );

    let report = report(&old, &new, &[]);

    assert_eq!(
        report["results"]["seo"]["title"],
        serde_json::json!([]),
        "{report}"
    );
}

#[test]
fn a_disallow_of_each_path_on_the_new_site_only_is_reported() {
    // f0023: the new site keeps the robots.txt of a staging site.
    let dir = tempfile::tempdir().unwrap();
    let old = temp_site(
        dir.path(),
        "old",
        &[
            ("index.html", br#"<a href="/a.html">a</a>"#),
            ("a.html", b"<title>A</title>"),
            ("robots.txt", b"User-agent: *\nDisallow: /private/\n"),
        ],
    );
    let new = temp_site(
        dir.path(),
        "new",
        &[
            ("index.html", br#"<a href="/a.html">a</a>"#),
            ("a.html", b"<title>A</title>"),
            ("robots.txt", b"User-agent: *\nDisallow: /\n"),
        ],
    );

    let report = report(&old, &new, &[]);

    let checks = report["results"]["seo"]["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 1, "{report}");
    assert_eq!(checks[0]["check"], "robots_disallow");
    assert_eq!(checks[0]["detail"], "Disallow: /");
    let pages: Vec<String> = checks[0]["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|page| short(page.as_str().unwrap(), &old, &new))
        .collect();
    assert_eq!(pages, ["new:/", "new:/a.html"]);
}

#[test]
fn a_disallow_of_some_pages_names_only_the_pages_that_the_old_site_allows() {
    let dir = tempfile::tempdir().unwrap();
    let links = br#"<a href="/a.html">a</a> <a href="/b.html">b</a> <a href="/c.html">c</a>"#;
    let old = temp_site(
        dir.path(),
        "old",
        &[
            ("index.html", links),
            ("a.html", b"<title>A</title>"),
            ("b.html", b"<title>B</title>"),
            ("c.html", b"<title>C</title>"),
            ("robots.txt", b"User-agent: *\nDisallow: /b.html\n"),
        ],
    );
    let new = temp_site(
        dir.path(),
        "new",
        &[
            ("index.html", links),
            ("a.html", b"<title>A</title>"),
            ("b.html", b"<title>B</title>"),
            ("c.html", b"<title>C</title>"),
            (
                "robots.txt",
                b"User-agent: *\nDisallow: /a.html\nDisallow: /b.html\n",
            ),
        ],
    );

    let report = report(&old, &new, &[]);

    let checks = report["results"]["seo"]["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 1, "{report}");
    assert_eq!(checks[0]["detail"], "Disallow: /a.html");
    assert_eq!(checks[0]["pages"].as_array().unwrap().len(), 1);
    assert!(checks[0]["pages"][0].as_str().unwrap().ends_with("/a.html"));
}

#[test]
fn a_new_site_with_no_sitemap_is_one_result() {
    let dir = tempfile::tempdir().unwrap();
    let old = temp_site(
        dir.path(),
        "old",
        &[
            ("index.html", b"<title>Home</title>"),
            (
                "sitemap.xml",
                b"<urlset><url><loc>{{origin}}/</loc></url></urlset>",
            ),
        ],
    );
    let new = temp_site(dir.path(), "new", &[("index.html", b"<title>Home</title>")]);

    let report = report(&old, &new, &[]);

    let checks = report["results"]["seo"]["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 1, "{report}");
    assert_eq!(checks[0]["check"], "no_sitemap");
    assert_eq!(checks[0]["detail"], "HTTP 404");
}

#[test]
fn a_sitemap_of_an_other_host_gives_no_comparison() {
    // A staging site whose CMS writes the URLs of the production host.
    let dir = tempfile::tempdir().unwrap();
    let old = temp_site(
        dir.path(),
        "old",
        &[
            ("index.html", br#"<a href="/a.html">a</a>"#),
            ("a.html", b"<title>A</title>"),
            (
                "sitemap.xml",
                b"<urlset><url><loc>{{origin}}/a.html</loc></url></urlset>",
            ),
        ],
    );
    let new = temp_site(
        dir.path(),
        "new",
        &[
            ("index.html", br#"<a href="/a.html">a</a>"#),
            ("a.html", b"<title>A</title>"),
            (
                "sitemap.xml",
                b"<urlset><url><loc>https://www.new.example/a.html</loc></url></urlset>",
            ),
        ],
    );

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args([
            "--ignore-robots",
            "site",
            &format!("{}/", old.url()),
            &format!("{}/", new.url()),
        ])
        .args(["--format", "json", "--fail-on", "none"])
        .output()
        .unwrap();

    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        report["results"]["seo"]["checks"],
        serde_json::json!([]),
        "{report}"
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("lists no URL on that origin"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn an_old_sitemap_url_with_an_error_status_does_not_count() {
    // The old sitemap still lists a page that gives 404 on the old site, and
    // it lists /a.html two times.
    let dir = tempfile::tempdir().unwrap();
    let old = temp_site(
        dir.path(),
        "old",
        &[
            ("index.html", br#"<a href="/gone.html">gone</a> <a href="/a.html">a</a>"#),
            ("a.html", b"<title>A</title>"),
            (
                "sitemap.xml",
                b"<urlset><url><loc>{{origin}}/gone.html</loc></url><url><loc>{{origin}}/a.html</loc></url><url><loc>{{origin}}/a.html</loc></url></urlset>",
            ),
        ],
    );
    let new = temp_site(
        dir.path(),
        "new",
        &[
            ("index.html", br#"<a href="/a.html">a</a>"#),
            ("a.html", b"<title>A</title>"),
            (
                "sitemap.xml",
                b"<urlset><url><loc>{{origin}}/</loc></url></urlset>",
            ),
        ],
    );

    let report = report(&old, &new, &[]);

    // Only /a.html is missing, one time. /gone.html gives 404 on the old site.
    let checks = report["results"]["seo"]["checks"].as_array().unwrap();
    assert_eq!(checks.len(), 1, "{report}");
    assert_eq!(checks[0]["check"], "sitemap_missing");
    assert!(checks[0]["pages"][0].as_str().unwrap().ends_with("/a.html"));
}
