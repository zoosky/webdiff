//! The files of a snapshot as JSON records (f0013). The types of the crawl
//! have no serde form, so these records copy their fields, with each URL as
//! a string.

use serde::{Deserialize, Serialize};

/// `manifest.json` of a snapshot.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Manifest {
    /// The schema version of the snapshot.
    pub schema_version: u32,
    /// The tool that wrote the snapshot.
    pub tool: Tool,
    /// The time of the snapshot, in UTC, as RFC 3339. Two snapshots of the
    /// same content differ only in this field.
    pub created: String,
    /// The start URL of the crawl, with no credentials.
    pub start: String,
    /// The origin where the crawl landed.
    pub origin: String,
    /// The `User-Agent` of the crawl, for the group of `robots.txt`.
    pub user_agent: String,
    /// True when the crawl respected `robots.txt`.
    pub respect_robots: bool,
    /// The page limit of the crawl, or `null`.
    pub limit: Option<u32>,
    /// The limit, when the crawl stopped at it, or `null`.
    pub limit_reached: Option<u32>,
    /// The URLs that `robots.txt` disallowed in the crawl, sorted.
    pub robots_disallowed: Vec<String>,
    /// `robots.txt` of the site.
    pub robots: RobotsRecord,
    /// The URL of the sitemap, or `null`.
    pub sitemap_url: Option<String>,
    /// The sitemap of the site.
    pub sitemap: SitemapRecord,
    /// Each page of the crawl, sorted by URL, and its file.
    pub pages: Vec<PageEntry>,
    /// The screenshots of the pages (f0012), or no field for a snapshot
    /// with no screenshots. So a snapshot with no screenshots has the same
    /// manifest as before, and an older webdiff reads it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub screenshots: Option<ScreenshotsRecord>,
}

/// The screenshots of a snapshot (f0012).
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ScreenshotsRecord {
    /// The viewport widths, in CSS pixels.
    pub widths: Vec<u32>,
    /// The CSS selectors of the hidden elements.
    pub hide: Vec<String>,
    /// Each screenshot, sorted by URL and width.
    pub shots: Vec<ShotRecord>,
}

/// One screenshot of a snapshot: its file in the directory `screenshots`,
/// or the reason why it failed.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ShotRecord {
    /// The URL of the page, with no credentials.
    pub url: String,
    /// The viewport width, in CSS pixels.
    pub width: u32,
    /// The name of the PNG file, or no field for a failed screenshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// The reason of a failed screenshot, or no field.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The schema version of a manifest, read first: a manifest of an other
/// version can lack the fields of this one.
#[derive(Debug, Deserialize)]
pub(super) struct Version {
    /// The schema version of the snapshot.
    pub schema_version: u32,
}

/// The owner of a manifest, read before a snapshot replaces a directory: a
/// directory with a `manifest.json` of an other tool is not a snapshot.
#[derive(Debug, Deserialize)]
pub(super) struct Owner {
    /// The tool that wrote the manifest.
    pub tool: OwnerTool,
}

/// The name of the tool of a manifest.
#[derive(Debug, Deserialize)]
pub(super) struct OwnerTool {
    /// `webdiff` for a snapshot.
    pub name: String,
}

/// The tool that wrote a snapshot.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct Tool {
    /// `webdiff`.
    pub name: String,
    /// The version of webdiff.
    pub version: String,
}

/// `robots.txt` of a site.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum RobotsRecord {
    /// The text is in the file `file` of the snapshot.
    Text {
        /// The name of the file.
        file: String,
    },
    /// The site has no file: a 4xx status.
    NotFound {
        /// The status.
        status: u16,
    },
    /// The file is not available: a 5xx status.
    Unavailable {
        /// The status.
        status: u16,
    },
    /// The file cannot be read.
    Unreadable,
}

/// The sitemap of a site.
#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum SitemapRecord {
    /// The URLs are in the file `file` of the snapshot.
    Urls {
        /// The name of the file.
        file: String,
    },
    /// The site has no sitemap: a 4xx status.
    NotFound {
        /// The status.
        status: u16,
    },
    /// The sitemap cannot be read.
    Unknown,
}

/// A page of the manifest.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct PageEntry {
    /// The URL that the crawl requested.
    pub url: String,
    /// The file of the page, in the directory `pages`.
    pub file: String,
}

/// The file of one page.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct PageRecord {
    /// The URL that the crawl requested.
    pub url: String,
    /// The final status.
    pub status: u16,
    /// The final URL, when a redirect changed it.
    pub redirect: Option<String>,
    /// The `Content-Type` header.
    pub content_type: Option<String>,
    /// The SEO metadata of the location of the page, or `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata: Option<MetadataRecord>,
    /// The main text of the location of the page, or `null`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<TextRecord>,
    /// The links and the assets of the location of the page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<ReferenceRecord>,
}

/// The SEO metadata of a page.
#[derive(Debug, Default, Serialize, Deserialize)]
pub(super) struct MetadataRecord {
    pub title: Option<String>,
    pub description: Option<String>,
    pub robots: Option<String>,
    pub canonical: Option<String>,
    pub hreflang: Vec<HreflangRecord>,
    pub h1: Option<String>,
    pub og_title: Option<String>,
    pub og_description: Option<String>,
    pub og_image: Option<String>,
    pub json_ld_types: Vec<String>,
}

/// One `hreflang` link.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct HreflangRecord {
    /// The language.
    pub language: String,
    /// The URL.
    pub url: String,
}

/// The main text of a page.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct TextRecord {
    /// `main` or `body`.
    pub source: String,
    /// True when the read stopped at the size limit.
    pub truncated: bool,
    /// The lines.
    pub lines: Vec<String>,
}

/// A link or an asset of a page.
#[derive(Debug, Serialize, Deserialize)]
pub(super) struct ReferenceRecord {
    /// The URL.
    pub url: String,
    /// `link` or `asset`.
    pub kind: String,
}
