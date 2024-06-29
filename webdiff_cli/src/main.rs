extern crate env_logger;
extern crate serde_json;
extern crate webdiff;

pub mod options;

use clap::Parser;
use options::{Cli, Commands};
use std::collections::HashMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use webdiff::string_concat::string_concat;
use webdiff::string_concat::string_concat_impl;
use webdiff::tokio;
use webdiff::website::Website;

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
}
