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

/// `webdiff <global> page` of the start page of `server`: one crawl, with
/// no other request. `webdiff site` also reads `robots.txt` and the sitemap
/// of each site for the SEO results (f0023).
fn crawl(server: &FixtureServer, global: &[&str]) -> Output {
    let url = format!("{}/", server.url());
    let mut args = global.to_vec();
    args.extend(["page", "--url1", &url, "--url2", &url]);
    webdiff(&args)
}

/// `webdiff <global> site OLD NEW --fail-on none`, with OLD and NEW on the
/// same server: the two crawls of `site`, each with the options of its site.
fn site_crawl(server: &FixtureServer, global: &[&str]) -> Output {
    let url = format!("{}/", server.url());
    let mut args = global.to_vec();
    args.extend(["site", &url, &url, "--fail-on", "none"]);
    webdiff(&args)
}

/// [`paths`] with no `/robots.txt` and no `/sitemap.xml`, which `webdiff
/// site` reads for the SEO results (f0023).
fn crawl_paths(server: &FixtureServer) -> Vec<String> {
    paths(server)
        .into_iter()
        .filter(|path| path != "/robots.txt" && path != "/sitemap.xml")
        .collect()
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

    let output = site_crawl(&server, &["--ignore-robots", "--include", "/blog/"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(crawl_paths(&server), ["/", "/blog/a.html"]);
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

    let output = site_crawl(&server, &["--ignore-robots", "--exclude", "/shop/"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(crawl_paths(&server), ["/", "/blog/a.html"]);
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
fn a_concurrency_of_0_is_an_error_and_1_crawls_each_page() {
    let site = |value: &str| {
        webdiff(&[
            "--concurrency",
            value,
            "site",
            "http://127.0.0.1:9/",
            "http://127.0.0.1:9/",
        ])
    };

    // clap refuses 0.
    let output = site("0");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--concurrency"),
        "{}",
        stderr(&output)
    );
    // With 1, the comparison of the fixture sites is complete (b0020).
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let output = webdiff(&[
        "--concurrency",
        "1",
        "site",
        &old.url(),
        &new.url(),
        "--map",
        "/de/produkte/=/de/products/",
        "--fail-on",
        "none",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Matched: 7. Missing: 1. New: 1."),
        "{stdout}"
    );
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
    // `site` also reads robots.txt and the sitemap for the SEO results.
    assert_eq!(
        paths(&server),
        [
            "/",
            "/about.html",
            "/private/",
            "/robots.txt",
            "/sitemap.xml"
        ]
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
    // The crawl requests the start URL and two pages of the sitemap.
    assert_eq!(pages.len(), 3, "{pages:?}");
    assert_eq!(
        pages.iter().filter(|path| *path == "/").count(),
        1,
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
    assert_eq!(crawl_paths(&server), ["/", "/blog/a.html"]);
}

#[test]
fn the_project_file_checks_the_concurrency() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("webdiff.yml");
    let run = |text: &str| {
        std::fs::write(&file, text).unwrap();
        webdiff(&[
            "site",
            "http://127.0.0.1:9/",
            "http://127.0.0.1:9/",
            "--config",
            file.to_str().unwrap(),
        ])
    };

    let output = run("crawl:\n  concurrency: 0\n");
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains(
            "webdiff.yml:2:16: `crawl.concurrency` must be a whole number from 1 to 65535"
        ),
        "{}",
        stderr(&output)
    );

    // A crawl accepts 1 (b0020), and the value of the file reaches it: each
    // site gets 1 request at a time. Each response waits 30 ms, so a crawl
    // with the default of 16 would send more.
    std::fs::write(&file, "crawl:\n  concurrency: 1\n").unwrap();
    let options = Options {
        delay: std::time::Duration::from_millis(30),
        ..Options::default()
    };
    let old = FixtureServer::start_with("site-a", options.clone()).unwrap();
    let new = FixtureServer::start_with("site-b", options).unwrap();
    let output = webdiff(&[
        "site",
        &old.url(),
        &new.url(),
        "--config",
        file.to_str().unwrap(),
        "--fail-on",
        "none",
    ]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    for server in [&old, &new] {
        assert_eq!(server.most_in_flight(), 1, "{}", server.url());
    }
}

#[test]
fn a_user_agent_with_a_control_character_is_an_error() {
    let output = webdiff(&[
        "--user-agent",
        "a\nb",
        "site",
        "http://127.0.0.1:9/",
        "http://127.0.0.1:9/",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("--user-agent"),
        "{}",
        stderr(&output)
    );

    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(&file, "crawl:\n  user_agent: \"a\\tb\\u0001\"\n").unwrap();
    let output = webdiff(&["site", "--config", file.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains(
            "webdiff.yml:2:15: `crawl.user_agent` is not a valid value of an HTTP header"
        ),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_start_url_that_robots_txt_disallows_names_robots_txt() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "closed",
        &[
            ("index.html", "<html></html>"),
            ("robots.txt", "User-agent: *\nDisallow: /\n"),
        ],
    );

    let output = crawl(&server, &[]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("robots.txt of the site disallows the start URL"),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("--ignore-robots"),
        "{}",
        stderr(&output)
    );
    assert_eq!(paths(&server), ["/robots.txt"]);
}

#[test]
fn a_robots_txt_that_needs_a_password_names_robots_txt() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "locked",
        &[
            ("index.html", "<html></html>"),
            (
                "_routes.toml",
                "[basic_auth]\nuser = \"review\"\npassword = \"fixture\"\n",
            ),
        ],
    );
    let url = server.url().replace("http://", "http://review:wrong@");

    let output = webdiff(&["site", &url, &url, "--fail-on", "none"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("HTTP 401 or 403"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn robots_txt_gives_the_number_of_the_disallowed_urls() {
    let server = FixtureServer::start("site-a").unwrap();

    let output = crawl(&server, &[]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains(&format!(
            "robots.txt of {} disallows 1 URL that the crawl found, so the crawl did not request it",
            server.url()
        )),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_larger_delay_of_robots_txt_and_delay_applies() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "slow",
        &[
            (
                "index.html",
                r#"<a href="/a.html">a</a> <a href="/b.html">b</a>"#,
            ),
            ("a.html", "<html></html>"),
            ("b.html", "<html></html>"),
            ("robots.txt", "User-agent: *\nCrawl-delay: 0\n"),
        ],
    );

    // `--delay 300` stays, although robots.txt asks for no wait.
    let start = std::time::Instant::now();
    let output = webdiff(&[
        "--delay",
        "300",
        "page",
        "--url1",
        &format!("{}/", server.url()),
        "--url2",
        &format!("{}/", server.url()),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        start.elapsed() >= std::time::Duration::from_millis(600),
        "{:?}",
        start.elapsed()
    );

    // A Crawl-delay of 1 s is longer than `--delay 0`, so it applies, with a message.
    std::fs::write(
        dir.path().join("slow/robots.txt"),
        "User-agent: *\nCrawl-delay: 1\n",
    )
    .unwrap();
    let start = std::time::Instant::now();
    let output = webdiff(&[
        "page",
        "--url1",
        &format!("{}/", server.url()),
        "--url2",
        &format!("{}/", server.url()),
    ]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        start.elapsed() >= std::time::Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    assert!(
        stderr(&output).contains("Crawl-delay of 1000 ms"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn from_sitemap_keeps_the_credentials_of_the_start_url() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "staging",
        &[
            (
                "_routes.toml",
                "[basic_auth]\nuser = \"review\"\npassword = \"fixture\"\n",
            ),
            ("index.html", r#"<a href="/linked.html">linked</a>"#),
            ("linked.html", "<html></html>"),
            ("orphan.html", "<html></html>"),
            (
                "sitemap.xml",
                "<urlset><url><loc>{{origin}}/linked.html</loc></url>\
                 <url><loc>{{origin}}/orphan.html</loc></url></urlset>",
            ),
        ],
    );
    let url = format!(
        "{}/",
        server.url().replace("http://", "http://review:fixture@")
    );

    let output = webdiff(&["--from-sitemap", "page", "--url1", &url, "--url2", &url]);

    assert!(output.status.success(), "{}", stderr(&output));
    let requests = server.requests();
    let pages: Vec<&str> = requests
        .iter()
        .filter(|request| request.path.ends_with(".html"))
        .map(|request| request.path.as_str())
        .collect();
    // Each page one time: the visited /linked.html is not requested again.
    let mut sorted = pages.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, ["/linked.html", "/orphan.html"], "{pages:?}");
    // Each request has Basic Auth, also the request of the link of the
    // first run (b0021).
    for request in &requests {
        assert!(
            request
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("authorization")),
            "{} had no Basic Auth",
            request.path
        );
    }
}

#[test]
fn from_sitemap_reads_a_sitemap_index_behind_basic_auth() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(
        dir.path(),
        "staging",
        &[
            (
                "_routes.toml",
                "[basic_auth]\nuser = \"review\"\npassword = \"fixture\"\n",
            ),
            ("index.html", "<html><body>no link</body></html>"),
            ("orphan.html", "<html></html>"),
            (
                "sitemap.xml",
                "<sitemapindex><sitemap><loc>{{origin}}/pages.xml</loc></sitemap></sitemapindex>",
            ),
            (
                "pages.xml",
                "<urlset><url><loc>{{origin}}/orphan.html</loc></url></urlset>",
            ),
        ],
    );
    let url = format!(
        "{}/",
        server.url().replace("http://", "http://review:fixture@")
    );

    let output = webdiff(&["--from-sitemap", "page", "--url1", &url, "--url2", &url]);

    assert!(output.status.success(), "{}", stderr(&output));
    let paths = paths(&server);
    assert!(paths.contains(&"/pages.xml".to_owned()), "{paths:?}");
    assert!(paths.contains(&"/orphan.html".to_owned()), "{paths:?}");
    for request in server.requests() {
        assert!(
            request
                .headers
                .iter()
                .any(|(name, _)| name.eq_ignore_ascii_case("authorization")),
            "{} had no Basic Auth",
            request.path
        );
    }
}
