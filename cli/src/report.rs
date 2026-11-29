//! The JSON report of the `site` command.
//!
//! `cli/README.md` describes the schema. Change [`SCHEMA_VERSION`] when a
//! field changes its meaning, or when you remove a field. A new field does
//! not need a new version. The report hides the password of each URL, as the text output
//! does.

use std::collections::BTreeMap;

use serde::Serialize;
use webdiff::inventory::{Comparison, Inventory};
use webdiff::url::Url;

use crate::crawl::shown;
use crate::site::seo::Results as SeoResults;

/// The version of the schema of the JSON report.
pub const SCHEMA_VERSION: u32 = 1;

/// The JSON report of one `site` comparison.
#[derive(Debug, Serialize)]
pub struct Report {
    /// The schema version ([`SCHEMA_VERSION`]).
    pub schema_version: u32,
    /// The program that wrote the report.
    pub tool: Tool,
    /// The command, `site`.
    pub command: &'static str,
    /// The two sites.
    pub sites: Sites,
    /// The options of the comparison.
    pub options: Options,
    /// The number of entries of each result class.
    pub summary: Summary,
    /// The result classes that give exit status 1.
    pub fail_on: Vec<&'static str>,
    /// True when a class of `fail_on` has an entry, so the exit status is 1.
    pub failed: bool,
    /// The entries of each result class, sorted by URL.
    pub results: Results,
}

/// The program that wrote the report.
#[derive(Debug, Serialize)]
pub struct Tool {
    /// `webdiff`.
    pub name: &'static str,
    /// The version of the CLI.
    pub version: &'static str,
}

/// The old site and the new site.
#[derive(Debug, Serialize)]
pub struct Sites {
    /// The old site.
    pub old: Site,
    /// The new site.
    pub new: Site,
}

/// One site of the comparison.
#[derive(Debug, Serialize)]
pub struct Site {
    /// The start URL, in the normal form of the URL parser, with the
    /// password hidden.
    pub start: String,
    /// The origin where the crawl landed, after the redirects of the start
    /// URL.
    pub origin: String,
    /// The number of pages of the site.
    pub pages: usize,
    /// The number of crawled URLs on other hosts, which the comparison
    /// ignores.
    pub other_hosts: usize,
    /// The page limit of the crawl of the site, or `null`.
    pub limit: Option<u32>,
    /// True when the crawl stopped at `--limit`. Then the comparison is
    /// partial: a page that the crawl did not reach shows as missing or new.
    pub limit_reached: bool,
}

/// The options of the comparison.
#[derive(Debug, Serialize)]
pub struct Options {
    /// The mapping rules, in order, in the form `FROM=TO`.
    pub rules: Vec<String>,
    /// `ignore` or `keep`: the rule for a trailing slash.
    pub trailing_slash: &'static str,
    /// The page limit of both crawls, or `null` when there is none or when
    /// each site has its own limit (see `Site::limit`).
    pub limit: Option<u32>,
}

/// The number of entries of each result class.
#[derive(Debug, Serialize)]
pub struct Summary {
    /// The pages of the old site that exist on the new site.
    pub matched: usize,
    /// The pages of the old site that do not exist on the new site.
    pub missing: usize,
    /// The pages of the new site that no page of the old site maps to.
    pub new: usize,
    /// The SEO results: the differences of the page pairs and the problems
    /// of the new site (f0009).
    pub seo: usize,
}

/// The SEO results (f0009).
#[derive(Debug, Serialize)]
pub struct Seo {
    /// One list for each field of the metadata, by the name of the field,
    /// also an empty list. A key is a field name, for example `title`.
    #[serde(flatten)]
    pub fields: BTreeMap<&'static str, Vec<SeoDifference>>,
    /// The problems of the new site.
    pub checks: Vec<SeoCheck>,
}

/// A difference of one field of a page pair.
#[derive(Debug, Serialize)]
pub struct SeoDifference {
    /// The page of the old site.
    pub old: String,
    /// The page of the new site.
    pub new: String,
    /// `changed`, `missing_on_new`, or `new_on_new`.
    pub change: &'static str,
    /// The value of the old page, or `null`.
    pub old_value: Option<String>,
    /// The value of the new page, or `null`.
    pub new_value: Option<String>,
}

/// A problem of the new site.
#[derive(Debug, Serialize)]
pub struct SeoCheck {
    /// `canonical_other_host`, `noindex`, `duplicate_title`,
    /// `robots_disallow`, `sitemap_missing`, `sitemap_broken`, or
    /// `no_sitemap`.
    pub check: &'static str,
    /// The pages, each a URL of the new site (see `SiteProblem::pages`).
    pub pages: Vec<String>,
    /// The canonical link, the meta robots value, the title, the rule of
    /// `robots.txt`, the old URL of `sitemap_missing`, or the HTTP status.
    pub detail: String,
}

/// The entries of each result class.
#[derive(Debug, Serialize)]
pub struct Results {
    /// The matched pages.
    pub matched: Vec<Matched>,
    /// The missing pages.
    pub missing: Vec<Missing>,
    /// The new pages.
    pub new: Vec<New>,
    /// The SEO results.
    pub seo: Seo,
}

/// A page of the old site that exists on the new site.
#[derive(Debug, Serialize)]
pub struct Matched {
    /// The URL of the page on the old site.
    pub old: String,
    /// The URL on the new site that matched the expected URL.
    pub new: String,
    /// The final URL, when `new` redirects to an other location. It is
    /// `null` when the page is at the expected URL.
    pub redirect: Option<String>,
}

/// A page of the old site that does not exist on the new site.
#[derive(Debug, Serialize)]
pub struct Missing {
    /// The URL of the page on the old site.
    pub old: String,
    /// The URL where the page was expected on the new site.
    pub expected: String,
    /// The HTTP status of the expected URL. It is `null` when the crawl of
    /// the new site did not find the URL.
    pub status: Option<u16>,
}

/// A page of the new site that no page of the old site maps to.
#[derive(Debug, Serialize)]
pub struct New {
    /// The URL of the page.
    pub url: String,
}

/// The two crawled sites of a comparison, with their start URLs.
pub struct Input<'a> {
    /// The start URL and the inventory of the old site, and true when its
    /// crawl stopped at `--limit`.
    pub old: (&'a Url, &'a Inventory, bool),
    /// The start URL and the inventory of the new site, and true when its
    /// crawl stopped at `--limit`.
    pub new: (&'a Url, &'a Inventory, bool),
    /// The page limits of the crawls of the old site and of the new site.
    /// The section of a site in the project file can give each site its own
    /// limit (f0008).
    pub limits: (Option<u32>, Option<u32>),
    /// The mapping rules, in their text form.
    pub rules: Vec<String>,
    /// True for `--strict-trailing-slash`.
    pub strict_trailing_slash: bool,
    /// The names of the classes of `--fail-on`.
    pub fail_on: Vec<&'static str>,
    /// True when a class of `--fail-on` has an entry.
    pub failed: bool,
}

/// The SEO section of the report: a list for each field, and the checks.
fn seo_section(seo: &SeoResults) -> Seo {
    let mut fields: BTreeMap<&'static str, Vec<SeoDifference>> = webdiff::seo::Field::ALL
        .iter()
        .map(|field| (field.name(), Vec::new()))
        .collect();
    for entry in &seo.differences {
        let difference = &entry.difference;
        fields
            .entry(difference.field.name())
            .or_default()
            .push(SeoDifference {
                old: shown(&entry.old),
                new: shown(&entry.new),
                change: difference.change.name(),
                old_value: difference.old.clone(),
                new_value: difference.new.clone(),
            });
    }
    Seo {
        fields,
        checks: seo
            .problems
            .iter()
            .map(|problem| SeoCheck {
                check: problem.check.name(),
                pages: problem.pages.iter().map(shown).collect(),
                detail: problem.detail.clone(),
            })
            .collect(),
    }
}

impl Report {
    /// The report of `comparison`, with the SEO results `seo`.
    pub fn new(input: Input<'_>, comparison: &Comparison, seo: &SeoResults) -> Self {
        let site =
            |(start, inventory, limit_reached): (&Url, &Inventory, bool), pages, limit| Site {
                start: shown(start),
                origin: shown(inventory.origin()),
                pages,
                other_hosts: inventory.other_hosts().len(),
                limit,
                limit_reached,
            };
        let (old_limit, new_limit) = input.limits;
        Self {
            schema_version: SCHEMA_VERSION,
            tool: Tool {
                name: "webdiff",
                version: env!("CARGO_PKG_VERSION"),
            },
            command: "site",
            sites: Sites {
                old: site(input.old, comparison.old_pages, old_limit),
                new: site(input.new, comparison.new_pages, new_limit),
            },
            options: Options {
                rules: input.rules,
                trailing_slash: if input.strict_trailing_slash {
                    "keep"
                } else {
                    "ignore"
                },
                limit: (old_limit == new_limit).then_some(old_limit).flatten(),
            },
            summary: Summary {
                matched: comparison.matched.len(),
                missing: comparison.missing.len(),
                new: comparison.new.len(),
                seo: seo.count(),
            },
            fail_on: input.fail_on,
            failed: input.failed,
            results: Results {
                matched: comparison
                    .matched
                    .iter()
                    .map(|matched| Matched {
                        old: shown(matched.old.location()),
                        new: shown(&matched.found),
                        redirect: matched.redirect.as_ref().map(shown),
                    })
                    .collect(),
                missing: comparison
                    .missing
                    .iter()
                    .map(|missing| Missing {
                        old: shown(missing.old.location()),
                        expected: shown(&missing.expected),
                        status: missing.status,
                    })
                    .collect(),
                new: comparison
                    .new
                    .iter()
                    .map(|page| New {
                        url: shown(page.location()),
                    })
                    .collect(),
                seo: seo_section(seo),
            },
        }
    }

    /// The report as pretty JSON, with a final newline.
    pub fn to_json(&self) -> String {
        // A struct of strings, numbers, and lists always serializes.
        let mut json = serde_json::to_string_pretty(self).unwrap_or_default();
        json.push('\n');
        json
    }
}
