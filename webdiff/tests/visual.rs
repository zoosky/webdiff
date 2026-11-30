//! Tests of `webdiff::visual` (f0012) with a headless Chrome and the fixture
//! server. On a machine with no Chrome, each test prints that it skips. In
//! CI (the variable `CI` is set), a missing Chrome is a failure, so CI
//! always runs them.
#![cfg(feature = "visual")]

use webdiff::url::Url;
use webdiff::visual::{Browser, DEFAULT_TOLERANCE, Options, compare};
use webdiff_fixture_server::FixtureServer;

/// The box of the page: its place and its size, in CSS pixels.
const BOX: (u32, u32, u32, u32) = (40, 60, 50, 30);

/// A page with a text, and a box of `color` at [`BOX`].
fn page(color: &str) -> String {
    let (x, y, width, height) = BOX;
    format!(
        "<!doctype html><html><head><style>body {{ margin: 0; background: #fff; }}</style></head>\
         <body><p style=\"margin: 0; padding: 8px; font: 16px sans-serif\">The same text on both pages.</p>\
         <div id=\"box\" style=\"position: absolute; left: {x}px; top: {y}px; width: {width}px; \
         height: {height}px; background: {color}\"></div></body></html>"
    )
}

/// A fixture site with the two pages `a.html` and `b.html`. They differ only
/// in the color of the box.
fn site(dir: &std::path::Path) -> FixtureServer {
    let root = dir.join("visual");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("a.html"), page("#2563eb")).unwrap();
    std::fs::write(root.join("b.html"), page("#16a34a")).unwrap();
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.to_path_buf(),
        ..Default::default()
    };
    FixtureServer::start_with("visual", options).unwrap()
}

/// A headless Chrome with `hide`, or `None` with a message when no Chrome
/// starts on a machine that is not CI.
async fn browser(hide: &[&str]) -> Option<Browser> {
    let ci = std::env::var_os("CI").is_some();
    let options = Options {
        hide: hide.iter().map(|selector| (*selector).to_owned()).collect(),
        // A CI runner can have no user namespaces for the sandbox of Chrome.
        sandbox: !ci,
        ..Options::default()
    };
    match Browser::launch(options).await {
        Ok(browser) => Some(browser),
        Err(error) if !ci => {
            eprintln!("no Chrome, so the test does not run: {error}");
            None
        }
        Err(error) => panic!("CI must have Chrome: {error}"),
    }
}

#[tokio::test]
async fn the_diff_image_marks_only_the_changed_element() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(dir.path());
    let Some(browser) = browser(&[]).await else {
        return;
    };
    let url = |path: &str| Url::parse(&server.url_for(path)).unwrap();

    let old = browser.screenshot(&url("/a.html"), 375).await.unwrap();
    let new = browser.screenshot(&url("/b.html"), 375).await.unwrap();
    let same = browser.screenshot(&url("/a.html"), 375).await.unwrap();
    browser.close().await;

    let diff = compare(&old, &new, DEFAULT_TOLERANCE).unwrap();
    let (x0, y0, width, height) = BOX;
    assert_eq!(diff.width, 375);
    assert_eq!(diff.different, u64::from(width * height), "{diff:?}");
    let image = image::load_from_memory(&diff.image).unwrap().to_rgba8();
    for (x, y, pixel) in image.enumerate_pixels() {
        let inside = (x0..x0 + width).contains(&x) && (y0..y0 + height).contains(&y);
        let marked = pixel.0 == [220, 38, 38, 255];
        assert_eq!(marked, inside, "{x},{y}");
    }
    // Two screenshots of one page are the same.
    assert_eq!(
        compare(&old, &same, DEFAULT_TOLERANCE).unwrap().different,
        0
    );
}

#[tokio::test]
async fn a_hidden_element_does_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(dir.path());
    let Some(browser) = browser(&["#box"]).await else {
        return;
    };
    let url = |path: &str| Url::parse(&server.url_for(path)).unwrap();

    let old = browser.screenshot(&url("/a.html"), 768).await.unwrap();
    let new = browser.screenshot(&url("/b.html"), 768).await.unwrap();
    browser.close().await;

    let diff = compare(&old, &new, DEFAULT_TOLERANCE).unwrap();
    assert_eq!(diff.width, 768);
    assert_eq!(diff.different, 0, "{diff:?}");
}
