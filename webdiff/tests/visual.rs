//! Tests of `webdiff::visual` (f0012) with a headless Chrome and the fixture
//! server. On a machine with no Chrome, each test prints that it skips. In
//! CI (the variable `CI` is set), a missing Chrome is a failure, so CI
//! always runs them.
#![cfg(feature = "visual")]

use std::path::Path;

use webdiff::url::Url;
use webdiff::visual::{Browser, DEFAULT_TOLERANCE, Options, compare};
use webdiff_fixture_server::{FixtureServer, RecordedRequest};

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

/// A page with only a box of 40 × 40 pixels: static, or with `script` that
/// adds it.
fn box_page(script: Option<&str>) -> String {
    const STYLE: &str = "position: absolute; left: 10px; top: 10px; width: 40px; height: 40px; \
                         background: #16a34a";
    match script {
        None => format!(
            "<!doctype html><html><body style=\"margin: 0\"><div style=\"{STYLE}\"></div></body></html>"
        ),
        Some(script) => format!(
            "<!doctype html><html><body style=\"margin: 0\"><script>\
             const add = () => document.body.insertAdjacentHTML('beforeend', '<div style=\"{STYLE}\"></div>');\
             {script}</script></body></html>"
        ),
    }
}

/// Serves the site `name` in `dir` with the files `files` (path and
/// content), with `tls` for HTTPS.
fn serve(dir: &Path, name: &str, files: &[(&str, &str)], tls: bool) -> FixtureServer {
    let root = dir.join(name);
    for (path, content) in files {
        let file = root.join(path);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, content).unwrap();
    }
    std::fs::create_dir_all(&root).unwrap();
    let options = webdiff_fixture_server::Options {
        sites_dir: dir.to_path_buf(),
        tls,
        ..Default::default()
    };
    FixtureServer::start_with(name, options).unwrap()
}

/// The fixture site with the two pages `a.html` and `b.html`. They differ
/// only in the color of the box.
fn site(dir: &Path) -> FixtureServer {
    serve(
        dir,
        "visual",
        &[("a.html", &page("#2563eb")), ("b.html", &page("#16a34a"))],
        false,
    )
}

/// A headless Chrome with `options`, or `None` with a message when no
/// Chrome starts on a machine that is not CI.
async fn launch(options: Options) -> Option<Browser> {
    let ci = std::env::var_os("CI").is_some();
    let options = Options {
        // A CI runner can have no user namespaces for the sandbox of Chrome.
        sandbox: !ci,
        ..options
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

/// [`Options`] with the headers `headers`.
fn with_headers(headers: &[(&str, &str)]) -> Options {
    Options {
        headers: headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
        ..Options::default()
    }
}

/// The value of the header `name` (lowercase) of `request`.
fn header(request: &RecordedRequest, name: &str) -> Option<String> {
    request
        .headers
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

/// The request of `path` to `server`.
fn request(server: &FixtureServer, path: &str) -> RecordedRequest {
    server
        .requests()
        .into_iter()
        .find(|request| request.path == path)
        .unwrap_or_else(|| panic!("no request of {path}"))
}

fn url(server: &FixtureServer, path: &str) -> Url {
    Url::parse(&server.url_for(path)).unwrap()
}

#[tokio::test]
async fn the_diff_image_marks_only_the_changed_element() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(dir.path());
    let Some(browser) = launch(Options::default()).await else {
        return;
    };

    let old = browser
        .screenshot(&url(&server, "/a.html"), 375)
        .await
        .unwrap();
    let new = browser
        .screenshot(&url(&server, "/b.html"), 375)
        .await
        .unwrap();
    let same = browser
        .screenshot(&url(&server, "/a.html"), 375)
        .await
        .unwrap();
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
    let options = Options {
        hide: vec!["#box".to_owned()],
        ..Options::default()
    };
    let Some(browser) = launch(options).await else {
        return;
    };

    let old = browser
        .screenshot(&url(&server, "/a.html"), 768)
        .await
        .unwrap();
    let new = browser
        .screenshot(&url(&server, "/b.html"), 768)
        .await
        .unwrap();
    browser.close().await;

    let diff = compare(&old, &new, DEFAULT_TOLERANCE).unwrap();
    assert_eq!(diff.width, 768);
    assert_eq!(diff.different, 0, "{diff:?}");
}

#[tokio::test]
async fn an_invalid_selector_to_hide_is_an_error() {
    let options = Options {
        hide: vec!["#banner".to_owned(), ".carousel:has(".to_owned()],
        ..Options::default()
    };
    let ci = std::env::var_os("CI").is_some();
    match Browser::launch(Options {
        sandbox: !ci,
        ..options
    })
    .await
    {
        Ok(_) => panic!("an invalid selector must be an error"),
        Err(error)
            if error
                .to_string()
                .contains("not valid CSS selectors: .carousel:has(") => {}
        Err(error) if !ci && error.to_string().contains("Chrome cannot start") => {
            eprintln!("no Chrome, so the test does not run: {error}");
        }
        Err(error) => panic!("{error}"),
    }
}

#[tokio::test]
async fn an_element_of_100vh_keeps_the_height_of_the_viewport() {
    // A hero of 100vh, then 2,000 px of content: the page is 2,900 px high.
    let dir = tempfile::tempdir().unwrap();
    let html = "<!doctype html><html><body style=\"margin: 0\">\
                <div style=\"height: 100vh; background: #2563eb\"></div>\
                <div style=\"height: 2000px; background: #f59e0b\"></div></body></html>";
    let server = serve(dir.path(), "tall", &[("index.html", html)], false);
    let Some(browser) = launch(Options::default()).await else {
        return;
    };

    let png = browser.screenshot(&url(&server, "/"), 375).await.unwrap();
    browser.close().await;

    let image = image::load_from_memory(&png).unwrap().to_rgba8();
    assert_eq!((image.width(), image.height()), (375, 2900));
    assert_eq!(image.get_pixel(10, 899).0, [37, 99, 235, 255]);
    assert_eq!(image.get_pixel(10, 900).0, [245, 158, 11, 255]);
}

#[tokio::test]
async fn the_screenshot_waits_for_a_slow_request() {
    // The box comes after a request of 800 ms, after the load of the page.
    let dir = tempfile::tempdir().unwrap();
    let late = box_page(Some(
        "window.addEventListener('load', () => fetch('/slow.txt').then((r) => r.text()).then(add));",
    ));
    let server = serve(
        dir.path(),
        "slow",
        &[
            ("late.html", &late),
            ("static.html", &box_page(None)),
            ("slow.txt", "slow"),
            (
                "_routes.toml",
                "[[delay]]\npath = \"/slow.txt\"\nms = 800\n",
            ),
        ],
        false,
    );
    let Some(browser) = launch(Options::default()).await else {
        return;
    };

    let late = browser
        .screenshot(&url(&server, "/late.html"), 375)
        .await
        .unwrap();
    let expected = browser
        .screenshot(&url(&server, "/static.html"), 375)
        .await
        .unwrap();
    browser.close().await;

    assert_eq!(compare(&late, &expected, 0).unwrap().different, 0);
}

#[tokio::test]
async fn an_element_that_fades_in_is_visible() {
    let dir = tempfile::tempdir().unwrap();
    let fade = "<!doctype html><html><head><style>\
                @keyframes fade { to { opacity: 1; } }\
                div { position: absolute; left: 10px; top: 10px; width: 40px; height: 40px; \
                background: #16a34a; opacity: 0; animation: fade 5s forwards; }\
                </style></head><body style=\"margin: 0\"><div></div></body></html>";
    let server = serve(
        dir.path(),
        "fade",
        &[("fade.html", fade), ("static.html", &box_page(None))],
        false,
    );
    let Some(browser) = launch(Options::default()).await else {
        return;
    };

    let fade = browser
        .screenshot(&url(&server, "/fade.html"), 375)
        .await
        .unwrap();
    let expected = browser
        .screenshot(&url(&server, "/static.html"), 375)
        .await
        .unwrap();
    browser.close().await;

    assert_eq!(compare(&fade, &expected, 0).unwrap().different, 0);
}

#[tokio::test]
async fn each_screenshot_has_its_own_cookies() {
    // The box shows only on the first visit: the page sets a cookie.
    let dir = tempfile::tempdir().unwrap();
    let first = box_page(Some(
        "if (!document.cookie.includes('seen=1')) { add(); document.cookie = 'seen=1; path=/'; }",
    ));
    let server = serve(dir.path(), "first", &[("index.html", &first)], false);
    let Some(browser) = launch(Options::default()).await else {
        return;
    };

    let one = browser.screenshot(&url(&server, "/"), 375).await.unwrap();
    let two = browser.screenshot(&url(&server, "/"), 375).await.unwrap();
    browser.close().await;

    assert_eq!(compare(&one, &two, 0).unwrap().different, 0);
}

#[tokio::test]
async fn an_error_status_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let server = site(dir.path());
    let Some(browser) = launch(Options::default()).await else {
        return;
    };

    let error = browser
        .screenshot(&url(&server, "/missing.html"), 375)
        .await
        .unwrap_err();
    browser.close().await;

    assert!(error.to_string().contains("HTTP status 404"), "{error}");
}

#[tokio::test]
async fn an_invalid_certificate_is_an_error_unless_accepted() {
    let dir = tempfile::tempdir().unwrap();
    let server = serve(dir.path(), "tls", &[("index.html", &box_page(None))], true);
    let Some(browser) = launch(Options::default()).await else {
        return;
    };
    let refused = browser.screenshot(&url(&server, "/"), 375).await;
    browser.close().await;
    let Some(browser) = launch(Options {
        accept_invalid_certs: true,
        ..Options::default()
    })
    .await
    else {
        return;
    };
    let accepted = browser.screenshot(&url(&server, "/"), 375).await;
    browser.close().await;

    let error = refused.unwrap_err();
    assert!(error.to_string().contains("CERT"), "{error}");
    accepted.unwrap();
}

#[tokio::test]
async fn a_credential_header_goes_only_to_the_origin_of_the_page() {
    // The page on `site` loads an image from `other`, an other origin.
    let dir = tempfile::tempdir().unwrap();
    let other = serve(dir.path(), "other", &[("logo.png", "no image")], false);
    let html = format!(
        "<!doctype html><html><body><img src=\"{}\" width=\"10\" height=\"10\"></body></html>",
        other.url_for("/logo.png")
    );
    let site = serve(dir.path(), "site", &[("index.html", &html)], false);
    let options = with_headers(&[("Authorization", "Basic c2VjcmV0"), ("X-Public", "1")]);
    let Some(browser) = launch(options).await else {
        return;
    };

    browser.screenshot(&url(&site, "/"), 375).await.unwrap();
    browser.close().await;

    let page = request(&site, "/");
    assert_eq!(
        header(&page, "authorization").as_deref(),
        Some("Basic c2VjcmV0")
    );
    assert_eq!(header(&page, "x-public").as_deref(), Some("1"));
    let image = request(&other, "/logo.png");
    assert_eq!(header(&image, "authorization"), None, "{:?}", image.headers);
    assert_eq!(header(&image, "x-public").as_deref(), Some("1"));
}

#[tokio::test]
async fn a_redirect_to_an_other_origin_gets_no_credential_header() {
    // `/start` on `site` redirects to `/landing.html` on `other`.
    let dir = tempfile::tempdir().unwrap();
    let landing = "<!doctype html><html><body><p>Landed.</p></body></html>";
    let other = serve(dir.path(), "other", &[("landing.html", landing)], false);
    let routes = format!(
        "[[redirect]]\nfrom = \"/start\"\nto = \"{}\"\nstatus = 302\n",
        other.url_for("/landing.html")
    );
    let site = serve(dir.path(), "site", &[("_routes.toml", &routes)], false);
    let options = with_headers(&[
        ("Authorization", "Basic c2VjcmV0"),
        ("Cookie", "session=secret"),
        ("X-Public", "1"),
    ]);
    let Some(browser) = launch(options).await else {
        return;
    };

    let error = browser
        .screenshot(&url(&site, "/start"), 375)
        .await
        .unwrap_err();
    browser.close().await;

    // The landing page has no credentials, so its screenshot is an error.
    assert!(error.to_string().contains("on an other origin"), "{error}");
    let start = request(&site, "/start");
    assert_eq!(
        header(&start, "authorization").as_deref(),
        Some("Basic c2VjcmV0")
    );
    assert_eq!(header(&start, "cookie").as_deref(), Some("session=secret"));
    let landing = request(&other, "/landing.html");
    for credential in ["authorization", "cookie"] {
        assert_eq!(
            header(&landing, credential),
            None,
            "{credential}: {:?}",
            landing.headers
        );
    }
    assert_eq!(header(&landing, "x-public").as_deref(), Some("1"));
}

#[tokio::test]
async fn a_cookie_header_joins_the_cookies_of_the_site() {
    // The page sets a cookie in the jar of Chrome, then loads an image of
    // its own origin.
    let dir = tempfile::tempdir().unwrap();
    let html = "<!doctype html><html><body><script>document.cookie = 'consent=0; path=/'; \
                const image = new Image(); image.src = '/after.png'; document.body.appendChild(image);\
                </script></body></html>";
    let site = serve(
        dir.path(),
        "site",
        &[("index.html", html), ("after.png", "no image")],
        false,
    );
    let Some(browser) = launch(with_headers(&[("Cookie", "session=secret")])).await else {
        return;
    };

    browser.screenshot(&url(&site, "/"), 375).await.unwrap();
    browser.close().await;

    let cookie = header(&request(&site, "/after.png"), "cookie");
    assert_eq!(cookie.as_deref(), Some("consent=0; session=secret"));
}

#[tokio::test]
async fn a_mapped_host_reaches_the_server() {
    // `staging.example` has no DNS entry: Chrome maps it to the fixture
    // server, as `--resolve` of the crawl does.
    let dir = tempfile::tempdir().unwrap();
    let server = serve(
        dir.path(),
        "mapped",
        &[("index.html", &box_page(None))],
        false,
    );
    let port = Url::parse(&server.url()).unwrap().port().unwrap();
    let options = Options {
        resolve: vec![("staging.example".to_owned(), "127.0.0.1".parse().unwrap())],
        ..Options::default()
    };
    let Some(browser) = launch(options).await else {
        return;
    };

    let url = Url::parse(&format!("http://staging.example:{port}/")).unwrap();
    let png = browser.screenshot(&url, 375).await;
    browser.close().await;

    png.unwrap();
    let page = request(&server, "/");
    assert_eq!(
        header(&page, "host").as_deref(),
        Some(format!("staging.example:{port}").as_str())
    );
}

#[cfg(all(feature = "crawl", feature = "seo"))]
/// The settings of the screenshots of a snapshot, with the sandbox of
/// [`launch`].
fn screenshots(widths: &[u32], limit: usize) -> webdiff::site::snapshot::Screenshots {
    webdiff::site::snapshot::Screenshots {
        options: Options {
            widths: widths.to_vec(),
            sandbox: std::env::var_os("CI").is_none(),
            ..Options::default()
        },
        limit,
        ..Default::default()
    }
}

#[cfg(all(feature = "crawl", feature = "seo"))]
#[tokio::test]
async fn a_snapshot_keeps_the_screenshots_of_its_html_pages() {
    use webdiff::site::Site;
    use webdiff::site::snapshot::Snapshot;

    let dir = tempfile::tempdir().unwrap();
    // `/old.html` redirects to `/a.html`: it shows the page of `/a.html`, so
    // it gets no screenshot of its own.
    let index = "<!doctype html><html><body><a href=\"/a.html\">a</a> <a href=\"/b.html\">b</a> \
                 <a href=\"/doc.pdf\">doc</a> <a href=\"/old.html\">old</a></body></html>";
    let server = serve(
        dir.path(),
        "shots",
        &[
            ("index.html", index),
            ("a.html", &page("#2563eb")),
            ("b.html", &page("#16a34a")),
            ("doc.pdf", "%PDF-1.4"),
            (
                "_routes.toml",
                "[[redirect]]\nfrom = \"/old.html\"\nto = \"/a.html\"\nstatus = 301\n",
            ),
        ],
        false,
    );
    let take = |widths: &[u32], limit| {
        Snapshot::take(Site::new(url(&server, "/"))).with_screenshots(screenshots(widths, limit))
    };
    let snapshot = match take(&[375, 768], 10).run().await {
        Ok(snapshot) => snapshot,
        Err(error)
            if std::env::var_os("CI").is_none()
                && error.to_string().contains("Chrome cannot start") =>
        {
            eprintln!("no Chrome, so the test does not run: {error}");
            return;
        }
        Err(error) => panic!("{error}"),
    };

    // The three HTML pages at two widths, sorted by URL. The PDF has none.
    let shots: Vec<(String, u32)> = snapshot
        .screenshots()
        .iter()
        .map(|shot| (shot.url.path().to_owned(), shot.width))
        .collect();
    assert_eq!(
        shots,
        [
            ("/".to_owned(), 375),
            ("/".to_owned(), 768),
            ("/a.html".to_owned(), 375),
            ("/a.html".to_owned(), 768),
            ("/b.html".to_owned(), 375),
            ("/b.html".to_owned(), 768),
        ]
    );
    assert!(
        snapshot
            .screenshots()
            .iter()
            .all(|shot| shot.error.is_none())
    );
    let settings = snapshot.screenshot_settings().unwrap();
    assert_eq!(settings.widths, [375, 768]);
    let a = url(&server, "/a.html");
    let png = snapshot.screenshot(&a, 375).unwrap().unwrap();

    let out = dir.path().join("snapshot");
    snapshot.write(&out).unwrap();
    let mut files: Vec<String> = std::fs::read_dir(out.join("screenshots"))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    assert_eq!(files.len(), 6, "{files:?}");
    assert!(
        files
            .iter()
            .any(|file| file.starts_with("a-html_") && file.ends_with("_375.png")),
        "{files:?}"
    );
    let manifest = std::fs::read_to_string(out.join("manifest.json")).unwrap();
    assert!(manifest.contains("\"screenshots\""), "{manifest}");

    // A read gives the same screenshots, and a new write replaces them.
    let read = Snapshot::read(&out).unwrap();
    assert_eq!(read.screenshots(), snapshot.screenshots());
    assert_eq!(read.screenshot(&a, 375).unwrap().unwrap(), png);
    assert!(read.screenshot(&url(&server, "/doc.pdf"), 375).is_none());
    snapshot.write(&out).unwrap();

    // With no directory of the screenshots, for example in a clone of a
    // repository that ignores the PNG files, the rest stays readable.
    std::fs::remove_dir_all(out.join("screenshots")).unwrap();
    let read = Snapshot::read(&out).unwrap();
    assert_eq!(read.screenshots(), snapshot.screenshots());
    assert!(read.screenshot(&a, 375).unwrap().is_err());

    // The limit takes the first pages by URL, and a width that comes again
    // counts once.
    let limited = take(&[375, 375], 2).run().await.unwrap();
    let pages: Vec<&str> = limited
        .screenshots()
        .iter()
        .map(|shot| shot.url.path())
        .collect();
    assert_eq!(pages, ["/", "/a.html"]);
}

#[tokio::test]
async fn a_page_cannot_load_an_other_internal_service() {
    // The page is on `site.example`, which `resolve` maps to loopback. It
    // embeds an image of 127.0.0.1 and a frame of `localhost`, both on an
    // other server: an internal service that is not the host of the page.
    let dir = tempfile::tempdir().unwrap();
    let internal = serve(
        dir.path(),
        "internal",
        &[("secret.png", "secret"), ("frame.html", "<p>secret</p>")],
        false,
    );
    let port = |server: &FixtureServer| Url::parse(&server.url()).unwrap().port().unwrap();
    let html = format!(
        "<!doctype html><html><body><img src=\"http://127.0.0.1:{0}/secret.png\">\
         <iframe src=\"http://localhost:{0}/frame.html\"></iframe></body></html>",
        port(&internal)
    );
    let site = serve(dir.path(), "site", &[("index.html", &html)], false);
    let options = Options {
        resolve: vec![("site.example".to_owned(), "127.0.0.1".parse().unwrap())],
        ..Options::default()
    };
    let Some(browser) = launch(options).await else {
        return;
    };

    // A screenshot of the internal server itself: its host is the page
    // host only in the browser context of that screenshot.
    let own = Url::parse(&internal.url_for("/frame.html")).unwrap();
    browser.screenshot(&own, 375).await.unwrap();
    let page = Url::parse(&format!("http://site.example:{}/", port(&site))).unwrap();
    let png = browser.screenshot(&page, 375).await;
    browser.close().await;

    png.unwrap();
    assert!(site.requested_paths().contains(&"/".to_owned()));
    let paths = internal.requested_paths();
    assert!(!paths.contains(&"/secret.png".to_owned()), "{paths:?}");
    assert_eq!(
        paths.iter().filter(|path| *path == "/frame.html").count(),
        1,
        "{paths:?}"
    );
}

#[tokio::test]
async fn chrome_sends_the_user_agent_of_the_options() {
    let dir = tempfile::tempdir().unwrap();
    let server = serve(
        dir.path(),
        "agent",
        &[("index.html", &box_page(None))],
        false,
    );
    let options = Options {
        user_agent: Some("review-bot/1".to_owned()),
        widths: vec![375, 375],
        ..Options::default()
    };
    let Some(browser) = launch(options).await else {
        return;
    };
    let widths = browser.options().widths.clone();

    browser.screenshot(&url(&server, "/"), 375).await.unwrap();
    browser.close().await;

    assert_eq!(widths, [375]);
    let page = request(&server, "/");
    assert_eq!(header(&page, "user-agent").as_deref(), Some("review-bot/1"));
}

/// A site of four pages for the visual check: `/`, `/a.html`, `/b.html`,
/// with the box of `b.html` in `color`, and `/c.html`, which only the link
/// `/c` reaches, through a redirect.
#[cfg(all(feature = "crawl", feature = "seo"))]
fn three_pages(dir: &Path, name: &str, color: &str) -> FixtureServer {
    let index = "<!doctype html><html><body style=\"margin: 0\"><a href=\"/a.html\">a</a> \
                 <a href=\"/b.html\">b</a> <a href=\"/c\">c</a></body></html>";
    serve(
        dir,
        name,
        &[
            ("index.html", index),
            ("a.html", &page("#2563eb")),
            ("b.html", &page(color)),
            ("c.html", &page("#f59e0b")),
            (
                "_routes.toml",
                "[[redirect]]\nfrom = \"/c\"\nto = \"/c.html\"\nstatus = 301\n",
            ),
        ],
        false,
    )
}

#[cfg(all(feature = "crawl", feature = "seo"))]
#[tokio::test]
async fn the_visual_check_finds_the_changed_page_of_a_site() {
    use webdiff::site::snapshot::Snapshot;
    use webdiff::site::visual::VisualCheck;
    use webdiff::site::{Check, FailClass, Site};

    let dir = tempfile::tempdir().unwrap();
    let before = three_pages(dir.path(), "before", "#16a34a");
    let after = three_pages(dir.path(), "after", "#dc2626");
    let snapshot = match Snapshot::take(Site::new(url(&before, "/")))
        .with_screenshots(screenshots(&[375], 10))
        .run()
        .await
    {
        Ok(snapshot) => snapshot,
        Err(error)
            if std::env::var_os("CI").is_none()
                && error.to_string().contains("Chrome cannot start") =>
        {
            eprintln!("no Chrome, so the test does not run: {error}");
            return;
        }
        Err(error) => panic!("{error}"),
    };
    let options = webdiff::site::Options {
        fail_on: vec![FailClass::Visual],
        ..Default::default()
    };
    let check = VisualCheck {
        options: Options {
            sandbox: std::env::var_os("CI").is_none(),
            ..Options::default()
        },
        images: true,
        ..VisualCheck::default()
    };

    let report = Check::new(snapshot.site(), Site::new(url(&after, "/")), options)
        .with_old_snapshot(snapshot)
        .with_screenshots(check)
        .run()
        .await
        .unwrap();

    let visual = report.visual().unwrap();
    let pairs: Vec<(&str, bool, bool)> = visual
        .pairs
        .iter()
        .map(|pair| (pair.new.path(), pair.changed, pair.images.is_some()))
        .collect();
    // `/c.html` has a screenshot, also though only `/c` links to it.
    assert_eq!(
        pairs,
        [
            ("/", false, false),
            ("/a.html", false, false),
            ("/b.html", true, true),
            ("/c.html", false, false),
        ]
    );
    assert_eq!(visual.pairs[0].share, Some(0.0));
    assert!(
        visual.pairs[2].name.starts_with("b-html_"),
        "{}",
        visual.pairs[2].name
    );
    assert_eq!(report.count(FailClass::Visual), 1);
    assert!(report.failed());
    assert!(report.text().contains(" Visual: 1."), "{}", report.text());
    let json: serde_json::Value = serde_json::from_str(&report.to_json()).unwrap();
    assert_eq!(json["summary"]["visual"], 1);
    assert_eq!(json["results"]["visual"]["pairs"][2]["changed"], true);
}

#[cfg(all(feature = "crawl", feature = "seo"))]
#[tokio::test]
async fn the_visual_check_finds_its_errors_before_the_crawl() {
    use webdiff::site::snapshot::Snapshot;
    use webdiff::site::visual::VisualCheck;
    use webdiff::site::{Check, Site};

    let dir = tempfile::tempdir().unwrap();
    let server = three_pages(dir.path(), "plain", "#16a34a");
    // `/no/chrome` does not start. Each error comes before a request.
    let check = || VisualCheck {
        options: Options {
            chrome: Some("/no/chrome".into()),
            ..Options::default()
        },
        ..VisualCheck::default()
    };
    let site = || Site::new(url(&server, "/"));

    // Two live sites need no snapshot (f0026). Chrome starts before the
    // crawl, so a missing Chrome stops the check with no request.
    let error = Check::new(site(), site(), Default::default())
        .with_screenshots(check())
        .run()
        .await
        .unwrap_err();
    assert!(error.to_string().contains("Chrome cannot start"), "{error}");
    assert!(
        server.requested_paths().is_empty(),
        "{:?}",
        server.requested_paths()
    );
    // A limit of 0 or no width could compare no pair.
    for settings in [
        VisualCheck {
            limit: 0,
            ..check()
        },
        VisualCheck {
            options: Options {
                widths: Vec::new(),
                ..check().options
            },
            ..check()
        },
    ] {
        let error = Check::new(site(), site(), Default::default())
            .with_screenshots(settings)
            .run()
            .await
            .unwrap_err();
        let text = error.to_string();
        assert!(
            text.contains("1 or more") || text.contains("one width"),
            "{text}"
        );
    }

    let snapshot = Snapshot::take(site()).run().await.unwrap();
    let error = Check::new(snapshot.site(), site(), Default::default())
        .with_old_snapshot(snapshot)
        .with_screenshots(check())
        .run()
        .await
        .unwrap_err();
    assert!(error.to_string().contains("has no screenshots"), "{error}");

    // The new site must be live.
    let old = Snapshot::take(site()).run().await.unwrap();
    let new = Snapshot::take(site()).run().await.unwrap();
    let error = Check::new(old.site(), new.site(), Default::default())
        .with_old_snapshot(old)
        .with_new_snapshot(new)
        .with_screenshots(check())
        .run()
        .await
        .unwrap_err();
    assert!(
        error.to_string().contains("need a live new site"),
        "{error}"
    );

    // `fail_on` with `visual` needs the visual check.
    let options = webdiff::site::Options {
        fail_on: vec![webdiff::site::FailClass::Visual],
        ..Default::default()
    };
    let error = Check::new(site(), site(), options).run().await.unwrap_err();
    assert!(
        error.to_string().contains("takes no screenshots"),
        "{error}"
    );
}
