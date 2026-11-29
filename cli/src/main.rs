mod crawl;
mod guard;
pub mod options;
mod output;
mod page;
mod project;
mod redirects;
mod report;
mod site;
mod sitemap;

use clap::Parser;
use options::sub_command::{FailClass, Format, RedirectClass};
use options::{Cli, Commands};
use std::process::ExitCode;

#[tokio::main]
async fn main() -> ExitCode {
    let mut cli = Cli::parse();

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
            Ok(project) => {
                if project.crawl.accept_invalid_certs == Some(true) && !cli.accept_invalid_certs {
                    eprintln!(
                        "webdiff: the project file {} disables the check of TLS certificates (crawl.accept_invalid_certs).",
                        path.display()
                    );
                }
                // A file from an other person can send the requests to an
                // address of its choice, so the user must see it.
                if let Some(resolve) = &project.crawl.resolve
                    && cli.resolve.is_empty()
                {
                    for entry in resolve {
                        let addresses: Vec<String> =
                            entry.addresses.iter().map(ToString::to_string).collect();
                        eprintln!(
                            "webdiff: the project file {} sends the requests for {} to {} (crawl.resolve).",
                            path.display(),
                            entry.host,
                            addresses.join(", ")
                        );
                    }
                }
                if project.crawl.ignore_robots == Some(true) && !cli.ignore_robots {
                    eprintln!(
                        "webdiff: the project file {} disables the respect for robots.txt (crawl.ignore_robots).",
                        path.display()
                    );
                }
                project
            }
            Err(message) => {
                eprintln!("{message}");
                return ExitCode::from(2);
            }
        },
        None => project::Project::default(),
    };
    project.apply_crawl(&mut cli);
    if let Err(message) = check_resolve(&cli.resolve) {
        eprintln!("{message}");
        return ExitCode::from(2);
    }

    // The exit status of f0006: 0 for no result over the thresholds, 1 for
    // a result over them, 2 for a failed run.
    let result = match &command {
        Commands::Page { url1, url2 } => page::run(&cli, url1, url2).await.map(|()| false),
        Commands::Site {
            old,
            new,
            map,
            strict_trailing_slash,
            format,
            output,
            fail_on,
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
            let args = site::SiteArgs {
                old: &old,
                new: &new,
                rules: &rules,
                strict_trailing_slash: *strict_trailing_slash
                    || project.site.strict_trailing_slash.unwrap_or(false),
                format: format.or(project.site.format).unwrap_or(Format::Text),
                output,
                fail_on: &fail_on,
            };
            site::run(&cli, &args).await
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
            let args = redirects::RedirectArgs {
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
            redirects::run(&cli, &args).await
        }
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
fn with_site_credentials(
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

/// Checks the entries of `--resolve`: each host one time. Through a proxy,
/// the proxy resolves the names, so a message on stderr says that the
/// entries can have no effect.
///
/// # Errors
///
/// Returns a message for the user when a host comes two times. The resolver
/// would use only the first entry.
fn check_resolve(resolve: &[options::access::Resolve]) -> Result<(), String> {
    for (index, entry) in resolve.iter().enumerate() {
        if resolve[..index]
            .iter()
            .any(|other| other.host == entry.host)
        {
            return Err(format!(
                "The host {} comes two times in --resolve. Give one entry for each host, with more than one address separated by commas.",
                entry.host
            ));
        }
    }
    if !resolve.is_empty() && !guard::proxy_hosts().is_empty() {
        eprintln!(
            "webdiff: a proxy is set, and a proxy resolves the host names itself. So --resolve has no effect for the requests through the proxy."
        );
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
