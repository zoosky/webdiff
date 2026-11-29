//! Compares an old site with a new site through the library, as `webdiff site` does.
//! Usage: `cargo run --example site <OLD> <NEW> [FROM=TO ...]`.

use webdiff::site::{Check, FailClass, Options, Site};
use webdiff::url::Url;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(old), Some(new)) = (args.next(), args.next()) else {
        return Err("usage: site <OLD> <NEW> [FROM=TO ...]".into());
    };
    let options = Options {
        // Each further argument is a mapping rule, for example /de/produkte/=/de/products/.
        rules: args.map(|rule| rule.parse()).collect::<Result<_, _>>()?,
        fail_on: vec![FailClass::Missing],
        ..Options::default()
    };
    let (old, new) = (Site::new(Url::parse(&old)?), Site::new(Url::parse(&new)?));
    let report = Check::new(old, new, options)
        .on_notice(|notice| eprintln!("{notice}"))
        .run()
        .await?;
    print!("{}", report.text());
    // Exit status 1 when the new site misses a page of the old site.
    std::process::exit(i32::from(report.failed()));
}
