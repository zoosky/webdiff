//! Tests of `fetch_page_html_raw` against the fixture sites.

use webdiff::Client;
use webdiff::utils::{FetchError, fetch_page_html_raw};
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

#[tokio::test]
async fn a_failed_request_is_an_error() {
    // b0008: a port with no server. Bind a port, then free it.
    let port = std::net::TcpListener::bind("127.0.0.1:0")
        .and_then(|listener| listener.local_addr())
        .expect("find a free port")
        .port();
    let url = format!("http://127.0.0.1:{port}/");

    let error = fetch_page_html_raw(&url, &Client::new())
        .await
        .expect_err("no server listens");

    assert!(matches!(error, FetchError::Request { .. }), "{error:?}");
    assert!(error.to_string().contains(&url), "{error}");
}

#[tokio::test]
async fn a_body_that_stops_in_the_middle_is_an_error() {
    // b0008: the server announces the full length, sends 100 bytes, and
    // closes the connection.
    let site = FixtureServer::start("site-b").expect("start site-b");

    let error = fetch_page_html_raw(&site.url_for("/truncated.html"), &Client::new())
        .await
        .expect_err("the body is not complete");

    assert!(matches!(error, FetchError::Body { .. }), "{error:?}");
}

#[tokio::test]
async fn a_url_that_is_not_valid_is_an_error() {
    let error = fetch_page_html_raw("not a url", &Client::new())
        .await
        .expect_err("the URL is not valid");

    assert!(matches!(error, FetchError::Url { .. }), "{error:?}");
}
