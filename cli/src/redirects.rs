//! The `redirects` command (f0005): check that each old URL reaches its
//! page on the new site with a permanent redirect, with the library
//! ([`webdiff::redirects::Check`]).
//!
//! The command reads the old URLs from `--from`, sends the path of each one
//! to `--host`, and follows each redirect chain. The guard of the crawl
//! decides about each step, so a chain cannot reach an internal service
//! (b0011, b0014).

use std::path::PathBuf;

use webdiff::inventory::{MapRule, TrailingSlash};
use webdiff::redirects::{Check, CheckOptions, Outcome, Source};
use webdiff::url::Url;

use crate::crawl;
use crate::options::Cli;
use crate::options::sub_command::{Format, RedirectClass};
use crate::site::{check_output_dir, write_result};

/// The arguments of the `redirects` command.
pub struct RedirectArgs<'a> {
    /// The source of the old URLs (`--from`).
    pub from: &'a str,
    /// The origin that receives the path of each old URL (`--host`).
    pub host: &'a Url,
    /// The origin where each chain must end (`--target`), or `None` for the
    /// host.
    pub target: Option<&'a Url>,
    /// The mapping rules, in order.
    pub rules: &'a [MapRule],
    /// The largest number of redirects of a chain that is `ok`.
    pub max_redirects: usize,
    /// True when `/blog/` and `/blog` are different pages.
    pub strict_trailing_slash: bool,
    /// The output format.
    pub format: Format,
    /// The output file, or `None` for stdout.
    pub output: Option<PathBuf>,
    /// The results that give exit status 1.
    pub fail_on: &'a [RedirectClass],
    /// The options of the source of the old URLs, the old site (see
    /// `Project::cli_for`). The check has the options of the new site.
    pub source_options: &'a Cli,
}

/// Checks the redirects of the old URLs with the library, and writes the
/// report to stdout or to the output file.
///
/// Returns `true` when a result of `--fail-on` occurs, so the exit status
/// is 1.
///
/// # Errors
///
/// Returns a message for the user when the arguments are not valid, when
/// the source has no URL, or when the report cannot be written. Then the
/// exit status is 2.
pub async fn run(cli: &Cli, args: &RedirectArgs<'_>) -> Result<bool, String> {
    let fail_on = fail_results(args.fail_on)?;
    if let Some(path) = &args.output {
        check_output_dir(path, "--output")?;
    }
    let options = CheckOptions {
        target: args.target.cloned(),
        rules: args.rules.to_vec(),
        max_redirects: args.max_redirects,
        trailing_slash: if args.strict_trailing_slash {
            TrailingSlash::Keep
        } else {
            TrailingSlash::Ignore
        },
        fail_on: fail_on.iter().filter_map(|class| class.outcome()).collect(),
        host_options: crawl::options(cli),
        source_options: crawl::options(args.source_options),
    };
    // The old URLs of a snapshot (f0013): a line names it and its time, as
    // `webdiff site` does.
    if let Some(dir) = args.from.strip_prefix("snapshot:")
        && !dir.is_empty()
    {
        let info = webdiff::site::snapshot::Snapshot::info(std::path::Path::new(dir))
            .map_err(|error| crawl::error_message(&error))?;
        eprintln!(
            "webdiff: the old URLs come from the snapshot {dir} of {}, from {}.",
            crawl::shown(&info.start),
            info.created
        );
    }
    let report = Check::new(Source::of(args.from), args.host.clone(), options)
        .on_notice(crawl::print_notice)
        .run()
        .await
        .map_err(|error| crawl::error_message(&error))?;

    let rendered = match args.format {
        Format::Text => report.text(),
        Format::Json => report.to_json(),
    };
    write_result(args.output.as_ref(), &rendered)?;

    if report.failed() {
        let found: Vec<String> = report
            .failing()
            .iter()
            .map(|outcome| format!("{} {}", report.count(*outcome), outcome.name()))
            .collect();
        let names: Vec<&str> = report
            .failing()
            .iter()
            .map(|outcome| outcome.name())
            .collect();
        eprintln!(
            "webdiff: the check found {}. The exit status is 1, because of --fail-on {}.",
            found.join(", "),
            names.join(",")
        );
    }
    Ok(report.failed())
}

/// The results of `--fail-on`, each one time. `none` gives no result.
///
/// # Errors
///
/// Returns a message when `none` comes with an other result.
fn fail_results(classes: &[RedirectClass]) -> Result<Vec<RedirectClass>, String> {
    if classes.contains(&RedirectClass::None) {
        if classes.iter().any(|class| *class != RedirectClass::None) {
            return Err("Do not use --fail-on none with an other result.".to_owned());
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

impl RedirectClass {
    /// The outcome of the class, or `None` for `none`.
    fn outcome(self) -> Option<Outcome> {
        match self {
            Self::Loop => Some(Outcome::Loop),
            Self::Broken => Some(Outcome::Broken),
            Self::ChainTooLong => Some(Outcome::ChainTooLong),
            Self::WrongTarget => Some(Outcome::WrongTarget),
            Self::NotPermanent => Some(Outcome::NotPermanent),
            Self::None => None,
        }
    }
}
