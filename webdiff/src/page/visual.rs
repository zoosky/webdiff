//! The screenshots of a comparison of two pages (f0020): the old page and
//! the new page at each width, live, in headless Chrome, and their
//! comparison pixel by pixel (f0012).
//!
//! Each page gets its own browser, with the access of its site: its headers,
//! its cookies, the credentials of its URL, its mappings of hosts, and its
//! user agent. The two browsers run at the same time. The results have the
//! form of the visual check of a site ([`VisualResults`]), with one pair for
//! each width.

use url::Url;

use crate::Error;
use crate::site::Site;
use crate::site::snapshot::browser_options;
use crate::site::visual::{Images, VisualCheck, VisualPair, VisualResults};
use crate::visual::{Browser, DEFAULT_TOLERANCE, compare};

/// The screenshots of `old_url` with the access of `old`, and of `new_url`
/// with the access of `new`, at each width of `check`, and their
/// comparison. A pair whose share of different pixels is above the
/// threshold is changed. A failed screenshot gives a pair with no
/// comparison and its reason.
///
/// # Errors
///
/// Returns [`Error::Visual`] when Chrome cannot start.
pub(super) async fn run(
    (old, old_url): (&Site, &Url),
    (new, new_url): (&Site, &Url),
    check: &VisualCheck,
) -> Result<VisualResults, Error> {
    let widths = &check.options.widths;
    let (old_shots, new_shots) =
        tokio::join!(shots(old, old_url, check), shots(new, new_url, check));
    let (old_shots, new_shots) = (old_shots?, new_shots?);
    let pairs = widths
        .iter()
        .zip(old_shots.into_iter().zip(new_shots))
        .map(|(&width, shots)| pair(old_url, new_url, width, shots, check))
        .collect();
    Ok(VisualResults {
        threshold: check.threshold,
        pairs,
    })
}

/// The screenshots of `url` at each width of `check`, in a browser with the
/// access of `site`. Each screenshot gives its PNG or its error.
async fn shots(
    site: &Site,
    url: &Url,
    check: &VisualCheck,
) -> Result<Vec<Result<Vec<u8>, Error>>, Error> {
    let browser = Browser::launch(browser_options(site, &check.options)).await?;
    let mut shots = Vec::new();
    for &width in &check.options.widths {
        shots.push(browser.screenshot(url, width).await);
    }
    browser.close().await;
    Ok(shots)
}

/// The pair of the screenshots of the old page and the new page at `width`.
fn pair(
    old: &Url,
    new: &Url,
    width: u32,
    (old_shot, new_shot): (Result<Vec<u8>, Error>, Result<Vec<u8>, Error>),
    check: &VisualCheck,
) -> VisualPair {
    let mut pair = VisualPair {
        old: old.clone(),
        new: new.clone(),
        width,
        name: format!("page_{width}"),
        share: None,
        changed: false,
        error: None,
        images: None,
    };
    let compared = old_shot.and_then(|old_shot| {
        let new_shot = new_shot?;
        let diff = compare(&old_shot, &new_shot, DEFAULT_TOLERANCE)?;
        Ok((old_shot, new_shot, diff))
    });
    match compared {
        Ok((old_shot, new_shot, diff)) => {
            let share = diff.share();
            pair.share = Some(share);
            pair.changed = share > check.threshold;
            if pair.changed && check.images {
                pair.images = Some(Images {
                    old: old_shot,
                    new: new_shot,
                    diff: diff.image,
                });
            }
        }
        Err(error) => pair.error = Some(error.to_string()),
    }
    pair
}
