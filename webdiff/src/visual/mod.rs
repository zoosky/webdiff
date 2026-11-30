//! The visual check of a site (f0012): full-page screenshots in headless
//! Chrome, and their comparison, pixel by pixel. The feature `visual`, off
//! by default, gives this module, so the default build needs no Chrome.
//!
//! A redesign changes the look of each page. So the main use is a
//! regression check: the screenshots of a site against those of a snapshot
//! of the same site (f0013).
//!
//! - [`Browser`] drives Chrome through the Chrome DevTools Protocol. It takes
//!   a screenshot of the whole page at a viewport width, after the network
//!   is idle, with the hidden elements of [`Options::hide`].
//! - [`compare`] compares two screenshots, with a tolerance for
//!   anti-aliasing, and gives a [`Diff`] with a diff image.
//!
//! Chrome loads each resource of a page, also from an other host. The guard
//! of the crawl does not apply to it, so take screenshots only of sites that
//! you trust.
//!
//! # Example
//!
//! ```no_run
//! use webdiff::url::Url;
//! use webdiff::visual::{Browser, DEFAULT_TOLERANCE, Options, compare};
//!
//! # async fn run() -> webdiff::Result<()> {
//! let browser = Browser::launch(Options::default()).await?;
//! let url = Url::parse("https://www.example.com/").unwrap();
//! let before = browser.screenshot(&url, 375).await?;
//! let after = browser.screenshot(&url, 375).await?;
//! browser.close().await;
//! let diff = compare(&before, &after, DEFAULT_TOLERANCE)?;
//! println!("{:.2} % of the pixels differ", diff.share() * 100.0);
//! # Ok(())
//! # }
//! ```

mod diff;

use std::path::PathBuf;
use std::time::Duration;

use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::fetch::{
    ContinueRequestParams, EnableParams, EventRequestPaused, HeaderEntry, RequestPattern,
    RequestStage,
};
use chromiumoxide::cdp::browser_protocol::network::{Headers, SetExtraHttpHeadersParams};
use chromiumoxide::cdp::browser_protocol::page::CaptureScreenshotFormat;
use chromiumoxide::page::ScreenshotParams;
use chromiumoxide::{BrowserConfig, Page};
use futures_util::StreamExt;
use url::Url;

pub use diff::{DEFAULT_TOLERANCE, Diff, compare};

use crate::Error;

/// The viewport widths of the default [`Options`], in CSS pixels: a phone, a
/// tablet, and a desktop.
pub const DEFAULT_WIDTHS: [u32; 3] = [375, 768, 1280];

/// The height of the viewport. A full-page screenshot covers the whole
/// page, so the height decides only what the page sees as its viewport.
const VIEWPORT_HEIGHT: u32 = 900;

/// The settings of the screenshots.
#[derive(Clone, Debug)]
pub struct Options {
    /// The viewport widths, in CSS pixels. The default is
    /// [`DEFAULT_WIDTHS`].
    pub widths: Vec<u32>,
    /// CSS selectors of the elements to hide, for example a cookie banner or
    /// a carousel. They keep their place, so the layout stays, and their
    /// pixels do not count as a difference.
    pub hide: Vec<String>,
    /// The headers of the requests of Chrome, as name and value. As in the
    /// crawl, a credential header (`Authorization`, `Cookie`, or
    /// `Proxy-Authorization`), for example of a staging site, goes only to
    /// the origin of the page. An other header goes with each request, also
    /// to an other host.
    pub headers: Vec<(String, String)>,
    /// The Chrome executable, or `None` for a search in the usual places.
    pub chrome: Option<PathBuf>,
    /// False to start Chrome with `--no-sandbox`, for example in a container
    /// that has no user namespaces.
    pub sandbox: bool,
    /// The longest time for one screenshot: the load, the wait for the
    /// network, and the capture.
    pub timeout: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            widths: DEFAULT_WIDTHS.to_vec(),
            hide: Vec::new(),
            headers: Vec::new(),
            chrome: None,
            sandbox: true,
            timeout: Duration::from_secs(30),
        }
    }
}

/// A headless Chrome for screenshots. Close it with [`Browser::close`].
pub struct Browser {
    browser: chromiumoxide::Browser,
    handler: tokio::task::JoinHandle<()>,
    /// The profile directory of this Chrome, with a random name and mode
    /// 0700. Two browsers on one profile fail, so each one has its own. A
    /// drop removes it.
    profile: tempfile::TempDir,
    options: Options,
}

impl Browser {
    /// Starts a headless Chrome with `options`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Visual`] when Chrome is not found or does not start.
    pub async fn launch(options: Options) -> Result<Self, Error> {
        let profile = tempfile::Builder::new()
            .prefix("webdiff-chrome-")
            .tempdir()
            .map_err(|error| Error::Visual {
                reason: format!("no profile directory for Chrome: {error}"),
            })?;
        let mut config = BrowserConfig::builder()
            .new_headless_mode()
            .window_size(1280, VIEWPORT_HEIGHT)
            .user_data_dir(profile.path())
            .request_timeout(options.timeout);
        if !options.sandbox {
            config = config.no_sandbox();
        }
        if let Some(chrome) = &options.chrome {
            config = config.chrome_executable(chrome);
        }
        let config = config.build().map_err(|reason| Error::Visual {
            reason: format!("Chrome cannot start: {reason}"),
        })?;
        let (browser, mut events) =
            chromiumoxide::Browser::launch(config)
                .await
                .map_err(|error| Error::Visual {
                    reason: format!("Chrome cannot start: {error}"),
                })?;
        // The handler reads the messages of Chrome. Without it, no command
        // gets an answer.
        let handler = tokio::spawn(async move {
            while let Some(event) = events.next().await {
                if event.is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            browser,
            handler,
            profile,
            options,
        })
    }

    /// The settings of the browser.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// A full-page screenshot of `url` as PNG, with a viewport of `width`
    /// CSS pixels. The page counts as loaded when its fonts are ready and it
    /// loads no new resource for 250 ms. The elements of [`Options::hide`]
    /// are hidden, and the animations stop.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Visual`] when the page does not load, or when the
    /// screenshot takes longer than [`Options::timeout`].
    pub async fn screenshot(&self, url: &Url, width: u32) -> Result<Vec<u8>, Error> {
        let fail = |what: &str, error: &dyn std::fmt::Display| Error::Visual {
            reason: format!("{what} of {}: {error}", crate::utils::shown(url)),
        };
        let page = self
            .browser
            .new_page("about:blank")
            .await
            .map_err(|error| fail("a page for the screenshot", &error))?;
        let shot =
            tokio::time::timeout(self.options.timeout, self.capture(&page, url, width)).await;
        let _ = page.close().await;
        match shot {
            Ok(Ok(png)) => Ok(png),
            Ok(Err(error)) => Err(fail("the screenshot", &error)),
            Err(_) => Err(fail(
                "the screenshot",
                &format!("it takes longer than {} s", self.options.timeout.as_secs()),
            )),
        }
    }

    /// The steps of [`Browser::screenshot`] on `page`.
    async fn capture(
        &self,
        page: &Page,
        url: &Url,
        width: u32,
    ) -> Result<Vec<u8>, chromiumoxide::error::CdpError> {
        page.execute(SetDeviceMetricsOverrideParams::new(
            width,
            VIEWPORT_HEIGHT,
            1.0,
            false,
        ))
        .await?;
        let (private, public): (Vec<_>, Vec<_>) = self
            .options
            .headers
            .iter()
            .cloned()
            .partition(|(name, _)| is_credential(name));
        if !public.is_empty() {
            let headers: serde_json::Map<String, serde_json::Value> = public
                .into_iter()
                .map(|(name, value)| (name, serde_json::Value::from(value)))
                .collect();
            page.execute(SetExtraHttpHeadersParams::new(Headers::new(headers)))
                .await?;
        }
        let guard = if private.is_empty() {
            None
        } else {
            Some(credentials(page, url, private).await?)
        };
        page.goto(url.as_str()).await?;
        page.evaluate_function(SETTLE).await?;
        page.evaluate_function(style(&self.options.hide)).await?;
        let shot = page
            .screenshot(
                ScreenshotParams::builder()
                    .format(CaptureScreenshotFormat::Png)
                    .full_page(true)
                    .build(),
            )
            .await;
        drop(guard);
        shot
    }

    /// Stops Chrome, and removes its profile directory.
    pub async fn close(self) {
        let Self {
            mut browser,
            handler,
            profile,
            ..
        } = self;
        let _ = browser.close().await;
        let _ = browser.wait().await;
        handler.abort();
        // Chrome has ended, so its profile directory can go.
        let _ = profile.close();
    }
}

/// True for a header that carries credentials: `Authorization`, `Cookie`,
/// or `Proxy-Authorization`, as in the crawl.
fn is_credential(name: &str) -> bool {
    ["authorization", "cookie", "proxy-authorization"]
        .iter()
        .any(|credential| name.eq_ignore_ascii_case(credential))
}

/// Ends the task of [`credentials`] when the screenshot ends.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Adds the credential headers `private` to each request of `page` on the
/// origin of `url`, and to no other request. Chrome pauses each request
/// (`Fetch.requestPaused`), and a task continues it with the headers of
/// [`rewrite`]. A redirect to an other origin is a new request, so it gets
/// no credentials either.
async fn credentials(
    page: &Page,
    url: &Url,
    private: Vec<(String, String)>,
) -> Result<AbortOnDrop, chromiumoxide::error::CdpError> {
    let mut paused = page.event_listener::<EventRequestPaused>().await?;
    page.execute(
        EnableParams::builder()
            .pattern(
                RequestPattern::builder()
                    .url_pattern("*")
                    .request_stage(RequestStage::Request)
                    .build(),
            )
            .build(),
    )
    .await?;
    let page = page.clone();
    let origin = url.origin();
    let task = tokio::spawn(async move {
        while let Some(event) = paused.next().await {
            let mut params = ContinueRequestParams::new(event.request_id.clone());
            let same =
                Url::parse(&event.request.url).is_ok_and(|request| request.origin() == origin);
            if let Some(headers) = rewrite(event.request.headers.inner(), same, &private) {
                params.headers = Some(
                    headers
                        .into_iter()
                        .map(|(name, value)| HeaderEntry::new(name, value))
                        .collect(),
                );
            }
            let _ = page.execute(params).await;
        }
    });
    Ok(AbortOnDrop(task))
}

/// The headers of a paused request with the request headers `headers` (a
/// JSON object), or `None` to continue the request with no change:
///
/// - A request on the origin of the page (`same_origin`) gets the
///   credential headers `private`, in place of a header with the same name.
/// - A request of an other origin loses each header with a name of
///   `private`. Chrome can keep the headers of a request across a redirect,
///   so a redirect to an other origin could carry them. An other request
///   has no change.
fn rewrite(
    headers: &serde_json::Value,
    same_origin: bool,
    private: &[(String, String)],
) -> Option<Vec<(String, String)>> {
    let mut list: Vec<(String, String)> = headers
        .as_object()
        .map(|map| {
            map.iter()
                .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let count = list.len();
    list.retain(|(name, _)| {
        !private
            .iter()
            .any(|(credential, _)| credential.eq_ignore_ascii_case(name))
    });
    if same_origin {
        list.extend(private.iter().cloned());
        Some(list)
    } else {
        (list.len() != count).then_some(list)
    }
}

/// Waits for the fonts, and until the page loads no new resource for
/// 250 ms, at most 10 s.
const SETTLE: &str = "async () => {
    if (document.fonts) { await document.fonts.ready; }
    let last = -1;
    for (let i = 0; i < 40; i++) {
        const count = performance.getEntriesByType('resource').length;
        if (count === last) { break; }
        last = count;
        await new Promise((resolve) => setTimeout(resolve, 250));
    }
    return true;
}";

/// A function that adds a style: the elements of `hide` become invisible,
/// in their place, and each animation, transition, and caret stops. The
/// selectors go into the script as a JSON string, so they cannot break it.
fn style(hide: &[String]) -> String {
    let mut css = String::from(
        "*, *::before, *::after { animation: none !important; transition: none !important; caret-color: transparent !important; }",
    );
    if !hide.is_empty() {
        css.push_str(&format!(
            " {} {{ visibility: hidden !important; }}",
            hide.join(", ")
        ));
    }
    let css = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".to_owned());
    format!(
        "() => {{ const style = document.createElement('style'); style.textContent = {css}; (document.head || document.documentElement).appendChild(style); return true; }}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private() -> Vec<(String, String)> {
        vec![("Authorization".to_owned(), "Basic c2VjcmV0".to_owned())]
    }

    #[test]
    fn a_request_of_the_page_origin_gets_the_credentials() {
        let headers = serde_json::json!({"Accept": "*/*", "authorization": "Basic old"});

        let rewritten = rewrite(&headers, true, &private()).unwrap();

        assert_eq!(
            rewritten,
            [
                ("Accept".to_owned(), "*/*".to_owned()),
                ("Authorization".to_owned(), "Basic c2VjcmV0".to_owned()),
            ]
        );
    }

    #[test]
    fn a_request_of_an_other_origin_loses_a_carried_credential() {
        let headers = serde_json::json!({"Accept": "*/*", "AUTHORIZATION": "Basic c2VjcmV0"});

        let rewritten = rewrite(&headers, false, &private()).unwrap();

        assert_eq!(rewritten, [("Accept".to_owned(), "*/*".to_owned())]);
    }

    #[test]
    fn a_request_of_an_other_origin_with_no_credential_has_no_change() {
        // A cookie of the browser is not a header of the options, so it stays.
        let headers = serde_json::json!({"Accept": "*/*", "Cookie": "jar=1"});

        assert_eq!(rewrite(&headers, false, &private()), None);
    }

    #[test]
    fn the_style_hides_the_selectors_as_a_json_string() {
        let script = style(&["#banner".to_owned(), "div[data-x=\"a'b\"]".to_owned()]);
        assert!(
            script.contains(r#"#banner, div[data-x=\"a'b\"] { visibility: hidden !important; }"#),
            "{script}"
        );
        assert!(style(&[]).contains("animation: none"));
        assert!(!style(&[]).contains("visibility"));
    }
}
