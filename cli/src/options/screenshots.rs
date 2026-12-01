//! The flags of the screenshots of the pages (f0012), for `webdiff
//! snapshot`, `webdiff site`, and `webdiff page`.
//!
//! The `screenshots` section of the project file (f0026) gives the same
//! settings. It activates the screenshots, a flag overrides its key, and
//! `--no-screenshots` overrides the section. So the flags have no clap
//! default: `resolve` adds the values of the file, and `settings` adds the
//! defaults. A flag of the screenshots with no screenshots is an error. The file has no key
//! for the Chrome executable, so `--chrome` comes only from the command line.

use std::path::PathBuf;

use clap::Args;
use webdiff::site::snapshot::{DEFAULT_LIMIT, DEFAULT_PARALLEL, Screenshots};
use webdiff::site::visual::{DEFAULT_VISUAL_THRESHOLD, VisualCheck};
use webdiff::visual::{DEFAULT_WIDTHS, MAX_WIDTH, Options};

use crate::project::{Project, ScreenshotsSection};

/// The flags of the screenshots of `webdiff snapshot`.
#[derive(Args, Clone, Debug)]
pub struct ScreenshotArgs {
    /// Take a full-page screenshot of each HTML page with a 2xx status in
    /// headless Chrome, at each width of --widths. Chrome or Chromium must be
    /// installed. As in the crawl, only the host of the page can be internal.
    /// Chrome runs the scripts of the pages, so take screenshots of sites
    /// that you trust. A `screenshots` section of the project file also
    /// activates them.
    #[clap(long, conflicts_with = "no_screenshots")]
    pub screenshots: bool,
    /// Take no screenshots, also with a `screenshots` section in the project
    /// file.
    #[clap(long)]
    pub no_screenshots: bool,
    /// The viewport widths of the screenshots, in CSS pixels, from 1 to
    /// 3840, separated by commas. The default is 375,768,1280.
    #[clap(
        long,
        value_name = "PX,...",
        value_delimiter = ',',
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_WIDTH))
    )]
    pub widths: Option<Vec<u32>>,
    /// A CSS selector of the elements to hide in the screenshots, for
    /// example a cookie banner or a carousel. They keep their place. Give
    /// the option one time for each selector.
    #[clap(long, value_name = "SELECTOR")]
    pub hide: Vec<String>,
    /// The most pages with screenshots: the first HTML pages with a 2xx
    /// status, sorted by URL. The default is 100.
    #[clap(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub screenshot_limit: Option<u32>,
    /// The Chrome executable. The default is a search in the usual places.
    #[clap(long, value_name = "PATH")]
    pub chrome: Option<PathBuf>,
    /// Start Chrome with no sandbox, for example in a container with no
    /// user namespaces. Use it only for sites that you trust.
    #[clap(long)]
    pub no_chrome_sandbox: bool,
}

impl ScreenshotArgs {
    /// The flags with the values of the `screenshots` section of `project`.
    /// The hidden elements of both sites of the file apply, as for a check of
    /// two live sites, so a later `webdiff site` with the snapshot hides the
    /// same elements.
    ///
    /// # Errors
    ///
    /// Returns a message for the user for a flag of the screenshots with no
    /// screenshots.
    pub fn resolve(&self, project: &Project) -> Result<Self, String> {
        let file = project.screenshots.as_ref();
        let flag = given(&[
            ("--widths", self.widths.is_some()),
            ("--hide", !self.hide.is_empty()),
            ("--screenshot-limit", self.screenshot_limit.is_some()),
            ("--chrome", self.chrome.is_some()),
            ("--no-chrome-sandbox", self.no_chrome_sandbox),
        ]);
        let mut out = self.clone();
        out.screenshots = active(self.screenshots, self.no_screenshots, file, flag)?;
        notice(out.screenshots && !self.screenshots);
        if out.screenshots {
            out.widths = out
                .widths
                .or_else(|| file.and_then(|file| file.widths.clone()));
            out.hide = hide(&self.hide, file, &[&project.old_hide, &project.new_hide]);
            out.screenshot_limit = out
                .screenshot_limit
                .or_else(|| file.and_then(|file| file.limit));
        }
        Ok(out)
    }

    /// The settings of the screenshots, or `None` with no `--screenshots`.
    pub fn settings(&self) -> Option<Screenshots> {
        self.screenshots.then(|| Screenshots {
            options: Options {
                widths: widths(self.widths.as_ref()),
                hide: self.hide.clone(),
                chrome: self.chrome.clone(),
                sandbox: !self.no_chrome_sandbox,
                ..Options::default()
            },
            limit: limit(self.screenshot_limit),
            parallel: DEFAULT_PARALLEL,
        })
    }
}

/// The flags of the visual check of `webdiff site` (f0012, f0026).
#[derive(Args, Clone, Debug)]
pub struct SiteScreenshotArgs {
    /// Compare the screenshots of the matched pages of the new site with the
    /// screenshots of the old site, in headless Chrome. The old site can be
    /// `snapshot:DIR` of `webdiff snapshot --screenshots`: then the new
    /// screenshots use its widths and its hidden elements. Or it is a live
    /// site, and both sites get screenshots. A `screenshots` section of the
    /// project file also activates the check.
    #[clap(long = "screenshots", conflicts_with = "no_screenshots")]
    pub screenshots: bool,
    /// Make no visual check, also with a `screenshots` section in the project
    /// file.
    #[clap(long)]
    pub no_screenshots: bool,
    /// With a live old site: the viewport widths of the screenshots, in CSS
    /// pixels, from 1 to 3840, separated by commas. The default is
    /// 375,768,1280. A snapshot has its own widths.
    #[clap(
        long,
        value_name = "PX,...",
        value_delimiter = ',',
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_WIDTH))
    )]
    pub widths: Option<Vec<u32>>,
    /// With a live old site: a CSS selector of the elements to hide in the
    /// screenshots, for example a cookie banner. Give the option one time for
    /// each selector. A snapshot has its own hidden elements.
    #[clap(long, value_name = "SELECTOR")]
    pub hide: Vec<String>,
    /// With a live old site: the most page pairs with screenshots, the first
    /// matched pairs of HTML pages with a 2xx status, sorted by the old URL.
    /// The default is 100.
    #[clap(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    pub screenshot_limit: Option<u32>,
    /// The share of different pixels, in percent, above which a page pair
    /// counts as visually changed. The default is 0.1.
    #[clap(long, value_name = "PERCENT", value_parser = parse_percent)]
    pub visual_threshold: Option<f64>,
    /// Write the images of each visually changed page pair into this
    /// directory: NAME-old.png, NAME-new.png, and NAME-diff.png. The HTML
    /// report links to them.
    #[clap(long, value_name = "DIR")]
    pub visual_diff: Option<PathBuf>,
    /// The Chrome executable. The default is a search in the usual places.
    #[clap(long, value_name = "PATH")]
    pub chrome: Option<PathBuf>,
    /// Start Chrome with no sandbox, for example in a container with no
    /// user namespaces. Use it only for sites that you trust.
    #[clap(long)]
    pub no_chrome_sandbox: bool,
    /// True when only the `screenshots` section of the project file
    /// activates the check, with no flag of the screenshots. Then a
    /// snapshot of the old site with no screenshots skips the check, with a
    /// notice. It is no flag.
    #[clap(skip)]
    pub from_file: bool,
}

impl SiteScreenshotArgs {
    /// The flags with the values of the `screenshots` section of `project`.
    /// `snapshots` tells if the old site and the new site are snapshots.
    ///
    /// - The hidden elements of both sites of the file apply to both sites.
    /// - With a snapshot of the old site, the file gives no widths, hidden
    ///   elements, or limit: the snapshot has its own.
    /// - When only the file activates the check, and the new site is a
    ///   snapshot, the check stays off, with a notice: it needs a live new
    ///   site. So an offline comparison of two snapshots still works.
    ///
    /// # Errors
    ///
    /// Returns a message for the user for a flag of the visual check with no
    /// check, and when the `diff` directory of the file leaves the
    /// directory of the file.
    pub fn resolve(&self, project: &Project, snapshots: (bool, bool)) -> Result<Self, String> {
        let (old_snapshot, new_snapshot) = snapshots;
        let file = project.screenshots.as_ref();
        let flag = given(&[
            ("--widths", self.widths.is_some()),
            ("--hide", !self.hide.is_empty()),
            ("--screenshot-limit", self.screenshot_limit.is_some()),
            ("--visual-threshold", self.visual_threshold.is_some()),
            ("--visual-diff", self.visual_diff.is_some()),
            ("--chrome", self.chrome.is_some()),
            ("--no-chrome-sandbox", self.no_chrome_sandbox),
        ]);
        let mut out = self.clone();
        out.screenshots = active(self.screenshots, self.no_screenshots, file, flag)?;
        out.from_file = out.screenshots && !self.screenshots && flag.is_none();
        if out.from_file && new_snapshot {
            eprintln!(
                "webdiff: the new site is a snapshot, so the `screenshots` section of the project file gives no visual check. It needs a live new site."
            );
            out.screenshots = false;
            out.from_file = false;
        }
        notice(out.screenshots && !self.screenshots);
        if !out.screenshots {
            return Ok(out);
        }
        if !old_snapshot {
            out.widths = out
                .widths
                .or_else(|| file.and_then(|file| file.widths.clone()));
            out.hide = hide(&self.hide, file, &[&project.old_hide, &project.new_hide]);
            out.screenshot_limit = out
                .screenshot_limit
                .or_else(|| file.and_then(|file| file.limit));
        }
        out.visual_threshold = out
            .visual_threshold
            .or_else(|| file.and_then(|file| file.threshold));
        out.visual_diff = match (&out.visual_diff, file.and_then(|file| file.diff.as_ref())) {
            (Some(flag), _) => Some(flag.clone()),
            (None, Some(dir)) => Some(project.check_output_dir(dir)?),
            (None, None) => None,
        };
        Ok(out)
    }

    /// The settings of the visual check, or `None` with no `--screenshots`.
    pub fn settings(&self) -> Option<VisualCheck> {
        self.screenshots.then(|| VisualCheck {
            options: Options {
                widths: widths(self.widths.as_ref()),
                hide: self.hide.clone(),
                chrome: self.chrome.clone(),
                sandbox: !self.no_chrome_sandbox,
                ..Options::default()
            },
            threshold: threshold(self.visual_threshold),
            parallel: DEFAULT_PARALLEL,
            // The report keeps the images only to write them.
            images: self.visual_diff.is_some(),
            limit: limit(self.screenshot_limit),
        })
    }

    /// The first flag for a live old site that the command line gives, or
    /// `None`. With a snapshot of the old site, such a flag is an error: the
    /// snapshot has its own widths, hidden elements, and pages.
    pub fn live_flag(&self) -> Option<&'static str> {
        given(&[
            ("--widths", self.widths.is_some()),
            ("--hide", !self.hide.is_empty()),
            ("--screenshot-limit", self.screenshot_limit.is_some()),
        ])
    }
}

/// The flags of the screenshots of `webdiff page` (f0020).
#[derive(Args, Clone, Debug)]
pub struct PageScreenshotArgs {
    /// Compare screenshots of the two pages in headless Chrome, at each width
    /// of --widths. Chrome or Chromium must be installed. Chrome runs the
    /// scripts of the pages, so take screenshots of sites that you trust. A
    /// `screenshots` section of the project file also activates them.
    #[clap(long = "screenshots", conflicts_with = "no_screenshots")]
    pub screenshots: bool,
    /// Take no screenshots, also with a `screenshots` section in the project
    /// file.
    #[clap(long)]
    pub no_screenshots: bool,
    /// The viewport widths of the screenshots, in CSS pixels, from 1 to
    /// 3840, separated by commas. The default is 375,768,1280.
    #[clap(
        long,
        value_name = "PX,...",
        value_delimiter = ',',
        value_parser = clap::value_parser!(u32).range(1..=i64::from(MAX_WIDTH))
    )]
    pub widths: Option<Vec<u32>>,
    /// A CSS selector of the elements to hide in the screenshots, for
    /// example a cookie banner or a carousel. They keep their place. Give
    /// the option one time for each selector.
    #[clap(long, value_name = "SELECTOR")]
    pub hide: Vec<String>,
    /// The share of different pixels, in percent, above which a width
    /// counts as visually changed. The default is 0.1.
    #[clap(long, value_name = "PERCENT", value_parser = parse_percent)]
    pub visual_threshold: Option<f64>,
    /// Write the images of each visually changed width into this directory:
    /// NAME_WIDTH-old.png, NAME_WIDTH-new.png, and NAME_WIDTH-diff.png. NAME
    /// has the path of the old page and a hash of the two URLs. The HTML
    /// report links to them.
    #[clap(long, value_name = "DIR")]
    pub visual_diff: Option<PathBuf>,
    /// The Chrome executable. The default is a search in the usual places.
    #[clap(long, value_name = "PATH")]
    pub chrome: Option<PathBuf>,
    /// Start Chrome with no sandbox, for example in a container with no
    /// user namespaces. Use it only for sites that you trust.
    #[clap(long)]
    pub no_chrome_sandbox: bool,
}

impl PageScreenshotArgs {
    /// The flags with the values of the `screenshots` section of `project`.
    /// The hidden elements of both sites of the file apply to both pages. A
    /// page comparison has one pair, so the file `limit` does not apply.
    ///
    /// # Errors
    ///
    /// Returns a message for the user for a flag of the screenshots with no
    /// screenshots, and when the `diff` directory of the file leaves the
    /// directory of the file.
    pub fn resolve(&self, project: &Project) -> Result<Self, String> {
        let file = project.screenshots.as_ref();
        let flag = given(&[
            ("--widths", self.widths.is_some()),
            ("--hide", !self.hide.is_empty()),
            ("--visual-threshold", self.visual_threshold.is_some()),
            ("--visual-diff", self.visual_diff.is_some()),
            ("--chrome", self.chrome.is_some()),
            ("--no-chrome-sandbox", self.no_chrome_sandbox),
        ]);
        let mut out = self.clone();
        out.screenshots = active(self.screenshots, self.no_screenshots, file, flag)?;
        notice(out.screenshots && !self.screenshots);
        if !out.screenshots {
            return Ok(out);
        }
        out.widths = out
            .widths
            .or_else(|| file.and_then(|file| file.widths.clone()));
        out.hide = hide(&self.hide, file, &[&project.old_hide, &project.new_hide]);
        out.visual_threshold = out
            .visual_threshold
            .or_else(|| file.and_then(|file| file.threshold));
        out.visual_diff = match (&out.visual_diff, file.and_then(|file| file.diff.as_ref())) {
            (Some(flag), _) => Some(flag.clone()),
            (None, Some(dir)) => Some(project.check_output_dir(dir)?),
            (None, None) => None,
        };
        Ok(out)
    }

    /// The settings of the comparison of the screenshots, or `None` with no
    /// `--screenshots`.
    pub fn settings(&self) -> Option<VisualCheck> {
        self.screenshots.then(|| VisualCheck {
            options: Options {
                widths: widths(self.widths.as_ref()),
                hide: self.hide.clone(),
                chrome: self.chrome.clone(),
                sandbox: !self.no_chrome_sandbox,
                ..Options::default()
            },
            threshold: threshold(self.visual_threshold),
            parallel: DEFAULT_PARALLEL,
            // The report keeps the images only to write them.
            images: self.visual_diff.is_some(),
            // A comparison of two pages has one pair.
            limit: 1,
        })
    }
}

/// The name of the first flag of `flags` that the command line gives.
fn given(flags: &[(&'static str, bool)]) -> Option<&'static str> {
    flags
        .iter()
        .find(|(_, given)| *given)
        .map(|(name, _)| *name)
}

/// True when the screenshots are active: `--screenshots` or the section
/// `file`, and no `--no-screenshots`.
///
/// # Errors
///
/// Returns a message for the user when `flag`, a flag of the screenshots,
/// comes with no screenshots.
fn active(
    screenshots: bool,
    no_screenshots: bool,
    file: Option<&ScreenshotsSection>,
    flag: Option<&'static str>,
) -> Result<bool, String> {
    let active = !no_screenshots && (screenshots || file.is_some());
    match flag {
        Some(flag) if !active => Err(format!(
            "{flag} needs the screenshots: give --screenshots, or a `screenshots` section in the project file, with no --no-screenshots."
        )),
        _ => Ok(active),
    }
}

/// The notice when the project file, not `--screenshots`, activates the
/// screenshots (`from_file`). A project file can come from an other
/// person, and Chrome runs the scripts of the pages, so the user must see
/// it.
fn notice(from_file: bool) {
    if from_file {
        eprintln!(
            "webdiff: the project file takes screenshots in headless Chrome (`screenshots`). Give --no-screenshots for none."
        );
    }
}

/// The elements to hide: the flags `flag`, or else the `hide` of the
/// section `file` and of each site of `sites`, each selector one time.
fn hide(flag: &[String], file: Option<&ScreenshotsSection>, sites: &[&[String]]) -> Vec<String> {
    if !flag.is_empty() {
        return flag.to_vec();
    }
    let mut hide: Vec<String> = file.map(|file| file.hide.clone()).unwrap_or_default();
    for selector in sites.iter().flat_map(|site| site.iter()) {
        if !hide.contains(selector) {
            hide.push(selector.clone());
        }
    }
    hide
}

/// The widths of the flags or the file, or [`DEFAULT_WIDTHS`].
fn widths(widths: Option<&Vec<u32>>) -> Vec<u32> {
    widths.cloned().unwrap_or_else(|| DEFAULT_WIDTHS.to_vec())
}

/// The limit of the flags or the file, or [`DEFAULT_LIMIT`].
fn limit(limit: Option<u32>) -> usize {
    limit.map_or(DEFAULT_LIMIT, |limit| {
        usize::try_from(limit).unwrap_or(usize::MAX)
    })
}

/// The threshold in percent of the flags or the file, as a share from 0 to
/// 1, or [`DEFAULT_VISUAL_THRESHOLD`].
fn threshold(percent: Option<f64>) -> f64 {
    percent.map_or(DEFAULT_VISUAL_THRESHOLD, |percent| percent / 100.0)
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

    #[test]
    fn a_hide_flag_replaces_the_file_and_the_sites() {
        let file = ScreenshotsSection {
            hide: vec!["#banner".to_owned()],
            ..ScreenshotsSection::default()
        };
        let old = ["#banner".to_owned(), ".carousel".to_owned()];
        let new = [".slider".to_owned()];

        assert_eq!(
            hide(&[], Some(&file), &[&old, &new]),
            ["#banner", ".carousel", ".slider"]
        );
        assert_eq!(
            hide(&[".ad".to_owned()], Some(&file), &[&old, &new]),
            [".ad"]
        );
    }

    #[test]
    fn the_section_activates_the_screenshots_and_the_flag_stops_them() {
        let file = ScreenshotsSection::default();

        assert_eq!(active(false, false, Some(&file), None), Ok(true));
        assert_eq!(active(false, true, Some(&file), None), Ok(false));
        assert_eq!(active(true, false, None, None), Ok(true));
        assert!(active(false, false, None, Some("--widths")).is_err());
        assert!(active(false, true, Some(&file), Some("--hide")).is_err());
    }
}
