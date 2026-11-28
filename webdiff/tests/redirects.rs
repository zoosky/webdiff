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

    assert_eq!(chain.outcome, Outcome::ChainTooLong);
    assert_eq!(site.requested_paths(), ["/chain-1", "/chain-2"]);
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
