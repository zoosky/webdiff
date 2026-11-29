//! Tests of `webdiff redirects` (f0005) against the fixture sites.

use std::path::Path;
use std::process::{Command, Output};

use serde_json::Value;
use webdiff_fixture_server::{FixtureServer, Options};

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

fn report(output: &Output) -> Value {
    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| {
        panic!(
            "{error}: {}\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        )
    })
}

/// A text file with one old URL for each redirect route of site-b. The
/// old host does not count: the command sends each path to --host.
fn url_file(dir: &Path) -> String {
    let file = dir.join("urls.txt");
    std::fs::write(
        &file,
        "# The old URLs of www.old.example\n\
         http://www.old.example/de/produkte/\n\
         http://www.old.example/old-contact.html\n\
         \n\
         http://www.old.example/discontinued.html\n\
         http://www.old.example/chain-1\n\
         http://www.old.example/moved-to-missing\n\
         http://www.old.example/loop-a\n\
         http://www.old.example/about.html\n\
         http://www.old.example/about.html\n",
    )
    .unwrap();
    file.display().to_string()
}

/// The rules that map the old paths of [`url_file`] to their pages.
const RULES: [&str; 6] = [
    "--map",
    "/de/produkte/=/de/products/",
    "--map",
    "/old-contact.html=/contact.html",
    "--map",
    "/chain-1=/about.html",
];

/// The result of each old path in the JSON report.
fn results(report: &Value) -> Vec<(String, String)> {
    report["results"]
        .as_array()
        .unwrap()
        .iter()
        .map(|result| {
            let old = result["old"].as_str().unwrap();
            let path = old.trim_start_matches("http://www.old.example");
            (
                path.to_owned(),
                result["result"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn a_url_file_gives_each_result() {
    let dir = tempfile::tempdir().unwrap();
    let file = url_file(dir.path());
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();

    let mut args = vec![
        "redirects",
        "--from",
        &file,
        "--host",
        &host,
        "--format",
        "json",
    ];
    args.extend(RULES);
    let output = webdiff(&args);

    assert_eq!(output.status.code(), Some(1));
    let report = report(&output);
    assert_eq!(report["command"], "redirects");
    assert_eq!(report["schema_version"], 1);
    assert_eq!(report["failed"], true);
    // The file names /about.html two times, and the list has it one time.
    assert_eq!(
        results(&report),
        [
            ("/de/produkte/", "ok"),
            ("/old-contact.html", "not_permanent"),
            ("/discontinued.html", "wrong_target"),
            ("/chain-1", "chain_too_long"),
            ("/moved-to-missing", "broken"),
            ("/loop-a", "loop"),
            ("/about.html", "ok"),
        ]
        .map(|(path, result)| (path.to_owned(), result.to_owned()))
    );
    let summary = &report["summary"];
    assert_eq!(summary["urls"], 7);
    assert_eq!(summary["ok"], 2);
    assert_eq!(summary["loop"], 1);

    // The report shows the full chain of a result that is not ok.
    let broken = &report["results"][4];
    assert_eq!(broken["expected"], site.url_for("/moved-to-missing"));
    assert_eq!(broken["final"], site.url_for("/missing.html"));
    let steps = broken["steps"].as_array().unwrap();
    assert_eq!(steps.len(), 2);
    assert_eq!(steps[0]["status"], 301);
    assert_eq!(steps[0]["location"], site.url_for("/missing.html"));
    assert_eq!(steps[1]["status"], 404);
}

#[test]
fn the_text_report_shows_the_chains_and_the_counts() {
    let dir = tempfile::tempdir().unwrap();
    let file = url_file(dir.path());
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();

    let mut args = vec!["redirects", "--from", &file, "--host", &host];
    args.extend(RULES);
    let output = webdiff(&args);

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.starts_with("Checked 7 old URLs of "), "{stdout}");
    assert!(
        stdout.contains(&format!(
            "    302 {} -> {}",
            site.url_for("/old-contact.html"),
            site.url_for("/contact.html")
        )),
        "{stdout}"
    );
    assert!(
        stdout
            .contains("2 ok, 1 not_permanent, 1 wrong_target, 1 chain_too_long, 1 broken, 1 loop."),
        "{stdout}"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("the check found 1 loop, 1 broken,"),
        "{stderr}"
    );
}

#[test]
fn fail_on_chooses_the_results_that_give_exit_status_1() {
    let dir = tempfile::tempdir().unwrap();
    let file = url_file(dir.path());
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();
    let run = |fail_on: &str| {
        let mut args = vec![
            "redirects",
            "--from",
            &file,
            "--host",
            &host,
            "--fail-on",
            fail_on,
        ];
        args.extend(RULES);
        webdiff(&args).status.code()
    };

    assert_eq!(run("none"), Some(0));
    assert_eq!(run("broken"), Some(1));
    assert_eq!(run("not_permanent,loop"), Some(1));
    assert_eq!(run("none,broken"), Some(2));
}

#[test]
fn a_sitemap_gives_its_urls() {
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let (sitemap, host) = (old.url_for("/sitemap.xml"), new.url());

    let output = webdiff(&[
        "redirects",
        "--from",
        &sitemap,
        "--host",
        &host,
        "--map",
        "/de/produkte/=/de/products/",
        "--format",
        "json",
    ]);

    let report = report(&output);
    assert_eq!(report["summary"]["urls"], 8);
    assert_eq!(report["summary"]["ok"], 7);
    // /team.html of site-a does not exist on site-b.
    assert_eq!(report["summary"]["broken"], 1);
    assert_eq!(old.requested_paths(), ["/sitemap.xml"]);
}

#[test]
fn a_crawl_gives_the_pages_of_the_old_site() {
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let (start, host) = (format!("{}/", old.url()), new.url());

    let output = webdiff(&[
        "redirects",
        "--from",
        &start,
        "--host",
        &host,
        "--map",
        "/de/produkte/=/de/products/",
        "--format",
        "json",
    ]);

    let report = report(&output);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(report["summary"]["urls"].as_u64().unwrap() >= 8, "{stderr}");
    assert_eq!(report["summary"]["broken"], 1, "{stderr}");
}

#[test]
fn the_target_is_the_origin_of_the_expected_urls() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("urls.txt");
    std::fs::write(&file, "http://www.old.example/about.html\n").unwrap();
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();
    let target = format!("http://localhost:{}", site.addr().port());

    let output = webdiff(&[
        "redirects",
        "--from",
        file.to_str().unwrap(),
        "--host",
        &host,
        "--target",
        &target,
        "--format",
        "json",
    ]);

    // The page answers on --host, not on --target.
    let report = report(&output);
    let result = &report["results"][0];
    assert_eq!(result["request"], site.url_for("/about.html"));
    assert_eq!(result["expected"], format!("{target}/about.html"));
    assert_eq!(result["result"], "wrong_target");
}

#[test]
fn the_guard_refuses_a_redirect_to_an_internal_service() {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join("metadata");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), "<html></html>").unwrap();
    std::fs::write(
        site.join("_routes.toml"),
        "[[redirect]]\nfrom = \"/old\"\nto = \"http://169.254.169.254/latest/meta-data/\"\nstatus = 301\n",
    )
    .unwrap();
    let options = Options {
        sites_dir: dir.path().to_path_buf(),
        ..Default::default()
    };
    let server = FixtureServer::start_with("metadata", options).unwrap();
    let file = dir.path().join("urls.txt");
    std::fs::write(&file, "http://www.old.example/old\n").unwrap();
    let host = server.url();

    let output = webdiff(&[
        "redirects",
        "--from",
        file.to_str().unwrap(),
        "--host",
        &host,
        "--format",
        "json",
    ]);

    let report = report(&output);
    let result = &report["results"][0];
    assert_eq!(result["result"], "broken");
    assert_eq!(result["error"], "a redirect to an other internal service");
    assert_eq!(result["steps"].as_array().unwrap().len(), 1);
}

#[test]
fn a_line_that_is_not_a_url_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("urls.txt");
    std::fs::write(&file, "http://www.old.example/a\nold.example/b\n").unwrap();

    let output = webdiff(&[
        "redirects",
        "--from",
        file.to_str().unwrap(),
        "--host",
        "http://127.0.0.1:9",
    ]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Line 2 of"), "{stderr}");
    assert!(
        stderr.contains("is not an http or https URL: old.example/b"),
        "{stderr}"
    );
}

#[test]
fn a_source_with_no_url_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("urls.txt");
    std::fs::write(&file, "# no URL\n\n").unwrap();

    let output = webdiff(&[
        "redirects",
        "--from",
        file.to_str().unwrap(),
        "--host",
        "http://127.0.0.1:9",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("has no URL"));

    let missing = dir.path().join("missing.txt");
    let output = webdiff(&[
        "redirects",
        "--from",
        missing.to_str().unwrap(),
        "--host",
        "http://127.0.0.1:9",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("cannot be read"));
}

/// A server for a site with a sitemap index that lists `children`, and a
/// sitemap `child.xml` with one URL.
fn sitemap_index(dir: &Path, children: &[&str]) -> FixtureServer {
    let site = dir.join("indexed");
    std::fs::create_dir_all(&site).unwrap();
    std::fs::write(site.join("index.html"), "<html></html>").unwrap();
    let entries: String = children
        .iter()
        .map(|child| format!("<sitemap><loc>{child}</loc></sitemap>"))
        .collect();
    std::fs::write(
        site.join("sitemap.xml"),
        format!("<?xml version=\"1.0\"?><sitemapindex>{entries}</sitemapindex>"),
    )
    .unwrap();
    std::fs::write(
        site.join("child.xml"),
        "<urlset><url><loc>http://www.old.example/about.html</loc></url></urlset>",
    )
    .unwrap();
    let options = Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with("indexed", options).unwrap()
}

#[test]
fn a_sitemap_index_gives_the_urls_of_its_sitemaps() {
    let dir = tempfile::tempdir().unwrap();
    let old = sitemap_index(dir.path(), &["{{origin}}/child.xml"]);
    let new = FixtureServer::start("site-b").unwrap();
    let (sitemap, host) = (old.url_for("/sitemap.xml"), new.url());

    let output = webdiff(&[
        "redirects",
        "--from",
        &sitemap,
        "--host",
        &host,
        "--format",
        "json",
    ]);

    let report = report(&output);
    assert_eq!(report["summary"]["urls"], 1);
    assert_eq!(report["summary"]["ok"], 1);
    assert_eq!(old.requested_paths(), ["/sitemap.xml", "/child.xml"]);
}

#[test]
fn the_guard_refuses_a_sitemap_on_an_internal_service() {
    let dir = tempfile::tempdir().unwrap();
    let old = sitemap_index(
        dir.path(),
        &["http://169.254.169.254/latest/meta-data/sitemap.xml"],
    );
    let sitemap = old.url_for("/sitemap.xml");

    let output = webdiff(&[
        "redirects",
        "--from",
        &sitemap,
        "--host",
        "http://127.0.0.1:9",
    ]);

    assert_eq!(output.status.code(), Some(2));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("and the guard refuses it: a redirect to an other internal service"),
        "{stderr}"
    );
}

/// A server for a site in `dir` with the files `files` and the route table
/// `routes`.
fn site_with(dir: &Path, name: &str, files: &[(&str, &str)], routes: &str) -> FixtureServer {
    let site = dir.join(name);
    for (path, text) in files {
        let file = site.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, text).unwrap();
    }
    std::fs::write(site.join("_routes.toml"), routes).unwrap();
    let options = Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with(name, options).unwrap()
}

/// A file `urls.txt` in `dir` with `text`.
fn urls(dir: &Path, text: &str) -> String {
    let file = dir.join("urls.txt");
    std::fs::write(&file, text).unwrap();
    file.display().to_string()
}

#[test]
fn the_credentials_of_the_host_go_to_each_request() {
    // A staging site behind Basic Auth, with a redirect on its own origin.
    let dir = tempfile::tempdir().unwrap();
    let server = site_with(
        dir.path(),
        "guarded",
        &[("new.html", "<html></html>")],
        "[basic_auth]\nuser = \"review\"\npassword = \"fixture\"\n\n\
         [[redirect]]\nfrom = \"/old.html\"\nto = \"/new.html\"\nstatus = 301\n",
    );
    let file = urls(dir.path(), "http://www.old.example/old.html\n");
    let host = format!("http://review:fixture@127.0.0.1:{}", server.addr().port());

    let output = webdiff(&[
        "redirects",
        "--from",
        &file,
        "--host",
        &host,
        "--map",
        "/old.html=/new.html",
        "--format",
        "json",
    ]);

    let report = report(&output);
    let result = &report["results"][0];
    assert_eq!(result["result"], "ok", "{result}");
    // The report hides the password.
    assert_eq!(
        result["request"],
        format!(
            "http://review:***@127.0.0.1:{}/old.html",
            server.addr().port()
        )
    );
}

#[test]
fn an_internal_target_is_trusted_as_the_host_is() {
    // After the cutover, the old host redirects to the new host. Here both
    // are names of the same loopback server.
    let dir = tempfile::tempdir().unwrap();
    let server = site_with(
        dir.path(),
        "cutover",
        &[("new.html", "<html></html>")],
        "[[redirect]]\nfrom = \"/old.html\"\nto = \"http://localhost:{{port}}/new.html\"\nstatus = 301\n",
    );
    let file = urls(dir.path(), "http://www.old.example/old.html\n");
    let port = server.addr().port();
    let (host, target) = (
        format!("http://127.0.0.1:{port}"),
        format!("http://localhost:{port}"),
    );

    let output = webdiff(&[
        "redirects",
        "--from",
        &file,
        "--host",
        &host,
        "--target",
        &target,
        "--map",
        "/old.html=/new.html",
        "--format",
        "json",
    ]);

    let report = report(&output);
    let result = &report["results"][0];
    assert_eq!(result["result"], "ok", "{result}");
    assert_eq!(result["final"], format!("{target}/new.html"));
}

#[test]
fn strict_trailing_slash_keeps_both_urls() {
    let dir = tempfile::tempdir().unwrap();
    let file = urls(
        dir.path(),
        "http://www.old.example/about.html\nhttp://www.old.example/about.html/\n",
    );
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();
    let count = |strict: bool| {
        let mut args = vec![
            "redirects",
            "--from",
            &file,
            "--host",
            &host,
            "--format",
            "json",
        ];
        if strict {
            args.push("--strict-trailing-slash");
        }
        report(&webdiff(&args))["summary"]["urls"].clone()
    };

    assert_eq!(count(false), 1);
    assert_eq!(count(true), 2);
}

#[test]
fn a_url_of_the_blacklist_gets_no_request() {
    let dir = tempfile::tempdir().unwrap();
    let file = urls(
        dir.path(),
        "http://www.old.example/about.html\nhttp://www.old.example/moved-to-missing\n",
    );
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();

    let output = webdiff(&[
        "-b",
        "/moved",
        "redirects",
        "--from",
        &file,
        "--host",
        &host,
        "--format",
        "json",
    ]);

    let report = report(&output);
    assert_eq!(report["summary"]["urls"], 1);
    assert_eq!(report["summary"]["skipped"], 1);
    assert_eq!(site.requested_paths(), ["/about.html"]);
}

#[test]
fn a_file_with_a_byte_order_mark_is_read() {
    let dir = tempfile::tempdir().unwrap();
    let file = urls(dir.path(), "\u{feff}http://www.old.example/about.html\n");
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();

    let output = webdiff(&["redirects", "--from", &file, "--host", &host]);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_message_names_each_result_with_its_count() {
    let dir = tempfile::tempdir().unwrap();
    let file = urls(
        dir.path(),
        "http://www.old.example/moved-to-missing\nhttp://www.old.example/team.html\n",
    );
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();

    let output = webdiff(&["redirects", "--from", &file, "--host", &host]);

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("the check found 2 broken."), "{stderr}");
}

#[test]
fn the_redirect_check_takes_a_concurrency_of_1_and_the_user_agent() {
    let dir = tempfile::tempdir().unwrap();
    let file = url_file(dir.path());
    let site = FixtureServer::start("site-b").unwrap();
    let host = site.url();

    let mut args = vec![
        "--concurrency",
        "1",
        "--user-agent",
        "redirect-check/1.0",
        "redirects",
        "--from",
        &file,
        "--host",
        &host,
        "--fail-on",
        "none",
    ];
    args.extend(RULES);
    let output = webdiff(&args);

    assert_eq!(
        output.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let requests = site.requests();
    assert!(!requests.is_empty());
    assert!(requests.iter().all(|request| {
        request.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("user-agent") && value == "redirect-check/1.0"
        })
    }));
}
