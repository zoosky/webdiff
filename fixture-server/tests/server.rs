//! Tests of the fixture server over real HTTP on loopback.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use reqwest::redirect::Policy;
use reqwest::{Client, Response, StatusCode};
use webdiff_fixture_server::{Error, FixtureServer, Options, SESSION_PASSWORD, SESSION_USER};

/// A client that does not follow redirects, with a known user agent.
fn client() -> Client {
    Client::builder()
        .redirect(Policy::none())
        .user_agent("fixture-test")
        .build()
        .expect("build the client")
}

async fn get(server: &FixtureServer, path: &str) -> Response {
    client()
        .get(server.url_for(path))
        .send()
        .await
        .expect("send the request")
}

fn header(response: &Response, name: &str) -> String {
    response
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or_default()
        .to_owned()
}

#[tokio::test]
async fn serves_pages_with_their_content_types() {
    let site = FixtureServer::start("site-a").expect("start site-a");

    let index = get(&site, "/").await;
    assert_eq!(index.status(), StatusCode::OK);
    assert_eq!(header(&index, "content-type"), "text/html; charset=utf-8");
    let body = index.text().await.expect("read the body");
    assert!(body.contains("<title>Example Shop</title>"), "{body}");
    assert!(
        body.contains(&format!(
            "<link rel=\"canonical\" href=\"{}/\">",
            site.url()
        )),
        "the canonical link is absolute: {body}"
    );

    let robots = get(&site, "/robots.txt").await;
    assert_eq!(header(&robots, "content-type"), "text/plain; charset=utf-8");
    let robots = robots.text().await.expect("read robots.txt");
    assert!(robots.contains("Disallow: /private/"), "{robots}");
    assert!(
        robots.contains(&format!("Sitemap: {}/sitemap.xml", site.url())),
        "{robots}"
    );

    let sitemap = get(&site, "/sitemap.xml").await;
    assert_eq!(header(&sitemap, "content-type"), "application/xml");
    let sitemap = sitemap.text().await.expect("read sitemap.xml");
    assert!(
        sitemap.contains(&format!("<loc>{}/team.html</loc>", site.url())),
        "{sitemap}"
    );

    assert_eq!(get(&site, "/de/produkte/").await.status(), StatusCode::OK);
    assert_eq!(
        get(&site, "/does-not-exist.html").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn does_not_serve_the_route_table() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    assert_eq!(
        get(&site, "/_routes.toml").await.status(),
        StatusCode::NOT_FOUND
    );
}

#[tokio::test]
async fn redirects_with_the_status_and_target_of_the_route_table() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let cases = [
        ("/de/produkte/", 301, "/de/products/"),
        ("/old-contact.html", 302, "/contact.html"),
        ("/temporary-307", 307, "/about.html"),
        ("/permanent-308", 308, "/about.html"),
        ("/chain-1", 301, "/chain-2"),
        ("/chain-2", 301, "/chain-3"),
        ("/chain-3", 301, "/about.html"),
        ("/loop-a", 301, "/loop-b"),
        ("/loop-b", 301, "/loop-a"),
    ];
    for (path, code, location) in cases {
        let response = get(&site, path).await;
        assert_eq!(response.status().as_u16(), code, "{path}");
        assert_eq!(header(&response, "location"), location, "{path}");
    }

    let absolute = get(&site, "/absolute").await;
    assert_eq!(header(&absolute, "location"), site.url_for("/about.html"));
}

#[tokio::test]
async fn a_following_client_reaches_the_end_of_a_chain_and_stops_at_a_loop() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let follow = Client::new();

    let end = follow
        .get(site.url_for("/chain-1"))
        .send()
        .await
        .expect("follow the chain");
    assert_eq!(end.status(), StatusCode::OK);
    assert_eq!(end.url().path(), "/about.html");

    let error = follow
        .get(site.url_for("/loop-a"))
        .send()
        .await
        .expect_err("a redirect loop is an error");
    assert!(error.is_redirect(), "{error}");
}

#[tokio::test]
async fn status_rules_give_their_code() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    assert_eq!(
        get(&site, "/error").await.status(),
        StatusCode::INTERNAL_SERVER_ERROR
    );
    assert_eq!(get(&site, "/gone").await.status(), StatusCode::GONE);
}

#[tokio::test]
async fn delays_the_page_of_a_delay_rule() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let start = Instant::now();
    let response = get(&site, "/slow.html").await;
    assert_eq!(response.status(), StatusCode::OK);
    assert!(
        start.elapsed() >= Duration::from_millis(400),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn applies_the_global_delay_of_the_options() {
    let options = Options {
        delay: Duration::from_millis(200),
        ..Options::default()
    };
    let site = FixtureServer::start_with("site-a", options).expect("start site-a");
    let start = Instant::now();
    assert_eq!(get(&site, "/").await.status(), StatusCode::OK);
    assert!(
        start.elapsed() >= Duration::from_millis(200),
        "{:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn truncates_the_body_of_a_truncate_rule() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let response = get(&site, "/truncated.html").await;
    assert_eq!(response.status(), StatusCode::OK);
    let announced: usize = header(&response, "content-length")
        .parse()
        .expect("a content-length header");
    assert!(
        announced > 100,
        "the page is longer than the cut: {announced}"
    );
    let body = response.bytes().await;
    assert!(body.is_err(), "an incomplete body is an error: {body:?}");
}

#[tokio::test]
async fn basic_auth_protects_every_path_of_the_staging_site() {
    let site = FixtureServer::start("staging").expect("start staging");

    let anonymous = get(&site, "/").await;
    assert_eq!(anonymous.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(
        header(&anonymous, "www-authenticate"),
        "Basic realm=\"fixture\""
    );
    assert_eq!(
        get(&site, "/login").await.status(),
        StatusCode::UNAUTHORIZED
    );

    let wrong = client()
        .get(site.url())
        .basic_auth("review", Some("wrong"))
        .send()
        .await
        .expect("send the request");
    assert_eq!(wrong.status(), StatusCode::UNAUTHORIZED);

    let right = client()
        .get(site.url())
        .basic_auth("review", Some("fixture"))
        .send()
        .await
        .expect("send the request");
    assert_eq!(right.status(), StatusCode::OK);
    assert!(
        right
            .text()
            .await
            .expect("read the body")
            .contains("<title>Staging</title>")
    );
}

#[tokio::test]
async fn records_each_request_with_its_headers() {
    let site = FixtureServer::start("site-a").expect("start site-a");
    get(&site, "/about.html?x=1").await;
    get(&site, "/missing").await;

    let requests = site.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].method, "GET");
    assert_eq!(requests[0].path, "/about.html");
    assert_eq!(requests[0].query.as_deref(), Some("x=1"));
    assert_eq!(requests[0].header("User-Agent"), Some("fixture-test"));
    assert_eq!(site.requested_paths(), ["/about.html", "/missing"]);

    site.clear_requests();
    assert!(site.requests().is_empty());
}

#[tokio::test]
async fn records_a_request_that_basic_auth_refuses() {
    let site = FixtureServer::start("staging").expect("start staging");
    assert_eq!(get(&site, "/").await.status(), StatusCode::UNAUTHORIZED);
    assert_eq!(site.requested_paths(), ["/"]);
}

#[tokio::test]
async fn keeps_the_cookie_session_of_the_driller_server() {
    let site = FixtureServer::start("site-a").expect("start site-a");
    assert_eq!(get(&site, "/counter").await.status(), StatusCode::FORBIDDEN);
    let wrong = format!("/login?user={SESSION_USER}&password=wrong");
    assert_eq!(get(&site, &wrong).await.status(), StatusCode::FORBIDDEN);

    let login = get(
        &site,
        &format!("/login?user={SESSION_USER}&password={SESSION_PASSWORD}"),
    )
    .await;
    assert_eq!(login.status(), StatusCode::OK);
    let cookie = header(&login, "set-cookie");
    assert_eq!(cookie, "sid=s0; Path=/");
    assert_eq!(login.text().await.expect("read the body"), "Welcome!");

    for expected in [2, 3] {
        let counter = client()
            .get(site.url_for("/counter"))
            .header("cookie", "sid=s0")
            .send()
            .await
            .expect("send the request");
        assert_eq!(
            counter.text().await.expect("read the body"),
            format!("{{\"counter\":{expected}}}")
        );
    }
}

#[test]
fn servers_started_in_parallel_receive_different_ports() {
    let starts: Vec<_> = (0..8)
        .map(|i| {
            std::thread::spawn(move || {
                let site = if i % 2 == 0 { "site-a" } else { "site-b" };
                FixtureServer::start(site).expect("start a server")
            })
        })
        .collect();
    let servers: Vec<FixtureServer> = starts
        .into_iter()
        .map(|start| start.join().expect("join the start thread"))
        .collect();

    let ports: HashSet<u16> = servers.iter().map(|s| s.addr().port()).collect();
    assert_eq!(ports.len(), servers.len(), "each server has its own port");

    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("build a runtime");
    runtime.block_on(async {
        for (i, server) in servers.iter().enumerate() {
            // Only site-a has /team.html.
            let expected = if i % 2 == 0 {
                StatusCode::OK
            } else {
                StatusCode::NOT_FOUND
            };
            assert_eq!(
                get(server, "/team.html").await.status(),
                expected,
                "server {i}"
            );
        }
    });
}

#[test]
fn stops_when_the_handle_is_dropped() {
    let site = FixtureServer::start("site-a").expect("start site-a");
    let addr = site.addr();
    drop(site);
    let connect = std::net::TcpStream::connect_timeout(&addr, Duration::from_secs(1));
    assert!(connect.is_err(), "the port is closed after the drop");
}

#[test]
fn an_unknown_site_is_an_error() {
    match FixtureServer::start("no-such-site") {
        Err(Error::UnknownSite { name, .. }) => assert_eq!(name, "no-such-site"),
        other => panic!("expected UnknownSite, got {other:?}"),
    }
}

#[test]
fn an_invalid_route_table_is_an_error() {
    let sites = tempfile::tempdir().expect("create a temporary directory");
    let site = sites.path().join("broken");
    std::fs::create_dir(&site).expect("create the site directory");
    std::fs::write(
        site.join("_routes.toml"),
        "[[redirect]]\nfrom = \"/a\"\nto = \"/b\"\nstatus = 200\n",
    )
    .expect("write the route table");

    let options = Options {
        sites_dir: sites.path().to_path_buf(),
        ..Options::default()
    };
    match FixtureServer::start_with("broken", options) {
        Err(Error::Routes { message, .. }) => {
            assert!(message.contains("not a redirect status"), "{message}");
        }
        other => panic!("expected Routes, got {other:?}"),
    }
}

#[tokio::test]
async fn the_log_counts_the_connections() {
    let server = FixtureServer::start("site-a").expect("start site-a");

    // One client keeps its connection alive for both requests.
    let shared = client();
    for path in ["/", "/about.html"] {
        let response = shared
            .get(server.url_for(path))
            .send()
            .await
            .expect("send the request");
        response.bytes().await.expect("read the body");
    }
    assert_eq!(server.connections(), 1);

    // A new client opens a new connection.
    get(&server, "/faq.html").await;
    assert_eq!(server.connections(), 2);
    assert!(server.requests().iter().all(|r| r.connection.is_some()));
}

#[test]
fn a_connection_with_no_request_counts() {
    let server = FixtureServer::start("site-a").expect("start site-a");

    let stream = std::net::TcpStream::connect(server.addr()).expect("connect");
    drop(stream);

    // The server accepts the connection on its own thread.
    let deadline = Instant::now() + Duration::from_secs(5);
    while server.connections() == 0 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.connections(), 1);
    assert!(server.requests().is_empty());

    server.clear_requests();
    assert_eq!(server.connections(), 0);
}

#[tokio::test]
async fn a_tls_server_serves_https_with_a_certificate_that_a_client_refuses() {
    let options = Options {
        tls: true,
        ..Default::default()
    };
    let server = FixtureServer::start_with("site-a", options).expect("start site-a with TLS");
    assert!(
        server.url().starts_with("https://127.0.0.1:"),
        "{}",
        server.url()
    );

    // A default client refuses the self-signed certificate. The connection
    // counts, and it sends no request.
    let refused = client().get(server.url_for("/")).send().await;
    assert!(refused.is_err(), "{refused:?}");
    assert!(server.requested_paths().is_empty());
    assert_eq!(server.connections(), 1);

    // A client that accepts a certificate that is not valid gets the page.
    // The certificate is for `localhost` too.
    let accepting = Client::builder()
        .danger_accept_invalid_certs(true)
        .build()
        .expect("build the client");
    let url = format!("https://localhost:{}/", server.addr().port());
    let response = accepting.get(url).send().await.expect("send the request");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(server.requested_paths(), ["/"]);
}

#[tokio::test]
async fn a_tls_server_writes_https_into_its_pages_and_redirects() {
    let options = Options {
        tls: true,
        ..Default::default()
    };
    let server = FixtureServer::start_with("site-b", options).expect("start site-b with TLS");
    let client = Client::builder()
        .danger_accept_invalid_certs(true)
        .redirect(Policy::none())
        .build()
        .expect("build the client");

    // A connection that sends nothing does not stop the other connections.
    let _silent = tokio::net::TcpStream::connect(server.addr())
        .await
        .expect("connect");

    let started = Instant::now();
    let response = client
        .get(server.url_for("/absolute"))
        .send()
        .await
        .expect("send the request");
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "{:?}",
        started.elapsed()
    );
    assert_eq!(response.status(), StatusCode::MOVED_PERMANENTLY);
    let location = header(&response, "location");
    assert!(location.starts_with("https://"), "{location}");
}
