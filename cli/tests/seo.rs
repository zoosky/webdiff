//! The SEO metadata of the matched pages of `webdiff site` (f0009), on the
//! fixture sites. `fixture-server/sites/README.md` lists each known
//! difference.

use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::FixtureServer;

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
                check["detail"].as_str().unwrap()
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
        ]
    );
    assert_eq!(report["summary"]["seo"], 9);
}

#[test]
fn fail_on_seo_gives_exit_status_1() {
    let (output, ..) = site(&["--fail-on", "seo"]);
    assert_eq!(output.status.code(), Some(1));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("9 SEO results"),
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
        stdout.contains("Matched: 7. Missing: 1. New: 1. SEO: 9."),
        "{stdout}"
    );
}
