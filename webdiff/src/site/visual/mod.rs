//! The visual check of a comparison (f0012, f0026): the screenshots of the
//! matched pages of the new site against the screenshots of the old site.
//!
//! A redesign changes the look of each page, so the check is for a
//! regression. The screenshots of the old site come from one of two places:
//!
//! - A snapshot of the site with screenshots (`webdiff snapshot
//!   --screenshots`), against the same site later. The new screenshots use
//!   the widths and the hidden elements of the snapshot.
//! - The live old site, for example the production site against a staging
//!   site (f0026). The screenshots of both sites use the widths and the
//!   hidden elements of [`VisualCheck::options`].
//!
//! A pair counts as changed when the share of its different pixels is above
//! a threshold. The run of the check is in `check`.

mod check;

use std::fmt::{self, Write as _};

use url::Url;

pub(super) use check::{prepare, run};

use super::snapshot::{self, DEFAULT_LIMIT};
use super::text::{TEXT_LIST_LIMIT, more};
use crate::utils::shown;
use crate::visual;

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
    /// - The check of two sites with a snapshot of the old site reads the
    ///   widths and the hidden elements from the snapshot, not from these
    ///   options.
    /// - The check of two live sites, and the check of two pages, read them
    ///   from these options.
    pub options: visual::Options,
    /// The share of different pixels, from 0 to 1, above which a page pair
    /// counts as changed. The default is [`DEFAULT_VISUAL_THRESHOLD`].
    pub threshold: f64,
    /// The pages that get their screenshots at the same time, as
    /// [`Screenshots::parallel`](snapshot::Screenshots::parallel). The check
    /// of two pages does not read it:
    /// each page gets its own browser.
    pub parallel: usize,
    /// True to keep the images of each changed pair in the report
    /// ([`VisualPair::images`]), for example to write them. A site-wide
    /// change can change each pair, so the default is false.
    pub images: bool,
    /// The most page pairs with screenshots when the old site is live: the
    /// first matched pairs, sorted by the old URL, whose two pages give a
    /// 2xx status and HTML (f0026). The default is [`DEFAULT_LIMIT`]. A
    /// snapshot has its own limit, and the check of two pages has one pair.
    pub limit: usize,
}

impl Default for VisualCheck {
    fn default() -> Self {
        Self {
            options: visual::Options::default(),
            threshold: DEFAULT_VISUAL_THRESHOLD,
            parallel: snapshot::DEFAULT_PARALLEL,
            images: false,
            limit: DEFAULT_LIMIT,
        }
    }
}

/// The images of a changed page pair, as PNG. Its `Debug` form gives their
/// sizes.
#[derive(Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Images {
    /// The screenshot of the old page, from the snapshot or from the live old
    /// site.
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
    /// The name of the images: the name of the screenshot of the old page,
    /// as in a snapshot, with the width. For example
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
