//! The write and the read of a snapshot directory (f0013).

use std::collections::HashMap;
use std::fs;
use std::path::Path;

use url::Url;

use super::record::{
    HreflangRecord, Manifest, MetadataRecord, PageEntry, PageRecord, ReferenceRecord, RobotsRecord,
    SitemapRecord, TextRecord, Tool, Version,
};
use super::{SCHEMA_VERSION, Snapshot, names};
use crate::crawl::Crawl;
use crate::crawl::sitemap::File;
use crate::inventory::{CrawledPage, Inventory};
use crate::seo::Metadata;
use crate::site::files::{Files, Sitemap};
use crate::site::links::{Kind, Reference, References};

/// The file of the manifest.
const MANIFEST: &str = "manifest.json";
/// The directory of the page files.
const PAGES: &str = "pages";
/// The file of the text of `robots.txt`.
const ROBOTS: &str = "robots.txt";
/// The file of the URLs of the sitemap.
const SITEMAP: &str = "sitemap.json";

/// Writes `snapshot` into `dir`, or gives the reason why it cannot.
pub(super) fn write(snapshot: &Snapshot, dir: &Path) -> Result<(), String> {
    prepare(dir)?;
    let crawl = &snapshot.crawl;
    let mut pages: Vec<&CrawledPage> = Vec::new();
    for page in &crawl.pages {
        if !pages.iter().any(|kept| kept.url == page.url) {
            pages.push(page);
        }
    }
    pages.sort_by(|a, b| a.url.as_str().cmp(b.url.as_str()));
    let origin = Inventory::new(&snapshot.start, crawl.pages.clone())
        .origin()
        .clone();

    // The metadata, the text, and the references belong to a location. The
    // file of the page at that location keeps them, else the file of the
    // first page that redirects there.
    let mut holder: HashMap<&Url, usize> = HashMap::new();
    for (index, page) in pages.iter().enumerate() {
        let slot = holder.entry(page.location()).or_insert(index);
        if page.redirect.is_none() && pages[*slot].redirect.is_some() {
            *slot = index;
        }
    }

    let pages_dir = dir.join(PAGES);
    fs::create_dir_all(&pages_dir).map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    for (index, page) in pages.iter().enumerate() {
        let location = page.location();
        let holds = holder.get(location) == Some(&index);
        let record = PageRecord {
            url: bare(&page.url),
            status: page.status,
            redirect: page.redirect.as_ref().map(bare),
            content_type: page.content_type.clone(),
            metadata: holds
                .then(|| crawl.metadata.get(location).map(metadata_record))
                .flatten(),
            text: holds.then(|| text_record(crawl, location)).flatten(),
            references: if holds {
                references_record(crawl.references.get(location))
            } else {
                Vec::new()
            },
        };
        let file = names::page_file(&bare_url(&page.url), &origin);
        if entries.iter().any(|entry: &PageEntry| entry.file == file) {
            return Err(format!("two pages have the file name {file}"));
        }
        write_json(&pages_dir.join(&file), &record)?;
        entries.push(PageEntry {
            url: bare(&page.url),
            file,
        });
    }

    let robots = match &snapshot.files.robots_file {
        Some(File::Text(text)) => {
            fs::write(dir.join(ROBOTS), text).map_err(|error| error.to_string())?;
            RobotsRecord::Text {
                file: ROBOTS.to_owned(),
            }
        }
        Some(File::NotFound(status)) => RobotsRecord::NotFound { status: *status },
        Some(File::Unavailable(status)) => RobotsRecord::Unavailable { status: *status },
        None => RobotsRecord::Unreadable,
    };
    let sitemap = match &snapshot.files.sitemap {
        Sitemap::Urls(urls) => {
            let urls: Vec<String> = urls.iter().map(bare).collect();
            write_json(&dir.join(SITEMAP), &urls)?;
            SitemapRecord::Urls {
                file: SITEMAP.to_owned(),
            }
        }
        Sitemap::NotFound(status) => SitemapRecord::NotFound { status: *status },
        Sitemap::Unknown => SitemapRecord::Unknown,
    };
    let manifest = Manifest {
        schema_version: SCHEMA_VERSION,
        tool: Tool {
            name: "webdiff".to_owned(),
            version: env!("CARGO_PKG_VERSION").to_owned(),
        },
        created: snapshot.created.clone(),
        start: bare(&snapshot.start),
        origin: bare(&origin),
        user_agent: snapshot.user_agent.clone(),
        respect_robots: snapshot.respect_robots,
        limit: snapshot.limit,
        limit_reached: crawl.limit_reached,
        robots_disallowed: crawl.robots_disallowed.iter().map(bare).collect(),
        robots,
        sitemap_url: snapshot.files.sitemap_url.as_ref().map(bare),
        sitemap,
        pages: entries,
    };
    write_json(&dir.join(MANIFEST), &manifest)
}

/// `url` with no user name and no password: a snapshot never keeps the
/// credentials of a site, and a crawl with Basic Auth has them in its URLs.
fn bare_url(url: &Url) -> Url {
    let mut url = url.clone();
    // These calls fail only for a URL that cannot have credentials.
    let _ = url.set_username("");
    let _ = url.set_password(None);
    url
}

/// The text of [`bare_url`].
fn bare(url: &Url) -> String {
    bare_url(url).to_string()
}

/// Makes `dir` ready for a snapshot: a new directory, an empty one, or an
/// old snapshot, whose files go away.
fn prepare(dir: &Path) -> Result<(), String> {
    if dir.exists() {
        if !dir.is_dir() {
            return Err("it is not a directory".to_owned());
        }
        let has_files = fs::read_dir(dir)
            .map_err(|error| error.to_string())?
            .next()
            .is_some();
        if has_files {
            if !dir.join(MANIFEST).is_file() {
                return Err(
                    "the directory has files, and it is not a snapshot. Give a new or an empty directory"
                        .to_owned(),
                );
            }
            for file in [MANIFEST, ROBOTS, SITEMAP] {
                let path = dir.join(file);
                if path.is_file() {
                    fs::remove_file(&path).map_err(|error| error.to_string())?;
                }
            }
            let pages = dir.join(PAGES);
            if pages.is_dir() {
                fs::remove_dir_all(&pages).map_err(|error| error.to_string())?;
            }
        }
    }
    fs::create_dir_all(dir).map_err(|error| error.to_string())
}

/// Writes `value` into `path` as pretty JSON, with a final newline.
fn write_json<T: serde::Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let mut json = serde_json::to_string_pretty(value).map_err(|error| error.to_string())?;
    json.push('\n');
    fs::write(path, json).map_err(|error| format!("{}: {error}", path.display()))
}

/// Reads the snapshot in `dir`, or gives the reason why it cannot.
pub(super) fn read(dir: &Path) -> Result<Snapshot, String> {
    let version: Version = read_json(&dir.join(MANIFEST))?;
    if version.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "it has the schema version {}, and webdiff {} reads the version {SCHEMA_VERSION}",
            version.schema_version,
            env!("CARGO_PKG_VERSION")
        ));
    }
    let manifest: Manifest = read_json(&dir.join(MANIFEST))?;
    let start = parse_url(&manifest.start)?;
    let mut crawl = Crawl::default();
    for entry in &manifest.pages {
        let record: PageRecord = read_json(&dir.join(PAGES).join(plain_name(&entry.file)?))?;
        let page = CrawledPage {
            url: parse_url(&record.url)?,
            status: record.status,
            redirect: record.redirect.as_deref().map(parse_url).transpose()?,
            content_type: record.content_type,
        };
        let location = page.location().clone();
        if let Some(metadata) = record.metadata {
            crawl
                .metadata
                .insert(location.clone(), metadata_of(metadata)?);
        }
        #[cfg(feature = "content")]
        if let Some(text) = record.text {
            crawl.content.insert(location.clone(), text_of(text)?);
        }
        if !record.references.is_empty() {
            crawl
                .references
                .insert(location, references_of(record.references)?);
        }
        crawl.pages.push(page);
    }
    crawl.limit_reached = manifest.limit_reached;
    crawl.robots_disallowed = manifest
        .robots_disallowed
        .iter()
        .map(|url| parse_url(url))
        .collect::<Result<_, _>>()?;
    let robots = match manifest.robots {
        RobotsRecord::Text { file } => Some(File::Text(
            fs::read_to_string(dir.join(plain_name(&file)?))
                .map_err(|error| format!("{file}: {error}"))?,
        )),
        RobotsRecord::NotFound { status } => Some(File::NotFound(status)),
        RobotsRecord::Unavailable { status } => Some(File::Unavailable(status)),
        RobotsRecord::Unreadable => None,
    };
    let sitemap = match manifest.sitemap {
        SitemapRecord::Urls { file } => {
            let urls: Vec<String> = read_json(&dir.join(plain_name(&file)?))?;
            Sitemap::Urls(
                urls.iter()
                    .map(|url| parse_url(url))
                    .collect::<Result<_, _>>()?,
            )
        }
        SitemapRecord::NotFound { status } => Sitemap::NotFound(status),
        SitemapRecord::Unknown => Sitemap::Unknown,
    };
    let sitemap_url = manifest.sitemap_url.as_deref().map(parse_url).transpose()?;
    Ok(Snapshot {
        start,
        created: manifest.created,
        user_agent: manifest.user_agent,
        respect_robots: manifest.respect_robots,
        limit: manifest.limit,
        crawl,
        files: Files::new(robots, sitemap, sitemap_url),
    })
}

/// The JSON value in `path`.
fn read_json<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text = fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?;
    serde_json::from_str(&text).map_err(|error| format!("{}: {error}", path.display()))
}

/// `name` when it is a plain file name, so a manifest cannot name a file
/// outside the snapshot.
fn plain_name(name: &str) -> Result<&str, String> {
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && name != "..";
    if plain {
        Ok(name)
    } else {
        Err(format!(
            "the manifest names the file `{name}`, which is not a plain file name"
        ))
    }
}

/// `text` as a URL.
fn parse_url(text: &str) -> Result<Url, String> {
    Url::parse(text).map_err(|error| format!("the URL `{text}` is not valid: {error}"))
}

/// The record of `metadata`.
fn metadata_record(metadata: &Metadata) -> MetadataRecord {
    MetadataRecord {
        title: metadata.title.clone(),
        description: metadata.description.clone(),
        robots: metadata.robots.clone(),
        canonical: metadata.canonical.as_ref().map(bare),
        hreflang: metadata
            .hreflang
            .iter()
            .map(|(language, url)| HreflangRecord {
                language: language.clone(),
                url: bare(url),
            })
            .collect(),
        h1: metadata.h1.clone(),
        og_title: metadata.og_title.clone(),
        og_description: metadata.og_description.clone(),
        og_image: metadata.og_image.as_ref().map(bare),
        json_ld_types: metadata.json_ld_types.clone(),
    }
}

/// The metadata of `record`.
fn metadata_of(record: MetadataRecord) -> Result<Metadata, String> {
    Ok(Metadata {
        title: record.title,
        description: record.description,
        robots: record.robots,
        canonical: record.canonical.as_deref().map(parse_url).transpose()?,
        hreflang: record
            .hreflang
            .into_iter()
            .map(|link| Ok((link.language, parse_url(&link.url)?)))
            .collect::<Result<_, String>>()?,
        h1: record.h1,
        og_title: record.og_title,
        og_description: record.og_description,
        og_image: record.og_image.as_deref().map(parse_url).transpose()?,
        json_ld_types: record.json_ld_types,
    })
}

/// The record of the text of the page at `location`, with the feature
/// `content`.
#[cfg_attr(not(feature = "content"), allow(unused_variables))]
fn text_record(crawl: &Crawl, location: &Url) -> Option<TextRecord> {
    #[cfg(feature = "content")]
    {
        crawl.content.get(location).map(|text| TextRecord {
            source: text.source().name().to_owned(),
            truncated: text.truncated(),
            lines: text.lines().to_vec(),
        })
    }
    #[cfg(not(feature = "content"))]
    {
        None
    }
}

/// The text of `record`.
#[cfg(feature = "content")]
fn text_of(record: TextRecord) -> Result<crate::content::Text, String> {
    use crate::content::{Source, Text};
    let source = match record.source.as_str() {
        "main" => Source::Main,
        "body" => Source::Body,
        other => return Err(format!("the text source `{other}` is not valid")),
    };
    Ok(Text::from_parts(record.lines, source, record.truncated))
}

/// The records of `references`.
fn references_record(references: Option<&References>) -> Vec<ReferenceRecord> {
    references.map_or_else(Vec::new, |references| {
        references
            .references
            .iter()
            .map(|reference| ReferenceRecord {
                url: bare(&reference.url),
                kind: reference.kind.name().to_owned(),
            })
            .collect()
    })
}

/// The references of `records`.
fn references_of(records: Vec<ReferenceRecord>) -> Result<References, String> {
    let references = records
        .into_iter()
        .map(|record| {
            let kind = match record.kind.as_str() {
                "link" => Kind::Link,
                "asset" => Kind::Asset,
                other => return Err(format!("the reference kind `{other}` is not valid")),
            };
            Ok(Reference {
                url: parse_url(&record.url)?,
                kind,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(References { references })
}
