//! Generated sites: an old site and a new site of any size.
//!
//! The fixture sites in `sites/` have a few pages. A test of a large crawl,
//! and the benchmark of `webdiff-bench`, need many pages. [`generate`]
//! writes two sites with a known set of differences into a sites directory.
//! A run of `webdiff site` on them must give the counts of [`Expected`].
//!
//! # Example
//!
//! ```
//! use webdiff_fixture_server::generated::{self, NEW, OLD};
//! use webdiff_fixture_server::{FixtureServer, Options};
//!
//! let dir = tempfile::tempdir().unwrap();
//! let expected = generated::generate(dir.path(), 100).unwrap();
//! assert_eq!(expected.missing, 2);
//!
//! let options = Options { sites_dir: dir.path().to_path_buf(), ..Options::default() };
//! let old = FixtureServer::start_with(OLD, options.clone()).unwrap();
//! let new = FixtureServer::start_with(NEW, options).unwrap();
//! // ... run `webdiff site` on old.url() and new.url() with --map generated::MAP_RULE ...
//! ```

use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::Path;

/// The name of the old site in the sites directory.
pub const OLD: &str = "old";
/// The name of the new site in the sites directory.
pub const NEW: &str = "new";
/// The mapping rule for the moved section of the new site.
pub const MAP_RULE: &str = "/section-0/=/area-0/";

/// The number of articles in one section.
const SECTION_SIZE: usize = 50;
/// The approximate size of the text of one article, in bytes. Real pages
/// have some text, so the HTML parse of a crawl has some work.
const ARTICLE_TEXT: usize = 4_000;

/// The counts that `webdiff site <old> <new> --map MAP_RULE` must give.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Expected {
    /// The pages of the old site.
    pub old_pages: usize,
    /// The pages of the new site.
    pub new_pages: usize,
    /// The matched pages.
    pub matched: usize,
    /// The missing pages.
    pub missing: usize,
    /// The new pages.
    pub new: usize,
}

/// Writes the sites [`OLD`] and [`NEW`] with `articles` articles into
/// `sites_dir`.
///
/// Both sites have a start page, one section page for each 50 articles,
/// and the articles. The new site has these differences:
///
/// - Section 0 moved from `/section-0/` to `/area-0/` ([`MAP_RULE`]).
/// - The last article of each full section is missing.
/// - Each section has one new article, `new-0.html`.
///
/// # Errors
///
/// Returns the I/O error of a failed write.
pub fn generate(sites_dir: &Path, articles: usize) -> io::Result<Expected> {
    let sections = articles.div_ceil(SECTION_SIZE).max(1);
    let is_missing = |index: usize| index % SECTION_SIZE == SECTION_SIZE - 1;
    let missing = (0..articles).filter(|&index| is_missing(index)).count();

    for (site, new) in [(OLD, false), (NEW, true)] {
        let root = sites_dir.join(site);
        let section_dir = |section: usize| match (new, section) {
            (true, 0) => "area-0".to_owned(),
            _ => format!("section-{section}"),
        };

        let links: Vec<String> = (0..sections)
            .map(|section| format!("/{}/", section_dir(section)))
            .collect();
        write_page(&root.join("index.html"), "Start", &links)?;

        for section in 0..sections {
            let dir = section_dir(section);
            let first = section * SECTION_SIZE;
            let last = (first + SECTION_SIZE).min(articles);
            let mut links: Vec<String> = (first..last)
                .filter(|&index| !(new && is_missing(index)))
                .map(|index| format!("/{dir}/page-{}.html", index - first))
                .collect();
            if new {
                links.push(format!("/{dir}/new-0.html"));
            }
            for link in &links {
                write_page(&root.join(&link[1..]), link, &["/".to_owned()])?;
            }
            write_page(
                &root.join(&dir).join("index.html"),
                &format!("Section {section}"),
                &links,
            )?;
        }
    }

    let old_pages = 1 + sections + articles;
    Ok(Expected {
        old_pages,
        new_pages: 1 + sections + (articles - missing) + sections,
        matched: old_pages - missing,
        missing,
        new: sections,
    })
}

/// Writes one HTML page with a title, some text, and links.
fn write_page(path: &Path, title: &str, links: &[String]) -> io::Result<()> {
    let mut html = format!(
        "<!doctype html>\n<html lang=\"en\">\n<head><meta charset=\"utf-8\"><title>{title}</title></head>\n<body>\n<h1>{title}</h1>\n"
    );
    let sentence = "The shop sells tables, chairs, and lamps for the home and the office. ";
    html.push_str("<p>");
    while html.len() < ARTICLE_TEXT {
        html.push_str(sentence);
    }
    html.push_str("</p>\n<ul>\n");
    for link in links {
        // Writing to a String does not fail.
        let _ = writeln!(html, "<li><a href=\"{link}\">{link}</a></li>");
    }
    html.push_str("</ul>\n</body>\n</html>\n");
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, html)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn count_html(dir: &Path) -> usize {
        fs::read_dir(dir)
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    count_html(&path)
                } else {
                    usize::from(path.extension().is_some_and(|ext| ext == "html"))
                }
            })
            .sum()
    }

    #[test]
    fn the_counts_of_100_articles() {
        let dir = tempfile::tempdir().unwrap();
        let expected = generate(dir.path(), 100).unwrap();
        assert_eq!(
            expected,
            Expected {
                old_pages: 103,
                new_pages: 103,
                matched: 101,
                missing: 2,
                new: 2,
            }
        );
        assert_eq!(count_html(&dir.path().join(OLD)), expected.old_pages);
        assert_eq!(count_html(&dir.path().join(NEW)), expected.new_pages);
    }

    #[test]
    fn the_new_site_has_the_known_differences() {
        let dir = tempfile::tempdir().unwrap();
        generate(dir.path(), 60).unwrap();
        let old = dir.path().join(OLD);
        let new = dir.path().join(NEW);

        assert!(old.join("section-0/page-0.html").is_file());
        assert!(new.join("area-0/page-0.html").is_file());
        assert!(!new.join("section-0").exists());
        // The last article of the full section 0 is missing.
        assert!(old.join("section-0/page-49.html").is_file());
        assert!(!new.join("area-0/page-49.html").exists());
        // Section 1 has 10 articles, so none is missing.
        assert!(new.join("section-1/page-9.html").is_file());
        assert!(new.join("section-1/new-0.html").is_file());
        assert!(!old.join("section-1/new-0.html").exists());
    }

    #[test]
    fn a_page_has_text_and_its_links() {
        let dir = tempfile::tempdir().unwrap();
        generate(dir.path(), 3).unwrap();
        let index = fs::read_to_string(dir.path().join(NEW).join("area-0/index.html")).unwrap();
        assert!(index.len() > ARTICLE_TEXT);
        assert!(index.contains("<a href=\"/area-0/page-2.html\">"));
        assert!(index.contains("<a href=\"/area-0/new-0.html\">"));
    }
}
