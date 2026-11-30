//! The JSON report of a site comparison ([`super::Report::to_json`]).
//!
//! `cli/README.md` describes the schema. Change [`SCHEMA_VERSION`] when a
//! field changes its meaning, or when you remove a field. A new field does
//! not need a new version. The report hides the password of each URL, as
//! the text output does.

use std::collections::BTreeMap;

use serde::Serialize;

use super::Crawled;
use super::seo::Results as SeoResults;
use crate::inventory::TrailingSlash;
use crate::utils::shown;
#[cfg(feature = "content")]
use content::{Content, content_section};
pub(super) use links::Links;
use links::links_section;

/// The version of the schema of the JSON report.
pub const SCHEMA_VERSION: u32 = 1;

#[cfg(feature = "content")]
pub(crate) mod content;
#[cfg(feature = "visual")]
pub(crate) mod visual;
#[cfg(feature = "visual")]
use visual::{Visual, visual_section};
mod links;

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
    /// The version of webdiff.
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
    /// The number of URLs that the crawl found, and that `robots.txt` of the
    /// site disallowed (f0022).
    pub robots_disallowed: usize,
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
    /// The content results that count for `fail_on`: the `changed` page
    /// pairs, and the pages with mojibake that their old page does not have
    /// (f0010).
    #[cfg(feature = "content")]
    pub content: usize,
    /// The link results that count for `fail_on`: each one but
    /// `redirected` (f0011).
    pub links: usize,
    /// The changed page pairs of the visual check, or no field with no
    /// check (f0012).
    #[cfg(feature = "visual")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual: Option<usize>,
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
    /// The content results (f0010).
    #[cfg(feature = "content")]
    pub content: Content,
    /// The results of the link check (f0011).
    pub links: Links,
    /// The results of the visual check, or no field with no check (f0012).
    #[cfg(feature = "visual")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub visual: Option<Visual>,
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
    /// True when the crawl of the new site found the expected URL, and
    /// `robots.txt` of the new site disallowed it (f0022).
    pub robots_disallowed: bool,
}

/// A page of the new site that no page of the old site maps to.
#[derive(Debug, Serialize)]
pub struct New {
    /// The URL of the page.
    pub url: String,
    /// True when the crawl of the old site found the URL that maps to the
    /// page, and `robots.txt` of the old site disallowed it (f0022).
    pub robots_disallowed: bool,
    /// That URL of the old site, or `null`.
    pub old: Option<String>,
}

/// The SEO section of the report: a list for each field, and the checks.
fn seo_section(seo: &SeoResults) -> Seo {
    let mut fields: BTreeMap<&'static str, Vec<SeoDifference>> = crate::seo::Field::ALL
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
    /// The JSON form of `report`. The templates of the HTML pages read it
    /// too.
    pub(super) fn new(report: &super::Report) -> Self {
        let site = |crawled: &Crawled, pages| Site {
            start: shown(&crawled.start),
            origin: shown(crawled.inventory.origin()),
            pages,
            other_hosts: crawled.inventory.other_hosts().len(),
            limit: crawled.limit,
            limit_reached: crawled.limit_reached.is_some(),
            robots_disallowed: crawled.robots_disallowed.len(),
        };
        let disallowed = &report.disallowed;
        let (old, new) = (&report.old, &report.new);
        let comparison = &report.comparison;
        let seo = &report.seo;
        Self {
            schema_version: SCHEMA_VERSION,
            tool: Tool {
                name: "webdiff",
                version: env!("CARGO_PKG_VERSION"),
            },
            command: "site",
            sites: Sites {
                old: site(old, comparison.old_pages),
                new: site(new, comparison.new_pages),
            },
            options: Options {
                rules: report.rules.iter().map(ToString::to_string).collect(),
                trailing_slash: match report.trailing_slash {
                    TrailingSlash::Keep => "keep",
                    TrailingSlash::Ignore => "ignore",
                },
                limit: (old.limit == new.limit).then_some(old.limit).flatten(),
            },
            summary: Summary {
                matched: comparison.matched.len(),
                missing: comparison.missing.len(),
                new: comparison.new.len(),
                seo: seo.count(),
                #[cfg(feature = "content")]
                content: report.content.count(),
                links: report.links.count(),
                #[cfg(feature = "visual")]
                visual: report
                    .visual
                    .as_ref()
                    .map(super::visual::VisualResults::count),
            },
            fail_on: report.fail_on.iter().map(|class| class.name()).collect(),
            failed: report.failed(),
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
                        robots_disallowed: disallowed.missing(missing),
                    })
                    .collect(),
                new: comparison
                    .new
                    .iter()
                    .map(|page| {
                        let old = disallowed.new_page(page);
                        New {
                            url: shown(page.location()),
                            robots_disallowed: old.is_some(),
                            old: old.map(shown),
                        }
                    })
                    .collect(),
                seo: seo_section(seo),
                #[cfg(feature = "content")]
                content: content_section(&report.content),
                links: links_section(&report.links),
                #[cfg(feature = "visual")]
                visual: report.visual.as_ref().map(visual_section),
            },
        }
    }

    /// The report as pretty JSON, with a final newline.
    fn to_json(&self) -> String {
        // A struct of strings, numbers, and lists always serializes.
        let mut json = serde_json::to_string_pretty(self).unwrap_or_default();
        json.push('\n');
        json
    }
}

/// `report` as pretty JSON, with a final newline.
pub(super) fn json(report: &super::Report) -> String {
    Report::new(report).to_json()
}
