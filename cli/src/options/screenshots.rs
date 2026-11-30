//! The flags of the screenshots of the pages (f0012), for `webdiff
//! snapshot`.

use std::path::PathBuf;

use clap::Args;
use webdiff::site::snapshot::{DEFAULT_PARALLEL, Screenshots};
use webdiff::visual::{MAX_WIDTH, Options};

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
