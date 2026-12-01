//! The `snapshot` command (f0013): the crawl of a site, saved as a directory
//! with [`webdiff::site::snapshot::Snapshot`].

use std::path::{Path, PathBuf};

use percent_encoding::percent_decode_str;
use webdiff::content::Selectors;
use webdiff::site::Site;
use webdiff::site::snapshot::Snapshot;
use webdiff::url::Url;

use crate::crawl::{self, shown};
use crate::options::Cli;
use crate::options::screenshots::ScreenshotArgs;
use crate::options::sub_command::SnapshotSite;
use crate::site::entries;

/// The arguments of the `snapshot` command.
pub struct SnapshotArgs<'a> {
    /// The start URL of the site, with its credentials.
    pub url: &'a Url,
    /// The directory of the snapshot.
    pub output: &'a Path,
    /// The selectors of the main text.
    pub selectors: Selectors,
    /// The flags of the screenshots.
    pub screenshots: &'a ScreenshotArgs,
}

/// The `snapshot` command with the arguments of the command line and the
/// project file. The site is `url`, else the URL of `site` in the project
/// file, with its settings and its content selectors.
///
/// # Errors
///
/// Returns a message for the user, for exit status 2: for no URL, and as
/// [`run`] does.
pub async fn dispatch(
    project: &crate::project::Project,
    cli: &Cli,
    url: Option<&Url>,
    output: &Path,
    site: SnapshotSite,
    screenshots: &ScreenshotArgs,
) -> Result<bool, String> {
    let (default, which, selectors) = match site {
        SnapshotSite::Old => (
            project.old.clone(),
            crate::project::Site::Old,
            project.old_selectors.clone(),
        ),
        SnapshotSite::New => (
            project.new.clone(),
            crate::project::Site::New,
            project.new_selectors.clone(),
        ),
    };
    // `site_options` takes the credentials of the old site from
    // --old-header and --old-cookie. A snapshot saves one site, so --header
    // and --cookie are for it, whichever site it is.
    let mut cli = cli.clone();
    let old_flags = !cli.old_headers.is_empty() || !cli.old_cookies.is_empty();
    match site {
        SnapshotSite::Old => {
            let flags =
                !cli.cookies.is_empty() || cli.headers.iter().any(|header| header.is_credential());
            if old_flags && flags {
                return Err(
                    "Give the credentials of the site with --header and --cookie, or with --old-header and --old-cookie, not with both."
                        .to_owned(),
                );
            }
            if !old_flags {
                cli.old_headers.clone_from(&cli.headers);
                cli.old_cookies.clone_from(&cli.cookies);
            }
        }
        SnapshotSite::New if old_flags => {
            return Err(
                "--old-header and --old-cookie are for --site old. Give the credentials of the new site with --header and --cookie."
                    .to_owned(),
            );
        }
        SnapshotSite::New => {}
    }
    let cli = &cli;
    let Some(url) = url.cloned().or(default) else {
        return Err(
            "webdiff snapshot needs the URL of the site: give it, or give sites.old (or sites.new with --site new) in the project file."
                .to_owned(),
        );
    };
    let options = crate::site_options(project, cli, &[(Some(which), Some(&url))])?;
    // The `screenshots` section of the project file, with the hidden
    // elements of this site (f0026).
    let site_hide = match which {
        crate::project::Site::Old => &project.old_hide,
        crate::project::Site::New => &project.new_hide,
    };
    let screenshots = screenshots.resolve(project, site_hide)?;
    let args = SnapshotArgs {
        url: &url,
        output,
        selectors: selectors.unwrap_or_default(),
        screenshots: &screenshots,
    };
    run(&options[0], &args).await.map(|()| false)
}

/// Crawls the site with the options of `cli`, takes the screenshots of
/// `--screenshots`, and writes the snapshot. A line on stderr names the
/// directory, the number of pages, and the time, and one more line the
/// number of screenshots.
///
/// # Errors
///
/// Returns a message for the user when the crawl finds no page, or when the
/// snapshot cannot be written.
pub async fn run(cli: &Cli, args: &SnapshotArgs<'_>) -> Result<(), String> {
    // A long crawl must not end with a snapshot that cannot be written.
    Snapshot::check_output(args.output).map_err(|error| crawl::error_message(&error))?;
    let site = Site {
        start: args.url.clone(),
        options: crawl::options(cli),
    };
    let mut take = Snapshot::take(site)
        .with_selectors(args.selectors.clone())
        .on_notice(crawl::print_site_notice);
    if let Some(settings) = args.screenshots.settings() {
        take = take.with_screenshots(settings);
    }
    let snapshot = take
        .run()
        .await
        .map_err(|error| crawl::error_message(&error))?;
    snapshot
        .write(args.output)
        .map_err(|error| crawl::error_message(&error))?;
    eprintln!(
        "webdiff: the snapshot {} has {} of {}, from {}.",
        args.output.display(),
        entries(snapshot.pages(), "requested URL"),
        shown(snapshot.start()),
        snapshot.created()
    );
    if args.screenshots.screenshots {
        let shots = snapshot.screenshots();
        let taken = shots.iter().filter(|shot| shot.error.is_none()).count();
        eprintln!("webdiff: it has {taken} of {} screenshots.", shots.len());
    }
    Ok(())
}

/// The directory of a URL `snapshot:DIR`, or `None` for an other URL. The
/// path is relative to the working directory.
pub fn snapshot_dir(url: &Url) -> Option<PathBuf> {
    (url.scheme() == "snapshot").then(|| {
        PathBuf::from(
            percent_decode_str(url.path())
                .decode_utf8_lossy()
                .into_owned(),
        )
    })
}
