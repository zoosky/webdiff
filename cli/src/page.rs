//! The `page` command (f0020): the comparison of two single pages, with no
//! crawl, with [`webdiff::page::PageCheck`].

use std::path::PathBuf;

use webdiff::page::PageCheck;
use webdiff::site::Site;
use webdiff::url::Url;

use crate::crawl;
use crate::options::Cli;
use crate::options::sub_command::Format;
use crate::project::{self, Project};
use crate::site::{check_output_dir, entries, write_result};

/// The `page` command with the options of the command line and the project
/// file. The old page gets the settings of `sites.old` and the credentials
/// of `--old-header` and `--old-cookie`. The new page gets those of
/// `sites.new`, `--header`, and `--cookie`, as in `webdiff site`.
///
/// Returns `true` when the pages differ, so the exit status must be 1.
///
/// # Errors
///
/// Returns a message for the user, for exit status 2: when the output file
/// cannot be written, when a page cannot be fetched, or when the options of
/// a site are not valid.
pub async fn dispatch(
    project: &Project,
    cli: &Cli,
    old: &Url,
    new: &Url,
    format: Option<Format>,
    output: Option<&PathBuf>,
) -> Result<bool, String> {
    if let Some(path) = output {
        check_output_dir(path, "--output")?;
    }
    let options = crate::site_options(
        project,
        cli,
        &[
            (Some(project::Site::Old), Some(old)),
            (Some(project::Site::New), Some(new)),
        ],
    )?;
    let site = |start: &Url, cli: &Cli| Site {
        start: start.clone(),
        options: crawl::options(cli),
    };
    let mut check = PageCheck::new(site(old, &options[0]), site(new, &options[1])).with_selectors(
        project.old_selectors.clone().unwrap_or_default(),
        project.new_selectors.clone().unwrap_or_default(),
    );
    if let Some(threshold) = project.content.threshold {
        check = check.with_content_threshold(threshold);
    }
    let report = check
        .run()
        .await
        .map_err(|error| crawl::error_message(&error))?;
    let rendered = match format.unwrap_or(Format::Text) {
        Format::Text => report.text(),
        Format::Json => report.to_json(),
    };
    write_result(output, &rendered)?;
    if report.failed() {
        eprintln!(
            "webdiff: the comparison found {}. The exit status is 1.",
            entries(report.differences(), "difference")
        );
    }
    Ok(report.failed())
}
