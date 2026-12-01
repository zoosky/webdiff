//! The `page` command (f0020): the comparison of two single pages, with no
//! crawl, with [`webdiff::page::PageCheck`].

use std::path::PathBuf;

use webdiff::inventory::MapRule;
use webdiff::page::PageCheck;
use webdiff::site::Site;
use webdiff::url::Url;

use crate::crawl;
use crate::options::Cli;
use crate::options::screenshots::PageScreenshotArgs;
use crate::options::sub_command::SiteFormat;
use crate::project::{self, Project};
use crate::site::{check_output_dir, entries, two_files, visual, write_result};

/// The output of the `page` command.
pub struct Files<'a> {
    /// The format of the result. The default is the text summary.
    pub format: Option<SiteFormat>,
    /// The file of the result, or `None` for stdout.
    pub output: Option<&'a PathBuf>,
    /// The file of the content diff page, or `None` (`--content-diff`).
    pub content_diff: Option<&'a PathBuf>,
    /// The flags of the screenshots, and the directory of their images.
    pub screenshots: &'a PageScreenshotArgs,
}

/// The `page` command with the options of the command line and the project
/// file, for the pages `old` and `new`. The old page gets the settings of
/// `sites.old`, with its `basic_auth` on its origin, and the credentials of
/// `--old-header` and `--old-cookie`. The new page gets those of
/// `sites.new`, `--header`, and `--cookie`, as in `webdiff site`. `rules`
/// map the links of the old page, as `--map` does for `webdiff site`.
/// `files` names the format and the files of the result, and the
/// screenshots. With `--visual-diff`, the images of each changed width go
/// into its directory, and the HTML report links to them.
///
/// Returns `true` when the pages differ, so the exit status must be 1.
///
/// # Errors
///
/// Returns a message for the user, for exit status 2, in these cases:
///
/// - An output file cannot be written.
/// - `--output` and `--content-diff` name the same file.
/// - A page cannot be fetched, or the options of a site are not valid.
/// - Neither page gives a 2xx status. Then the result is written first.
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
        two_files(files.output, path)?;
    }
    // The `screenshots` section of the project file (f0026).
    let screenshots = files.screenshots.resolve(project)?;
    let visual_diff = screenshots.visual_diff.as_ref();
    if let Some(dir) = visual_diff {
        visual::check(dir)?;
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
    if let Some(settings) = screenshots.settings() {
        check = check.with_screenshots(settings);
    }
    let mut report = check.run().await.map_err(|error| message(&error))?;
    // A failed screenshot is no difference, so the user must see it here,
    // also with the result in a file. `webdiff site` says it too.
    for pair in report.visual.iter().flat_map(|results| &results.pairs) {
        if let Some(reason) = &pair.error {
            eprintln!(
                "webdiff: the screenshots at {} px have no comparison: {reason}.",
                pair.width
            );
        }
    }
    if let Some(dir) = visual_diff {
        let written = visual::write_images(dir, report.visual.as_ref())?;
        eprintln!(
            "webdiff: {} has the images of {written} visually changed {}.",
            dir.display(),
            if written == 1 { "width" } else { "widths" }
        );
        let output = files.output.map(PathBuf::as_path);
        report.set_visual_images(visual::link_base(dir, output)?);
    }
    let rendered = match files.format.unwrap_or(SiteFormat::Text) {
        SiteFormat::Text => report.text(),
        SiteFormat::Json => report.to_json(),
        SiteFormat::Html => report
            .to_html()
            .map_err(|error| crawl::error_message(&error))?,
    };
    write_result(files.output, &rendered)?;
    if let Some(path) = files.content_diff {
        two_files(files.output, path)?;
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
