//! Tests of `fetch_page_html_raw` against the fixture sites.

use std::time::Duration;

use webdiff::Client;
use webdiff::Error;
use webdiff::utils::{Limits, fetch_page_html_raw, fetch_page_html_raw_with};
use webdiff_fixture_server::FixtureServer;

#[tokio::test]
async fn fetches_the_content_of_a_page() {
    let site = FixtureServer::start("site-a").expect("start site-a");
    let page = fetch_page_html_raw(&site.url_for("/about.html"), &Client::new())
        .await
        .expect("fetch the page");

    assert_eq!(page.status_code, 200);
    assert_eq!(page.final_url, None, "no redirect");
    let content = page.content.expect("the page has content");
    let html = std::str::from_utf8(&content).expect("the page is UTF-8");
    assert!(html.contains("<title>About us</title>"), "{html}");
    assert_eq!(site.requested_paths(), ["/about.html"]);
}

#[tokio::test]
async fn reports_the_final_url_after_a_redirect() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let page = fetch_page_html_raw(&site.url_for("/de/produkte/"), &Client::new())
        .await
        .expect("fetch the page");

    assert_eq!(page.status_code, 200);
    assert_eq!(page.final_url, Some(site.url_for("/de/products/")));
    assert_eq!(site.requested_paths(), ["/de/produkte/", "/de/products/"]);
}

#[tokio::test]
async fn reports_the_status_of_a_missing_page() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let page = fetch_page_html_raw(&site.url_for("/team.html"), &Client::new())
        .await
        .expect("fetch the page");

    assert_eq!(page.status_code, 404);
    assert!(page.content.is_none(), "an error status gives no content");
    assert_eq!(page.final_url, None);
}

#[tokio::test]
async fn reports_the_final_url_of_a_redirect_to_a_missing_page() {
    // b0010: the old URL redirects to a page that does not exist.
    let site = FixtureServer::start("site-b").expect("start site-b");
    let page = fetch_page_html_raw(&site.url_for("/moved-to-missing"), &Client::new())
        .await
        .expect("fetch the page");

    assert_eq!(page.status_code, 404);
    assert_eq!(page.final_url, Some(site.url_for("/missing.html")));
    assert_eq!(
        site.requested_paths(),
        ["/moved-to-missing", "/missing.html"]
    );
}

#[tokio::test]
async fn an_other_form_of_the_url_is_no_redirect() {
    // b0009: reqwest adds the `/` path and writes the host in lower case.
    let site = FixtureServer::start("site-a").expect("start site-a");
    let port = site.addr().port();
    for url in [site.url(), format!("http://LocalHost:{port}/")] {
        let page = fetch_page_html_raw(&url, &Client::new())
            .await
            .expect("fetch the page");
        assert_eq!(page.status_code, 200, "{url}");
        assert_eq!(page.final_url, None, "{url}");
    }
    assert_eq!(site.requested_paths(), ["/", "/"]);
}

/// A server that accepts each connection and closes it at once, with no
/// response. Unlike a port that a test frees, no other test can take it.
fn closing_server() -> std::net::SocketAddr {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a port");
    let addr = listener.local_addr().expect("the address of the listener");
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            drop(stream);
        }
    });
    addr
}

#[tokio::test]
async fn a_failed_request_is_an_error_with_no_password() {
    // b0008: the server closes each connection before a response.
    let addr = closing_server();
    let url = format!("http://ci:s3cret@{addr}/");

    let error = fetch_page_html_raw(&url, &Client::new())
        .await
        .expect_err("the server sends no response");

    assert!(matches!(error, Error::Request { .. }), "{error:?}");
    let message = error.to_string();
    assert!(
        message.contains(&format!("http://ci:***@{addr}/")),
        "{message}"
    );
    assert!(!message.contains("s3cret"), "{message}");
    assert!(std::error::Error::source(&error).is_some());
}

#[tokio::test]
async fn a_user_name_and_a_password_in_the_url_are_no_redirect() {
    // reqwest sends them as Basic Auth, and the URL of the response does
    // not have them.
    let site = FixtureServer::start("staging").expect("start staging");
    let port = site.addr().port();
    let url = format!("http://review:fixture@127.0.0.1:{port}/");

    let page = fetch_page_html_raw(&url, &Client::new())
        .await
        .expect("fetch the page");

    assert_eq!(page.status_code, 200);
    assert_eq!(page.final_url, None);
    assert_eq!(site.requested_paths(), ["/"]);
}

#[tokio::test]
async fn the_connection_stays_open_after_an_error_status() {
    // A themed 404 page of 48 KiB, as many sites have. The fetch reads the
    // body of the error status, so the connection goes back to the pool.
    let dir = tempfile::tempdir().expect("make a directory");
    let site = dir.path().join("themed");
    std::fs::create_dir_all(&site).expect("make the site");
    std::fs::write(site.join("index.html"), "<html><body>start</body></html>").expect("write");
    let page = format!("<html><body>{}</body></html>", "x".repeat(48 * 1024));
    std::fs::write(site.join("_404.html"), page).expect("write the 404 page");
    std::fs::write(
        site.join("_routes.toml"),
        "[[status]]\npath = \"/missing\"\ncode = 404\nbody = \"_404.html\"\n",
    )
    .expect("write the routes");
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.path().to_path_buf(),
        ..Default::default()
    };
    let server = FixtureServer::start_with("themed", options).expect("start the site");
    let client = Client::new();
    for _ in 0..3 {
        let page = fetch_page_html_raw(&server.url_for("/missing"), &client)
            .await
            .expect("fetch the page");
        assert_eq!(page.status_code, 404);
    }

    assert_eq!(server.connections(), 1);
}

#[tokio::test]
async fn a_url_with_an_other_scheme_is_an_error() {
    for url in ["ftp://example.com/", "mailto:a@example.com", "data:,x"] {
        let error = fetch_page_html_raw(url, &Client::new())
            .await
            .expect_err("not an http URL");
        assert!(matches!(error, Error::NotHttp { .. }), "{url}: {error:?}");
    }
}

#[tokio::test]
async fn a_body_that_stops_in_the_middle_is_an_error() {
    // b0008: the server announces the full length, sends 100 bytes, and
    // closes the connection.
    let site = FixtureServer::start("site-b").expect("start site-b");

    let error = fetch_page_html_raw(&site.url_for("/truncated.html"), &Client::new())
        .await
        .expect_err("the body is not complete");

    assert!(matches!(error, Error::Body { .. }), "{error:?}");
}

#[tokio::test]
async fn a_url_that_is_not_valid_is_an_error() {
    let error = fetch_page_html_raw("not a url", &Client::new())
        .await
        .expect_err("the URL is not valid");

    assert!(matches!(error, Error::Url { .. }), "{error:?}");
}

#[tokio::test]
async fn a_request_over_its_time_limit_is_an_error() {
    // /slow.html answers after 400 ms.
    let site = FixtureServer::start("site-b").expect("start site-b");
    let url = site.url_for("/slow.html");

    let limits = Limits {
        timeout: Some(Duration::from_millis(100)),
        ..Limits::default()
    };
    let error = fetch_page_html_raw_with(&url, &Client::new(), limits)
        .await
        .unwrap_err();
    assert!(matches!(error, Error::Request { .. }), "{error:?}");

    // The default time limit of 30 s lets the page arrive.
    let page = fetch_page_html_raw(&url, &Client::new()).await.unwrap();
    assert_eq!(page.status_code, 200);
}

#[tokio::test]
async fn a_body_over_the_size_limit_is_an_error() {
    let site = FixtureServer::start("site-a").expect("start site-a");
    let url = site.url_for("/about.html");
    let limits = Limits {
        max_bytes: Some(10),
        ..Limits::default()
    };

    let error = fetch_page_html_raw_with(&url, &Client::new(), limits)
        .await
        .unwrap_err();

    assert!(
        matches!(error, Error::TooLarge { limit: 10, .. }),
        "{error:?}"
    );
}
