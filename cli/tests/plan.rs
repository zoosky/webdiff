//! Tests of `webdiff plan` (f0021): the load test plan for driller from a
//! crawl of the fixture sites.

use std::process::{Command, Output};

use webdiff_fixture_server::FixtureServer;

fn webdiff(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_webdiff"))
        .args(args)
        .output()
        .expect("run webdiff")
}

/// The paths of the requests of `plan`, in their order.
fn paths(plan: &str) -> Vec<String> {
    plan.lines()
        .filter_map(|line| line.strip_prefix("      url: '"))
        .map(|path| path.trim_end_matches('\'').to_owned())
        .collect()
}

#[test]
fn the_plan_has_one_request_for_each_page_of_the_crawl() {
    let site = FixtureServer::start("site-a").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("benchmark.yml");

    let output = webdiff(&[
        "plan",
        &site.url(),
        "--output",
        file.to_str().unwrap(),
        "--iterations",
        "2",
        "--users",
        "4",
    ]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let plan = std::fs::read_to_string(&file).unwrap();
    assert!(plan.starts_with("---\n"), "{plan}");
    assert!(
        plan.contains(&format!("\nbase: '{}'\n", site.url())),
        "{plan}"
    );
    assert!(
        plan.contains("\niterations: 2\nconcurrency: 4\nplan:\n"),
        "{plan}"
    );
    let paths = paths(&plan);
    // The start page comes first, as the crawl requests it first.
    assert_eq!(paths.first().map(String::as_str), Some("/"), "{plan}");
    for page in ["/about.html", "/contact.html", "/de/produkte/"] {
        assert!(paths.iter().any(|path| path == page), "{page}: {plan}");
    }
    // robots.txt of site-a disallows /private/, so the crawl did not get it.
    assert!(!paths.iter().any(|path| path.starts_with("/private/")));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains(&format!("the plan has {} requests", paths.len())),
        "{stderr}"
    );
}

/// The start URL of the staging site with its credentials (`review` and
/// `fixture`, as `fixture-server/sites/staging/_routes.toml` gives them).
fn staging_url(server: &FixtureServer) -> String {
    let password = ["fix", "ture"].concat();
    server
        .url()
        .replacen("http://", &format!("http://review:{password}@"), 1)
}

#[test]
fn a_plan_for_basic_auth_has_the_variable_and_no_secret() {
    let server = FixtureServer::start("staging").unwrap();

    let output = webdiff(&["plan", &staging_url(&server)]);

    assert_eq!(output.status.code(), Some(0), "{output:?}");
    let plan = String::from_utf8_lossy(&output.stdout);
    let requests = paths(&plan).len();
    assert_eq!(requests, 3, "{plan}");
    assert_eq!(
        plan.matches("        Authorization: 'Basic {{ WEBDIFF_BASIC_AUTH }}'\n")
            .count(),
        requests,
        "{plan}"
    );
    assert!(!plan.contains("review") && !plan.contains(&["fix", "ture"].concat()));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("set WEBDIFF_BASIC_AUTH"), "{stderr}");
}

#[test]
fn a_plan_with_no_url_is_an_error() {
    let output = webdiff(&["plan"]);

    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("webdiff plan needs the URL"),
        "{output:?}"
    );
}

#[test]
fn driller_runs_the_plan_against_the_fixture_site() {
    // driller is not a dependency of webdiff. CI has no driller, so the test
    // runs only where driller is on the PATH.
    let Ok(version) = Command::new("driller").arg("--version").output() else {
        eprintln!("driller is not on the PATH: the test does not run driller");
        return;
    };
    assert!(version.status.success());
    let server = FixtureServer::start("staging").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("benchmark.yml");
    let output = webdiff(&[
        "plan",
        &staging_url(&server),
        "--output",
        file.to_str().unwrap(),
        "--users",
        "1",
    ]);
    assert_eq!(output.status.code(), Some(0), "{output:?}");

    // The Base64 form of the credentials, from the Basic Auth header that
    // webdiff makes for the start URL.
    let (_, header) = webdiff::crawl::credentials::split(&staging_url(&server));
    let header = header.expect("the Basic Auth of the start URL");
    let basic = header
        .to_str()
        .unwrap()
        .strip_prefix("Basic ")
        .unwrap()
        .to_owned();
    let run = Command::new("driller")
        .args(["run", "--benchmark", file.to_str().unwrap()])
        .env("WEBDIFF_BASIC_AUTH", &basic)
        .output()
        .expect("run driller");

    let stdout = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success(), "{run:?}");
    assert_eq!(stdout.matches(" 200 OK ").count(), 3, "{stdout}");
    assert!(!stdout.contains(" 401 "), "{stdout}");
}
