//! The results of the visual check in the JSON report (f0012).

use serde::Serialize;

use crate::site::visual::VisualResults;
use crate::utils::shown;

/// The results of the visual check: each page pair at each width.
#[derive(Debug, Serialize)]
pub struct Visual {
    /// The threshold of a changed pair, in percent of the pixels.
    pub threshold_percent: f64,
    /// The number of compared pairs.
    pub compared: usize,
    /// Each page pair at each width, sorted by the old URL and the width.
    pub pairs: Vec<VisualPair>,
}

/// The visual result of one page pair at one width.
#[derive(Debug, Serialize)]
pub struct VisualPair {
    /// The URL of the old page.
    pub old: String,
    /// The URL of the new page.
    pub new: String,
    /// The viewport width, in CSS pixels.
    pub width: u32,
    /// The name of the images of the pair: `NAME-old.png`, `NAME-new.png`,
    /// and `NAME-diff.png` of a changed pair, with `--visual-diff`.
    pub name: String,
    /// The share of different pixels, in percent with three decimals, or
    /// `null` for a pair with no comparison.
    pub percent: Option<f64>,
    /// True when `percent` is above the threshold.
    pub changed: bool,
    /// The reason of a pair with no comparison, or no field.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// A share from 0 to 1 in percent, with three decimals.
fn percent(share: f64) -> f64 {
    (share * 100_000.0).round() / 1_000.0
}

/// The JSON section of `results`.
pub(super) fn visual_section(results: &VisualResults) -> Visual {
    Visual {
        threshold_percent: percent(results.threshold),
        compared: results.compared(),
        pairs: results
            .pairs
            .iter()
            .map(|pair| VisualPair {
                old: shown(&pair.old),
                new: shown(&pair.new),
                width: pair.width,
                name: pair.name.clone(),
                percent: pair.share.map(percent),
                changed: pair.changed,
                error: pair.error.clone(),
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_share_is_a_percent_with_three_decimals() {
        assert!((percent(0.001) - 0.1).abs() < 1e-12);
        assert!((percent(0.123_456_7) - 12.346).abs() < 1e-12);
        assert!((percent(1.0) - 100.0).abs() < 1e-12);
    }
}
