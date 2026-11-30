use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};
use webdiff::inventory::MapRule;
use webdiff::url::Url;

/// The subcommands of `webdiff`.
#[derive(Subcommand, Clone)]
pub enum Commands {
    /// Compare two single pages, with no crawl: the HTTP status, the final
    /// URL after the redirects, the SEO metadata, the main text, and with
    /// --screenshots their look in headless Chrome (f0020). A difference
    /// gives exit status 1.
    Page {
        /// The URL of the old page, with http or https.
        #[clap(value_parser = parse_site_url)]
        old: Url,
        /// The URL of the new page, with http or https.
        #[clap(value_parser = parse_site_url)]
        new: Url,
        /// A rule that changes the path of the old URLs, in the form FROM=TO,
        /// as for `webdiff site`. The SEO comparison maps the links of the
        /// old page to other old pages with it, for example `hreflang`.
        #[clap(long = "map", value_name = "RULE")]
        map: Vec<MapRule>,
        /// The format of the result: a short text summary (the default), the
        /// JSON report, or the HTML report.
        #[clap(long, value_enum)]
        format: Option<SiteFormat>,
        /// Write the result into this file, not to stdout.
        #[clap(long, value_name = "FILE")]
        output: Option<PathBuf>,
        /// Write the diff of the texts as an HTML page into this file, also
        /// for a text that differs only a little.
        #[clap(long, value_name = "FILE")]
        content_diff: Option<PathBuf>,
        #[clap(flatten)]
        screenshots: super::screenshots::PageScreenshotArgs,
    },
    /// Crawl a site and print the URLs of its pages, one on each line, for a
    /// script (f0020).
    Crawl {
        /// The start URL of the site, with http or https.
        #[clap(value_parser = parse_site_url)]
        url: Url,
    },
    /// Compare the page inventory of an old site and a new site.
    ///
    /// The command crawls the two sites at the same time. It maps each page
    /// of the old site to its expected URL on the new site, and prints the
    /// missing pages and the new pages.
    Site {
        /// The start URL of the old site, or `snapshot:DIR` for a snapshot of
        /// `webdiff snapshot`. The default is `sites.old` of the project
        /// file.
        #[clap(value_parser = parse_site_or_snapshot)]
        old: Option<Url>,
        /// The start URL of the new site. The mapping replaces the scheme,
        /// the host, and the port of each old URL with those of this URL.
        /// When this URL redirects to an other origin, the mapping uses that
        /// origin. Or `snapshot:DIR`. The default is `sites.new` of the
        /// project file.
        #[clap(value_parser = parse_site_or_snapshot)]
        new: Option<Url>,
        /// A rule that changes the path of the old URLs, in the form FROM=TO.
        /// A FROM that starts with `/` is a path prefix (`/de/produkte/=/de/products/`).
        /// A FROM that starts with `^` is a regular expression, and TO can use
        /// its groups (`^/news/(\d+)/(.*)$=/blog/$1-$2`). The first rule that
        /// matches applies. Give the option one time for each rule.
        #[clap(long = "map", value_name = "RULE")]
        map: Vec<MapRule>,
        /// Treat `/blog/` and `/blog` as different pages. By default, a
        /// trailing slash does not change the page.
        #[clap(long)]
        strict_trailing_slash: bool,
        /// The format of the result: a short text summary (the default), the
        /// full JSON report, or the HTML report, one page for a browser.
        #[clap(long, value_enum)]
        format: Option<SiteFormat>,
        /// Write the result into this file, not to stdout.
        #[clap(long, value_name = "FILE")]
        output: Option<PathBuf>,
        /// Also write an HTML page into this file. It shows the page pairs
        /// whose text changed, with the removed and the added words marked,
        /// and the mojibake of the new site. The page loads nothing, so it
        /// opens with no network access.
        #[clap(long, value_name = "FILE")]
        content_diff: Option<PathBuf>,
        /// The result classes that give exit status 1, separated by commas:
        /// `missing`, `new`, `seo` (the SEO metadata), `content` (the text
        /// of the pages), `links` (the links and the assets of the new
        /// site), and `visual` (the screenshots, with --screenshots). The
        /// default is `missing`. `none` gives exit status 0 for
        /// each complete comparison.
        #[clap(long, value_enum, value_delimiter = ',', value_name = "CLASSES")]
        fail_on: Option<Vec<FailClass>>,
        /// A staging host: a link or an asset of the new site on it gives
        /// the link result `to_staging`. A host, or a host and a port, for
        /// example `staging.new.example`. Give the option one time for each
        /// host.
        #[clap(long, value_name = "HOST")]
        staging_host: Vec<String>,
        /// Also check the links and the assets on other hosts. These
        /// requests go to third parties. They go one at a time for each
        /// host, at least 1 s apart, with no header and no credentials.
        #[clap(long)]
        check_external: bool,
        /// The visual check (f0012).
        #[clap(flatten)]
        screenshots: super::screenshots::SiteScreenshotArgs,
    },
    /// Check that each old URL reaches its page with a permanent redirect.
    ///
    /// The command sends the path of each old URL to --host, and follows
    /// the redirect chain. Each URL gets one result, the worst that
    /// applies: loop, broken, chain_too_long, wrong_target, not_permanent,
    /// or ok.
    Redirects {
        /// The old URLs: a sitemap (an http or https URL that ends with
        /// `.xml`), a site to crawl (an other http or https URL), a snapshot
        /// of `webdiff snapshot` (`snapshot:DIR`), or a text file with one
        /// URL on each line.
        /// The default is `redirects.from` of the project file, else a crawl
        /// of `sites.old`.
        #[clap(long, value_name = "SOURCE")]
        from: Option<String>,
        /// The origin that receives the path of each old URL, for example a
        /// staging host, or the old domain after the cutover. The default is
        /// `redirects.host` of the project file, else `sites.new`.
        #[clap(long, value_parser = parse_site_url, value_name = "ORIGIN")]
        host: Option<Url>,
        /// The origin where each redirect chain must end: the old URL with
        /// the mapping rules, on this origin. The default is --host.
        #[clap(long, value_parser = parse_site_url, value_name = "ORIGIN")]
        target: Option<Url>,
        /// A rule that changes the path of the old URLs, in the form
        /// FROM=TO, as for `site`. Give the option one time for each rule.
        #[clap(long = "map", value_name = "RULE")]
        map: Vec<MapRule>,
        /// The largest number of redirects of a chain that is ok. A chain
        /// with more is chain_too_long. The default is 2.
        #[clap(long, value_name = "N")]
        max_redirects: Option<usize>,
        /// Treat `/blog/` and `/blog` as different pages. By default, a
        /// trailing slash does not change the page.
        #[clap(long)]
        strict_trailing_slash: bool,
        /// The format of the result: a short text summary (the default), or
        /// the full JSON report.
        #[clap(long, value_enum)]
        format: Option<Format>,
        /// Write the result into this file, not to stdout.
        #[clap(long, value_name = "FILE")]
        output: Option<PathBuf>,
        /// The results that give exit status 1, separated by commas. The
        /// default is each result other than ok. `none` gives exit status 0
        /// for each complete check.
        #[clap(long, value_enum, value_delimiter = ',', value_name = "RESULTS")]
        fail_on: Option<Vec<RedirectClass>>,
    },
    /// Write a load test plan for driller (benchmark.yml) from a crawl of the
    /// new site.
    ///
    /// The plan has one request for each page of the crawl with a 2xx
    /// status, in the order of the crawl. Run it with `driller run
    /// --benchmark FILE`. For a site behind Basic Auth, set
    /// WEBDIFF_BASIC_AUTH to the Base64 form of user:password: the plan has
    /// no secret.
    Plan {
        /// The start URL of the new site. The default is `sites.new` of the
        /// project file.
        url: Option<Url>,
        /// Write the plan into this file, not to stdout.
        #[clap(long, value_name = "FILE")]
        output: Option<PathBuf>,
        /// How many times driller runs the plan. The default is 1, or the
        /// value of --users.
        #[clap(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
        iterations: Option<u32>,
        /// How many iterations of the plan run at the same time (the
        /// `concurrency` of driller), at most --iterations. Without it,
        /// driller runs each iteration at the same time.
        #[clap(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
        users: Option<u32>,
    },
    /// Save a crawl of a site as a snapshot directory, for a later
    /// comparison with `webdiff site snapshot:DIR NEW` (f0013).
    ///
    /// The snapshot has the status, the redirect, the SEO metadata, the main
    /// text, and the links and assets of each page, and the robots.txt and
    /// the sitemap of the site. Two snapshots of the same content differ
    /// only in the time of the manifest.
    Snapshot {
        /// The start URL of the site. The default is the URL of --site in
        /// the project file.
        #[clap(value_parser = parse_site_url)]
        url: Option<Url>,
        /// The directory of the snapshot. It must be new or empty, or hold a
        /// snapshot, which the new one replaces.
        #[clap(long, value_name = "DIR")]
        output: PathBuf,
        /// The site of the project file: its URL, its crawl settings, and
        /// its content selectors.
        #[clap(long, value_enum, default_value = "old")]
        site: SnapshotSite,
        /// The screenshots of the pages (f0012).
        #[clap(flatten)]
        screenshots: super::screenshots::ScreenshotArgs,
    },
    /// Write a commented example of the project file `webdiff.yml`.
    Init {
        /// The file to write. The default is `webdiff.yml`. An existing file
        /// stays as it is, and the command fails.
        #[clap(long, value_name = "FILE")]
        output: Option<PathBuf>,
    },
}

/// A result of the `redirects` command that can give exit status 1
/// (`--fail-on`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "snake_case")]
pub enum RedirectClass {
    /// The chain comes back to a URL that it requested before.
    Loop,
    /// The chain ends with an error status or with no response.
    Broken,
    /// The chain has more redirects than --max-redirects.
    ChainTooLong,
    /// The chain ends at an other URL than the expected URL.
    WrongTarget,
    /// A redirect of the chain is not 301 or 308.
    NotPermanent,
    /// No result: a complete check always gives exit status 0.
    None,
}

/// The output format of a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// A short summary for a person.
    Text,
    /// The full report as JSON, for a program or a CI job.
    Json,
}

/// The output format of `webdiff site` and `webdiff page`: the formats of
/// [`Format`], and the HTML report (f0014, f0020).
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SiteFormat {
    /// A short summary for a person.
    Text,
    /// The full report as JSON, for a program or a CI job.
    Json,
    /// The full report as one self-contained HTML page, for a person who
    /// reads it in a browser.
    Html,
}

/// The site of the project file for `webdiff snapshot`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum SnapshotSite {
    /// `sites.old`.
    Old,
    /// `sites.new`.
    New,
}

/// A result class that can give exit status 1 (`--fail-on`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FailClass {
    /// A page of the old site that does not exist on the new site.
    Missing,
    /// A page of the new site that no page of the old site maps to.
    New,
    /// A difference of the SEO metadata of a page pair, or a problem of the
    /// SEO metadata of the new site (f0009).
    Seo,
    /// A page pair whose text changed below the threshold, or a page of the
    /// new site with mojibake that its old page does not have (f0010).
    Content,
    /// A link or an asset of the new site that is broken, on the old host,
    /// on a staging host, or mixed content (f0011).
    Links,
    /// A page pair whose screenshot differs from the snapshot above the
    /// threshold of `--visual-threshold` (f0012).
    Visual,
    /// No class: a complete comparison always gives exit status 0.
    None,
}

impl FailClass {
    /// The name of the class in the output and in the JSON report.
    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::New => "new",
            Self::Seo => "seo",
            Self::Content => "content",
            Self::Links => "links",
            Self::Visual => "visual",
            Self::None => "none",
        }
    }
}

/// Reads a site of `webdiff site`: an `http` or `https` URL, or
/// `snapshot:DIR`, the directory of a snapshot (f0013).
fn parse_site_or_snapshot(text: &str) -> Result<Url, String> {
    if let Some(dir) = text.strip_prefix("snapshot:") {
        if dir.is_empty() {
            return Err(
                "`snapshot:` needs the directory of the snapshot, for example snapshot:./old"
                    .to_owned(),
            );
        }
        // Each byte but a letter or a digit is percent-encoded, so the URL
        // parser changes nothing of the path: `#`, `?`, `%`, `..`, or `//`
        // stay as the user wrote them.
        let path = percent_encoding::utf8_percent_encode(dir, percent_encoding::NON_ALPHANUMERIC);
        return Url::parse(&format!("snapshot:{path}"))
            .map_err(|error| format!("not a valid snapshot: {error}"));
    }
    parse_site_url(text)
}

/// Reads the start URL of a site. It must be an `http` or `https` URL.
fn parse_site_url(text: &str) -> Result<Url, String> {
    let url = Url::parse(text).map_err(|error| format!("not a valid URL: {error}"))?;
    match url.scheme() {
        "http" | "https" => Ok(url),
        scheme => Err(format!(
            "the scheme `{scheme}` is not supported. Use http or https"
        )),
    }
}
