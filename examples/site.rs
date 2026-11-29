//! Compares two sites through the library, as `webdiff site` does: `site <OLD> <NEW> [FROM=TO ...]`.
//! The exit status is 1 when the new site misses a page of the old site, and 2 for an error.
use std::process::ExitCode;
use webdiff::site::{Check, FailClass, Options, Site};
#[tokio::main]
async fn main() -> ExitCode {
    run().await.unwrap_or_else(|error| {
        eprintln!("webdiff: {error}");
        ExitCode::from(2)
    })
}

async fn run() -> Result<ExitCode, Box<dyn std::error::Error>> {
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
    let (old, new) = (Site::new(old.parse()?), Site::new(new.parse()?));
    let check = Check::new(old, new, options).on_notice(|notice| eprintln!("{notice}"));
    let report = check.run().await?;
    print!("{}", report.text());
    Ok(ExitCode::from(u8::from(report.failed())))
}
