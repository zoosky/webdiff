//! The `page` command (f0020): the comparison of two single pages, with no
//! crawl, with [`webdiff::page::PageCheck`].

use std::path::PathBuf;

use webdiff::inventory::MapRule;
use webdiff::page::PageCheck;
use webdiff::site::Site;
use webdiff::url::Url;

use crate::crawl;
use crate::options::Cli;
use crate::options::sub_command::SiteFormat;
use crate::project::{self, Project};
use crate::site::{check_output_dir, entries, same_path, write_result};

/// The output of the `page` command.
pub struct Files<'a> {
    /// The format of the result. The default is the text summary.
    pub format: Option<SiteFormat>,
    /// The file of the result, or `None` for stdout.
    pub output: Option<&'a PathBuf>,
    /// The file of the content diff page, or `None` (`--content-diff`).
    pub content_diff: Option<&'a PathBuf>,
}

/// The `page` command with the options of the command line and the project
/// file, for the pages `old` and `new`. The old page gets the settings of
/// `sites.old`, with its `basic_auth` on its origin, and the credentials of
/// `--old-header` and `--old-cookie`. The new page gets those of
/// `sites.new`, `--header`, and `--cookie`, as in `webdiff site`. `rules`
/// map the links of the old page, as `--map` does for `webdiff site`.
/// `files` names the format and the files of the result.
///
/// Returns `true` when the pages differ, so the exit status must be 1.
///
/// # Errors
///
/// Returns a message for the user, for exit status 2: when an output file
/// cannot be written, or `--output` and `--content-diff` name the same
/// file, when a page cannot be fetched, when the options of a site are not
/// valid, or when neither page gives a 2xx status. In the last case, the
/// result is written first.
pub async fn dispatch(
    project: &Project,
    cli: &Cli,
    (old, new): (&Url, &Url),
    rules: Vec<MapRule>,
    files: Files<'_>,
) -> Result<bool, String> {
    if let Some(path) = files.output {
        check_output_dir(path, "--output")?;
    }
    if let Some(path) = files.content_diff {
        check_output_dir(path, "--content-diff")?;
        // The page would replace the report in the same file.
        if files.output.is_some_and(|output| same_path(output, path)) {
            return Err(format!(
                "--output and --content-diff name the same file {}. Give two files.",
                path.display()
            ));
        }
    }
    // The `basic_auth` of a site of the project file goes to a page on the
    // origin of the site, as for `redirects.host` (f0008).
    let old = crate::with_site_credentials(old.clone(), project.old.as_ref());
    let new = crate::with_site_credentials(new.clone(), project.new.as_ref());
    let options = crate::site_options_with(
        project,
        cli,
        &[
            (Some(project::Site::Old), Some(&old)),
            (Some(project::Site::New), Some(&new)),
        ],
        false,
    )?;
    let site = |start: &Url, cli: &Cli| Site {
        start: start.clone(),
        options: crawl::options(cli),
    };
    let mut check = PageCheck::new(site(&old, &options[0]), site(&new, &options[1]))
        .with_rules(rules)
        .with_selectors(
            project.old_selectors.clone().unwrap_or_default(),
            project.new_selectors.clone().unwrap_or_default(),
        );
    if let Some(threshold) = project.content.threshold {
        check = check.with_content_threshold(threshold);
    }
    let report = check.run().await.map_err(|error| message(&error))?;
    let rendered = match files.format.unwrap_or(SiteFormat::Text) {
        SiteFormat::Text => report.text(),
        SiteFormat::Json => report.to_json(),
        SiteFormat::Html => report
            .to_html()
            .map_err(|error| crawl::error_message(&error))?,
    };
    write_result(files.output, &rendered)?;
    if let Some(path) = files.content_diff {
        let page = report
            .content_html()
            .map_err(|error| crawl::error_message(&error))?;
        write_result(Some(path), &page)?;
    }
    if report.no_page() {
        return Err(format!(
            "Neither page gives a 2xx status (HTTP {} and HTTP {}), so webdiff has no page to compare. Make sure that the URLs are correct and that the sites are available.",
            report.old.status, report.new.status
        ));
    }
    if report.failed() {
        eprintln!(
            "webdiff: the comparison found {}. The exit status is 1.",
            entries(report.differences(), "difference")
        );
    }
    Ok(report.failed())
}

/// The message for `error`. A failed request and a body that cannot be read
/// also give their cause, for example a timeout, a DNS error, or a redirect
/// that the guard refuses.
fn message(error: &webdiff::Error) -> String {
    match error {
        webdiff::Error::Request { .. } | webdiff::Error::Body { .. } => {
            crawl::sentence(&error.report())
        }
        other => crawl::error_message(other),
    }
}
