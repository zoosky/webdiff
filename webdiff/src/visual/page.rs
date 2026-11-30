//! The steps of one screenshot on a page of Chrome (f0012).

use std::collections::HashSet;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use chromiumoxide::Page;
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::network::{
    EventLoadingFailed, EventLoadingFinished, EventRequestWillBeSent,
};
use chromiumoxide::cdp::browser_protocol::page::{CaptureScreenshotFormat, Viewport};
use chromiumoxide::page::ScreenshotParams;
use futures_util::StreamExt;
use url::Url;

use super::{AbortOnDrop, MAX_HEIGHT, Options, VIEWPORT_HEIGHT, headers};
use crate::utils::shown;

/// The network is idle when no request is open for this time.
const QUIET: Duration = Duration::from_millis(500);

/// The longest wait for an idle network. A page that never becomes idle,
/// for example with a long poll, gets its screenshot after this time.
const IDLE_LIMIT: Duration = Duration::from_secs(10);

/// Takes the screenshot of `url` on the new `page`, at the viewport
/// `width`, as [`Browser::screenshot`](super::Browser::screenshot) says.
pub(super) async fn shoot(
    page: &Page,
    url: &Url,
    width: u32,
    options: &Options,
) -> Result<Vec<u8>, String> {
    let cdp = |error: chromiumoxide::error::CdpError| error.to_string();
    page.execute(SetDeviceMetricsOverrideParams::new(
        width,
        VIEWPORT_HEIGHT,
        1.0,
        false,
    ))
    .await
    .map_err(cdp)?;
    let _credentials = headers::apply(page, url, &options.headers)
        .await
        .map_err(cdp)?;
    let network = Network::watch(page).await.map_err(cdp)?;
    page.goto(url.as_str()).await.map_err(cdp)?;
    check_document(page, url, &options.headers).await?;
    page.evaluate_function(PREPARE).await.map_err(cdp)?;
    // A page that is not idle after the limit gets its screenshot as it is.
    network.idle(QUIET, IDLE_LIMIT).await;
    page.evaluate_function(freeze(&options.hide))
        .await
        .map_err(cdp)?;
    let size = page.layout_metrics().await.map_err(cdp)?.css_content_size;
    // The capture goes beyond the viewport, so the viewport keeps its
    // height, and an element with a height of `100vh` keeps its size.
    let clip = Viewport {
        x: 0.0,
        y: 0.0,
        width: size.width.ceil().max(1.0),
        height: size.height.ceil().clamp(1.0, f64::from(MAX_HEIGHT)),
        scale: 1.0,
    };
    page.screenshot(
        ScreenshotParams::builder()
            .format(CaptureScreenshotFormat::Png)
            .clip(clip)
            .capture_beyond_viewport(true)
            .from_surface(true)
            .build(),
    )
    .await
    .map_err(cdp)
}

/// Checks the main document of the page after the load: a page that is not
/// on `http` or `https`, for example the error page of Chrome, is an error.
/// So is an HTTP status of 400 or more, and a redirect to an other origin
/// when the options have credential headers, which only the origin of `url`
/// gets.
async fn check_document(
    page: &Page,
    url: &Url,
    headers: &[(String, String)],
) -> Result<(), String> {
    let (location, status): (String, u16) = page
        .evaluate_function(
            "() => { const entry = performance.getEntriesByType('navigation')[0]; \
             return [location.href, (entry && entry.responseStatus) || 0]; }",
        )
        .await
        .and_then(|result| result.into_value().map_err(Into::into))
        .map_err(|error| format!("the page cannot be read: {error}"))?;
    if status >= 400 {
        return Err(format!("the page answers with the HTTP status {status}"));
    }
    let landed = Url::parse(&location).ok();
    if !landed
        .as_ref()
        .is_some_and(|landed| matches!(landed.scheme(), "http" | "https"))
    {
        // For example the error page of Chrome, `chrome-error://`.
        return Err("the page does not load".to_owned());
    }
    let off_origin = landed
        .as_ref()
        .is_some_and(|landed| landed.origin() != url.origin());
    if off_origin && headers.iter().any(|(name, _)| headers::is_credential(name)) {
        let landed = landed.as_ref().map_or(location.clone(), shown);
        return Err(format!(
            "the page redirects to {landed}, on an other origin, which gets no credential header. \
             Give the URL on its final origin"
        ));
    }
    Ok(())
}

/// Prepares the page for the screenshot: it loads the lazy images and
/// frames at once, scrolls through the page once, so that a script loads
/// the content of each part, and goes back to the top. Then it waits for
/// the fonts.
const PREPARE: &str = "async () => {
    for (const element of document.querySelectorAll('[loading=\"lazy\"]')) {
        element.loading = 'eager';
    }
    const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
    const step = Math.max(window.innerHeight, 100);
    for (let y = 0, i = 0; y < document.documentElement.scrollHeight && i < 100; y += step, i++) {
        window.scrollTo(0, y);
        await pause(50);
    }
    window.scrollTo(0, 0);
    if (document.fonts) { await document.fonts.ready; }
    return true;
}";

/// A function that freezes the page for the screenshot:
///
/// - It waits for the fonts again, for the content that came after
///   [`PREPARE`].
/// - Each animation with an end goes to its end state, so an element that
///   fades in is visible. An animation with no end goes back to its start.
/// - Each transition and caret stops.
/// - The elements of `hide` become invisible, in their place. Each selector
///   has its own rule, and [`invalid`] checks them before, so one selector
///   cannot change the others or add an other rule.
///
/// The selectors go into the script as a JSON string, so they cannot break
/// it.
pub(super) fn freeze(hide: &[String]) -> String {
    let mut css = String::from(
        "*, *::before, *::after { transition: none !important; caret-color: transparent !important; }",
    );
    for selector in hide {
        css.push_str(&format!(
            "\n{selector} {{ visibility: hidden !important; }}"
        ));
    }
    let css = serde_json::to_string(&css).unwrap_or_else(|_| "\"\"".to_owned());
    format!(
        "async () => {{
    if (document.fonts) {{ await document.fonts.ready; }}
    for (const animation of document.getAnimations()) {{
        try {{
            const timing = animation.effect ? animation.effect.getComputedTiming() : null;
            if (timing && Number.isFinite(timing.endTime)) {{ animation.finish(); }} else {{ animation.cancel(); }}
        }} catch (error) {{ animation.cancel(); }}
    }}
    const style = document.createElement('style');
    style.textContent = {css};
    (document.head || document.documentElement).appendChild(style);
    await new Promise((resolve) => {{
        requestAnimationFrame(() => requestAnimationFrame(resolve));
        setTimeout(resolve, 100);
    }});
    return true;
}}"
    )
}

/// A function that gives the selectors of `hide` that are not valid CSS
/// selectors.
pub(super) fn invalid(hide: &[String]) -> String {
    let list = serde_json::to_string(hide).unwrap_or_else(|_| "[]".to_owned());
    format!(
        "() => {list}.filter((selector) => {{
    try {{ document.querySelector(selector); return false; }} catch (error) {{ return true; }}
}})"
    )
}

/// The open requests of a page, from the network events of Chrome. A
/// resource of the page is in the list from its request to its end.
struct Network {
    state: Arc<Mutex<State>>,
    _task: AbortOnDrop,
}

/// The open requests, and the time of the last change.
struct State {
    open: HashSet<String>,
    changed: Instant,
}

/// A network event of a request.
enum Change {
    Open(String),
    Close(String),
}

impl Network {
    /// Watches the requests of `page`. Call it before the page loads.
    async fn watch(page: &Page) -> Result<Self, chromiumoxide::error::CdpError> {
        let sent = page.event_listener::<EventRequestWillBeSent>().await?;
        let finished = page.event_listener::<EventLoadingFinished>().await?;
        let failed = page.event_listener::<EventLoadingFailed>().await?;
        let mut changes = futures_util::stream::select(
            sent.map(|event| Change::Open(event.request_id.inner().clone())),
            futures_util::stream::select(
                finished.map(|event| Change::Close(event.request_id.inner().clone())),
                failed.map(|event| Change::Close(event.request_id.inner().clone())),
            ),
        );
        let state = Arc::new(Mutex::new(State {
            open: HashSet::new(),
            changed: Instant::now(),
        }));
        let shared = Arc::clone(&state);
        let task = tokio::spawn(async move {
            while let Some(change) = changes.next().await {
                let mut state = shared.lock().unwrap_or_else(PoisonError::into_inner);
                match change {
                    Change::Open(id) => state.open.insert(id),
                    Change::Close(id) => state.open.remove(&id),
                };
                state.changed = Instant::now();
            }
        });
        Ok(Self {
            state,
            _task: AbortOnDrop(task),
        })
    }

    /// Waits until no request is open for `quiet`, at most `limit`.
    async fn idle(&self, quiet: Duration, limit: Duration) {
        let end = Instant::now() + limit;
        loop {
            let (open, since) = {
                let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                (state.open.len(), state.changed.elapsed())
            };
            if (open == 0 && since >= quiet) || Instant::now() >= end {
                return;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_hidden_selector_has_its_own_rule_in_a_json_string() {
        let script = freeze(&["#banner".to_owned(), "div[data-x=\"a'b\"]".to_owned()]);
        assert!(
            script.contains(r#"\n#banner { visibility: hidden !important; }\ndiv[data-x=\"a'b\"] { visibility: hidden !important; }"#),
            "{script}"
        );
        assert!(freeze(&[]).contains("transition: none"));
        assert!(!freeze(&[]).contains("visibility"));
    }

    #[test]
    fn the_selector_check_gets_the_selectors_as_json() {
        let script = invalid(&["#a".to_owned(), "\"".to_owned()]);
        assert!(
            script.starts_with(r##"() => ["#a","\""].filter("##),
            "{script}"
        );
    }
}
