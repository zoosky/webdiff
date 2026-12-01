//! The `site` command with the options of the command line and the project
//! file: the sites, the outputs, the classes of `--fail-on`, the options of
//! each site, and the screenshots (f0026).

use crate::options::Cli;
use crate::options::sub_command::{FailClass, SiteCommand, SiteFormat};
use crate::project::{self, Project};
use crate::{output_of, rules, site, site_options, snapshot};

/// Runs `webdiff site` with `command`, the arguments of the command line,
/// and the values of `project` for each argument that `command` does not
/// give.
///
/// Returns `true` when the comparison fails, for exit status 1.
///
/// # Errors
///
/// Returns a message for the user, for exit status 2: for no old site or
/// no new site, for an output of the project file that is not valid, for a
/// flag of the screenshots with no screenshots, and as [`site::run`] does.
pub async fn dispatch(project: &Project, cli: &Cli, command: &SiteCommand) -> Result<bool, String> {
    let (Some(old), Some(new)) = (
        command.old.clone().or_else(|| project.old.clone()),
        command.new.clone().or_else(|| project.new.clone()),
    ) else {
        return Err(
            "webdiff site needs OLD and NEW: give them, or give sites.old and sites.new in the project file."
                .to_owned(),
        );
    };
    let rules = rules(&command.map, project.map.as_ref());
    let staging_hosts = if command.staging_host.is_empty() {
        project.site.staging_hosts.clone().unwrap_or_default()
    } else {
        command.staging_host.clone()
    };
    let fail_on = command
        .fail_on
        .clone()
        .or_else(|| project.site.fail_on.clone())
        .unwrap_or_else(|| vec![FailClass::Missing]);
    let output = output_of(
        command.output.as_ref(),
        project.site.output.as_ref(),
        project,
    )?;
    let content_diff = output_of(
        command.content_diff.as_ref(),
        project.site.content_diff.as_ref(),
        project,
    )?;
    let (old_dir, new_dir) = (snapshot::snapshot_dir(&old), snapshot::snapshot_dir(&new));
    // The `screenshots` section of the project file (f0026). A snapshot of
    // the old site has its own widths and hidden elements, and a snapshot
    // of the new site cannot have a visual check.
    let screenshots = command
        .screenshots
        .resolve(project, (old_dir.is_some(), new_dir.is_some()))?;
    let placeholder = cli.clone();
    let args = site::SiteArgs {
        old_snapshot: old_dir.as_deref(),
        new_snapshot: new_dir.as_deref(),
        old_options: &placeholder,
        new_options: &placeholder,
        old: &old,
        new: &new,
        rules: &rules,
        strict_trailing_slash: command.strict_trailing_slash
            || project.site.strict_trailing_slash.unwrap_or(false),
        format: command
            .format
            .or(project.site.format)
            .unwrap_or(SiteFormat::Text),
        output,
        content_diff,
        selectors: (
            project.old_selectors.clone().unwrap_or_default(),
            project.new_selectors.clone().unwrap_or_default(),
        ),
        content_threshold: project.content.threshold,
        fail_on: &fail_on,
        staging_hosts: &staging_hosts,
        check_external: command.check_external || project.site.check_external.unwrap_or(false),
        screenshots: &screenshots,
    };
    let options = site_options(
        project,
        cli,
        // A snapshot side sends no request, so its settings and their
        // notices of the project file do not count.
        &[
            if args.old_snapshot.is_some() {
                (None, None)
            } else {
                (Some(project::Site::Old), Some(&old))
            },
            if args.new_snapshot.is_some() {
                (None, None)
            } else {
                (Some(project::Site::New), Some(&new))
            },
        ],
    )?;
    let args = site::SiteArgs {
        old_options: &options[0],
        new_options: &options[1],
        ..args
    };
    site::run(&args).await
}
