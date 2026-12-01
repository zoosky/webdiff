mod crawl;
mod listing;
pub mod options;
mod output;
mod page;
mod plan;
mod project;
mod redirects;
mod site;
mod snapshot;

use clap::Parser;
use options::sub_command::{FailClass, Format, RedirectClass, SiteFormat};
use options::{Cli, Commands};
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();

    if cli.verbose {
        use env_logger::Env;
        let env = Env::default()
            .filter_or("RUST_LOG", "info")
            .write_style_or("RUST_LOG_STYLE", "always");

        env_logger::init_from_env(env);
    }

    let command = cli.command.clone();
    if let Commands::Init { output } = &command {
        return init(output.as_deref().or(cli.config.as_deref()));
    }

    // The project file (f0007), only with --config: an option of the command
    // line overrides the same value of the file.
    let project = match cli.config.clone() {
        Some(path) => match project::load(&path) {
            Ok(project) => project,
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::from(2);
            }
        },
        None => project::Project::default(),
    };

    // The exit status of f0006: 0 for no result over the thresholds, 1 for
    // a result over them, 2 for a failed run.
    let result = match &command {
        Commands::Page {
            old,
            new,
            map,
            format,
            output,
            content_diff,
            screenshots,
        } => {
            let files = page::Files {
                format: *format,
                output: output.as_ref(),
                content_diff: content_diff.as_ref(),
                screenshots,
            };
            let rules = rules(map, project.map.as_ref());
            page::dispatch(&project, &cli, (old, new), rules, files).await
        }
        Commands::Crawl { url } => listing::dispatch(&project, &cli, url).await,
        Commands::Site {
            old,
            new,
            map,
            strict_trailing_slash,
            format,
            output,
            content_diff,
            fail_on,
            staging_host,
            check_external,
            screenshots,
        } => {
            let (Some(old), Some(new)) = (
                old.clone().or_else(|| project.old.clone()),
                new.clone().or_else(|| project.new.clone()),
            ) else {
                eprintln!(
                    "webdiff site needs OLD and NEW: give them, or give sites.old and sites.new in the project file."
                );
                return ExitCode::from(2);
            };
            let rules = rules(map, project.map.as_ref());
            let staging_hosts = if staging_host.is_empty() {
                project.site.staging_hosts.clone().unwrap_or_default()
            } else {
                staging_host.clone()
            };
            let fail_on = fail_on
                .clone()
                .or_else(|| project.site.fail_on.clone())
                .unwrap_or_else(|| vec![FailClass::Missing]);
            let output = match output_of(output.as_ref(), project.site.output.as_ref(), &project) {
                Ok(output) => output,
                Err(message) => {
                    eprintln!("{message}");
                    return ExitCode::from(2);
                }
            };
            let content_diff = match output_of(
                content_diff.as_ref(),
                project.site.content_diff.as_ref(),
                &project,
            ) {
                Ok(path) => path,
                Err(message) => {
                    eprintln!("{message}");
                    return ExitCode::from(2);
                }
            };
            let (old_dir, new_dir) = (snapshot::snapshot_dir(&old), snapshot::snapshot_dir(&new));
            // The `screenshots` section of the project file (f0026). A
            // snapshot of the old site has its own widths and hidden elements.
            let screenshots = match screenshots.resolve(&project, old_dir.is_some()) {
                Ok(screenshots) => screenshots,
                Err(message) => {
                    eprintln!("{message}");
                    return ExitCode::from(2);
                }
            };
            let placeholder = cli.clone();
            let args = site::SiteArgs {
                old_snapshot: old_dir.as_deref(),
                new_snapshot: new_dir.as_deref(),
                old_options: &placeholder,
                new_options: &placeholder,
                old: &old,
                new: &new,
                rules: &rules,
                strict_trailing_slash: *strict_trailing_slash
                    || project.site.strict_trailing_slash.unwrap_or(false),
                format: format.or(project.site.format).unwrap_or(SiteFormat::Text),
                output,
                content_diff,
                selectors: (
                    project.old_selectors.clone().unwrap_or_default(),
                    project.new_selectors.clone().unwrap_or_default(),
                ),
                content_threshold: project.content.threshold,
                fail_on: &fail_on,
                staging_hosts: &staging_hosts,
                check_external: *check_external || project.site.check_external.unwrap_or(false),
                screenshots: &screenshots,
            };
            let options = match site_options(
                &project,
                &cli,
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
            ) {
                Ok(options) => options,
                Err(message) => {
                    eprintln!("{message}");
                    return ExitCode::from(2);
                }
            };
            let args = site::SiteArgs {
                old_options: &options[0],
                new_options: &options[1],
                ..args
            };
            site::run(&args).await
        }
        Commands::Redirects {
            from,
            host,
            target,
            map,
            max_redirects,
            strict_trailing_slash,
            format,
            output,
            fail_on,
        } => {
            let section = &project.redirects;
            let from = from
                .clone()
                .or_else(|| section.from.clone())
                .or_else(|| project.old.as_ref().map(ToString::to_string));
            let host = host
                .clone()
                .or_else(|| {
                    section
                        .host
                        .clone()
                        .map(|host| with_site_credentials(host, project.new.as_ref()))
                })
                .or_else(|| project.new.clone());
            let (Some(from), Some(host)) = (from, host) else {
                eprintln!(
                    "webdiff redirects needs --from and --host: give them, or give them in the project file."
                );
                return ExitCode::from(2);
            };
            let target = target.clone().or_else(|| section.target.clone());
            let output = match output_of(output.as_ref(), section.output.as_ref(), &project) {
                Ok(output) => output,
                Err(message) => {
                    eprintln!("{message}");
                    return ExitCode::from(2);
                }
            };
            let rules = rules(map, project.map.as_ref());
            let fail_on = fail_on
                .clone()
                .or_else(|| section.fail_on.clone())
                .unwrap_or_else(|| {
                    vec![
                        RedirectClass::Loop,
                        RedirectClass::Broken,
                        RedirectClass::ChainTooLong,
                        RedirectClass::WrongTarget,
                        RedirectClass::NotPermanent,
                    ]
                });
            let placeholder = cli.clone();
            let args = redirects::RedirectArgs {
                source_options: &placeholder,
                from: &from,
                host: &host,
                target: target.as_ref(),
                rules: &rules,
                max_redirects: max_redirects.or(section.max_redirects).unwrap_or(2),
                strict_trailing_slash: *strict_trailing_slash
                    || section.strict_trailing_slash.unwrap_or(false),
                format: format.or(section.format).unwrap_or(Format::Text),
                output,
                fail_on: &fail_on,
            };
            // The source of the old URLs is the old site, and the check goes
            // to --host, the new site.
            let source = webdiff::url::Url::parse(&from)
                .ok()
                .filter(|url| matches!(url.scheme(), "http" | "https"));
            let unused = source
                .as_ref()
                .is_none_or(|source| source.origin() == host.origin());
            if unused && (!cli.old_headers.is_empty() || !cli.old_cookies.is_empty()) {
                eprintln!(
                    "webdiff: --old-header and --old-cookie have no effect: the source of the old URLs is a file or a snapshot, or it is on the origin of --host."
                );
            }
            // A snapshot sends no request, so the settings of `sites.old` and
            // their notices do not count (f0013).
            let source_site = if from.starts_with("snapshot:") {
                (None, None)
            } else {
                (Some(project::Site::Old), source.as_ref())
            };
            let options = match site_options(
                &project,
                &cli,
                &[source_site, (Some(project::Site::New), Some(&host))],
            ) {
                Ok(options) => options,
                Err(message) => {
                    eprintln!("{message}");
                    return ExitCode::from(2);
                }
            };
            let args = redirects::RedirectArgs {
                source_options: &options[0],
                ..args
            };
            redirects::run(&options[1], &args).await
        }
        Commands::Plan {
            url,
            output,
            iterations,
            users,
        } => {
            plan::dispatch(
                &project,
                &cli,
                url.as_ref(),
                output.as_ref(),
                *iterations,
                *users,
            )
            .await
        }
        Commands::Snapshot {
            url,
            output,
            site,
            screenshots,
        } => snapshot::dispatch(&project, &cli, url.as_ref(), output, *site, screenshots).await,
        Commands::Init { .. } => Ok(false),
    };
    match result {
        Ok(false) => ExitCode::SUCCESS,
        Ok(true) => ExitCode::from(1),
        Err(message) => {
            eprintln!("{message}");
            ExitCode::from(2)
        }
    }
}

/// The output file: the file of `--output`, else the `output` of the
/// project file. An `output` of the file must stay in the directory of the
/// file (see [`project::Project::check_output`]).
///
/// # Errors
///
/// Returns a message for the user when the output of the file leaves its
/// directory.
fn output_of(
    flag: Option<&std::path::PathBuf>,
    file: Option<&std::path::PathBuf>,
    project: &project::Project,
) -> Result<Option<std::path::PathBuf>, String> {
    match (flag, file) {
        (Some(flag), _) => Ok(Some(flag.clone())),
        (None, Some(file)) => project.check_output(file).map(|()| Some(file.clone())),
        (None, None) => Ok(None),
    }
}

/// `host` with the user name and the password of `site`, when `host` has
/// none and is on the origin of `site`. So `redirects.host` of the project
/// file gets the `basic_auth` of `sites.new`.
pub(crate) fn with_site_credentials(
    mut host: webdiff::url::Url,
    site: Option<&webdiff::url::Url>,
) -> webdiff::url::Url {
    if let Some(site) = site
        && host.username().is_empty()
        && host.password().is_none()
        && host.origin() == site.origin()
    {
        // The URLs have the same origin, so `host` can have credentials, and
        // these calls do not fail.
        let _ = host.set_username(site.username());
        let _ = host.set_password(site.password());
    }
    host
}

/// The options of each site that a command uses (f0008), in the order of
/// `used`. Each entry is a site, or `None` for `webdiff crawl`, and the URL
/// that the options are for (see `Project::cli_for`).
///
/// A message on stderr names each setting of the project file that disables
/// a check or sends the requests to an address, one time. A project file can
/// come from an other person, so the user must see it. Through a proxy, a
/// message says that `--resolve` has no effect.
///
/// # Errors
///
/// Returns a message for the user when a host comes two times in the
/// entries of `--resolve` of one site. The resolver would use only the
/// first entry.
pub(crate) fn site_options(
    project: &project::Project,
    cmd: &options::Cli,
    used: &[(Option<project::Site>, Option<&webdiff::url::Url>)],
) -> Result<Vec<options::Cli>, String> {
    site_options_with(project, cmd, used, true)
}

/// [`site_options`] for a command that reads `robots.txt` only when
/// `robots` is true. `webdiff page` fetches only its two URLs, so a setting
/// of the project file for `robots.txt` gives it no notice.
///
/// # Errors
///
/// As [`site_options`].
pub(crate) fn site_options_with(
    project: &project::Project,
    cmd: &options::Cli,
    used: &[(Option<project::Site>, Option<&webdiff::url::Url>)],
    robots: bool,
) -> Result<Vec<options::Cli>, String> {
    let mut notices: Vec<String> = Vec::new();
    let mut options = Vec::new();
    for (site, start) in used {
        let cli = project.cli_for(*site, cmd, *start);
        check_resolve(&cli.resolve)?;
        if let Some(path) = &cmd.config {
            for notice in file_notices(path, project, *site, &cli, cmd, robots) {
                if !notices.contains(&notice) {
                    eprintln!("{notice}");
                    notices.push(notice);
                }
            }
        }
        options.push(cli);
    }
    if options.iter().any(|cli| !cli.resolve.is_empty())
        && !webdiff::crawl::guard::proxy_hosts().is_empty()
    {
        eprintln!(
            "webdiff: a proxy is set, and a proxy resolves the host names itself. So --resolve has no effect for the requests through the proxy."
        );
    }
    Ok(options)
}

/// The messages for the settings of the project file at `path` that `cli`,
/// the options of `site`, has and `cmd`, the command line, does not set. A
/// message names the section of the setting, for example `sites.new.crawl`.
/// The setting for `robots.txt` gives a message only when `robots` is true.
fn file_notices(
    path: &std::path::Path,
    project: &project::Project,
    site: Option<project::Site>,
    cli: &options::Cli,
    cmd: &options::Cli,
    robots: bool,
) -> Vec<String> {
    let own = site.map(|site| project.section(site));
    let key = |own_sets: fn(&project::Crawl) -> bool| match (site, own.is_some_and(own_sets)) {
        (Some(project::Site::Old), true) => "sites.old.crawl",
        (Some(project::Site::New), true) => "sites.new.crawl",
        _ => "crawl",
    };
    let file = path.display();
    let mut notices = Vec::new();
    if cli.accept_invalid_certs && !cmd.accept_invalid_certs {
        let key = key(|crawl| crawl.accept_invalid_certs.is_some());
        notices.push(format!(
            "webdiff: the project file {file} disables the check of TLS certificates ({key}.accept_invalid_certs)."
        ));
    }
    if cmd.resolve.is_empty() {
        let key = key(|crawl| crawl.resolve.is_some());
        for entry in &cli.resolve {
            let addresses: Vec<String> = entry.addresses.iter().map(ToString::to_string).collect();
            notices.push(format!(
                "webdiff: the project file {file} sends the requests for {} to {} ({key}.resolve).",
                entry.host,
                addresses.join(", ")
            ));
        }
    }
    if robots && cli.ignore_robots && !cmd.ignore_robots {
        let key = key(|crawl| crawl.ignore_robots.is_some());
        notices.push(format!(
            "webdiff: the project file {file} disables the respect for robots.txt ({key}.ignore_robots)."
        ));
    }
    notices
}

/// Checks the entries of `--resolve` of one site: each host one time.
///
/// # Errors
///
/// Returns a message for the user when a host comes two times.
fn check_resolve(resolve: &[options::access::Resolve]) -> Result<(), String> {
    for (index, entry) in resolve.iter().enumerate() {
        if resolve[..index]
            .iter()
            .any(|other| other.host == entry.host)
        {
            return Err(format!(
                "The host {} comes two times in --resolve, or in the key resolve of the project file. Give one entry for each host, with more than one address separated by commas.",
                entry.host
            ));
        }
    }
    Ok(())
}

/// The mapping rules: those of `--map`, else those of the project file.
fn rules(
    flags: &[webdiff::inventory::MapRule],
    file: Option<&Vec<webdiff::inventory::MapRule>>,
) -> Vec<webdiff::inventory::MapRule> {
    if flags.is_empty() {
        file.cloned().unwrap_or_default()
    } else {
        flags.to_vec()
    }
}

/// `webdiff init`: writes the commented example of the project file into
/// `output` (the file of `--output` or of `--config`), or into
/// `webdiff.yml`. An existing file stays as it is.
fn init(output: Option<&std::path::Path>) -> ExitCode {
    let path = output.unwrap_or(std::path::Path::new(project::DEFAULT_FILE));
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| std::io::Write::write_all(&mut file, project::TEMPLATE.as_bytes()));
    match written {
        Ok(()) => {
            eprintln!("webdiff: wrote the project file {}.", path.display());
            ExitCode::SUCCESS
        }
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
            eprintln!(
                "The file {} exists. webdiff init does not change it.",
                path.display()
            );
            ExitCode::from(2)
        }
        Err(error) => {
            eprintln!("The file {} cannot be written: {error}.", path.display());
            ExitCode::from(2)
        }
    }
}
