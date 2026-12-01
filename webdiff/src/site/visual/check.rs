//! The run of the visual check of a comparison of two sites (f0012, f0026):
//! the screenshots of the old pages, from a snapshot or from the live old
//! site, against new screenshots of the matched pages of the new site.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use futures_util::StreamExt;
use url::Url;

use super::{Images, VisualCheck, VisualPair, VisualResults, bare};
use crate::Error;
use crate::crawl::is_html;
use crate::inventory::{Comparison, Matched};
use crate::site::snapshot::{self, Pace, Screenshots, Snapshot, Taken};
use crate::site::{Notice, Notify, Site};
use crate::utils::shown;
use crate::visual::{self, Browser, DEFAULT_TOLERANCE};

/// Where the screenshots of the old pages come from.
enum Baseline {
    /// The screenshots of a snapshot of the old site.
    Snapshot(Taken),
    /// A browser with the access of the live old site, and the most page
    /// pairs with screenshots (f0026). The browser is large, so it is boxed.
    Live { browser: Box<Browser>, limit: usize },
}

/// The visual check before the crawl: the screenshots of the snapshot or a
/// browser for the old site, and Chrome for the new site. So a missing
/// Chrome stops the comparison before a long crawl.
pub(in crate::site) struct Prepared {
    browser: Browser,
    baseline: Baseline,
    threshold: f64,
    pace: Pace,
    images: bool,
}

impl Prepared {
    /// Stops Chrome, for a comparison that ends before the visual check.
    pub(in crate::site) async fn close(self) {
        let Self {
            browser, baseline, ..
        } = self;
        browser.close().await;
        if let Baseline::Live { browser, .. } = baseline {
            browser.close().await;
        }
    }
}

/// Prepares the visual check of `settings` for the old site `old` and the
/// new site `new`. `old_snapshot` is the snapshot of the old site, or `None`
/// for a live old site. `new_snapshot` is true when the new site is a
/// snapshot.
///
/// - With a snapshot, it takes the screenshots out of the snapshot, and
///   starts Chrome with the widths and the hidden elements of the snapshot,
///   and the access of `new`.
/// - With a live old site, it starts one Chrome for each site. Each Chrome
///   has the access of its site, and the widths and the hidden elements of
///   `settings`. The pace is the stricter pace of the two sites.
///
/// # Errors
///
/// Returns [`Error::Visual`] when the threshold is not from 0 to 1, when
/// the snapshot has no screenshots, when the new site is a snapshot, and
/// when Chrome does not start. With a live old site, it also returns it for
/// a limit of 0 and for no width: then the check could compare no pair.
pub(in crate::site) async fn prepare(
    settings: VisualCheck,
    (old, old_snapshot): (&Site, Option<&mut Snapshot>),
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
    let taken = match old_snapshot {
        Some(snapshot) => Some(snapshot.take_screenshots().ok_or_else(|| {
            fail("the snapshot of the old site has no screenshots. Take it with `webdiff snapshot --screenshots`")
        })?),
        None => None,
    };
    if taken.is_none() {
        if settings.limit == 0 {
            return Err(fail("the limit of the page pairs must be 1 or more"));
        }
        if settings.options.widths.is_empty() {
            return Err(fail("the screenshots need one width or more"));
        }
    }
    let mut options = settings.options;
    if let Some(taken) = &taken {
        options.widths.clone_from(&taken.settings.widths);
        options.hide.clone_from(&taken.settings.hide);
    }
    let screenshots = Screenshots {
        parallel: settings.parallel,
        ..Screenshots::default()
    };
    let mut pace = Pace::of(&screenshots, new);
    let new_options = snapshot::browser_options(new, &options);
    let (browser, baseline) = match taken {
        Some(taken) => (
            Browser::launch(new_options).await?,
            Baseline::Snapshot(taken),
        ),
        None => {
            pace = pace.stricter(Pace::of(&screenshots, old));
            let (old_browser, browser) = visual::launch_two(
                ("old site", snapshot::browser_options(old, &options)),
                ("new site", new_options),
            )
            .await?;
            let baseline = Baseline::Live {
                browser: Box::new(old_browser),
                limit: settings.limit,
            };
            (browser, baseline)
        }
    };
    Ok(Prepared {
        browser,
        baseline,
        threshold: settings.threshold,
        pace,
        images: settings.images,
    })
}

/// One page pair of the visual check: the old URL, the new URL, the name of
/// its images, and its widths. With a snapshot, a width has the reason of a
/// failed screenshot in the snapshot.
struct Job {
    old: Url,
    new: Url,
    name: String,
    shots: Vec<(u32, Option<String>)>,
}

/// Runs the visual check: a screenshot of the new page of each matched pair
/// at each width, and its comparison with the screenshot of the old page.
///
/// - With a snapshot, the pairs are those whose old page has screenshots in
///   the snapshot, at each of their widths.
/// - With a live old site, the pairs are the first `limit` matched pairs,
///   sorted by the old URL, whose two pages give a 2xx status and HTML. The
///   old screenshot is taken live, at each width of the browser.
///
/// A failed screenshot gives a notice, and the pair has no comparison.
/// `old_origin` is where the crawl of the old site landed, for the names of
/// the images. It closes Chrome at the end.
pub(in crate::site) async fn run(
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
    let mut jobs = match &baseline {
        Baseline::Snapshot(taken) => snapshot_jobs(taken, comparison, old_origin),
        Baseline::Live { limit, .. } => {
            live_jobs(comparison, old_origin, &browser.options().widths, *limit)
        }
    };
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
    if let Baseline::Live { browser, .. } = baseline {
        browser.close().await;
    }
    let mut pairs: Vec<VisualPair> = results.into_iter().flatten().collect();
    pairs.sort_by(|a, b| (a.old.as_str(), a.width).cmp(&(b.old.as_str(), b.width)));
    VisualResults { threshold, pairs }
}

/// The jobs of a snapshot: each matched pair whose old page has screenshots
/// in the snapshot `taken`, with the widths of those screenshots.
fn snapshot_jobs(taken: &Taken, comparison: &Comparison, old_origin: &Url) -> Vec<Job> {
    let mut by_url: HashMap<String, Vec<(u32, Option<String>)>> = HashMap::new();
    for shot in &taken.shots {
        by_url
            .entry(shot.url.to_string())
            .or_default()
            .push((shot.width, shot.error.clone()));
    }
    comparison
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
        .collect()
}

/// The jobs of a live old site: the first `limit` matched pairs, sorted by
/// the old URL, whose two pages give a 2xx status and HTML, at each of
/// `widths`. An old page that comes again has one pair.
fn live_jobs(comparison: &Comparison, old_origin: &Url, widths: &[u32], limit: usize) -> Vec<Job> {
    let page = |matched: &&Matched| {
        [&matched.old, &matched.new]
            .iter()
            .all(|page| page.is_success() && is_html(page))
    };
    let mut pairs: Vec<(Url, Url)> = comparison
        .matched
        .iter()
        .filter(page)
        .map(|matched| {
            (
                bare(matched.old.location().clone()),
                bare(matched.new.location().clone()),
            )
        })
        .collect();
    pairs.sort_by(|a, b| a.0.as_str().cmp(b.0.as_str()));
    let mut seen = HashSet::new();
    pairs
        .into_iter()
        .filter(|(old, _)| seen.insert(old.clone()))
        .take(limit)
        .map(|(old, new)| Job {
            name: Snapshot::shot_name(&old, old_origin),
            shots: widths.iter().map(|width| (*width, None)).collect(),
            old,
            new,
        })
        .collect()
}

/// The screenshot of the old page of `job` at `width`: from the snapshot,
/// or live. `error` is the reason of a failed screenshot in the snapshot.
async fn old_png(
    baseline: &Baseline,
    job: &Job,
    width: u32,
    error: Option<String>,
) -> Result<Vec<u8>, String> {
    match baseline {
        Baseline::Snapshot(taken) => match (error, taken.png(&job.old, width)) {
            (Some(reason), _) => Err(format!("the snapshot has no screenshot: {reason}")),
            (None, Some(Ok(png))) => Ok(png),
            (None, Some(Err(error))) => Err(error.to_string()),
            (None, None) => Err("the snapshot has no screenshot".to_owned()),
        },
        Baseline::Live { browser, .. } => browser
            .screenshot(&job.old, width)
            .await
            .map_err(|error| format!("the old page: {}", snapshot::reason_of(error, &job.old))),
    }
}

/// The visual result of `job` at `width`. `error` is the reason of a failed
/// screenshot in the snapshot.
async fn pair(
    browser: &Browser,
    baseline: &Baseline,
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
    let failed = |url: &Url, reason: String, pair: &mut VisualPair| {
        notify.send(Notice::ScreenshotFailed {
            url: shown(url),
            width,
            reason: reason.clone(),
        });
        pair.error = Some(reason);
    };
    let old = match old_png(baseline, job, width, error).await {
        Ok(png) => png,
        Err(reason) => {
            failed(&job.old, reason, &mut pair);
            return pair;
        }
    };
    let new = match browser.screenshot(&job.new, width).await {
        Ok(png) => png,
        Err(error) => {
            let reason = snapshot::reason_of(error, &job.new);
            // With a live old site, both reasons name their page. With a
            // snapshot, the reason of the old page names the snapshot.
            let reason = match baseline {
                Baseline::Live { .. } => format!("the new page: {reason}"),
                Baseline::Snapshot(_) => reason,
            };
            failed(&job.new, reason, &mut pair);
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
        Err(error) => failed(&job.new, error.to_string(), &mut pair),
    }
    pair
}
