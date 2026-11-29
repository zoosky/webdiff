//! The crawl controls of f0008 (step 1): `--concurrency`, `--user-agent`,
//! the respect for `robots.txt`, `--include`, `--exclude`, and
//! `--from-sitemap`, also as keys of the project file.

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

/// `webdiff <global> site OLD NEW --fail-on none`, with OLD and NEW on the
/// same server.
fn crawl(server: &FixtureServer, global: &[&str]) -> Output {
    let url = format!("{}/", server.url());
    let mut args = global.to_vec();
    args.extend(["site", &url, &url, "--fail-on", "none"]);
    webdiff(&args)
}

/// The paths that `server` received, sorted, each one time.
fn paths(server: &FixtureServer) -> Vec<String> {
    let mut paths = server.requested_paths();
    paths.sort();
    paths.dedup();
    paths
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

#[test]
fn the_crawl_respects_robots_txt_by_default() {
    // site-a disallows /private/ in its robots.txt, and links to it.
    let server = FixtureServer::start("site-a").unwrap();

    let output = crawl(&server, &[]);

    assert!(output.status.success(), "{}", stderr(&output));
    let paths = paths(&server);
    assert!(paths.contains(&"/robots.txt".to_owned()), "{paths:?}");
    assert!(
        !paths.iter().any(|path| path.starts_with("/private/")),
        "{paths:?}"
    );
}

#[test]
fn ignore_robots_crawls_a_disallowed_path() {
    let server = FixtureServer::start("site-a").unwrap();

    let output = crawl(&server, &["--ignore-robots"]);

    assert!(output.status.success(), "{}", stderr(&output));
    let paths = paths(&server);
    assert!(paths.contains(&"/private/".to_owned()), "{paths:?}");
    assert!(!paths.contains(&"/robots.txt".to_owned()), "{paths:?}");
}

#[test]
fn the_user_agent_is_webdiff_or_the_given_text() {
    let user_agents = |global: &[&str]| {
        let server = FixtureServer::start("site-a").unwrap();
        let output = crawl(&server, global);
        assert!(output.status.success(), "{}", stderr(&output));
        let mut agents: Vec<String> = server
            .requests()
            .iter()
            .filter_map(|request| {
                request
                    .headers
                    .iter()
                    .find(|(name, _)| name.eq_ignore_ascii_case("user-agent"))
                    .map(|(_, value)| value.clone())
            })
            .collect();
        agents.dedup();
        agents
    };

    assert_eq!(
        user_agents(&[]),
        [concat!("webdiff/", env!("CARGO_PKG_VERSION"))]
    );
    assert_eq!(
        user_agents(&["--user-agent", "migration-check/1.0"]),
        ["migration-check/1.0"]
    );
}

#[test]
fn include_crawls_only_the_matching_urls_and_the_start_url() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "sections",
        &[
            (
                "index.html",
                r#"<a href="/blog/a.html">a</a> <a href="/shop/b.html">b</a>"#,
            ),
            ("blog/a.html", "<html></html>"),
            ("shop/b.html", "<html></html>"),
        ],
    );

    let output = crawl(&server, &["--ignore-robots", "--include", "/blog/"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(paths(&server), ["/", "/blog/a.html"]);
}

#[test]
fn exclude_is_the_name_of_blacklist_url() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "sections",
        &[
            (
                "index.html",
                r#"<a href="/blog/a.html">a</a> <a href="/shop/b.html">b</a>"#,
            ),
            ("blog/a.html", "<html></html>"),
            ("shop/b.html", "<html></html>"),
        ],
    );

    let output = crawl(&server, &["--ignore-robots", "--exclude", "/shop/"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(paths(&server), ["/", "/blog/a.html"]);
}

#[test]
fn from_sitemap_finds_a_page_that_no_link_reaches() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "orphan",
        &[
            ("index.html", "<html><body>no link</body></html>"),
            ("orphan.html", "<html></html>"),
            (
                "sitemap.xml",
                "<urlset><url><loc>{{origin}}/orphan.html</loc></url>\
                 <url><loc>https://other.example/away.html</loc></url></urlset>",
            ),
        ],
    );

    let without = crawl(&server, &["--ignore-robots"]);
    assert!(without.status.success(), "{}", stderr(&without));
    assert!(!paths(&server).contains(&"/orphan.html".to_owned()));

    let with = crawl(&server, &["--ignore-robots", "--from-sitemap"]);
    assert!(with.status.success(), "{}", stderr(&with));
    assert!(
        paths(&server).contains(&"/orphan.html".to_owned()),
        "{:?}",
        paths(&server)
    );
}

#[test]
fn a_concurrency_below_4_is_a_usage_error() {
    for value in ["0", "1", "3"] {
        let output = webdiff(&[
            "--concurrency",
            value,
            "site",
            "http://127.0.0.1:9/",
            "http://127.0.0.1:9/",
        ]);
        assert_eq!(output.status.code(), Some(2), "{value}");
        assert!(
            stderr(&output).contains("must be 4 or more"),
            "{value}: {}",
            stderr(&output)
        );
    }
}

#[test]
fn the_project_file_sets_the_crawl_controls() {
    let dir = tempfile::tempdir().unwrap();
    let server = FixtureServer::start("site-a").unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(
        &file,
        format!(
            "sites:\n  old:\n    url: {0}/\n  new:\n    url: {0}/\n\
             crawl:\n  ignore_robots: true\n  user_agent: from-the-file\n  concurrency: 4\n  include: [/private/, /about]\n  from_sitemap: true\n\
             site:\n  fail_on: [none]\n",
            server.url()
        ),
    )
    .unwrap();

    let output = webdiff(&["site", "--config", file.to_str().unwrap()]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("(crawl.ignore_robots)"),
        "{}",
        stderr(&output)
    );
    assert_eq!(
        paths(&server),
        ["/", "/about.html", "/private/", "/sitemap.xml"]
    );
    assert!(server.requests().iter().all(|request| {
        request.headers.iter().any(|(name, value)| {
            name.eq_ignore_ascii_case("user-agent") && value == "from-the-file"
        })
    }));
}

#[test]
fn from_sitemap_stays_in_the_limit() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "orphans",
        &[
            ("index.html", "<html><body>no link</body></html>"),
            ("one.html", "<html></html>"),
            ("two.html", "<html></html>"),
            ("three.html", "<html></html>"),
            (
                "sitemap.xml",
                "<urlset><url><loc>{{origin}}/one.html</loc></url>\
                 <url><loc>{{origin}}/two.html</loc></url>\
                 <url><loc>{{origin}}/three.html</loc></url></urlset>",
            ),
        ],
    );

    let output = crawl(
        &server,
        &["--ignore-robots", "--from-sitemap", "--limit", "3"],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    let pages: Vec<String> = server
        .requested_paths()
        .into_iter()
        .filter(|path| path.ends_with(".html") || path == "/")
        .collect();
    // Each of the two crawls of `webdiff site` requests the start URL and
    // two pages of the sitemap.
    assert_eq!(pages.len(), 6, "{pages:?}");
    assert_eq!(
        pages.iter().filter(|path| *path == "/").count(),
        2,
        "{pages:?}"
    );
}

#[test]
fn include_keeps_a_start_url_with_no_path() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "sections",
        &[
            (
                "index.html",
                r#"<a href="/blog/a.html">a</a> <a href="/shop/b.html">b</a>"#,
            ),
            ("blog/a.html", "<html></html>"),
            ("shop/b.html", "<html></html>"),
        ],
    );
    let url = server.url();

    let output = webdiff(&[
        "--ignore-robots",
        "--include",
        "/blog/",
        "site",
        &url,
        &url,
        "--fail-on",
        "none",
    ]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(paths(&server), ["/", "/blog/a.html"]);
}

#[test]
fn the_project_file_refuses_a_concurrency_below_4() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(&file, "crawl:\n  concurrency: 2\n").unwrap();

    let output = webdiff(&["site", "--config", file.to_str().unwrap()]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains(
            "webdiff.yml:2:16: `crawl.concurrency` must be a whole number from 4 to 65535"
        ),
        "{}",
        stderr(&output)
    );
}
