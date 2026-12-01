//! The screenshots of a comparison of two pages (f0020): the old page and
//! the new page at each width, live, in headless Chrome, and their
//! comparison pixel by pixel (f0012).
//!
//! Each page gets its own browser, with the access of its site: its headers,
//! its cookies, the credentials of its URL, its mappings of hosts, and its
//! user agent. The two browsers run at the same time. The results have the
//! form of the visual check of a site ([`VisualResults`]), with one pair for
//! each width.

use std::collections::HashSet;

use url::Url;

use crate::Error;
use crate::site::Site;
use crate::site::snapshot::{browser_options, pair_name, reason_of};
use crate::site::visual::{Images, VisualCheck, VisualPair, VisualResults};
use crate::visual::{Browser, DEFAULT_TOLERANCE, compare, launch_two};

/// The screenshots of `old_url` with the access of `old`, and of `new_url`
/// with the access of `new`, at each width of `check`, and their
/// comparison. A width that comes again counts once. A pair whose share of
/// different pixels is above the threshold is changed. A failed screenshot
/// gives a pair with no comparison and its reason.
///
/// The images of a pair are named with [`pair_name`] and the width, for
/// example `about-html_9e2b5f4a3c1d7e60_375`.
///
/// # Errors
///
/// Returns [`Error::Visual`] when a browser cannot start, as
/// [`Browser::launch`] says, with the page in front of the reason. The
/// other browser then closes cleanly.
pub(super) async fn run(
    (old, old_url): (&Site, &Url),
    (new, new_url): (&Site, &Url),
    check: &VisualCheck,
) -> Result<VisualResults, Error> {
    let mut seen = HashSet::new();
    let widths: Vec<u32> = check
        .options
        .widths
        .iter()
        .copied()
        .filter(|width| seen.insert(*width))
        .collect();
    let (old_browser, new_browser) = launch_two(
        ("old page", browser_options(old, &check.options)),
        ("new page", browser_options(new, &check.options)),
    )
    .await?;
    let (old_shots, new_shots) = tokio::join!(
        shots(&old_browser, old_url, &widths),
        shots(&new_browser, new_url, &widths)
    );
    old_browser.close().await;
    new_browser.close().await;
    let name = pair_name(old_url, new_url);
    let pairs = widths
        .iter()
        .zip(old_shots.into_iter().zip(new_shots))
        .map(|(&width, shots)| pair((old_url, new_url), &name, width, shots, check))
        .collect();
    Ok(VisualResults {
        threshold: check.threshold,
        pairs,
    })
}

/// The screenshots of `url` at each of `widths`, with `browser`. Each
/// screenshot gives its PNG or its error.
async fn shots(browser: &Browser, url: &Url, widths: &[u32]) -> Vec<Result<Vec<u8>, Error>> {
    let mut shots = Vec::new();
    for &width in widths {
        shots.push(browser.screenshot(url, width).await);
    }
    shots
}

/// The pair of the screenshots of the old page and the new page at `width`.
/// The reason of a failed screenshot names the page.
fn pair(
    (old, new): (&Url, &Url),
    name: &str,
    width: u32,
    (old_shot, new_shot): (Result<Vec<u8>, Error>, Result<Vec<u8>, Error>),
    check: &VisualCheck,
) -> VisualPair {
    let mut pair = VisualPair {
        old: old.clone(),
        new: new.clone(),
        width,
        name: format!("{name}_{width}"),
        share: None,
        changed: false,
        error: None,
        images: None,
    };
    let compared = old_shot
        .map_err(|error| format!("the old page: {}", reason_of(error, old)))
        .and_then(|old_shot| {
            let new_shot =
                new_shot.map_err(|error| format!("the new page: {}", reason_of(error, new)))?;
            let diff = compare(&old_shot, &new_shot, DEFAULT_TOLERANCE)
                .map_err(|error| reason_of(error, new))?;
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
        Err(reason) => pair.error = Some(reason),
    }
    pair
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn a_failed_screenshot_names_its_page_and_its_reason() {
        let (old, new) = (
            url("https://www.old.example/about.html"),
            url("https://www.new.example/about.html"),
        );
        let failed = Err(Error::Visual {
            reason:
                "the screenshot of https://www.new.example/about.html: it takes longer than 30s"
                    .to_owned(),
        });

        let pair = pair(
            (&old, &new),
            "about-html_0000000000000000",
            375,
            (Ok(Vec::new()), failed),
            &VisualCheck::default(),
        );

        assert_eq!(pair.name, "about-html_0000000000000000_375");
        assert_eq!(pair.share, None);
        assert_eq!(
            pair.error.as_deref(),
            Some("the new page: it takes longer than 30s")
        );
    }

    #[test]
    fn the_name_of_the_images_has_the_old_path_and_both_urls() {
        let old = url("https://www.old.example/de/produkte/");
        let name = pair_name(&old, &url("https://www.new.example/de/products/"));
        let other = pair_name(&old, &url("https://staging.new.example/de/products/"));

        assert!(name.starts_with("de-produkte_"), "{name}");
        assert_ne!(name, other);
    }
}
