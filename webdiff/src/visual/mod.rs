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
//!   is idle, with the hidden elements of [`Options::hide`]. Each screenshot
//!   has its own browser context, so no cookie or cache of an earlier page
//!   changes it.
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
mod headers;
mod page;

use std::net::IpAddr;
use std::path::PathBuf;
use std::time::Duration;

use chromiumoxide::BrowserConfig;
use chromiumoxide::cdp::browser_protocol::target::{
    CreateBrowserContextParams, CreateTargetParams,
};
use futures_util::StreamExt;
use url::Url;

pub use diff::{DEFAULT_TOLERANCE, Diff, compare};

use crate::Error;
use crate::utils::shown;

/// The viewport widths of the default [`Options`], in CSS pixels: a phone, a
/// tablet, and a desktop.
pub const DEFAULT_WIDTHS: [u32; 3] = [375, 768, 1280];

/// The largest viewport width, in CSS pixels: the width of a 4K screen.
pub const MAX_WIDTH: u32 = 3840;

/// The largest height of a screenshot, in CSS pixels. A longer page gives a
/// screenshot of its top part. The limit keeps the size of the images and
/// of their comparison in memory to some hundred megabytes.
pub const MAX_HEIGHT: u32 = 16_384;

/// The height of the viewport. A screenshot covers the whole page, so the
/// height decides only what the page sees as its viewport, for example for
/// an element with a height of `100vh`.
const VIEWPORT_HEIGHT: u32 = 900;

/// The longest wait for Chrome to close a browser context, or to stop.
const CLOSE_LIMIT: Duration = Duration::from_secs(5);

/// The settings of the screenshots.
#[derive(Clone, Debug)]
pub struct Options {
    /// The viewport widths, in CSS pixels, from 1 to [`MAX_WIDTH`]. The
    /// default is [`DEFAULT_WIDTHS`].
    pub widths: Vec<u32>,
    /// CSS selectors of the elements to hide, for example a cookie banner or
    /// a carousel. They keep their place, so the layout stays, and their
    /// pixels do not count as a difference.
    pub hide: Vec<String>,
    /// The headers of the requests of Chrome, as name and value. As in the
    /// crawl, a credential header (`Authorization`, `Cookie`, or
    /// `Proxy-Authorization`), for example of a staging site, goes only to
    /// the origin of the page. The cookies of a `Cookie` header join the
    /// cookies that the site sets. An other header goes with each request,
    /// also to an other host.
    pub headers: Vec<(String, String)>,
    /// Host names that Chrome maps to an address, in place of a DNS answer,
    /// as the option `resolve` of the crawl: for example a staging site
    /// before its DNS change. A mapping applies to each port of the host.
    pub resolve: Vec<(String, IpAddr)>,
    /// True to accept an invalid TLS certificate, for example the
    /// self-signed certificate of a staging site, as the option
    /// `accept_invalid_certs` of the crawl. The default is false.
    pub accept_invalid_certs: bool,
    /// The Chrome executable, or `None` for a search in the usual places.
    pub chrome: Option<PathBuf>,
    /// False to start Chrome with `--no-sandbox`, for example in a container
    /// that has no user namespaces.
    pub sandbox: bool,
    /// The longest time for one screenshot: the load, the wait for the
    /// network, and the capture. The close of its browser context can take
    /// 5 s more.
    pub timeout: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            widths: DEFAULT_WIDTHS.to_vec(),
            hide: Vec::new(),
            headers: Vec::new(),
            resolve: Vec::new(),
            accept_invalid_certs: false,
            chrome: None,
            sandbox: true,
            timeout: Duration::from_secs(30),
        }
    }
}

/// A headless Chrome for screenshots. Close it with [`Browser::close`]. It
/// needs a Tokio runtime with the time driver.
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
    /// Returns [`Error::Visual`] for a width of 0 or above [`MAX_WIDTH`], for
    /// a header that is not valid, for a host name of [`Options::resolve`]
    /// that is not valid, for a selector of [`Options::hide`] that is not a
    /// valid CSS selector, and when Chrome is not found or does not start.
    ///
    /// # Panics
    ///
    /// Panics outside a Tokio runtime, because the browser starts a task
    /// that reads the messages of Chrome.
    pub async fn launch(options: Options) -> Result<Self, Error> {
        let fail = |reason: String| Error::Visual { reason };
        for width in &options.widths {
            check_width(*width).map_err(fail)?;
        }
        headers::check(&options.headers).map_err(fail)?;
        let rules = resolver_rules(&options.resolve).map_err(fail)?;
        let profile = tempfile::Builder::new()
            .prefix("webdiff-chrome-")
            .tempdir()
            .map_err(|error| fail(format!("no profile directory for Chrome: {error}")))?;
        let mut config = BrowserConfig::builder()
            .new_headless_mode()
            .window_size(1280, VIEWPORT_HEIGHT)
            .user_data_dir(profile.path())
            .request_timeout(options.timeout);
        // chromiumoxide accepts each certificate by default.
        if !options.accept_invalid_certs {
            config = config.respect_https_errors();
        }
        if !rules.is_empty() {
            // chromiumoxide writes the argument as `--host-resolver-rules=...`.
            config = config.arg(format!("host-resolver-rules={}", rules.join(",")));
        }
        if !options.sandbox {
            config = config.no_sandbox();
        }
        if let Some(chrome) = &options.chrome {
            config = config.chrome_executable(chrome);
        }
        let config = config
            .build()
            .map_err(|reason| fail(format!("Chrome cannot start: {reason}")))?;
        let (browser, mut events) = chromiumoxide::Browser::launch(config)
            .await
            .map_err(|error| fail(format!("Chrome cannot start: {error}")))?;
        // The handler reads the messages of Chrome. Without it, no command
        // gets an answer.
        let handler = tokio::spawn(async move {
            while let Some(event) = events.next().await {
                if event.is_err() {
                    break;
                }
            }
        });
        let browser = Self {
            browser,
            handler,
            profile,
            options,
        };
        match browser.invalid_selectors().await {
            Ok(invalid) if invalid.is_empty() => Ok(browser),
            Ok(invalid) => {
                browser.close().await;
                Err(fail(format!(
                    "these selectors to hide are not valid CSS selectors: {}",
                    invalid.join(", ")
                )))
            }
            Err(reason) => {
                browser.close().await;
                Err(fail(reason))
            }
        }
    }

    /// The selectors of [`Options::hide`] that Chrome does not accept.
    async fn invalid_selectors(&self) -> Result<Vec<String>, String> {
        if self.options.hide.is_empty() {
            return Ok(Vec::new());
        }
        let check = async {
            let page = self.browser.new_page("about:blank").await?;
            let invalid = page
                .evaluate_function(page::invalid(&self.options.hide))
                .await;
            let _ = page.close().await;
            invalid?.into_value::<Vec<String>>().map_err(Into::into)
        };
        tokio::time::timeout(self.options.timeout, check)
            .await
            .map_err(|_| "Chrome does not check the selectors to hide in time".to_owned())?
            .map_err(|error: chromiumoxide::error::CdpError| {
                format!("Chrome cannot check the selectors to hide: {error}")
            })
    }

    /// The settings of the browser.
    pub fn options(&self) -> &Options {
        &self.options
    }

    /// A full-page screenshot of `url` as PNG, with a viewport of `width`
    /// CSS pixels, at most [`MAX_HEIGHT`] high. The steps:
    ///
    /// 1. A new browser context, with no cookie, storage, or cache of an
    ///    earlier screenshot.
    /// 2. The load of the page. The lazy images and frames load at once, and
    ///    a scroll through the page loads the content that a script adds.
    /// 3. A wait until no request is open for 500 ms (at most 10 s), and the
    ///    fonts are ready.
    /// 4. Each animation with an end goes to its end state, and the others
    ///    and the transitions stop. The elements of [`Options::hide`] become
    ///    invisible.
    /// 5. The capture of the whole page, with the viewport at its height.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Visual`] for a width of 0 or above [`MAX_WIDTH`], when
    /// the page does not load, when its HTTP status is 400 or more, when it
    /// redirects to an other origin while [`Options::headers`] has a
    /// credential header, and when the screenshot takes longer than
    /// [`Options::timeout`].
    pub async fn screenshot(&self, url: &Url, width: u32) -> Result<Vec<u8>, Error> {
        let fail = |reason: String| Error::Visual {
            reason: format!("the screenshot of {}: {reason}", shown(url)),
        };
        check_width(width).map_err(fail)?;
        let timeout = self.options.timeout;
        let deadline = tokio::time::Instant::now() + timeout;
        let context = tokio::time::timeout_at(
            deadline,
            self.browser
                .create_browser_context(CreateBrowserContextParams::default()),
        )
        .await
        .map_err(|_| fail(format!("it takes longer than {timeout:?}")))?
        .map_err(|error| fail(format!("Chrome has no new browser context: {error}")))?;
        let shot = tokio::time::timeout_at(deadline, async {
            let mut target = CreateTargetParams::new("about:blank");
            target.browser_context_id = Some(context.clone());
            let page = self
                .browser
                .new_page(target)
                .await
                .map_err(|error| format!("Chrome has no new page: {error}"))?;
            page::shoot(&page, url, width, &self.options).await
        })
        .await;
        // The close of the context closes its page too.
        let _ =
            tokio::time::timeout(CLOSE_LIMIT, self.browser.dispose_browser_context(context)).await;
        match shot {
            Ok(Ok(png)) => Ok(png),
            Ok(Err(reason)) => Err(fail(reason)),
            Err(_) => Err(fail(format!("it takes longer than {timeout:?}"))),
        }
    }

    /// Stops Chrome, and removes its profile directory. When Chrome does not
    /// stop in 5 s, or the connection to it is gone, the process ends by
    /// force.
    pub async fn close(self) {
        let Self {
            mut browser,
            handler,
            profile,
            ..
        } = self;
        let closed = tokio::time::timeout(CLOSE_LIMIT, browser.close()).await;
        if !matches!(closed, Ok(Ok(_)))
            || tokio::time::timeout(CLOSE_LIMIT, browser.wait())
                .await
                .is_err()
        {
            let _ = browser.kill().await;
        }
        handler.abort();
        // Chrome has ended, so its profile directory can go.
        let _ = profile.close();
    }
}

/// The rules of the Chrome option `--host-resolver-rules` for `resolve`,
/// for example `MAP staging.example 192.0.2.10`.
///
/// # Errors
///
/// Returns the reason for a host name with an other character than an
/// ASCII letter, a digit, `-`, or `.`, so that it cannot add a rule.
fn resolver_rules(resolve: &[(String, IpAddr)]) -> Result<Vec<String>, String> {
    resolve
        .iter()
        .map(|(host, address)| {
            if host.is_empty()
                || !host
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
            {
                return Err(format!("the host name {host:?} to resolve is not valid"));
            }
            Ok(match address {
                IpAddr::V4(address) => format!("MAP {host} {address}"),
                IpAddr::V6(address) => format!("MAP {host} [{address}]"),
            })
        })
        .collect()
}

/// Checks a viewport width: from 1 to [`MAX_WIDTH`]. Chrome takes a width of
/// 0 as no width, and uses its own.
fn check_width(width: u32) -> Result<(), String> {
    if (1..=MAX_WIDTH).contains(&width) {
        Ok(())
    } else {
        Err(format!(
            "the viewport width {width} is not from 1 to {MAX_WIDTH} CSS pixels"
        ))
    }
}

/// Ends a task when it drops, for example the task of the headers or of the
/// network events of a page when its screenshot ends.
struct AbortOnDrop(tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_width_must_be_from_1_to_the_maximum() {
        assert!(check_width(1).is_ok());
        assert!(check_width(MAX_WIDTH).is_ok());
        assert!(check_width(0).unwrap_err().contains("width 0"));
        assert!(check_width(MAX_WIDTH + 1).is_err());
    }

    #[test]
    fn a_mapping_of_a_host_is_a_resolver_rule() {
        let resolve = vec![
            ("staging.example".to_owned(), IpAddr::from([192, 0, 2, 10])),
            ("v6.example".to_owned(), "2001:db8::1".parse().unwrap()),
        ];
        assert_eq!(
            resolver_rules(&resolve).unwrap(),
            [
                "MAP staging.example 192.0.2.10",
                "MAP v6.example [2001:db8::1]"
            ]
        );
        let bad = vec![("a.example,MAP b".to_owned(), IpAddr::from([127, 0, 0, 1]))];
        assert!(resolver_rules(&bad).unwrap_err().contains("not valid"));
    }

    #[tokio::test]
    async fn invalid_options_are_an_error_before_chrome_starts() {
        let options = Options {
            widths: vec![0],
            // A path that is not Chrome: the check comes first.
            chrome: Some(PathBuf::from("/no/chrome")),
            ..Options::default()
        };
        let error = Browser::launch(options).await.err().unwrap();
        assert!(error.to_string().contains("width 0"), "{error}");

        let options = Options {
            headers: vec![("Authorization".to_owned(), "Bearer token\n".to_owned())],
            chrome: Some(PathBuf::from("/no/chrome")),
            ..Options::default()
        };
        let error = Browser::launch(options).await.err().unwrap();
        assert!(error.to_string().contains("Authorization"), "{error}");
    }
}
