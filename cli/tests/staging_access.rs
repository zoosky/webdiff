//! The access to a staging site (f0008, step 2): `--header`, `--cookie`,
//! and `--resolve`, also as keys of the project file.

use std::path::Path;
use std::process::{Command, Output};

use webdiff_fixture_server::{FixtureServer, Options, RecordedRequest};

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

/// The value of the header `name` of `request`, if it has one.
fn header<'a>(request: &'a RecordedRequest, name: &str) -> Option<&'a str> {
    request
        .headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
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

/// `webdiff <global> page` of the start page of `server`.
fn page(server: &FixtureServer, global: &[&str]) -> Output {
    let url = format!("{}/", server.url());
    let mut args = global.to_vec();
    args.extend(["page", "--url1", &url, "--url2", &url]);
    webdiff(&args)
}

#[test]
fn header_and_cookie_go_with_each_request() {
    let server = FixtureServer::start("site-a").unwrap();

    let output = page(
        &server,
        &[
            "-H",
            "X-Debug: 1",
            "--cookie",
            "session=abc",
            "--cookie",
            "lang=de",
        ],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    let requests = server.requests();
    assert!(requests.len() > 2, "{:?}", server.requested_paths());
    for request in &requests {
        assert_eq!(header(request, "x-debug"), Some("1"), "{}", request.path);
        assert_eq!(
            header(request, "cookie"),
            Some("session=abc; lang=de"),
            "{}",
            request.path
        );
    }
}

#[test]
fn the_log_shows_no_header_value() {
    let server = FixtureServer::start("site-a").unwrap();

    let output = page(
        &server,
        &["--verbose", "-H", "Authorization: Bearer hidden-token"],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        !stderr(&output).contains("hidden-token"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn resolve_reaches_a_host_name_with_no_dns_entry() {
    // `.invalid` never has a DNS entry (RFC 6761).
    let server = FixtureServer::start("site-a").unwrap();
    let port = server.addr().port();
    let url = format!("http://staging.invalid:{port}/");
    let entry = format!("staging.invalid:{port}:127.0.0.1");

    let output = webdiff(&["--resolve", &entry, "page", "--url1", &url, "--url2", &url]);

    assert!(output.status.success(), "{}", stderr(&output));
    let requests = server.requests();
    assert!(requests.iter().any(|request| request.path == "/about.html"));
    for request in &requests {
        assert_eq!(
            header(request, "host"),
            Some(format!("staging.invalid:{port}").as_str()),
            "{}",
            request.path
        );
    }
}

#[test]
fn without_resolve_a_host_name_with_no_dns_entry_is_an_error() {
    let output = webdiff(&[
        "page",
        "--url1",
        "http://staging.invalid:9/",
        "--url2",
        "http://staging.invalid:9/",
    ]);

    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
}

#[test]
fn credentials_in_the_url_and_in_a_header_are_an_error() {
    let output = webdiff(&[
        "-H",
        "Authorization: Bearer token",
        "page",
        "--url1",
        "http://review:secret@127.0.0.1:9/",
        "--url2",
        "http://127.0.0.1:9/",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Give the credentials one time"),
        "{}",
        stderr(&output)
    );

    let output = webdiff(&[
        "-H",
        "Cookie: a=1",
        "--cookie",
        "b=2",
        "page",
        "--url1",
        "http://127.0.0.1:9/",
        "--url2",
        "http://127.0.0.1:9/",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("not both"), "{}", stderr(&output));
}

#[test]
fn a_header_that_is_not_permitted_is_a_usage_error() {
    let output = webdiff(&[
        "-H",
        "Host: other.example",
        "page",
        "--url1",
        "http://127.0.0.1:9/",
        "--url2",
        "http://127.0.0.1:9/",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(stderr(&output).contains("--resolve"), "{}", stderr(&output));
}

#[test]
fn the_redirect_check_sends_a_credential_header_only_to_the_host() {
    // The host redirects /old to the target, an other origin.
    let dir = tempfile::tempdir().unwrap();
    let target = site(dir.path(), "target", &[("new.html", "<html></html>")]);
    let routes = format!(
        "[[redirect]]\nfrom = \"/old\"\nto = \"{}/new.html\"\nstatus = 301\n",
        target.url()
    );
    let host = site(dir.path(), "host", &[("_routes.toml", &routes)]);
    let urls = dir.path().join("urls.txt");
    std::fs::write(&urls, "http://www.old.example/old\n").unwrap();

    let output = webdiff(&[
        "--cookie",
        "session=abc",
        "-H",
        "X-Debug: 1",
        "redirects",
        "--from",
        urls.to_str().unwrap(),
        "--host",
        &host.url(),
        "--target",
        &target.url(),
        "--map",
        "/old=/new.html",
        "--fail-on",
        "none",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let to_host = host.requests();
    let to_target = target.requests();
    assert_eq!(to_host.len(), 1);
    assert_eq!(to_target.len(), 1, "{:?}", target.requested_paths());
    assert_eq!(header(&to_host[0], "cookie"), Some("session=abc"));
    assert_eq!(header(&to_host[0], "x-debug"), Some("1"));
    assert_eq!(header(&to_target[0], "cookie"), None);
    assert_eq!(header(&to_target[0], "x-debug"), Some("1"));
}

#[test]
fn a_sitemap_index_with_a_cookie_reads_no_sitemap_of_an_other_origin() {
    let dir = tempfile::tempdir().unwrap();
    let other = site(
        dir.path(),
        "other",
        &[(
            "pages.xml",
            "<urlset><url><loc>{{origin}}/a.html</loc></url></urlset>",
        )],
    );
    let index = format!(
        "<sitemapindex><sitemap><loc>{}/pages.xml</loc></sitemap></sitemapindex>",
        other.url()
    );
    let server = site(
        dir.path(),
        "start",
        &[("index.html", "<html></html>"), ("sitemap.xml", &index)],
    );

    let output = page(
        &server,
        &[
            "--ignore-robots",
            "--cookie",
            "session=abc",
            "--from-sitemap",
        ],
    );

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("the guard refuses it"),
        "{}",
        stderr(&output)
    );
    assert!(other.requests().is_empty(), "{:?}", other.requested_paths());
}

#[test]
fn the_project_file_sets_the_headers_the_cookie_and_resolve() {
    // Two host names with no DNS entry. The cookie is a credential, so only
    // the new site gets it. The other header goes to both sites.
    let dir = tempfile::tempdir().unwrap();
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let (old_port, new_port) = (old.addr().port(), new.addr().port());
    let file = dir.path().join("webdiff.yml");
    std::fs::write(
        &file,
        format!(
            "sites:\n  old:\n    url: http://old.invalid:{old_port}/\n  new:\n    url: http://new.invalid:{new_port}/\n\
             crawl:\n  headers:\n    X-Token: ${{WEBDIFF_TEST_TOKEN}}\n  cookie: [session=abc]\n\
             \x20 resolve: [\"old.invalid:{old_port}:127.0.0.1\", \"new.invalid:{new_port}:127.0.0.1\"]\n\
             site:\n  fail_on: [none]\n"
        ),
    )
    .unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(["site", "--config", file.to_str().unwrap()])
        .env("WEBDIFF_TEST_TOKEN", "from-the-environment")
        .output()
        .unwrap();

    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("(crawl.resolve)"),
        "{}",
        stderr(&output)
    );
    let (to_old, to_new) = (old.requests(), new.requests());
    assert!(!to_old.is_empty() && !to_new.is_empty());
    for request in &to_old {
        assert_eq!(
            header(request, "x-token"),
            Some("from-the-environment"),
            "old {}",
            request.path
        );
        assert_eq!(header(request, "cookie"), None, "old {}", request.path);
    }
    for request in &to_new {
        assert_eq!(
            header(request, "x-token"),
            Some("from-the-environment"),
            "new {}",
            request.path
        );
        assert_eq!(
            header(request, "cookie"),
            Some("session=abc"),
            "new {}",
            request.path
        );
    }
}

#[test]
fn a_header_of_the_project_file_that_is_not_valid_names_its_line() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(&file, "crawl:\n  headers:\n    Host: other.example\n").unwrap();

    let output = webdiff(&[
        "site",
        "http://127.0.0.1:9/",
        "http://127.0.0.1:9/",
        "--config",
        file.to_str().unwrap(),
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("webdiff.yml:3:11: the header `host` is not permitted"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn the_source_of_the_redirect_check_gets_no_credential_header() {
    // The old site is the crawl source, and the new site is --host. The
    // cookie is for --host.
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();
    let from = format!("{}/", old.url());

    let output = webdiff(&[
        "--cookie",
        "session=abc",
        "-H",
        "X-Debug: 1",
        "--ignore-robots",
        "redirects",
        "--from",
        &from,
        "--host",
        &new.url(),
        "--fail-on",
        "none",
    ]);

    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let to_old = old.requests();
    let to_new = new.requests();
    assert!(!to_old.is_empty() && !to_new.is_empty());
    for request in &to_old {
        assert_eq!(header(request, "cookie"), None, "old {}", request.path);
        assert_eq!(
            header(request, "x-debug"),
            Some("1"),
            "old {}",
            request.path
        );
    }
    for request in &to_new {
        assert_eq!(
            header(request, "cookie"),
            Some("session=abc"),
            "new {}",
            request.path
        );
    }
}

#[test]
fn an_option_value_that_is_not_valid_is_not_in_the_error() {
    for (option, value) in [
        ("--cookie", "session=top-secret-value\u{1}"),
        ("-H", "Authorization: Bearer top-secret-value\u{1}"),
    ] {
        let output = webdiff(&[
            option,
            value,
            "page",
            "--url1",
            "http://127.0.0.1:9/",
            "--url2",
            "http://127.0.0.1:9/",
        ]);
        assert_eq!(output.status.code(), Some(2), "{option}");
        assert!(
            stderr(&output).contains("is not valid"),
            "{}",
            stderr(&output)
        );
        assert!(
            !stderr(&output).contains("top-secret-value"),
            "{}",
            stderr(&output)
        );
    }
}

#[test]
fn a_cookie_with_a_line_break_at_the_end_is_accepted() {
    let server = FixtureServer::start("site-a").unwrap();

    let output = page(&server, &["--cookie", "session=abc\n"]);

    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(header(&server.requests()[0], "cookie"), Some("session=abc"));
}

#[test]
fn a_header_or_a_resolve_host_two_times_is_an_error() {
    let output = webdiff(&[
        "-H",
        "X-A: 1",
        "-H",
        "x-a: 2",
        "page",
        "--url1",
        "http://127.0.0.1:9/",
        "--url2",
        "http://127.0.0.1:9/",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("comes two times"),
        "{}",
        stderr(&output)
    );

    let output = webdiff(&[
        "--resolve",
        "staging.invalid:80:127.0.0.1",
        "--resolve",
        "Staging.invalid:443:127.0.0.2",
        "page",
        "--url1",
        "http://127.0.0.1:9/",
        "--url2",
        "http://127.0.0.1:9/",
    ]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("comes two times in --resolve"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_authorization_header_and_credentials_of_host_are_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let urls = dir.path().join("urls.txt");
    std::fs::write(&urls, "http://www.old.example/a\n").unwrap();

    let output = webdiff(&[
        "-H",
        "Authorization: Bearer token",
        "redirects",
        "--from",
        urls.to_str().unwrap(),
        "--host",
        "http://review:secret@127.0.0.1:9/",
    ]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("Give the credentials one time"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn a_cookie_of_the_command_line_replaces_the_cookie_of_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let server = FixtureServer::start("site-a").unwrap();
    let file = dir.path().join("webdiff.yml");
    std::fs::write(&file, "crawl:\n  cookie: [from=file]\n").unwrap();
    let url = format!("{}/", server.url());

    let output = webdiff(&[
        "-H",
        "Cookie: from=command-line",
        "page",
        "--url1",
        &url,
        "--url2",
        &url,
        "--config",
        file.to_str().unwrap(),
    ]);

    assert!(output.status.success(), "{}", stderr(&output));
    for request in server.requests() {
        assert_eq!(
            header(&request, "cookie"),
            Some("from=command-line"),
            "{}",
            request.path
        );
    }
}

#[test]
fn the_old_site_gets_no_credential_of_the_command_line() {
    // The user decided on 2026-11-29: in a CMS migration, the two sites have
    // different credentials, so those of the command line are for the new
    // site only.
    let old = FixtureServer::start("site-a").unwrap();
    let new = FixtureServer::start("site-b").unwrap();

    let output = webdiff(&[
        "--cookie",
        "session=abc",
        "-H",
        "Authorization: Bearer token",
        "-H",
        "X-Debug: 1",
        "site",
        &format!("{}/", old.url()),
        &format!("{}/", new.url()),
        "--fail-on",
        "none",
    ]);

    assert!(output.status.success(), "{}", stderr(&output));
    for request in old.requests() {
        assert_eq!(header(&request, "cookie"), None, "old {}", request.path);
        assert_eq!(
            header(&request, "authorization"),
            None,
            "old {}",
            request.path
        );
        assert_eq!(
            header(&request, "x-debug"),
            Some("1"),
            "old {}",
            request.path
        );
    }
    for request in new.requests() {
        assert_eq!(
            header(&request, "cookie"),
            Some("session=abc"),
            "new {}",
            request.path
        );
        assert_eq!(
            header(&request, "authorization"),
            Some("Bearer token"),
            "new {}",
            request.path
        );
    }
}
