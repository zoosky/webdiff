mod crawl;
pub mod options;
mod report;
mod site;

use clap::Parser;
use options::{Cli, Commands};
use std::io::{self, Write};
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
        Some(Commands::Page { url1, url2 }) => {
            println!("Comparing pages: {} and {}", url1, url2);

            let mut website = match crawl::website(url1, &cli) {
                Ok(website) => website,
                Err(message) => {
                    eprintln!("{message}");
                    // Bug b0007: the exit status is 0 after this error.
                    return ExitCode::SUCCESS;
                }
            };

            website.crawl().await;

            let links: Vec<String> = website
                .get_links()
                .iter()
                .map(|l| l.inner().to_string())
                .collect();

            io::stdout()
                .write_all(format!("{:?}", links).as_bytes())
                .unwrap();
        }
        Some(Commands::Site {
            old,
            new,
            map,
            strict_trailing_slash,
            format,
            output,
            fail_on,
        }) => {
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
            return match site::run(&cli, &args).await {
                Ok(false) => ExitCode::SUCCESS,
                Ok(true) => ExitCode::from(1),
                Err(message) => {
                    eprintln!("{message}");
                    ExitCode::from(2)
                }
            };
        }
        None => {
            eprintln!("No command provided.");
        }
    }
    ExitCode::SUCCESS
}
