use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};
use webdiff::inventory::MapRule;
use webdiff::url::Url;

/// The subcommands of `webdiff`.
#[derive(Subcommand)]
#[expect(
    clippy::large_enum_variant,
    reason = "clap parses the command line one time, so the size of the enum does not matter"
)]
pub enum Commands {
    /// Crawl the site of --url1 and print the URLs of its pages. The
    /// command does not use --url2 yet.
    Page {
        /// URL of the first page
        #[clap(short, long)]
        url1: String,
        /// URL of the second page
        // No short flag: `-u` is the short flag of `--url1` (b0003).
        #[clap(long)]
        url2: String,
    },
    /// Compare the page inventory of an old site and a new site.
    ///
    /// The command crawls the two sites at the same time. It maps each page
    /// of the old site to its expected URL on the new site, and prints the
    /// missing pages and the new pages.
    Site {
        /// The start URL of the old site.
        #[clap(value_parser = parse_site_url)]
        old: Url,
        /// The start URL of the new site. The mapping replaces the scheme,
        /// the host, and the port of each old URL with those of this URL.
        /// When this URL redirects to an other origin, the mapping uses that
        /// origin.
        #[clap(value_parser = parse_site_url)]
        new: Url,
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
        /// The format of the result: a short text summary, or the full JSON
        /// report.
        #[clap(long, value_enum, default_value_t = Format::Text)]
        format: Format,
        /// Write the result into this file, not to stdout.
        #[clap(long, value_name = "FILE")]
        output: Option<PathBuf>,
        /// The result classes that give exit status 1, separated by commas.
        /// `none` gives exit status 0 for each complete comparison.
        #[clap(
            long,
            value_enum,
            value_delimiter = ',',
            default_value = "missing",
            value_name = "CLASSES"
        )]
        fail_on: Vec<FailClass>,
    },
}

/// The output format of a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum Format {
    /// A short summary for a person.
    Text,
    /// The full report as JSON, for a program or a CI job.
    Json,
}

/// A result class that can give exit status 1 (`--fail-on`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum FailClass {
    /// A page of the old site that does not exist on the new site.
    Missing,
    /// A page of the new site that no page of the old site maps to.
    New,
    /// No class: a complete comparison always gives exit status 0.
    None,
}

impl FailClass {
    /// The name of the class in the output and in the JSON report.
    pub fn name(self) -> &'static str {
        match self {
            Self::Missing => "missing",
            Self::New => "new",
            Self::None => "none",
        }
    }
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
