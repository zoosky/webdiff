use spider::tokio;
use spider::website::Website;
use std::env;
use std::fs::File;
use std::io::Write;

#[tokio::main]
async fn main() {
    // Get the command line arguments and skip the first one (program name)
    let args: Vec<String> = env::args().skip(1).collect();

    if args.is_empty() {
        eprintln!("Usage: program <URL>");
        return;
    }
    let url = &args[0];
    let mut website: Website = Website::new(url);

    website.crawl().await;

    let links = website.get_links();

    // Sanitize the URL to create a valid filename
    let filename = url.replace("://", "_").replace("/", "_") + ".txt";

    // Open a file in write mode, this will create `url.txt` if it doesn't exist
    let mut file = File::create(filename).expect("Failed to create file");

    for link in &links {
        println!("{}", link.as_ref());
        // Write each link to the file, followed by a newline
        writeln!(file, "{}", link.as_ref()).expect("Failed to write to file");
    }
    println!("{} paths", links.len());
}
