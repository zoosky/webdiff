extern crate env_logger;
extern crate serde_json;
extern crate webdiff;

pub mod options;

use clap::Parser;
use options::{Cli, Commands};
use std::io::{self, Write};
use std::path::Path;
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

    match &cli.command {
        Commands::Page { url1, url2 } => {
            println!("Comparing pages:");
            println!("URL 1: {}", url1);
            println!("URL 2: {}", url2);
            // Add your page comparison logic here
        }
        Commands::Site { domain1, domain2 } => {
            println!("Comparing sites:");
            println!("Domain 1: {}", domain1);
            println!("Domain 2: {}", domain2);
            // Add your site comparison logic here
        }
    }

    // let url = if cli.url1.starts_with("http") {
    //     cli.url
    // } else {
    //     string_concat!("https://", cli.url)
    // };

    let mut website = Website::new();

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

                Some(Commands::Page {
                    url1 ,
                    url2 ,
                }) => {
                    println!("Comparing pages: {} and {}", url1, url2);
                    website.crawl().await;
            
                    if true {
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
                Some(Commands::Website{ domain1, domain2 }) => {
                    println!("Comparing website: {} and {}", domain1, domain2);
                    let tmp_dir: String = domain1
                        .to_owned();
                       // .unwrap_or(String::from("./_temp_spider_downloads/"));
                    let tmp_path = Path::new(&tmp_dir);
            
                    if !Path::new(&tmp_path).exists() {
                        match std::fs::create_dir_all(tmp_path) {
                            _ => (),
                        };
                    }
            
                    website.scrape().await;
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