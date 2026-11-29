//! Tests of `webdiff::redirects::check` against the redirect routes of
//! site-b (`fixture-server/sites/README.md`).

use webdiff::Client;
use webdiff::redirects::{self, Chain, Options, Outcome};
use webdiff::reqwest::redirect::Policy;
use webdiff::url::Url;
use webdiff_fixture_server::FixtureServer;

/// A client that does not follow redirects, as `check` needs.
fn client() -> Client {
    Client::builder()
        .redirect(Policy::none())
        .build()
        .expect("build the client")
}

/// The check of `path` on `site`, which must end at `expected`.
async fn check(site: &FixtureServer, path: &str, expected: &str, options: &Options) -> Chain {
    let request = Url::parse(&site.url_for(path)).unwrap();
    let expected = Url::parse(&site.url_for(expected)).unwrap();
    redirects::check(&client(), &request, &expected, options, &|_, _| Ok(())).await
}

/// The statuses of the steps of `chain`.
fn statuses(chain: &Chain) -> Vec<Option<u16>> {
    chain.steps.iter().map(|step| step.status).collect()
}

#[tokio::test]
async fn the_redirect_routes_give_each_outcome() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let options = Options::default();
    let cases = [
        ("/de/produkte/", "/de/products/", Outcome::Ok),
        ("/old-contact.html", "/contact.html", Outcome::NotPermanent),
        (
            "/discontinued.html",
            "/discontinued.html",
            Outcome::WrongTarget,
        ),
        ("/chain-1", "/about.html", Outcome::ChainTooLong),
        ("/moved-to-missing", "/missing.html", Outcome::Broken),
        ("/loop-a", "/about.html", Outcome::Loop),
        // A page with no redirect at the expected URL.
        ("/about.html", "/about.html", Outcome::Ok),
    ];
    for (path, expected, outcome) in cases {
        let chain = check(&site, path, expected, &options).await;
        assert_eq!(chain.outcome, outcome, "{path}: {chain:?}");
    }
}

#[tokio::test]
async fn the_chain_has_each_step_with_its_status() {
    let site = FixtureServer::start("site-b").expect("start site-b");

    let chain = check(&site, "/chain-1", "/about.html", &Options::default()).await;

    let paths: Vec<&str> = chain.steps.iter().map(|step| step.url.path()).collect();
    assert_eq!(paths, ["/chain-1", "/chain-2", "/chain-3", "/about.html"]);
    assert_eq!(
        statuses(&chain),
        [Some(301), Some(301), Some(301), Some(200)]
    );
    assert_eq!(chain.redirects(), 3);
    assert_eq!(chain.last_url().path(), "/about.html");
}

#[tokio::test]
async fn a_loop_stops_at_the_first_url_that_comes_back() {
    let site = FixtureServer::start("site-b").expect("start site-b");

    let chain = check(&site, "/loop-a", "/about.html", &Options::default()).await;

    assert_eq!(chain.outcome, Outcome::Loop);
    assert_eq!(chain.steps.len(), 2);
    assert_eq!(chain.steps[1].location.as_ref().unwrap().path(), "/loop-a");
    assert_eq!(site.requested_paths(), ["/loop-a", "/loop-b"]);
}

#[tokio::test]
async fn the_check_stops_after_the_max_steps() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let options = Options {
        max_steps: 2,
        ..Options::default()
    };

    let chain = check(&site, "/chain-1", "/about.html", &options).await;

    // The check follows 2 redirects. The third makes the chain too long, so
    // the check does not request its next URL.
    assert_eq!(chain.outcome, Outcome::ChainTooLong);
    assert_eq!(site.requested_paths(), ["/chain-1", "/chain-2", "/chain-3"]);
}

#[tokio::test]
async fn a_step_that_the_hook_refuses_is_broken() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let request = Url::parse(&site.url_for("/de/produkte/")).unwrap();
    let expected = Url::parse(&site.url_for("/de/products/")).unwrap();

    let chain = redirects::check(
        &client(),
        &request,
        &expected,
        &Options::default(),
        &|next, count| Err(format!("refused {} after {count}", next.path())),
    )
    .await;

    assert_eq!(chain.outcome, Outcome::Broken);
    assert_eq!(
        chain.error.as_deref(),
        Some("refused /de/products/ after 1")
    );
    assert_eq!(site.requested_paths(), ["/de/produkte/"]);
}

#[tokio::test]
async fn a_request_with_no_response_is_broken() {
    // A server that closes each connection with no response.
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a port");
    let addr = listener.local_addr().expect("the address");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            drop(stream);
        }
    });
    let request = Url::parse(&format!("http://{addr}/old")).unwrap();

    let chain = redirects::check(
        &client(),
        &request,
        &request,
        &Options::default(),
        &|_, _| Ok(()),
    )
    .await;

    assert_eq!(chain.outcome, Outcome::Broken);
    assert_eq!(statuses(&chain), [None]);
    assert!(chain.error.is_some());
}

#[tokio::test]
async fn a_chain_of_the_max_steps_is_followed() {
    // `/chain-1` has 3 redirects to `/about.html`.
    let site = FixtureServer::start("site-b").expect("start site-b");
    let options = Options {
        limit: 3,
        max_steps: 3,
        ..Options::default()
    };

    let chain = check(&site, "/chain-1", "/about.html", &options).await;

    assert_eq!(chain.outcome, Outcome::Ok);
}

#[tokio::test]
async fn a_location_with_utf8_bytes_is_followed() {
    // The fixture server sends the target as raw UTF-8 bytes.
    let dir = tempfile::tempdir().expect("make a directory");
    let site = dir.path().join("umlaut");
    std::fs::create_dir_all(site.join("de/über-uns")).expect("make the site");
    std::fs::write(site.join("index.html"), "<html></html>").expect("write");
    std::fs::write(site.join("de/über-uns/index.html"), "<html>über uns</html>").expect("write");
    std::fs::write(
        site.join("_routes.toml"),
        "[[redirect]]\nfrom = \"/de/about-us/\"\nto = \"/de/über-uns/\"\nstatus = 301\n",
    )
    .expect("write the routes");
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.path().to_path_buf(),
        ..Default::default()
    };
    let server = FixtureServer::start_with("umlaut", options).expect("start the site");

    let chain = check(
        &server,
        "/de/about-us/",
        "/de/%C3%BCber-uns/",
        &Options::default(),
    )
    .await;

    assert_eq!(chain.error, None, "{chain:?}");
    assert_eq!(
        chain.steps[0].location.as_ref().unwrap().path(),
        "/de/%C3%BCber-uns/"
    );
    assert_eq!(chain.outcome, Outcome::Ok, "{chain:?}");
}

#[tokio::test]
async fn a_staging_site_behind_basic_auth_keeps_the_credentials() {
    // The staging site needs Basic Auth for each path, also after a
    // redirect on its own origin.
    let dir = tempfile::tempdir().expect("make a directory");
    let site = dir.path().join("guarded");
    std::fs::create_dir_all(&site).expect("make the site");
    std::fs::write(site.join("new.html"), "<html></html>").expect("write");
    std::fs::write(
        site.join("_routes.toml"),
        "[basic_auth]\nuser = \"review\"\npassword = \"fixture\"\n\n\
         [[redirect]]\nfrom = \"/old.html\"\nto = \"/new.html\"\nstatus = 301\n",
    )
    .expect("write the routes");
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.path().to_path_buf(),
        ..Default::default()
    };
    let server = FixtureServer::start_with("guarded", options).expect("start the site");
    let port = server.addr().port();
    let request = Url::parse(&format!("http://review:fixture@127.0.0.1:{port}/old.html")).unwrap();
    let expected = Url::parse(&server.url_for("/new.html")).unwrap();

    let chain = redirects::check(
        &client(),
        &request,
        &expected,
        &Options::default(),
        &|_, _| Ok(()),
    )
    .await;

    assert_eq!(statuses(&chain), [Some(301), Some(200)], "{chain:?}");
    assert_eq!(chain.outcome, Outcome::Ok);
}

#[tokio::test]
async fn a_step_over_the_time_limit_is_broken() {
    // /slow.html answers after 400 ms.
    let site = FixtureServer::start("site-b").expect("start site-b");
    let options = Options {
        timeout: Some(std::time::Duration::from_millis(100)),
        ..Options::default()
    };

    let chain = check(&site, "/slow.html", "/slow.html", &options).await;

    assert_eq!(chain.outcome, Outcome::Broken, "{chain:?}");
    let error = chain.error.unwrap_or_default();
    assert!(
        error.contains("timed out") || error.contains("timeout"),
        "{error}"
    );
}
