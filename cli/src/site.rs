//! The `site` command: the page inventory comparison of two sites.

use std::io::{self, Write};

use webdiff::inventory::{
    Comparison, CrawledPage, Inventory, MapRule, Normalizer, TrailingSlash, compare,
};
use webdiff::url::Url;

use crate::crawl::{self, Crawl, shown};
use crate::options::Cli;

/// The arguments of the `site` command.
pub struct SiteArgs<'a> {
    /// The start URL of the old site.
    pub old: &'a Url,
    /// The start URL of the new site.
    pub new: &'a Url,
    /// The mapping rules, in order.
    pub rules: &'a [MapRule],
    /// True when `/blog/` and `/blog` are different pages.
    pub strict_trailing_slash: bool,
}

/// One crawled site: its start URL and its inventory.
struct Site<'a> {
    start: &'a Url,
    inventory: Inventory,
}

/// Crawls the two sites at the same time, compares their inventories, and
/// prints the result on stdout.
///
/// # Errors
///
/// Returns a message for the user when a crawl cannot start, when a crawl
/// finds no page, or when the result cannot be written. A closed stdout
/// (for example `webdiff site ... | head`) is not an error.
pub async fn run(cli: &Cli, args: &SiteArgs<'_>) -> Result<(), String> {
    let old_site = crawl::website(args.old.as_str(), cli)?;
    let new_site = crawl::website(args.new.as_str(), cli)?;
    let (old_crawl, new_crawl) = tokio::join!(crawl::crawl(old_site), crawl::crawl(new_site));
    let old = site(args.old, old_crawl?)?;
    let new = site(args.new, new_crawl?)?;

    let normalizer = Normalizer::new().with_trailing_slash(if args.strict_trailing_slash {
        TrailingSlash::Keep
    } else {
        TrailingSlash::Ignore
    });
    let comparison = compare(&old.inventory, &new.inventory, args.rules, &normalizer);

    match print(&mut io::stdout().lock(), &old, &new, &comparison) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result.map_err(|error| format!("The result cannot be written: {error}")),
    }
}

/// Makes the inventory of one crawl.
///
/// # Errors
///
/// Fails when the crawl found no page with a 2xx status on the origin of
/// the site. Then the site cannot be reached, and a comparison would report
/// each page of the other site as missing or new.
fn site(start: &Url, crawl: Crawl) -> Result<Site<'_>, String> {
    if crawl.lost > 0 {
        eprintln!(
            "Warning: the crawl of {} lost {}. The comparison is incomplete.",
            shown(start),
            pages(crawl.lost as usize)
        );
    }
    let first = crawl.pages.first().map(|page| page.status);
    let inventory = Inventory::new(start, crawl.pages);
    if inventory.pages().iter().any(CrawledPage::is_success) {
        return Ok(Site { start, inventory });
    }
    let reason = match (crawl.first_error, first) {
        (Some(error), _) => error,
        (None, Some(status)) => format!("the start URL gave HTTP {status}"),
        (None, None) => "the crawl sent no request".to_owned(),
    };
    Err(format!(
        "The crawl of {} found no page: {reason}. Make sure that the URL is correct and that the site is available.",
        shown(start)
    ))
}

/// Writes the comparison: a header line, the notes about the crawls, one
/// line for each missing page and each new page, and the counts.
fn print(
    out: &mut impl Write,
    old: &Site<'_>,
    new: &Site<'_>,
    comparison: &Comparison,
) -> io::Result<()> {
    writeln!(
        out,
        "Compared {} of {} with {} of {}.",
        pages(comparison.old_pages),
        shown(old.start),
        pages(comparison.new_pages),
        shown(new.start)
    )?;
    for site in [old, new] {
        let origin = site.inventory.origin();
        if origin.origin() != site.start.origin() {
            writeln!(
                out,
                "The start URL {} redirects to {origin}. The comparison uses {origin}.",
                shown(site.start)
            )?;
        }
        let others = site.inventory.other_hosts().len();
        if others > 0 {
            writeln!(
                out,
                "The comparison ignores {} of the crawl of {} on other hosts.",
                pages(others),
                shown(site.start)
            )?;
        }
    }
    for missing in &comparison.missing {
        let reason = match missing.status {
            Some(status) => format!("HTTP {status}"),
            None => "not found in the crawl".to_owned(),
        };
        writeln!(
            out,
            "missing  {} -> {} ({reason})",
            shown(missing.old.location()),
            shown(&missing.expected)
        )?;
    }
    for page in &comparison.new {
        writeln!(out, "new      {}", shown(page.location()))?;
    }
    writeln!(
        out,
        "Matched: {}. Missing: {}. New: {}.",
        comparison.matched.len(),
        comparison.missing.len(),
        comparison.new.len()
    )?;
    out.flush()
}

/// "1 page" or "N pages".
fn pages(count: usize) -> String {
    if count == 1 {
        "1 page".to_owned()
    } else {
        format!("{count} pages")
    }
}
