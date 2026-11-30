//! The visual check of a comparison (f0012): the screenshots of the matched
//! pages of the new site against the screenshots of a snapshot of the old
//! site.
//!
//! A redesign changes the look of each page, so the check is for a
//! regression: a snapshot of a site with screenshots (`webdiff snapshot
//! --screenshots`) against the same site later. The new screenshots use the
//! widths and the hidden elements of the snapshot. A pair counts as changed
//! when the share of its different pixels is above a threshold.

use std::collections::HashMap;
use std::fmt::{self, Write as _};
use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::StreamExt;
use url::Url;

use super::snapshot::{self, Pace, Screenshots, Snapshot, Taken};
use super::text::{TEXT_LIST_LIMIT, more};
use super::{Notice, Notify, Site};
use crate::Error;
use crate::inventory::Comparison;
use crate::utils::shown;
use crate::visual::{self, Browser, DEFAULT_TOLERANCE};

/// The default threshold of a changed page pair: 0.1 % different pixels.
pub const DEFAULT_VISUAL_THRESHOLD: f64 = 0.001;

/// The settings of the visual check of a comparison of two sites
/// ([`Check::with_screenshots`](super::Check::with_screenshots)) or of two
/// pages (`PageCheck::with_screenshots`, f0020).
#[derive(Clone, Debug)]
pub struct VisualCheck {
    /// The settings of Chrome: the executable, the sandbox, and the timeout.
    /// The access of each site comes from its crawl options.
    ///
    /// - The check of two sites reads the widths and the hidden elements
    ///   from the snapshot of the old site, not from these options.
    /// - The check of two pages reads them from these options.
    pub options: visual::Options,
    /// The share of different pixels, from 0 to 1, above which a page pair
    /// counts as changed. The default is [`DEFAULT_VISUAL_THRESHOLD`].
    pub threshold: f64,
    /// The pages that get their screenshots at the same time, as
    /// [`Screenshots::parallel`]. The check of two pages does not read it:
    /// each page gets its own browser.
    pub parallel: usize,
    /// True to keep the images of each changed pair in the report
    /// ([`VisualPair::images`]), for example to write them. A site-wide
    /// change can change each pair, so the default is false.
    pub images: bool,
}

impl Default for VisualCheck {
    fn default() -> Self {
        Self {
            options: visual::Options::default(),
            threshold: DEFAULT_VISUAL_THRESHOLD,
            parallel: snapshot::DEFAULT_PARALLEL,
            images: false,
        }
    }
}

/// The images of a changed page pair, as PNG. Its `Debug` form gives their
/// sizes.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Images {
    /// The screenshot of the old page, from the snapshot.
    pub old: Vec<u8>,
    /// The screenshot of the new page.
    pub new: Vec<u8>,
    /// The diff image: the new screenshot in light gray, with each
    /// different pixel in red.
    pub diff: Vec<u8>,
}

impl fmt::Debug for Images {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Images")
            .field("old", &self.old.len())
            .field("new", &self.new.len())
            .field("diff", &self.diff.len())
            .finish()
    }
}

/// The visual result of one page pair at one width.
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct VisualPair {
    /// The URL of the old page, with no credentials.
    pub old: Url,
    /// The URL of the new page, with no credentials.
    pub new: Url,
    /// The viewport width, in CSS pixels.
    pub width: u32,
    /// The name of the images, as the screenshot of the old page in the
    /// snapshot, with the width: for example
    /// `de-produkte_9e2b5f4a3c1d7e60_375`.
    pub name: String,
    /// The share of different pixels, from 0 to 1, or `None` when the pair
    /// has no comparison.
    pub share: Option<f64>,
    /// True when [`share`](Self::share) is above the threshold.
    pub changed: bool,
    /// The reason when the pair has no comparison, for example a failed
    /// screenshot of the new page.
    pub error: Option<String>,
    /// The images of a changed pair with [`VisualCheck::images`], else
    /// `None`.
    pub images: Option<Images>,
}

/// The results of the visual check
/// ([`Report::visual`](super::Report::visual)).
#[derive(Clone, Debug, Default)]
#[non_exhaustive]
pub struct VisualResults {
    /// The threshold of a changed pair.
    pub threshold: f64,
    /// Each pair, sorted by the old URL and the width.
    pub pairs: Vec<VisualPair>,
}

impl VisualResults {
    /// The number of changed pairs.
    pub fn count(&self) -> usize {
        self.pairs.iter().filter(|pair| pair.changed).count()
    }

    /// The number of compared pairs.
    pub fn compared(&self) -> usize {
        self.pairs
            .iter()
            .filter(|pair| pair.share.is_some())
            .count()
    }

    /// The number of pairs with no comparison.
    pub fn unchecked(&self) -> usize {
        self.pairs
            .iter()
            .filter(|pair| pair.share.is_none())
            .count()
    }
}

/// The visual check before the crawl: the screenshots of the snapshot, and
/// Chrome for the new site. So a missing Chrome stops the comparison before
/// a long crawl.
pub(super) struct Prepared {
    browser: Browser,
    baseline: Taken,
    threshold: f64,
    pace: Pace,
    images: bool,
}

impl Prepared {
    /// Stops Chrome, for a comparison that ends before the visual check.
    pub(super) async fn close(self) {
        self.browser.close().await;
    }
}

/// Prepares the visual check of `settings`: it takes the screenshots out of
/// the snapshot `old`, and starts Chrome with the widths and the hidden
/// elements of the snapshot, and the access of `new`. `new_snapshot` is
/// true when the new site is a snapshot.
///
/// # Errors
///
/// Returns [`Error::Visual`] when the threshold is not from 0 to 1, when
/// the old site is not a snapshot, when the snapshot has no screenshots,
/// when the new site is a snapshot, and when Chrome does not start.
pub(super) async fn prepare(
    settings: VisualCheck,
    old: Option<&mut Snapshot>,
    new: &Site,
    new_snapshot: bool,
) -> Result<Prepared, Error> {
    let fail = |reason: &str| Error::Visual {
        reason: reason.to_owned(),
    };
    if !(0.0..=1.0).contains(&settings.threshold) {
        return Err(Error::Visual {
            reason: format!(
                "the threshold must be from 0 to 1, not {}",
                settings.threshold
            ),
        });
    }
    // A snapshot of the new site has no live pages, and its host can be gone.
    if new_snapshot {
        return Err(fail(
            "the screenshots need a live new site, not a snapshot. Give the URL of the new site",
        ));
    }
    let old = old.ok_or_else(|| {
        fail("the screenshots need a snapshot of the old site with screenshots, as `snapshot:DIR`")
    })?;
    let baseline = old.take_screenshots().ok_or_else(|| {
        fail("the snapshot of the old site has no screenshots. Take it with `webdiff snapshot --screenshots`")
    })?;
    let mut options = settings.options;
    options.widths.clone_from(&baseline.settings.widths);
    options.hide.clone_from(&baseline.settings.hide);
    let pace = Pace::of(
        &Screenshots {
            parallel: settings.parallel,
            ..Screenshots::default()
        },
        new,
    );
    let browser = Browser::launch(snapshot::browser_options(new, &options)).await?;
    Ok(Prepared {
        browser,
        baseline,
        threshold: settings.threshold,
        pace,
        images: settings.images,
    })
}

/// One page pair of the visual check: the old URL, the new URL, and the
/// screenshots of the old page in the snapshot.
struct Job {
    old: Url,
    new: Url,
    name: String,
    /// Each width of the old page, with the reason of a failed screenshot.
    shots: Vec<(u32, Option<String>)>,
}

/// Runs the visual check: a screenshot of the new page of each matched pair
/// whose old page has screenshots in the snapshot, at each of their widths,
/// and its comparison. A failed screenshot gives a notice, and the pair has
/// no comparison. `old_origin` is where the crawl of the old site landed,
/// for the names of the images. It closes Chrome at the end.
pub(super) async fn run(
    prepared: Prepared,
    comparison: &Comparison,
    old_origin: &Url,
    notify: &Notify,
) -> VisualResults {
    let Prepared {
        browser,
        baseline,
        threshold,
        pace,
        images,
    } = prepared;
    let mut by_url: HashMap<String, Vec<(u32, Option<String>)>> = HashMap::new();
    for shot in &baseline.shots {
        by_url
            .entry(shot.url.to_string())
            .or_default()
            .push((shot.width, shot.error.clone()));
    }
    let mut jobs: Vec<Job> = comparison
        .matched
        .iter()
        .filter_map(|matched| {
            // The snapshot has a screenshot of the page itself, not of a URL
            // that redirects to it, so the key is the location of the page.
            let old = bare(matched.old.location().clone());
            let shots = by_url.get(old.as_str())?.clone();
            Some(Job {
                name: Snapshot::shot_name(&old, old_origin),
                new: bare(matched.new.location().clone()),
                old,
                shots,
            })
        })
        .collect();
    jobs.sort_by(|a, b| a.old.as_str().cmp(b.old.as_str()));
    let total = jobs.len();
    let done = AtomicUsize::new(0);
    let (browser_ref, baseline_ref, done_ref) = (&browser, &baseline, &done);
    let results: Vec<Vec<VisualPair>> = futures_util::stream::iter(jobs.into_iter().enumerate())
        .map(|(index, job)| async move {
            if let Some(delay) = pace.delay().filter(|_| index > 0) {
                tokio::time::sleep(delay).await;
            }
            let mut pairs = Vec::new();
            for (width, error) in &job.shots {
                pairs.push(
                    pair(
                        browser_ref,
                        baseline_ref,
                        &job,
                        *width,
                        error.clone(),
                        (threshold, images),
                        notify,
                    )
                    .await,
                );
            }
            let done = done_ref.fetch_add(1, Ordering::Relaxed) + 1;
            if done % 10 == 0 || done == total {
                notify.send(Notice::ScreenshotProgress { done, total });
            }
            pairs
        })
        .buffer_unordered(pace.parallel())
        .collect()
        .await;
    browser.close().await;
    let mut pairs: Vec<VisualPair> = results.into_iter().flatten().collect();
    pairs.sort_by(|a, b| (a.old.as_str(), a.width).cmp(&(b.old.as_str(), b.width)));
    VisualResults { threshold, pairs }
}

/// The visual result of `job` at `width`. `error` is the reason of a failed
/// screenshot in the snapshot.
async fn pair(
    browser: &Browser,
    baseline: &Taken,
    job: &Job,
    width: u32,
    error: Option<String>,
    (threshold, keep): (f64, bool),
    notify: &Notify,
) -> VisualPair {
    let mut pair = VisualPair {
        old: job.old.clone(),
        new: job.new.clone(),
        width,
        name: format!("{}_{width}", job.name),
        share: None,
        changed: false,
        error: None,
        images: None,
    };
    let old = match (error, baseline.png(&job.old, width)) {
        (Some(reason), _) => Err(format!("the snapshot has no screenshot: {reason}")),
        (None, Some(Ok(png))) => Ok(png),
        (None, Some(Err(error))) => Err(error.to_string()),
        (None, None) => Err("the snapshot has no screenshot".to_owned()),
    };
    let old = match old {
        Ok(png) => png,
        Err(reason) => {
            notify.send(Notice::ScreenshotFailed {
                url: shown(&job.old),
                width,
                reason: reason.clone(),
            });
            pair.error = Some(reason);
            return pair;
        }
    };
    let new = match browser.screenshot(&job.new, width).await {
        Ok(png) => png,
        Err(error) => {
            let reason = snapshot::reason_of(error, &job.new);
            notify.send(Notice::ScreenshotFailed {
                url: shown(&job.new),
                width,
                reason: reason.clone(),
            });
            pair.error = Some(reason);
            return pair;
        }
    };
    match visual::compare(&old, &new, DEFAULT_TOLERANCE) {
        Ok(diff) => {
            let share = diff.share();
            pair.share = Some(share);
            pair.changed = share > threshold;
            if pair.changed && keep {
                pair.images = Some(Images {
                    old,
                    new,
                    diff: diff.image,
                });
            }
        }
        Err(error) => {
            let reason = error.to_string();
            notify.send(Notice::ScreenshotFailed {
                url: shown(&job.new),
                width,
                reason: reason.clone(),
            });
            pair.error = Some(reason);
        }
    }
    pair
}

/// `share`, from 0 to 1, in percent with `decimals` decimals. A changed pair
/// rounds up and an other pair rounds down, so a shown value is never on
/// the wrong side of the threshold.
pub(crate) fn percent(share: f64, changed: bool, decimals: i32) -> f64 {
    let scale = 10f64.powi(decimals);
    let value = share * 100.0 * scale;
    if changed {
        value.ceil() / scale
    } else {
        value.floor() / scale
    }
}

/// Writes the changed pairs and the pairs with no comparison into the text
/// report, each list with at most [`TEXT_LIST_LIMIT`] lines.
pub(crate) fn text(out: &mut String, results: &VisualResults) {
    let changed: Vec<&VisualPair> = results.pairs.iter().filter(|pair| pair.changed).collect();
    for pair in changed.iter().take(TEXT_LIST_LIMIT) {
        let _ = writeln!(
            out,
            "visual   {} -> {} at {} px: {:.2} % of the pixels differ",
            shown(&pair.old),
            shown(&pair.new),
            pair.width,
            percent(pair.share.unwrap_or_default(), true, 2)
        );
    }
    more(out, changed.len(), "visually changed page pair");
    let unchecked: Vec<&VisualPair> = results
        .pairs
        .iter()
        .filter(|pair| pair.share.is_none())
        .collect();
    for pair in unchecked.iter().take(TEXT_LIST_LIMIT) {
        let _ = writeln!(
            out,
            "visual   {} -> {} at {} px: no comparison: {}",
            shown(&pair.old),
            shown(&pair.new),
            pair.width,
            pair.error.as_deref().unwrap_or_default()
        );
    }
    more(out, unchecked.len(), "unchecked page pair");
}

/// `url` with no user name and no password.
fn bare(mut url: Url) -> Url {
    // These calls fail only for a URL that cannot have credentials.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(share: Option<f64>, changed: bool) -> VisualPair {
        VisualPair {
            old: Url::parse("https://www.example.com/a").unwrap(),
            new: Url::parse("https://www.example.com/a").unwrap(),
            width: 375,
            name: "a_0000000000000000_375".to_owned(),
            share,
            changed,
            error: share.is_none().then(|| "failed".to_owned()),
            images: None,
        }
    }

    #[test]
    fn the_counts_of_the_results() {
        let results = VisualResults {
            threshold: DEFAULT_VISUAL_THRESHOLD,
            pairs: vec![
                pair(Some(0.0), false),
                pair(Some(0.2), true),
                pair(None, false),
            ],
        };
        assert_eq!(
            (results.count(), results.compared(), results.unchecked()),
            (1, 2, 1)
        );
    }

    #[test]
    fn a_percent_is_on_the_side_of_its_verdict() {
        // 0.10004 % is above the default threshold of 0.1 %.
        assert!((percent(0.001_000_4, true, 2) - 0.11).abs() < 1e-9);
        assert!((percent(0.001_000_4, true, 3) - 0.101).abs() < 1e-9);
        assert!((percent(0.000_999, false, 3) - 0.099).abs() < 1e-9);
        assert!((percent(1e-9, true, 2) - 0.01).abs() < 1e-9);
        assert!((percent(0.0, false, 2)).abs() < 1e-12);
    }

    #[test]
    fn the_debug_form_of_the_images_gives_their_sizes() {
        let images = Images {
            old: vec![0; 3],
            new: vec![0; 4],
            diff: vec![0; 5],
        };
        assert_eq!(format!("{images:?}"), "Images { old: 3, new: 4, diff: 5 }");
    }
}
