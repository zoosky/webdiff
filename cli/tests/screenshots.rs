//! Tests of `--screenshots` (f0012) against the fixture sites. A test that
//! needs Chrome prints that it skips on a machine with no Chrome. In CI (the
//! variable `CI` is set), a missing Chrome is a failure.

use std::path::Path;
use std::process::{Command, Output};

use webdiff_fixture_server::FixtureServer;

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// `webdiff snapshot URL --output DIR --screenshots` with `extra`, or
/// `None` with a message when Chrome does not start on a machine that is
/// not CI. CI starts Chrome with no sandbox, because a runner can have no
/// user namespaces.
fn snapshot(url: &str, dir: &Path, extra: &[&str]) -> Option<Output> {
    let ci = std::env::var_os("CI").is_some();
    let dir = dir.to_str().unwrap();
    let mut args = vec!["snapshot", url, "--output", dir, "--screenshots"];
    if ci {
        args.push("--no-chrome-sandbox");
    }
    args.extend(extra);
    let output = webdiff(&args);
    if !ci && stderr(&output).contains("Chrome cannot start") {
        eprintln!("no Chrome, so the test does not run: {}", stderr(&output));
        return None;
    }
    Some(output)
}

/// The names of the files in `dir/screenshots`, sorted.
fn files(dir: &Path) -> Vec<String> {
    let mut files: Vec<String> = std::fs::read_dir(dir.join("screenshots"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    files
}

#[test]
fn a_flag_of_the_screenshots_needs_screenshots() {
    let output = webdiff(&[
        "snapshot",
        "http://127.0.0.1:9/",
        "--output",
        "unused",
        "--widths",
        "375",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--screenshots"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_missing_chrome_stops_the_snapshot_before_the_crawl() {
    let server = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snapshot");

    let output = webdiff(&[
        "snapshot",
        &server.url(),
        "--output",
        out.to_str().unwrap(),
        "--screenshots",
        "--chrome",
        "/no/chrome",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Chrome cannot start"),
        "{}",
        stderr(&output)
    );
    assert!(
        server.requested_paths().is_empty(),
        "{:?}",
        server.requested_paths()
    );
    assert!(!out.exists());
}

#[test]
fn a_snapshot_keeps_the_screenshots_of_the_first_pages() {
    let server = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snapshot");
    let Some(output) = snapshot(
        &server.url(),
        &out,
        &["--widths", "375,768", "--screenshot-limit", "2"],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("webdiff: it has 4 of 4 screenshots."),
        "{}",
        stderr(&output)
    );
    let files = files(&out);
    assert_eq!(files.len(), 4, "{files:?}");
    assert!(
        files
            .iter()
            .all(|file| file.ends_with("_375.png") || file.ends_with("_768.png"))
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&std::fs::read(out.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        manifest["screenshots"]["widths"],
        serde_json::json!([375, 768])
    );
    assert_eq!(
        manifest["screenshots"]["shots"].as_array().unwrap().len(),
        4
    );
}

#[test]
fn the_screenshots_of_a_staging_site_get_its_basic_auth() {
    // Basic Auth protects each path of the staging site. Chrome gets the
    // credentials of the URL as an Authorization header.
    let server = FixtureServer::start("staging").unwrap();
    let url = server.url().replace("http://", "http://review:fixture@");
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snapshot");
    let Some(output) = snapshot(&url, &out, &["--widths", "375", "--screenshot-limit", "1"]) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("webdiff: it has 1 of 1 screenshots."),
        "{}",
        stderr(&output)
    );
    // The manifest keeps no credentials.
    let manifest = std::fs::read_to_string(out.join("manifest.json")).unwrap();
    assert!(!manifest.contains("fixture@"), "{manifest}");
}

#[test]
fn a_width_that_comes_again_counts_once() {
    let server = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("snapshot");
    let Some(output) = snapshot(
        &server.url(),
        &out,
        &["--widths", "375,375", "--screenshot-limit", "1"],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("webdiff: it has 1 of 1 screenshots."),
        "{}",
        stderr(&output)
    );
    assert_eq!(files(&out).len(), 1);
}

/// A fixture site in `dir/name` with three pages: `/`, `/a.html`, and
/// `/b.html`, with the box of `b.html` in `color`.
fn three_pages(dir: &Path, name: &str, color: &str) -> FixtureServer {
    let root = dir.join(name);
    std::fs::create_dir_all(&root).unwrap();
    let page = |color: &str| {
        format!(
            "<!doctype html><html><body style=\"margin: 0\"><div style=\"position: absolute; \
             left: 10px; top: 10px; width: 40px; height: 40px; background: {color}\"></div></body></html>"
        )
    };
    std::fs::write(
        root.join("index.html"),
        "<!doctype html><html><body><a href=\"/a.html\">a</a> <a href=\"/b.html\">b</a></body></html>",
    )
    .unwrap();
    std::fs::write(root.join("a.html"), page("#2563eb")).unwrap();
    std::fs::write(root.join("b.html"), page(color)).unwrap();
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with(name, options).unwrap()
}

#[test]
fn the_visual_check_of_the_site_command_checks_its_flags_before_the_crawl() {
    // Two live sites need no snapshot (f0026). Chrome starts before the
    // crawl, so a missing Chrome stops the check with no request.
    let server = FixtureServer::start("site-a").unwrap();
    let output = webdiff(&[
        "site",
        &server.url(),
        &server.url(),
        "--screenshots",
        "--chrome",
        "/no/chrome",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Chrome cannot start"),
        "{}",
        stderr(&output)
    );
    assert!(
        server.requested_paths().is_empty(),
        "{:?}",
        server.requested_paths()
    );

    let output = webdiff(&[
        "site",
        "http://127.0.0.1:9/",
        "http://127.0.0.1:9/",
        "--screenshots",
        "--visual-threshold",
        "200",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("not from 0 to 100"),
        "{}",
        stderr(&output)
    );

    // `--fail-on visual` with no check could never fail.
    let output = webdiff(&[
        "site",
        "http://127.0.0.1:9/",
        "http://127.0.0.1:9/",
        "--fail-on",
        "missing,visual",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--fail-on visual needs the visual check"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_site_command_writes_the_images_of_a_visual_change() {
    let dir = tempfile::tempdir().unwrap();
    let before = three_pages(dir.path(), "before", "#16a34a");
    let after = three_pages(dir.path(), "after", "#dc2626");
    let snapshot_dir = dir.path().join("snapshot");
    let Some(output) = snapshot(&before.url(), &snapshot_dir, &["--widths", "375"]) else {
        return;
    };
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));

    let reports = dir.path().join("reports");
    std::fs::create_dir_all(&reports).unwrap();
    let images = dir.path().join("visual");
    let old = format!("snapshot:{}", snapshot_dir.display());
    let new = after.url();
    let report = reports.join("report.html");
    let mut args = vec![
        "site",
        &old,
        &new,
        "--screenshots",
        "--visual-diff",
        images.to_str().unwrap(),
        "--format",
        "html",
        "--output",
        report.to_str().unwrap(),
        "--fail-on",
        "visual",
    ];
    if std::env::var_os("CI").is_some() {
        args.push("--no-chrome-sandbox");
    }
    let output = webdiff(&args);

    // The box of b.html changed, so the comparison fails.
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("has the images of 1 visually changed page pair."),
        "{}",
        stderr(&output)
    );
    let mut files: Vec<String> = std::fs::read_dir(&images)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files.len(), 3, "{files:?}");
    assert!(
        files[0].starts_with("b-html_") && files[0].ends_with("_375-diff.png"),
        "{files:?}"
    );
    let html = std::fs::read_to_string(&report).unwrap();
    // MiniJinja escapes each `/` of a value.
    let link = format!("href=\"..&#x2f;visual&#x2f;{}\"", files[0]);
    assert!(html.contains(&link), "{link} not in the report");
    assert!(html.contains("Visual changes"));
}

/// `webdiff page OLD NEW --screenshots --widths 375` with `extra`, or `None`
/// with a message when Chrome does not start on a machine that is not CI.
fn page(old: &str, new: &str, extra: &[&str]) -> Option<Output> {
    let ci = std::env::var_os("CI").is_some();
    let mut args = vec!["page", old, new, "--screenshots", "--widths", "375"];
    if ci {
        args.push("--no-chrome-sandbox");
    }
    args.extend(extra);
    let output = webdiff(&args);
    if !ci && stderr(&output).contains("Chrome cannot start") {
        eprintln!("no Chrome, so the test does not run: {}", stderr(&output));
        return None;
    }
    Some(output)
}

#[test]
fn the_page_command_reports_a_visual_change_and_writes_its_images() {
    let dir = tempfile::tempdir().unwrap();
    let old = three_pages(dir.path(), "page-old", "#16a34a");
    let new = three_pages(dir.path(), "page-new", "#dc2626");
    let (report, images) = (dir.path().join("page.html"), dir.path().join("visual"));

    // Only the square of b.html changed its color.
    let Some(output) = page(
        &old.url_for("/b.html"),
        &new.url_for("/b.html"),
        &[
            "--format",
            "html",
            "--output",
            report.to_str().unwrap(),
            "--visual-diff",
            images.to_str().unwrap(),
        ],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let html = std::fs::read_to_string(&report).unwrap();
    assert!(
        html.contains("<h2 id=\"screenshots-title\">Screenshots</h2>"),
        "{html}"
    );
    // The name has the path of the old page and a hash of both URLs.
    let mut names: Vec<String> = std::fs::read_dir(&images)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names.len(), 3, "{names:?}");
    assert!(
        names[0].starts_with("b-html_") && names[0].ends_with("_375-diff.png"),
        "{names:?}"
    );
    // The HTML escape gives `/` as `&#x2f;`, and a browser reads it as `/`.
    assert!(
        html.contains(&format!("href=\"visual&#x2f;{}\"", names[0])),
        "{html}"
    );

    // The JSON report has one difference for the width, also when it comes
    // two times in --widths.
    let Some(output) = page(
        &old.url_for("/b.html"),
        &new.url_for("/b.html"),
        &["--format", "json", "--widths", "375"],
    ) else {
        return;
    };
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let visual: Vec<_> = json["differences"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|entry| entry["kind"] == "visual")
        .collect();
    assert_eq!(visual.len(), 1, "{json}");
    assert_eq!(visual[0]["width"], 375);
    assert_eq!(json["visual"]["pairs"].as_array().unwrap().len(), 1);
    assert_eq!(json["visual"]["pairs"][0]["changed"], true);
}

#[test]
fn two_pages_that_look_the_same_have_no_visual_difference() {
    let dir = tempfile::tempdir().unwrap();
    let old = three_pages(dir.path(), "same-old", "#16a34a");
    let new = three_pages(dir.path(), "same-new", "#dc2626");

    // a.html is the same on both sites.
    let Some(output) = page(
        &old.url_for("/a.html"),
        &new.url_for("/a.html"),
        &["--format", "json"],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["differences"], serde_json::json!([]));
    assert_eq!(json["visual"]["pairs"][0]["changed"], false);
    assert_eq!(json["visual"]["pairs"][0]["percent"], 0.0);
}

#[test]
fn a_flag_of_the_page_screenshots_needs_screenshots() {
    let output = webdiff(&[
        "page",
        "http://127.0.0.1:9/a",
        "http://127.0.0.1:9/b",
        "--widths",
        "375",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--screenshots"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_missing_chrome_stops_the_page_command() {
    let server = FixtureServer::start("site-a").unwrap();
    let url = server.url_for("/about.html");

    let output = webdiff(&[
        "page",
        &url,
        &url,
        "--screenshots",
        "--chrome",
        "/no/chrome",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    assert!(
        stderr(&output).contains("Chrome cannot start"),
        "{}",
        stderr(&output)
    );
}

/// `webdiff site OLD NEW --screenshots --format json` with `extra`, or
/// `None` with a message when Chrome does not start on a machine that is
/// not CI.
fn live_site(old: &str, new: &str, extra: &[&str]) -> Option<Output> {
    live_site_with(&[], old, new, extra)
}

/// [`live_site`] with the global options `global` before `site`, for
/// example `--header`.
fn live_site_with(global: &[&str], old: &str, new: &str, extra: &[&str]) -> Option<Output> {
    let ci = std::env::var_os("CI").is_some();
    let mut args = global.to_vec();
    args.extend(["site", old, new, "--screenshots", "--format", "json"]);
    if ci {
        args.push("--no-chrome-sandbox");
    }
    args.extend(extra);
    let output = webdiff(&args);
    if !ci && stderr(&output).contains("Chrome cannot start") {
        eprintln!("no Chrome, so the test does not run: {}", stderr(&output));
        return None;
    }
    Some(output)
}

#[test]
fn the_site_command_compares_the_screenshots_of_two_live_sites() {
    let dir = tempfile::tempdir().unwrap();
    let old = three_pages(dir.path(), "live-old", "#16a34a");
    let new = three_pages(dir.path(), "live-new", "#dc2626");

    // No snapshot: both sites are live (f0026).
    let Some(output) = live_site(
        &old.url(),
        &new.url(),
        &["--widths", "375", "--fail-on", "visual"],
    ) else {
        return;
    };

    // Only the square of b.html changed its color.
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let pairs = json["results"]["visual"]["pairs"].as_array().unwrap();
    assert_eq!(pairs.len(), 3, "{json}");
    let changed: Vec<&str> = pairs
        .iter()
        .filter(|pair| pair["changed"] == true)
        .map(|pair| pair["old"].as_str().unwrap())
        .collect();
    assert_eq!(changed, [old.url_for("/b.html")], "{json}");
    assert!(pairs.iter().all(|pair| pair["width"] == 375));
    // Chrome of each site requested b.html, not only the crawl.
    for server in [&old, &new] {
        assert!(server.requests().iter().any(|request| {
            request.path == "/b.html"
                && request
                    .header("user-agent")
                    .is_some_and(|agent| agent.contains("Chrome"))
        }));
    }
}

#[test]
fn the_screenshot_limit_of_two_live_sites_takes_the_first_pairs() {
    let dir = tempfile::tempdir().unwrap();
    let old = three_pages(dir.path(), "limit-old", "#16a34a");
    let new = three_pages(dir.path(), "limit-new", "#dc2626");

    let Some(output) = live_site(
        &old.url(),
        &new.url(),
        &["--widths", "375", "--screenshot-limit", "1"],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let pairs = json["results"]["visual"]["pairs"].as_array().unwrap();
    // The pairs are sorted by the old URL, so the first is /, then a.html.
    assert_eq!(pairs.len(), 1, "{json}");
    assert_eq!(pairs[0]["old"], old.url_for("/"), "{json}");
}

#[test]
fn each_live_site_gets_its_own_access_in_chrome() {
    let dir = tempfile::tempdir().unwrap();
    let old = three_pages(dir.path(), "access-old", "#16a34a");
    let new = three_pages(dir.path(), "access-new", "#16a34a");

    // Each site gets its own header, also in its Chrome.
    let Some(output) = live_site_with(
        &["--old-header", "X-Site: old", "--header", "X-Site: new"],
        &old.url(),
        &new.url(),
        &["--widths", "375"],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    for (server, value) in [(&old, "old"), (&new, "new")] {
        let requests = server.requests();
        assert!(
            requests
                .iter()
                .all(|request| request.header("x-site") == Some(value)),
            "{value}: {:?}",
            requests
                .iter()
                .map(|request| (
                    request.path.clone(),
                    request.header("x-site").map(str::to_owned)
                ))
                .collect::<Vec<_>>()
        );
        // Chrome sent requests too, not only the crawl.
        assert!(
            requests.iter().any(|request| request
                .header("user-agent")
                .is_some_and(|agent| agent.contains("Chrome"))),
            "{value}"
        );
    }
}

#[test]
fn each_live_site_gets_its_own_basic_auth_in_chrome() {
    // Basic Auth protects each path of the staging site. Each Chrome gets
    // the credentials of the URL of its site.
    let (old, new) = (
        FixtureServer::start("staging").unwrap(),
        FixtureServer::start("staging").unwrap(),
    );
    let auth = |server: &FixtureServer| server.url().replace("http://", "http://review:fixture@");

    let Some(output) = live_site(
        &auth(&old),
        &auth(&new),
        &["--widths", "375", "--screenshot-limit", "1"],
    ) else {
        return;
    };

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let pair = &json["results"]["visual"]["pairs"][0];
    assert!(pair.get("error").is_none(), "{json}");
    assert_eq!(pair["changed"], false, "{json}");
}

#[test]
fn a_chrome_that_does_not_start_names_its_site() {
    let dir = tempfile::tempdir().unwrap();
    let old = three_pages(dir.path(), "names-old", "#16a34a");
    let new = three_pages(dir.path(), "names-new", "#16a34a");

    // A selector that is not valid stops both Chromes. The first error is
    // of the old site, and the other Chrome closes.
    let Some(output) = live_site(&old.url(), &new.url(), &["--hide", "div["]) else {
        return;
    };

    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("the old site: "),
        "{}",
        stderr(&output)
    );
    assert!(
        old.requested_paths().is_empty(),
        "{:?}",
        old.requested_paths()
    );
}

#[test]
fn a_flag_for_a_live_old_site_is_an_error_with_a_snapshot() {
    let dir = tempfile::tempdir().unwrap();
    let old = format!("snapshot:{}", dir.path().display());

    for flag in [
        ["--widths", "375"],
        ["--hide", ".banner"],
        ["--screenshot-limit", "5"],
    ] {
        let mut args = vec!["site", &old, "http://127.0.0.1:9/", "--screenshots"];
        args.extend(flag);
        let output = webdiff(&args);

        assert_eq!(output.status.code(), Some(2), "{flag:?}");
        assert!(
            stderr(&output).contains(&format!("{} is for a live old site", flag[0])),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn the_project_file_gives_the_screenshots_of_a_snapshot() {
    let server = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let config = dir.path().join("webdiff.yml");
    std::fs::write(&config, "screenshots:\n  widths: [375]\n  limit: 1\n").unwrap();
    let ci = std::env::var_os("CI").is_some();
    let run = |out: &Path, extra: &[&str]| {
        let url = server.url();
        let mut args = vec![
            "--config",
            config.to_str().unwrap(),
            "snapshot",
            &url,
            "--output",
            out.to_str().unwrap(),
        ];
        if ci {
            args.push("--no-chrome-sandbox");
        }
        args.extend(extra);
        webdiff(&args)
    };

    // The section activates the screenshots, with no flag (f0026).
    let first = dir.path().join("first");
    let output = run(&first, &[]);
    if !ci && stderr(&output).contains("Chrome cannot start") {
        eprintln!("no Chrome, so the test does not run: {}", stderr(&output));
        return;
    }
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let shots = files(&first);
    assert_eq!(shots.len(), 1, "{shots:?}");
    assert!(shots[0].ends_with("_375.png"), "{shots:?}");

    // A flag overrides a key of the section.
    let second = dir.path().join("second");
    let output = run(&second, &["--widths", "400"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let shots = files(&second);
    assert_eq!(shots.len(), 1, "{shots:?}");
    assert!(shots[0].ends_with("_400.png"), "{shots:?}");
}
