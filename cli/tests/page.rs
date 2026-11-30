//! Tests of `webdiff page A B`, the comparison of two single pages (f0020),
//! against the fixture sites. `fixture-server/sites/README.md` lists their
//! differences.

use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::FixtureServer;

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The JSON report of `webdiff page OLD NEW`, and its exit status.
fn report(old: &str, new: &str) -> (Option<i32>, Value) {
    let output = webdiff(&["page", old, new, "--format", "json"]);
    let json = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stderr(&output)));
    (output.status.code(), json)
}

/// The kinds of the differences of a JSON report, with the field of an SEO
/// difference: `seo:title`, `content`.
fn kinds(report: &Value) -> Vec<String> {
    report["differences"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| match entry["field"].as_str() {
            Some(field) => format!("{}:{field}", entry["kind"].as_str().unwrap()),
            None => entry["kind"].as_str().unwrap().to_owned(),
        })
        .collect()
}

#[test]
fn the_about_pages_differ_in_title_description_and_text() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );

    let (code, json) = report(&a.url_for("/about.html"), &b.url_for("/about.html"));

    assert_eq!(code, Some(1), "{json}");
    assert_eq!(
        kinds(&json),
        ["seo:title", "seo:description", "content"],
        "{json}"
    );
    assert_eq!(json["failed"], true);
    assert_eq!(json["pages"]["old"]["status"], 200);
    assert_eq!(json["content"]["changed"], true);
    let removed = json["content"]["diff"]["hunks"].to_string();
    assert!(
        removed.contains("We answer each mail in one day."),
        "{removed}"
    );

    // The text summary names each difference.
    let output = webdiff(&["page", &a.url_for("/about.html"), &b.url_for("/about.html")]);
    assert_eq!(output.status.code(), Some(1));
    let text = stdout(&output);
    assert!(
        text.contains("title changed from \"About us\" to \"About Example Shop\""),
        "{text}"
    );
    assert!(text.contains("content  the text changed, score"), "{text}");
    assert!(text.contains("Differences: 3."), "{text}");
    assert!(
        stderr(&output).contains("the comparison found 3 differences"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_contact_pages_differ_in_their_paragraph_and_description() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );

    let (code, json) = report(&a.url_for("/contact.html"), &b.url_for("/contact.html"));

    assert_eq!(code, Some(1), "{json}");
    assert_eq!(kinds(&json), ["seo:description", "content"], "{json}");
    assert_eq!(json["differences"][0]["change"], "missing_on_new");
    let diff = json["content"]["diff"]["hunks"].to_string();
    assert!(diff.contains("Saturday"), "{diff}");
}

#[test]
fn a_missing_page_differs_in_its_status() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );

    let (code, json) = report(&a.url_for("/team.html"), &b.url_for("/team.html"));

    assert_eq!(code, Some(1), "{json}");
    assert_eq!(kinds(&json), ["status"], "{json}");
    assert_eq!(json["differences"][0]["old"], 200);
    assert_eq!(json["differences"][0]["new"], 404);
}

#[test]
fn a_page_that_redirects_on_one_side_is_a_difference() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );

    // site-b moved /de/produkte/ to /de/products/, with a redirect.
    let (code, json) = report(&a.url_for("/de/produkte/"), &b.url_for("/de/produkte/"));

    assert_eq!(code, Some(1), "{json}");
    assert!(kinds(&json).contains(&"redirect".to_owned()), "{json}");
    assert_eq!(json["pages"]["new"]["location"], b.url_for("/de/products/"));
}

#[test]
fn two_equal_pages_give_exit_status_0_and_no_entry() {
    let a = FixtureServer::start("site-a").unwrap();

    let (code, json) = report(&a.url_for("/about.html"), &a.url_for("/about.html"));

    assert_eq!(code, Some(0), "{json}");
    assert_eq!(json["differences"], serde_json::json!([]));
    assert_eq!(json["failed"], false);
    let output = webdiff(&["page", &a.url_for("/about.html"), &a.url_for("/about.html")]);
    assert_eq!(output.status.code(), Some(0));
    assert!(
        stdout(&output).contains("No difference."),
        "{}",
        stdout(&output)
    );
}

#[test]
fn each_page_gets_the_basic_auth_of_its_url() {
    // Basic Auth protects each path of the staging site.
    let staging = FixtureServer::start("staging").unwrap();
    let url = format!("http://review:fixture@{}/about.html", staging.addr());

    let output = webdiff(&["page", &url, &url, "--format", "json"]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(!text.contains("fixture"), "{text}");
    assert!(
        staging
            .requests()
            .iter()
            .all(|request| request.header("authorization").is_some())
    );
}

#[test]
fn the_old_flags_are_gone() {
    let output = webdiff(&[
        "page",
        "--url1",
        "http://a.example/",
        "--url2",
        "http://b.example/",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--url1"), "{}", stderr(&output));
}

#[test]
fn a_page_that_is_not_html_is_not_parsed() {
    let b = FixtureServer::start("site-b").unwrap();
    let css = b.url_for("/style.css");

    // Two pages that are not HTML: only the status and the redirect count.
    let (code, json) = report(&css, &css);
    assert_eq!(code, Some(0), "{json}");
    assert_eq!(json["differences"], serde_json::json!([]));
    // With no --screenshots, the report has no field `visual`.
    assert!(json.get("visual").is_none(), "{json}");
    // With --screenshots, `visual` is null: webdiff takes no screenshot of
    // a page that is not HTML, so it needs no Chrome.
    let output = webdiff(&["page", &css, &css, "--format", "json", "--screenshots"]);
    let with: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert!(with.get("visual").is_some_and(Value::is_null), "{with}");
    assert!(
        json["pages"]["new"]["content_type"]
            .as_str()
            .unwrap()
            .starts_with("text/css"),
        "{json}"
    );
    let output = webdiff(&["page", &css, &css]);
    assert!(
        stdout(&output).contains("note     neither page is HTML"),
        "{}",
        stdout(&output)
    );

    // An HTML page that became an other type is a difference, with no
    // comparison of the metadata and the text.
    let a = FixtureServer::start("site-a").unwrap();
    let (code, json) = report(&a.url_for("/about.html"), &css);
    assert_eq!(code, Some(1), "{json}");
    assert_eq!(kinds(&json), ["content_type"], "{json}");
}

#[test]
fn two_pages_with_no_2xx_status_are_an_error() {
    let a = FixtureServer::start("site-a").unwrap();
    let missing = a.url_for("/missing.html");

    let output = webdiff(&["page", &missing, &missing, "--format", "json"]);

    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    // The report is written first.
    let json: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["pages"]["old"]["status"], 404);
    assert!(
        stderr(&output).contains("Neither page gives a 2xx status (HTTP 404 and HTTP 404)"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_project_file_gives_its_basic_auth_to_the_page_on_its_origin() {
    let dir = tempfile::tempdir().unwrap();
    let (a, staging) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("staging").unwrap(),
    );
    std::fs::write(
        dir.path().join("webdiff.yml"),
        format!(
            "sites:\n  old:\n    url: {}/\n    crawl:\n      ignore_robots: true\n  new:\n    url: {}/\n    basic_auth:\n      user: review\n      password: fixture\n",
            a.url(),
            staging.url()
        ),
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args([
            "--config",
            "webdiff.yml",
            "page",
            &a.url_for("/about.html"),
            &staging.url_for("/about.html"),
            "--format",
            "json",
        ])
        .current_dir(dir.path())
        .output()
        .unwrap();

    let json: Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("{error}: {}", stderr(&output)));
    assert_eq!(json["pages"]["new"]["status"], 200, "{json}");
    assert!(
        staging
            .requests()
            .iter()
            .all(|request| request.header("authorization").is_some())
    );
    assert!(!stdout(&output).contains("fixture"));
    // `page` does not read robots.txt, so the setting for it gives no notice.
    assert!(
        !stderr(&output).contains("robots.txt"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_failed_request_gives_its_cause() {
    let closed = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .unwrap();
    let url = format!("http://{closed}/");

    let output = webdiff(&["page", &url, &url]);

    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty());
    let text = stderr(&output);
    assert!(text.contains("failed: "), "{text}");
}

#[test]
fn the_html_report_shows_the_differences_and_the_diff() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    let (report, diff) = (dir.path().join("page.html"), dir.path().join("text.html"));

    let output = webdiff(&[
        "page",
        &a.url_for("/about.html"),
        &b.url_for("/about.html"),
        "--format",
        "html",
        "--output",
        report.to_str().unwrap(),
        "--content-diff",
        diff.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(output.stdout.is_empty());
    let html = std::fs::read_to_string(&report).unwrap();
    assert!(html.contains("<h1>Page comparison</h1>"), "{html}");
    assert!(html.contains("The pages differ: 3 differences."), "{html}");
    assert!(html.contains("About Example Shop"), "{html}");
    assert!(html.contains("<tr class=\"removed\">"), "{html}");
    // The content diff page has only the text, with the removed paragraph.
    let page = std::fs::read_to_string(&diff).unwrap();
    assert!(page.contains("<h1>Text changes</h1>"), "{page}");
    assert!(page.contains("We answer each mail in one day."), "{page}");
    assert!(!page.contains("id=\"differences\""), "{page}");
}

#[test]
fn the_content_diff_page_shows_a_text_that_differs_a_little() {
    let (a, b) = (
        FixtureServer::start("site-a").unwrap(),
        FixtureServer::start("site-b").unwrap(),
    );
    let dir = tempfile::tempdir().unwrap();
    let diff = dir.path().join("text.html");
    let file = dir.path().join("webdiff.yml");
    // With a threshold of 0, no text is a difference.
    std::fs::write(&file, "content:\n  threshold: 0\n").unwrap();

    let output = webdiff(&[
        "--config",
        file.to_str().unwrap(),
        "page",
        &a.url_for("/about.html"),
        &b.url_for("/about.html"),
        "--content-diff",
        diff.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(!stdout(&output).contains("content  the text changed"));
    let page = std::fs::read_to_string(&diff).unwrap();
    assert!(page.contains("The text differs a little"), "{page}");
    assert!(page.contains("We answer each mail in one day."), "{page}");
}

#[test]
fn output_and_content_diff_must_name_two_files() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("page.html");
    let file = file.to_str().unwrap();

    let output = webdiff(&[
        "page",
        "http://127.0.0.1:9/a",
        "http://127.0.0.1:9/b",
        "--output",
        file,
        "--content-diff",
        file,
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("name the same file"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn output_and_content_diff_must_name_two_files_through_a_parent_directory() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("sub")).unwrap();
    let (report, other) = (
        dir.path().join("page.json"),
        dir.path().join("sub/../page.json"),
    );

    let output = webdiff(&[
        "page",
        "http://127.0.0.1:9/a",
        "http://127.0.0.1:9/b",
        "--output",
        report.to_str().unwrap(),
        "--content-diff",
        other.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("name the same file"),
        "{}",
        stderr(&output)
    );
}

/// A link to the report does not exist before the run, so only the check
/// before the second write finds it. The report stays.
#[cfg(unix)]
#[test]
fn a_content_diff_through_a_link_to_the_report_does_not_replace_it() {
    let a = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (report, link) = (dir.path().join("page.json"), dir.path().join("link.html"));
    std::os::unix::fs::symlink(&report, &link).unwrap();

    let output = webdiff(&[
        "page",
        &a.url_for("/about.html"),
        &a.url_for("/about.html"),
        "--format",
        "json",
        "--output",
        report.to_str().unwrap(),
        "--content-diff",
        link.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("name the same file"),
        "{}",
        stderr(&output)
    );
    let json: Value = serde_json::from_str(&std::fs::read_to_string(&report).unwrap()).unwrap();
    assert_eq!(json["command"], "page");
}
