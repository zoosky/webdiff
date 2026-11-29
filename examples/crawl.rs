//! Crawls a site through the library, and writes the URL of each page to a file and to stdout.
//! Usage: `cargo run --example crawl <URL>`. The file is `<sanitized-url>.txt`, for example
//! `https_www.example.com.txt`. The exit status is 1 for an error, also for a crawl that finds no page.

use std::fs::File;
use std::io::Write;
use std::process::ExitCode;

use webdiff::crawl::{Crawler, Options};
use webdiff::url::Url;

#[tokio::main]
async fn main() -> ExitCode {
    run().await.unwrap_or_else(|error| {
        eprintln!("webdiff: {error}");
        ExitCode::FAILURE
    })
}

async fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
    let Some(url) = std::env::args().nth(1) else {
        return Err("usage: crawl <URL>".into());
    };
    let crawl = Crawler::new(&url, &Options::default())?
        .on_notice(|notice| eprintln!("{notice}"))
        .run()
        .await;
    let shown = webdiff::utils::shown_text(&url);
    if let Some(reason) = &crawl.not_started {
        return Err(format!("the crawl of {shown} cannot start: {reason}").into());
    }
    if !crawl.found_a_page() {
        let reason = crawl.failure_reason();
        return Err(format!("the crawl of {shown} found no page: {reason}").into());
    }

    // The file name has the scheme that the crawl adds to a URL with none,
    // so `.gitignore` ignores the file, and it has no user name or password.
    let start = if url.contains("://") {
        url
    } else {
        format!("https://{url}")
    };
    let mut name = Url::parse(&start)?;
    let _ = name.set_username("");
    let _ = name.set_password(None);
    // Each character other than a letter, a digit, `.`, or `-` becomes `_`,
    // so the name is valid on each system, for example with no `:` of a port.
    let safe: String = name
        .as_str()
        .trim_end_matches('/')
        .replace("://", "_")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '.' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .take(200)
        .collect();
    let filename = safe + ".txt";
    let mut file = File::create(filename)?;
    for page in &crawl.pages {
        writeln!(file, "{}", page.url)?;
    }
    // A closed stdout, for example `crawl ... | head`, ends the list.
    let mut out = std::io::stdout().lock();
    for page in &crawl.pages {
        if writeln!(out, "{}", page.url).is_err() {
            return Ok(ExitCode::SUCCESS);
        }
    }
    let _ = writeln!(out, "{} paths", crawl.pages.len());
    Ok(ExitCode::SUCCESS)
}
