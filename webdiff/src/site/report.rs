//! The results of a comparison of two sites ([`Report`]).

use std::fmt;

#[cfg(feature = "content")]
use super::content;
#[cfg(feature = "visual")]
use super::visual;
use super::{Crawled, Disallowed, FailClass, json, links, seo, text};
use crate::inventory::{Comparison, MapRule, TrailingSlash};

/// The results of a comparison of two sites. Its `Debug` form gives the
/// sites and the counts, with no password.
pub struct Report {
    /// The old site.
    pub(super) old: Crawled,
    /// The new site.
    pub(super) new: Crawled,
    /// The inventory comparison.
    pub(super) comparison: Comparison,
    /// The missing pages and the new pages that `robots.txt` explains.
    pub(super) disallowed: Disallowed,
    /// The SEO results.
    pub(super) seo: seo::Results,
    /// The results of the link check (f0011).
    pub(super) links: links::Results,
    /// The content results (f0010).
    #[cfg(feature = "content")]
    pub(super) content: content::Results,
    /// The results of the visual check (f0012), or `None` with no check.
    #[cfg(feature = "visual")]
    pub(super) visual: Option<visual::VisualResults>,
    /// The start of the links of the HTML report to the images of the
    /// visual check ([`Report::set_visual_images`]).
    #[cfg(feature = "visual")]
    pub(super) visual_images: Option<String>,
    /// The mapping rules.
    pub(super) rules: Vec<MapRule>,
    /// The rule for a trailing slash.
    pub(super) trailing_slash: TrailingSlash,
    /// The classes of [`Options::fail_on`](super::Options::fail_on), each one time.
    pub(super) fail_on: Vec<FailClass>,
    /// The classes of `fail_on` with an entry.
    pub(super) failing: Vec<FailClass>,
}

impl fmt::Debug for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Report")
            .field("old", &self.old)
            .field("new", &self.new)
            .field("matched", &self.comparison.matched.len())
            .field("missing", &self.comparison.missing.len())
            .field("new_pages", &self.comparison.new.len())
            .field("seo", &self.seo.count())
            .field("links", &self.links.count())
            .field("failing", &self.failing)
            .finish_non_exhaustive()
    }
}

impl Report {
    /// The old site.
    pub fn old_site(&self) -> &Crawled {
        &self.old
    }

    /// The new site.
    pub fn new_site(&self) -> &Crawled {
        &self.new
    }

    /// The comparison of the page inventories.
    pub fn comparison(&self) -> &Comparison {
        &self.comparison
    }

    /// The missing pages and the new pages that `robots.txt` explains
    /// (f0022). They still count for their class.
    pub fn robots_disallowed(&self) -> &Disallowed {
        &self.disallowed
    }

    /// The results of the check of the links and the assets of the new
    /// site (f0011).
    pub fn links(&self) -> &links::Results {
        &self.links
    }

    /// The SEO results: the differences of the page pairs, and the problems
    /// of the new site.
    pub fn seo(&self) -> &seo::Results {
        &self.seo
    }

    /// The content results: the page pairs whose text differs, and the
    /// pages of the new site with mojibake (f0010).
    #[cfg(feature = "content")]
    pub fn content(&self) -> &content::Results {
        &self.content
    }

    /// The results of the visual check (f0012): each page pair at each
    /// width, with the share of different pixels. `None` with no
    /// [`Check::with_screenshots`](super::Check::with_screenshots).
    #[cfg(feature = "visual")]
    pub fn visual(&self) -> Option<&visual::VisualResults> {
        self.visual.as_ref()
    }

    /// Lets the HTML report link to the images of each changed pair of the
    /// visual check. A link is `base`, then the
    /// [`name`](super::visual::VisualPair::name) of the pair, then
    /// `-old.png`, `-new.png`, or `-diff.png`. `base` is relative to the HTML
    /// report and ends with `/`, for example `visual/`. The caller writes the
    /// images ([`VisualPair::images`](super::visual::VisualPair::images)).
    #[cfg(feature = "visual")]
    pub fn set_visual_images(&mut self, base: impl Into<String>) {
        self.visual_images = Some(base.into());
    }

    /// The number of entries of `class`.
    pub fn count(&self, class: FailClass) -> usize {
        match class {
            FailClass::Missing => self.comparison.missing.len(),
            FailClass::New => self.comparison.new.len(),
            FailClass::Seo => self.seo.count(),
            FailClass::Links => self.links.count(),
            #[cfg(feature = "content")]
            FailClass::Content => self.content.count(),
            #[cfg(feature = "visual")]
            FailClass::Visual => self.visual.as_ref().map_or(0, visual::VisualResults::count),
        }
    }

    /// The classes of [`Options::fail_on`](super::Options::fail_on) that have an entry, in their
    /// order.
    pub fn failing(&self) -> &[FailClass] {
        &self.failing
    }

    /// True when a class of [`Options::fail_on`](super::Options::fail_on) has an entry.
    pub fn failed(&self) -> bool {
        !self.failing.is_empty()
    }

    /// The report as pretty JSON, with a final newline. `cli/README.md`
    /// describes the schema. Each URL hides its password.
    pub fn to_json(&self) -> String {
        json::json(self)
    }

    /// The text summary: a header line, the notes about the crawls, one line
    /// for each of the first [`TEXT_LIST_LIMIT`](super::TEXT_LIST_LIMIT) entries of each class, and
    /// the counts. Each URL hides its password.
    pub fn text(&self) -> String {
        text::text(self)
    }
}
