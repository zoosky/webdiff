//! The `site` command: the comparison of two sites with the library
//! ([`webdiff::site`]): the page inventories, the SEO metadata and the text
//! of each page pair, and the `robots.txt` files and the sitemaps.

mod dispatch;
pub(crate) mod visual;

pub use dispatch::dispatch;

use std::path::PathBuf;

use webdiff::content::Selectors;
use webdiff::inventory::{MapRule, TrailingSlash};
use webdiff::site::{self, Check, Site};
use webdiff::url::Url;

use crate::crawl::{self, shown};
use crate::options::screenshots::SiteScreenshotArgs;
use crate::options::{Cli, FailClass, SiteFormat};
use crate::output;

/// The arguments of the `site` command.
pub struct SiteArgs<'a> {
    /// The start URL of the old site.
    pub old: &'a Url,
    /// The start URL of the new site.
    pub new: &'a Url,
    /// The snapshot of the old site, from `snapshot:DIR` (f0013).
    pub old_snapshot: Option<&'a std::path::Path>,
    /// The snapshot of the new site, from `snapshot:DIR` (f0013).
    pub new_snapshot: Option<&'a std::path::Path>,
    /// The mapping rules, in order.
    pub rules: &'a [MapRule],
    /// True when `/blog/` and `/blog` are different pages.
    pub strict_trailing_slash: bool,
    /// The output format.
    pub format: SiteFormat,
    /// The output file, or `None` for stdout.
    pub output: Option<PathBuf>,
    /// The file of the content diff page, or `None` for no page.
    pub content_diff: Option<PathBuf>,
    /// The selectors of the main text of the old site and of the new site.
    pub selectors: (Selectors, Selectors),
    /// The threshold of a `changed` page pair, or `None` for the default.
    pub content_threshold: Option<f64>,
    /// The result classes that give exit status 1.
    pub fail_on: &'a [FailClass],
    /// The staging hosts of the link check (f0011).
    pub staging_hosts: &'a [String],
    /// True to check also the links and the assets on other hosts.
    pub check_external: bool,
    /// The flags of the visual check (f0012).
    pub screenshots: &'a SiteScreenshotArgs,
    /// The options of the crawl of the old site (see `Project::cli_for`).
    pub old_options: &'a Cli,
    /// The options of the crawl of the new site.
    pub new_options: &'a Cli,
}

/// Compares the two sites with the library, and writes the result to
/// stdout or to the output file. Each notice of the comparison goes to
/// stderr at the time that it occurs.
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
        check_output_dir(path, "--output")?;
    }
    if fail_on.contains(&FailClass::Visual) && !args.screenshots.screenshots {
        return Err(
            "--fail-on visual needs the visual check: give --screenshots, or a `screenshots` section in the project file. With no check, no pair can fail."
                .to_owned(),
        );
    }
    if let Some(dir) = &args.screenshots.visual_diff {
        visual::check(dir)?;
    }
    if args.old_snapshot.is_some()
        && let Some(flag) = args.screenshots.live_flag()
    {
        return Err(format!(
            "{flag} is for a live old site. The snapshot of the old site has its own widths, hidden elements, and pages."
        ));
    }
    if let Some(path) = &args.content_diff {
        check_output_dir(path, "--content-diff")?;
        // The page would replace the report in the same file.
        two_files(args.output.as_ref(), path)?;
    }
    // Each site has its own options. The credentials of the command line
    // are for the new site (f0008).
    let site = |start: &Url, cli: &Cli| Site {
        start: start.clone(),
        options: crawl::options(cli),
    };
    let options = site::Options {
        rules: args.rules.to_vec(),
        trailing_slash: if args.strict_trailing_slash {
            TrailingSlash::Keep
        } else {
            TrailingSlash::Ignore
        },
        fail_on: fail_on
            .iter()
            .filter_map(|class| match class {
                FailClass::Missing => Some(site::FailClass::Missing),
                FailClass::New => Some(site::FailClass::New),
                FailClass::Seo => Some(site::FailClass::Seo),
                FailClass::Content => Some(site::FailClass::Content),
                FailClass::Links => Some(site::FailClass::Links),
                FailClass::Visual => Some(site::FailClass::Visual),
                FailClass::None => None,
            })
            .collect(),
    };
    let mut check = Check::new(
        site(args.old, args.old_options),
        site(args.new, args.new_options),
        options,
    )
    .with_selectors(args.selectors.0.clone(), args.selectors.1.clone())
    .with_staging_hosts(args.staging_hosts.iter().cloned())
    .with_external_check(args.check_external)
    .on_notice(crawl::print_site_notice);
    if let Some(threshold) = args.content_threshold {
        check = check.with_content_threshold(threshold);
    }
    let mut visual_check = args.screenshots.settings();
    // A snapshot replaces the crawl of its site (f0013).
    let read = |dir: &std::path::Path| {
        site::snapshot::Snapshot::read(dir).map_err(|error| crawl::error_message(&error))
    };
    if let Some(dir) = args.old_snapshot {
        let snapshot = read(dir)?;
        eprintln!(
            "webdiff: the old site is the snapshot {} of {}, from {}.",
            dir.display(),
            shown(snapshot.start()),
            snapshot.created()
        );
        // A check that only the project file activates needs a snapshot
        // with screenshots. Without, the comparison runs with no check, as
        // before the file had the section (f0026).
        if args.screenshots.from_file && snapshot.screenshot_settings().is_none() {
            eprintln!(
                "webdiff: the snapshot {} has no screenshots, so the `screenshots` section of the project file gives no visual check.",
                dir.display()
            );
            visual_check = None;
        }
        check = check.with_old_snapshot(snapshot);
    }
    if let Some(dir) = args.new_snapshot {
        let snapshot = read(dir)?;
        eprintln!(
            "webdiff: the new site is the snapshot {} of {}, from {}. The link check sends no request.",
            dir.display(),
            shown(snapshot.start()),
            snapshot.created()
        );
        check = check.with_new_snapshot(snapshot);
    }
    if let Some(settings) = visual_check {
        check = check.with_screenshots(settings);
    }
    let mut report = check
        .run()
        .await
        .map_err(|error| crawl::error_message(&error))?;
    if let Some(dir) = args
        .screenshots
        .visual_diff
        .as_ref()
        .filter(|_| report.visual().is_some())
    {
        let written = visual::write_images(dir, report.visual())?;
        eprintln!(
            "webdiff: {} has the images of {written} visually changed {}.",
            dir.display(),
            if written == 1 {
                "page pair"
            } else {
                "page pairs"
            }
        );
        report.set_visual_images(visual::link_base(dir, args.output.as_deref())?);
    }

    let rendered = match args.format {
        SiteFormat::Text => report.text(),
        SiteFormat::Json => report.to_json(),
        SiteFormat::Html => report
            .to_html()
            .map_err(|error| crawl::error_message(&error))?,
    };
    write_result(args.output.as_ref(), &rendered)?;
    if let Some(path) = &args.content_diff {
        two_files(args.output.as_ref(), path)?;
        let page = report
            .content_html()
            .map_err(|error| crawl::error_message(&error))?;
        write_result(Some(path), &page)?;
    }

    for crawled in [report.old_site(), report.new_site()] {
        if let Some(limit) = crawled.limit_reached {
            eprintln!(
                "webdiff: the crawl of {} stopped at the limit of {} (--limit). The comparison is partial.",
                shown(&crawled.start),
                pages(limit as usize)
            );
        }
    }

    if report.failed() {
        let found: Vec<String> = report
            .failing()
            .iter()
            .map(|class| {
                let noun = match class {
                    site::FailClass::Missing => "missing page".to_owned(),
                    site::FailClass::New => "new page".to_owned(),
                    site::FailClass::Seo => "SEO result".to_owned(),
                    site::FailClass::Content => "content result".to_owned(),
                    site::FailClass::Links => "link result".to_owned(),
                    site::FailClass::Visual => "visually changed page pair".to_owned(),
                    other => format!("{} result", other.name()),
                };
                entries(report.count(*class), &noun)
            })
            .collect();
        let names: Vec<&str> = report.failing().iter().map(|class| class.name()).collect();
        eprintln!(
            "webdiff: the comparison found {}. The exit status is 1, because of --fail-on {}.",
            found.join(" and "),
            names.join(",")
        );
    }
    Ok(report.failed())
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

/// Fails before the crawls when `path` is a directory, or when its directory
/// does not exist, so a long crawl does not end with a result that cannot be
/// written. `option` names the option of the path in the message.
pub(crate) fn check_output_dir(path: &std::path::Path, option: &str) -> Result<(), String> {
    if path.is_dir() {
        return Err(format!(
            "{option} {} is a directory. Give a file.",
            path.display()
        ));
    }
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() && !dir.is_dir() => Err(format!(
            "The directory of {option} {} does not exist.",
            path.display()
        )),
        _ => Ok(()),
    }
}

/// True when `a` and `b` name the same file: the same existing file, or
/// the same name in the same directory after `..` and the symbolic links of
/// the directories are resolved.
///
/// A file that does not exist yet can have an other spelling of the same
/// name, for example on a file system that ignores the case. So check the
/// second file again with [`two_files`] before it is written.
pub(crate) fn same_path(a: &std::path::Path, b: &std::path::Path) -> bool {
    if same_file(a, b) {
        return true;
    }
    // The directory of each file exists (see `check_output_dir`).
    let resolved = |path: &std::path::Path| {
        let absolute = std::path::absolute(path).ok()?;
        let name = absolute.file_name()?.to_owned();
        let dir = std::fs::canonicalize(absolute.parent()?).ok()?;
        Some(dir.join(name))
    };
    match (resolved(a), resolved(b)) {
        (Some(a), Some(b)) => a == b,
        _ => a == b,
    }
}

/// True when `a` and `b` are the same existing file, also through an other
/// spelling of its name or a symbolic link.
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(a), Ok(b)) => a.dev() == b.dev() && a.ino() == b.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
            (Ok(a), Ok(b)) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
            _ => false,
        }
    }
}

/// Checks that `--output` and `--content-diff` name two files, so the
/// content diff page does not replace the report. Call it before the run,
/// and again before the content diff page is written: then the report
/// exists, and an other spelling of its name is the same file.
///
/// # Errors
///
/// Returns a message for the user when the two options name the same file.
pub(crate) fn two_files(
    output: Option<&PathBuf>,
    content_diff: &std::path::Path,
) -> Result<(), String> {
    match output {
        Some(output) if same_path(output, content_diff) => Err(format!(
            "--output and --content-diff name the same file {}. Give two files.",
            content_diff.display()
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
