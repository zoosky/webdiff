mod crawl;
mod guard;
pub mod options;
mod output;
mod page;
mod redirects;
mod report;
mod site;

use clap::Parser;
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

    match &cli.command {
        Commands::Page { url1, url2 } => match page::run(&cli, url1, url2).await {
            Ok(()) => ExitCode::SUCCESS,
            Err(message) => {
                eprintln!("{message}");
                ExitCode::from(2)
            }
        },
        Commands::Site {
            old,
            new,
            map,
            strict_trailing_slash,
            format,
            output,
            fail_on,
        } => {
            let args = site::SiteArgs {
                old,
                new,
                rules: map,
                strict_trailing_slash: *strict_trailing_slash,
                format: *format,
                output: output.clone(),
                fail_on,
            };
            // The exit status of f0006: 0 for no result over the
            // thresholds, 1 for a result over them, 2 for a failed run.
            match site::run(&cli, &args).await {
                Ok(false) => ExitCode::SUCCESS,
                Ok(true) => ExitCode::from(1),
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::from(2)
                }
            }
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
            let args = redirects::RedirectArgs {
                from,
                host,
                target: target.as_ref(),
                rules: map,
                max_redirects: *max_redirects,
                strict_trailing_slash: *strict_trailing_slash,
                format: *format,
                output: output.clone(),
                fail_on,
            };
            // The exit status of f0006, as for `site`.
            match redirects::run(&cli, &args).await {
                Ok(false) => ExitCode::SUCCESS,
                Ok(true) => ExitCode::from(1),
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::from(2)
                }
            }
        }
    }
}
