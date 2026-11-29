//! Crawls a site through the library, and writes the URL of each page to stdout and to a file.
//! Usage: `cargo run --example crawl <URL>`. The file is `<sanitized-url>.txt`.

use std::fs::File;
use std::io::Write;

use webdiff::crawl::{Crawler, Options};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let Some(url) = std::env::args().nth(1) else {
        return Err("usage: crawl <URL>".into());
    };
    let crawl = Crawler::new(&url, &Options::default())?
        .on_notice(|notice| eprintln!("{notice}"))
        .run()
        .await;

    // A valid file name, for example `https_www.example.com.txt`.
    let filename = url.replace("://", "_").replace('/', "_") + ".txt";
    let mut file = File::create(filename)?;
    for page in &crawl.pages {
        println!("{}", page.url);
        writeln!(file, "{}", page.url)?;
    }
    println!("{} paths", crawl.pages.len());
    Ok(())
}
