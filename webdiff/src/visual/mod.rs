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
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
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
    /// The headers of each request of Chrome, for example the
    /// `Authorization` of a staging site, as name and value.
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
    /// The profile directory of this Chrome. Two browsers on one profile
    /// fail, so each one has its own.
    profile: PathBuf,
    options: Options,
}

impl Browser {
    /// Starts a headless Chrome with `options`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Visual`] when Chrome is not found or does not start.
    pub async fn launch(options: Options) -> Result<Self, Error> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let profile = std::env::temp_dir().join(format!(
            "webdiff-chrome-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut config = BrowserConfig::builder()
            .new_headless_mode()
            .window_size(1280, VIEWPORT_HEIGHT)
            .user_data_dir(&profile)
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
        if !self.options.headers.is_empty() {
            let headers: serde_json::Map<String, serde_json::Value> = self
                .options
                .headers
                .iter()
                .map(|(name, value)| (name.clone(), serde_json::Value::from(value.clone())))
                .collect();
            page.execute(SetExtraHttpHeadersParams::new(Headers::new(headers)))
                .await?;
        }
        page.goto(url.as_str()).await?;
        page.evaluate_function(SETTLE).await?;
        page.evaluate_function(style(&self.options.hide)).await?;
        page.screenshot(
            ScreenshotParams::builder()
                .format(CaptureScreenshotFormat::Png)
                .full_page(true)
                .build(),
        )
        .await
    }

    /// Stops Chrome, and removes its profile directory.
    pub async fn close(mut self) {
        let _ = self.browser.close().await;
        let _ = self.browser.wait().await;
        self.handler.abort();
        let _ = std::fs::remove_dir_all(&self.profile);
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
