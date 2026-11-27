//! Tests of `fetch_page_html_raw` against the fixture sites.

use webdiff::Client;
use webdiff::utils::fetch_page_html_raw;
use webdiff_fixture_server::FixtureServer;

#[tokio::test]
async fn fetches_the_content_of_a_page() {
    let site = FixtureServer::start("site-a").expect("start site-a");
    let page = fetch_page_html_raw(&site.url_for("/about.html"), &Client::new()).await;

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
    let page = fetch_page_html_raw(&site.url_for("/de/produkte/"), &Client::new()).await;

    assert_eq!(page.status_code, 200);
    assert_eq!(page.final_url, Some(site.url_for("/de/products/")));
    assert_eq!(site.requested_paths(), ["/de/produkte/", "/de/products/"]);
}

#[tokio::test]
async fn reports_the_status_of_a_missing_page() {
    let site = FixtureServer::start("site-b").expect("start site-b");
    let page = fetch_page_html_raw(&site.url_for("/team.html"), &Client::new()).await;

    assert_eq!(page.status_code, 404);
    assert!(page.content.is_none(), "an error status gives no content");
}
