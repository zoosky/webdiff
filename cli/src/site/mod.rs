//! The `site` command: the page inventory comparison of two sites, and the
//! comparison of the SEO metadata of each page pair (`seo`, f0009).

mod files;
pub(crate) mod seo;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use webdiff::inventory::{
    Comparison, CrawledPage, Inventory, MapRule, Normalizer, TrailingSlash, compare,
};
use webdiff::seo::Metadata;
use webdiff::url::Url;

use webdiff::crawl::Crawl;

use crate::crawl::{self, shown};
use crate::options::{Cli, FailClass, Format};
use crate::output;
use crate::report::{self, Report};

/// The number of entries of each class that the text output lists. The
/// JSON report lists all entries.
pub(crate) const TEXT_LIST_LIMIT: usize = 20;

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
    /// The output format.
    pub format: Format,
    /// The output file, or `None` for stdout.
    pub output: Option<PathBuf>,
    /// The result classes that give exit status 1.
    pub fail_on: &'a [FailClass],
    /// The options of the crawl of the old site (see `Project::cli_for`).
    pub old_options: &'a Cli,
    /// The options of the crawl of the new site.
    pub new_options: &'a Cli,
}

/// One crawled site: its start URL and its inventory.
struct Site<'a> {
    start: &'a Url,
    inventory: Inventory,
    /// The limit of `--limit`, when the crawl stopped at it.
    limit_reached: Option<u32>,
    /// The SEO metadata of each page, by the URL where the page is.
    metadata: HashMap<Url, Metadata>,
}

/// Crawls the two sites at the same time, compares their inventories, and
/// writes the result to stdout or to the output file.
///
/// Returns `true` when a class of `--fail-on` has an entry, so the exit
/// status must be 1.
///
/// # Errors
///
/// Returns a message for the user when `--fail-on` combines `none` with an
/// other class, when a crawl cannot start, when a crawl finds no page, or
/// when the result cannot be written. A closed stdout (for example
/// `webdiff site ... | head`) is not an error.
pub async fn run(args: &SiteArgs<'_>) -> Result<bool, String> {
    let fail_on = fail_classes(args.fail_on)?;
    if let Some(path) = &args.output {
        check_output_dir(path)?;
    }
    // Each site has its own options. The credentials of the command line
    // are for the new site (f0008).
    let old_site = crawl::prepare(args.old.as_str(), args.old_options)?.with_metadata();
    let new_site = crawl::prepare(args.new.as_str(), args.new_options)?.with_metadata();
    let (old_crawl, new_crawl) = tokio::join!(crawl::crawl(old_site), crawl::crawl(new_site));
    let old = site(args.old, old_crawl)?;
    let new = site(args.new, new_crawl)?;

    let normalizer = Normalizer::new().with_trailing_slash(if args.strict_trailing_slash {
        TrailingSlash::Keep
    } else {
        TrailingSlash::Ignore
    });
    let comparison = compare(&old.inventory, &new.inventory, args.rules, &normalizer);
    let mut seo = seo::results(
        &comparison,
        &seo::Sites {
            old: &old.metadata,
            old_origin: old.inventory.origin(),
            new: &new.metadata,
            new_origin: new.inventory.origin(),
        },
        args.rules,
        &normalizer,
    );
    // The robots.txt files and the sitemaps of both sites (f0023).
    let (old_files, new_files) = tokio::join!(
        files::read(args.old, old.inventory.origin(), args.old_options),
        files::read(args.new, new.inventory.origin(), args.new_options)
    );
    seo.problems.extend(files::problems(
        &files::Side {
            files: &old_files,
            inventory: &old.inventory,
            user_agent: files::user_agent(args.old_options),
        },
        &files::Side {
            files: &new_files,
            inventory: &new.inventory,
            user_agent: files::user_agent(args.new_options),
        },
        args.rules,
        &normalizer,
    ));
    seo.sort();

    let count = |class: &FailClass| match class {
        FailClass::Missing => comparison.missing.len(),
        FailClass::New => comparison.new.len(),
        FailClass::Seo => seo.count(),
        FailClass::None => 0,
    };
    let failing: Vec<FailClass> = fail_on
        .iter()
        .copied()
        .filter(|class| count(class) > 0)
        .collect();
    let rendered = match args.format {
        Format::Text => text(&old, &new, &comparison, &seo),
        Format::Json => Report::new(
            report::Input {
                old: (old.start, &old.inventory, old.limit_reached.is_some()),
                new: (new.start, &new.inventory, new.limit_reached.is_some()),
                limits: (args.old_options.limit, args.new_options.limit),
                rules: args.rules.iter().map(ToString::to_string).collect(),
                strict_trailing_slash: args.strict_trailing_slash,
                fail_on: fail_on.iter().map(|class| class.name()).collect(),
                failed: !failing.is_empty(),
            },
            &comparison,
            &seo,
        )
        .to_json(),
    };
    write_result(args.output.as_ref(), &rendered)?;

    for site in [&old, &new] {
        if let Some(limit) = site.limit_reached {
            eprintln!(
                "webdiff: the crawl of {} stopped at the limit of {} (--limit). The comparison is partial.",
                shown(site.start),
                pages(limit as usize)
            );
        }
    }

    if !failing.is_empty() {
        let found: Vec<String> = failing
            .iter()
            .map(|class| match class {
                FailClass::Missing => entries(count(class), "missing page"),
                FailClass::Seo => entries(count(class), "SEO result"),
                _ => entries(count(class), "new page"),
            })
            .collect();
        let names: Vec<&str> = failing.iter().map(|class| class.name()).collect();
        eprintln!(
            "webdiff: the comparison found {}. The exit status is 1, because of --fail-on {}.",
            found.join(" and "),
            names.join(",")
        );
    }
    Ok(!failing.is_empty())
}

/// The classes of `--fail-on`, with `none` as the empty list.
///
/// # Errors
///
/// Returns a message when `none` comes with an other class.
fn fail_classes(classes: &[FailClass]) -> Result<Vec<FailClass>, String> {
    if classes.contains(&FailClass::None) {
        if classes.iter().any(|class| *class != FailClass::None) {
            return Err("Do not use --fail-on none with an other class.".to_owned());
        }
        return Ok(Vec::new());
    }
    let mut unique = Vec::new();
    for class in classes {
        if !unique.contains(class) {
            unique.push(*class);
        }
    }
    Ok(unique)
}

/// Fails before the crawls when the directory of `path` does not exist, so
/// a long crawl does not end with a result that cannot be written.
pub(crate) fn check_output_dir(path: &std::path::Path) -> Result<(), String> {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() && !dir.is_dir() => Err(format!(
            "The directory of --output {} does not exist.",
            path.display()
        )),
        _ => Ok(()),
    }
}

/// Writes `rendered` into `output`, or to stdout.
///
/// # Errors
///
/// Returns a message when the write fails. A closed stdout is not an error.
pub(crate) fn write_result(output: Option<&PathBuf>, rendered: &str) -> Result<(), String> {
    match output {
        Some(path) => std::fs::write(path, rendered)
            .map_err(|error| format!("{} cannot be written: {error}", path.display())),
        None => output::write_stdout(rendered),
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
    let message = crawl::failure_message(&crawl, &shown(start));
    let limit_reached = crawl.limit_reached;
    let metadata = crawl.metadata;
    let inventory = Inventory::new(start, crawl.pages);
    if inventory.pages().iter().any(CrawledPage::is_success) {
        return Ok(Site {
            start,
            inventory,
            limit_reached,
            metadata,
        });
    }
    Err(message)
}

/// The text summary of the comparison: a header line, the notes about the
/// crawls, one line for each of the first [`TEXT_LIST_LIMIT`] missing pages,
/// new pages, and SEO results, and the counts.
fn text(old: &Site<'_>, new: &Site<'_>, comparison: &Comparison, seo: &seo::Results) -> String {
    // A write to a String does not fail.
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Compared {} of {} with {} of {}.",
        pages(comparison.old_pages),
        shown(old.start),
        pages(comparison.new_pages),
        shown(new.start)
    );
    for site in [old, new] {
        let origin = site.inventory.origin();
        if origin.origin() != site.start.origin() {
            let _ = writeln!(
                out,
                "The start URL {} redirects to {origin}. The comparison uses {origin}.",
                shown(site.start)
            );
        }
        let others = site.inventory.other_hosts().len();
        if others > 0 {
            let _ = writeln!(
                out,
                "The comparison ignores {} of the crawl of {} on other hosts.",
                pages(others),
                shown(site.start)
            );
        }
        if let Some(limit) = site.limit_reached {
            let _ = writeln!(
                out,
                "The crawl of {} stopped at the limit of {} (--limit). The comparison is partial: a page that the crawl did not reach shows as missing or new.",
                shown(site.start),
                pages(limit as usize)
            );
        }
    }
    for missing in comparison.missing.iter().take(TEXT_LIST_LIMIT) {
        let reason = match missing.status {
            Some(status) => format!("HTTP {status}"),
            None => "not found in the crawl".to_owned(),
        };
        let _ = writeln!(
            out,
            "missing  {} -> {} ({reason})",
            shown(missing.old.location()),
            shown(&missing.expected)
        );
    }
    more(&mut out, comparison.missing.len(), "missing page");
    for page in comparison.new.iter().take(TEXT_LIST_LIMIT) {
        let _ = writeln!(out, "new      {}", shown(page.location()));
    }
    more(&mut out, comparison.new.len(), "new page");
    seo::text(&mut out, seo);
    let _ = writeln!(
        out,
        "Matched: {}. Missing: {}. New: {}. SEO: {}.",
        comparison.matched.len(),
        comparison.missing.len(),
        comparison.new.len(),
        seo.count()
    );
    out
}

/// A line for the entries over [`TEXT_LIST_LIMIT`], when there are any.
fn more(out: &mut String, count: usize, noun: &str) {
    if count > TEXT_LIST_LIMIT {
        let _ = writeln!(
            out,
            "         ... and {}. The JSON report (--format json) lists all of them.",
            entries(count - TEXT_LIST_LIMIT, &format!("other {noun}"))
        );
    }
}

/// "1 missing page" or "N missing pages".
pub(crate) fn entries(count: usize, noun: &str) -> String {
    if count == 1 {
        format!("1 {noun}")
    } else {
        format!("{count} {noun}s")
    }
}

/// "1 page" or "N pages".
pub(crate) fn pages(count: usize) -> String {
    if count == 1 {
        "1 page".to_owned()
    } else {
        format!("{count} pages")
    }
}
