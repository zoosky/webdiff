extern crate env_logger;
extern crate serde_json;
extern crate webdiff;

pub mod options;

use clap::Parser;
use options::{Cli, Commands};
use std::io::{self, Write};
use std::path::Path;
use webdiff::string_concat::string_concat;
use webdiff::string_concat::string_concat_impl;
use webdiff::tokio;
use spider::website::Website;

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

    let url = if cli.url.starts_with("http") {
        cli.url
    } else {
        string_concat!("https://", cli.url)
    };

    let mut website = Website::new(&url);

    website.with_tld(cli.tld);

    match cli.delay {
        Some(delay) => {
            website.with_delay(delay);
        }
        _ => (),
    }

    match website.build() {
        Ok(mut website) => {
            match cli.command {
                Some(Commands::CRAWL {
                    sync: _,
                    output_links,
                }) => {
                    website.crawl().await;
            
                    if output_links {
                        let links: Vec<String> = website
                            .get_links()
                            .iter()
                            .map(|l| l.inner().to_string())
                            .collect();
            
                        io::stdout()
                            .write_all(format!("{:?}", links).as_bytes())
                            .unwrap();
                    }
                }
                Some(Commands::DOWNLOAD { target_destination }) => {
                    let tmp_dir: String = target_destination
                        .to_owned()
                        .unwrap_or(String::from("./_temp_spider_downloads/"));
                    let tmp_path = Path::new(&tmp_dir);
            
                    if !Path::new(&tmp_path).exists() {
                        match std::fs::create_dir_all(tmp_path) {
                            _ => (),
                        };
                    }
            
                    website.scrape().await;
                }
                Some(Commands::SCRAPE { .. }) => {
                    // Handle SCRAPE command here
                }
                None => {
                    eprintln!("No command provided.");
                }
            }
        }
        Err(e) => {
            eprintln!("Failed to build website: {:?}", e);
        }
    }
}