//! The flags of the screenshots of the pages (f0012), for `webdiff
//! snapshot`, `webdiff site`, and `webdiff page`.

use std::path::PathBuf;

use clap::Args;
use webdiff::site::snapshot::{DEFAULT_LIMIT, DEFAULT_PARALLEL, Screenshots};
use webdiff::site::visual::VisualCheck;
use webdiff::visual::{DEFAULT_WIDTHS, MAX_WIDTH, Options};

/// The flags of the screenshots. Each flag but `--screenshots` needs
/// `--screenshots`.
#[derive(Args, Clone, Debug)]
pub struct ScreenshotArgs {
    /// Take a full-page screenshot of each HTML page with a 2xx status in
    /// headless Chrome, at each width of --widths. Chrome or Chromium must be
    /// installed. As in the crawl, only the host of the page can be internal.
    /// Chrome runs the scripts of the pages, so take screenshots of sites
    /// that you trust.
    #[clap(long)]
    pub screenshots: bool,
    /// The viewport widths of the screenshots, in CSS pixels, from 1 to
    /// 3840, separated by commas.
    #[clap(
        long,
        value_name = "PX,...",
        value_delimiter = ',',
        default_value = "375,768,1280",
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_WIDTH)),
        requires = "screenshots"
    )]
    pub widths: Vec<u32>,
    /// A CSS selector of the elements to hide in the screenshots, for
    /// example a cookie banner or a carousel. They keep their place. Give
    /// the option one time for each selector.
    #[clap(long, value_name = "SELECTOR", requires = "screenshots")]
    pub hide: Vec<String>,
    /// The most pages with screenshots: the first HTML pages with a 2xx
    /// status, sorted by URL.
    #[clap(
        long,
        value_name = "N",
        default_value_t = 100,
        value_parser = clap::value_parser!(u32).range(1..),
        requires = "screenshots"
    )]
    pub screenshot_limit: u32,
    /// The Chrome executable. The default is a search in the usual places.
    #[clap(long, value_name = "PATH", requires = "screenshots")]
    pub chrome: Option<PathBuf>,
    /// Start Chrome with no sandbox, for example in a container with no
    /// user namespaces. Use it only for sites that you trust.
    #[clap(long, requires = "screenshots")]
    pub no_chrome_sandbox: bool,
}

impl ScreenshotArgs {
    /// The settings of the screenshots, or `None` with no `--screenshots`.
    pub fn settings(&self) -> Option<Screenshots> {
        self.screenshots.then(|| Screenshots {
            options: Options {
                widths: self.widths.clone(),
                hide: self.hide.clone(),
                chrome: self.chrome.clone(),
                sandbox: !self.no_chrome_sandbox,
                ..Options::default()
            },
            limit: usize::try_from(self.screenshot_limit).unwrap_or(usize::MAX),
            parallel: DEFAULT_PARALLEL,
        })
    }
}

/// The flags of the visual check of `webdiff site` (f0012, f0026). Each flag
/// but `--screenshots` needs `--screenshots`.
#[derive(Args, Clone, Debug)]
pub struct SiteScreenshotArgs {
    /// Compare the screenshots of the matched pages of the new site with the
    /// screenshots of the old site, in headless Chrome. The old site can be
    /// `snapshot:DIR` of `webdiff snapshot --screenshots`: then the new
    /// screenshots use its widths and its hidden elements. Or it is a live
    /// site, and both sites get screenshots.
    #[clap(long = "screenshots")]
    pub screenshots: bool,
    /// With a live old site: the viewport widths of the screenshots, in CSS
    /// pixels, from 1 to 3840, separated by commas. The default is
    /// 375,768,1280. A snapshot has its own widths.
    #[clap(
        long,
        value_name = "PX,...",
        value_delimiter = ',',
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_WIDTH)),
        requires = "screenshots"
    )]
    pub widths: Option<Vec<u32>>,
    /// With a live old site: a CSS selector of the elements to hide in the
    /// screenshots, for example a cookie banner. Give the option one time for
    /// each selector. A snapshot has its own hidden elements.
    #[clap(long, value_name = "SELECTOR", requires = "screenshots")]
    pub hide: Vec<String>,
    /// With a live old site: the most page pairs with screenshots, the first
    /// matched pairs of HTML pages with a 2xx status, sorted by the old URL.
    /// The default is 100.
    #[clap(
        long,
        value_name = "N",
        value_parser = clap::value_parser!(u32).range(1..),
        requires = "screenshots"
    )]
    pub screenshot_limit: Option<u32>,
    /// The share of different pixels, in percent, above which a page pair
    /// counts as visually changed.
    #[clap(
        long,
        value_name = "PERCENT",
        default_value_t = 0.1,
        value_parser = parse_percent,
        requires = "screenshots"
    )]
    pub visual_threshold: f64,
    /// Write the images of each visually changed page pair into this
    /// directory: NAME-old.png, NAME-new.png, and NAME-diff.png. The HTML
    /// report links to them.
    #[clap(long, value_name = "DIR", requires = "screenshots")]
    pub visual_diff: Option<PathBuf>,
    /// The Chrome executable. The default is a search in the usual places.
    #[clap(long, value_name = "PATH", requires = "screenshots")]
    pub chrome: Option<PathBuf>,
    /// Start Chrome with no sandbox, for example in a container with no
    /// user namespaces. Use it only for sites that you trust.
    #[clap(long, requires = "screenshots")]
    pub no_chrome_sandbox: bool,
}

impl SiteScreenshotArgs {
    /// The settings of the visual check, or `None` with no `--screenshots`.
    pub fn settings(&self) -> Option<VisualCheck> {
        self.screenshots.then(|| VisualCheck {
            options: Options {
                widths: self
                    .widths
                    .clone()
                    .unwrap_or_else(|| DEFAULT_WIDTHS.to_vec()),
                hide: self.hide.clone(),
                chrome: self.chrome.clone(),
                sandbox: !self.no_chrome_sandbox,
                ..Options::default()
            },
            threshold: self.visual_threshold / 100.0,
            parallel: DEFAULT_PARALLEL,
            // The report keeps the images only to write them.
            images: self.visual_diff.is_some(),
            limit: self.screenshot_limit.map_or(DEFAULT_LIMIT, |limit| {
                usize::try_from(limit).unwrap_or(usize::MAX)
            }),
        })
    }

    /// The first flag for a live old site that the command line gives, or
    /// `None`. With a snapshot of the old site, such a flag is an error: the
    /// snapshot has its own widths, hidden elements, and pages.
    pub fn live_flag(&self) -> Option<&'static str> {
        if self.widths.is_some() {
            Some("--widths")
        } else if !self.hide.is_empty() {
            Some("--hide")
        } else if self.screenshot_limit.is_some() {
            Some("--screenshot-limit")
        } else {
            None
        }
    }
}

/// The flags of the screenshots of `webdiff page` (f0020). Each flag but
/// `--screenshots` needs `--screenshots`.
#[derive(Args, Clone, Debug)]
pub struct PageScreenshotArgs {
    /// Compare screenshots of the two pages in headless Chrome, at each width
    /// of --widths. Chrome or Chromium must be installed. Chrome runs the
    /// scripts of the pages, so take screenshots of sites that you trust.
    #[clap(long = "screenshots")]
    pub screenshots: bool,
    /// The viewport widths of the screenshots, in CSS pixels, from 1 to
    /// 3840, separated by commas.
    #[clap(
        long,
        value_name = "PX,...",
        value_delimiter = ',',
        default_value = "375,768,1280",
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_WIDTH)),
        requires = "screenshots"
    )]
    pub widths: Vec<u32>,
    /// A CSS selector of the elements to hide in the screenshots, for
    /// example a cookie banner or a carousel. They keep their place. Give
    /// the option one time for each selector.
    #[clap(long, value_name = "SELECTOR", requires = "screenshots")]
    pub hide: Vec<String>,
    /// The share of different pixels, in percent, above which a width
    /// counts as visually changed.
    #[clap(
        long,
        value_name = "PERCENT",
        default_value_t = 0.1,
        value_parser = parse_percent,
        requires = "screenshots"
    )]
    pub visual_threshold: f64,
    /// Write the images of each visually changed width into this directory:
    /// NAME_WIDTH-old.png, NAME_WIDTH-new.png, and NAME_WIDTH-diff.png. NAME
    /// has the path of the old page and a hash of the two URLs. The HTML
    /// report links to them.
    #[clap(long, value_name = "DIR", requires = "screenshots")]
    pub visual_diff: Option<PathBuf>,
    /// The Chrome executable. The default is a search in the usual places.
    #[clap(long, value_name = "PATH", requires = "screenshots")]
    pub chrome: Option<PathBuf>,
    /// Start Chrome with no sandbox, for example in a container with no
    /// user namespaces. Use it only for sites that you trust.
    #[clap(long, requires = "screenshots")]
    pub no_chrome_sandbox: bool,
}

impl PageScreenshotArgs {
    /// The settings of the comparison of the screenshots, or `None` with no
    /// `--screenshots`.
    pub fn settings(&self) -> Option<VisualCheck> {
        self.screenshots.then(|| VisualCheck {
            options: Options {
                widths: self.widths.clone(),
                hide: self.hide.clone(),
                chrome: self.chrome.clone(),
                sandbox: !self.no_chrome_sandbox,
                ..Options::default()
            },
            threshold: self.visual_threshold / 100.0,
            parallel: DEFAULT_PARALLEL,
            // The report keeps the images only to write them.
            images: self.visual_diff.is_some(),
            // A comparison of two pages has one pair.
            limit: 1,
        })
    }
}

/// A percent from 0 to 100.
fn parse_percent(text: &str) -> Result<f64, String> {
    let value: f64 = text
        .trim()
        .parse()
        .map_err(|_| format!("`{text}` is not a number"))?;
    if (0.0..=100.0).contains(&value) {
        Ok(value)
    } else {
        Err(format!("{value} is not from 0 to 100"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_threshold_is_a_percent_from_0_to_100() {
        assert_eq!(parse_percent("0.1"), Ok(0.1));
        assert_eq!(parse_percent("100"), Ok(100.0));
        assert!(parse_percent("-1").is_err());
        assert!(parse_percent("101").is_err());
        assert!(parse_percent("a").is_err());
        assert!(parse_percent("NaN").is_err());
    }
}
