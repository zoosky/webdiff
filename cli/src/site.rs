//! The `site` command: the page inventory comparison of two sites.

use std::io::{self, Write};

use webdiff::inventory::{
    Comparison, CrawledPage, MapRule, Normalizer, TrailingSlash, UrlMapper, compare,
};
use webdiff::url::Url;

use crate::crawl::{self, Crawl};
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

/// Crawls the two sites at the same time, compares their inventories, and
/// prints the result on stdout.
///
/// # Errors
///
/// Returns a message for the user when a crawl cannot start, when a crawl
/// finds no page, or when the result cannot be written. A closed stdout (for example `webdiff site ... | head`)
/// is not an error.
pub async fn run(cli: &Cli, args: &SiteArgs<'_>) -> Result<(), String> {
    let old_site = crawl::website(args.old.as_str(), cli)?;
    let new_site = crawl::website(args.new.as_str(), cli)?;
    let (old_crawl, new_crawl) = tokio::join!(crawl::crawl(old_site), crawl::crawl(new_site));
    let (old_crawl, new_crawl) = (old_crawl?, new_crawl?);
    for (url, crawl) in [(args.old, &old_crawl), (args.new, &new_crawl)] {
        check_reached(url, crawl)?;
        if crawl.lost > 0 {
            eprintln!(
                "Warning: the crawl of {url} lost {}. The comparison is incomplete.",
                pages(crawl.lost as usize)
            );
        }
    }

    let mapper = UrlMapper::new(args.new).with_rules(args.rules.iter().cloned());
    let normalizer = Normalizer::new().with_trailing_slash(if args.strict_trailing_slash {
        TrailingSlash::Keep
    } else {
        TrailingSlash::Ignore
    });
    let comparison = compare(&old_crawl.pages, &new_crawl.pages, &mapper, &normalizer);

    match print(&mut io::stdout().lock(), args, &comparison) {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        result => result.map_err(|error| format!("The result cannot be written: {error}")),
    }
}

/// Fails when the crawl of `url` found no page with a 2xx status. Then the
/// site cannot be reached, and a comparison would report each page of the
/// other site as missing or new.
fn check_reached(url: &Url, crawl: &Crawl) -> Result<(), String> {
    if crawl.pages.iter().any(CrawledPage::is_success) {
        return Ok(());
    }
    let reason = match (&crawl.first_error, crawl.pages.first()) {
        (Some(error), _) => error.clone(),
        (None, Some(page)) => format!("the start URL gave HTTP {}", page.status),
        (None, None) => "the crawl sent no request".to_owned(),
    };
    Err(format!(
        "The crawl of {url} found no page: {reason}. Make sure that the URL is correct and that the site is available."
    ))
}

/// Writes the comparison: a header line, one line for each missing page and
/// each new page, and the counts.
fn print(out: &mut impl Write, args: &SiteArgs<'_>, comparison: &Comparison) -> io::Result<()> {
    writeln!(
        out,
        "Compared {} of {} with {} of {}.",
        pages(comparison.old_pages),
        args.old,
        pages(comparison.new_pages),
        args.new
    )?;
    for missing in &comparison.missing {
        let reason = match missing.status {
            Some(status) => format!("HTTP {status}"),
            None => "not found in the crawl".to_owned(),
        };
        writeln!(
            out,
            "missing  {} -> {} ({reason})",
            missing.old.location(),
            missing.expected
        )?;
    }
    for page in &comparison.new {
        writeln!(out, "new      {}", page.location())?;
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
