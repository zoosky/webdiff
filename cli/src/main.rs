extern crate env_logger;
extern crate serde_json;
extern crate webdiff;

pub mod options;

use clap::Parser;
use options::{Cli, Commands};
use spider::website::Website;
use std::io::{self, Write};
use std::path::Path;
use webdiff::tokio;

fn configure_website(url: &str, cli: &Cli) -> Option<Website> {
    let mut website = Website::new(url);

    website.with_tld(cli.tld);

    if let Some(delay) = cli.delay {
        website.with_delay(delay);
    }

    match website.build() {
        Ok(website) => Some(website),
        Err(e) => {
            eprintln!("Failed to build website: {:?}", e);
            None
        }
    }
}

#[tokio::main]
async fn main() {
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

            let mut website = match configure_website(url1, &cli) {
                Some(website) => website,
                None => return,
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
        Some(Commands::Website { domain1, domain2 }) => {
            println!("Comparing website: {} and {}", domain1, domain2);

            let tmp_dir: String = domain1.to_owned();
            let tmp_path = Path::new(&tmp_dir);

            if !tmp_path.exists() {
                let _ = std::fs::create_dir_all(tmp_path);
            }

            let mut website = match configure_website(domain1, &cli) {
                Some(website) => website,
                None => return,
            };

            website.scrape().await;
        }
        None => {
            eprintln!("No command provided.");
        }
    }
}
