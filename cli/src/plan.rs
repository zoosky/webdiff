//! The `plan` command (f0021): a load test plan for driller from a crawl of
//! the new site, with [`webdiff::plan::Plan`].

use std::path::PathBuf;

use webdiff::inventory::{CrawledPage, Inventory};
use webdiff::plan::{BASIC_AUTH_VARIABLE, Plan};
use webdiff::url::Url;

use crate::crawl::{self, shown};
use crate::options::Cli;
use crate::site::{check_output_dir, write_result};

/// The arguments of the `plan` command.
pub struct PlanArgs<'a> {
    /// The start URL of the new site, with its credentials.
    pub url: &'a Url,
    /// The output file, or `None` for stdout.
    pub output: Option<&'a PathBuf>,
    /// The `iterations` of the plan.
    pub iterations: Option<u32>,
    /// The `concurrency` of the plan.
    pub users: Option<u32>,
}

/// Crawls the new site with the options of `cli`, and writes the plan of its
/// pages to stdout or to the output file. A note on stderr gives the number
/// of requests, and the variable of a site behind Basic Auth.
///
/// # Errors
///
/// Returns a message for the user when the crawl cannot start, when it finds
/// no page, or when the plan cannot be written.
pub async fn run(cli: &Cli, args: &PlanArgs<'_>) -> Result<(), String> {
    if let Some(path) = args.output {
        check_output_dir(path, "--output")?;
    }
    let crawler = crawl::prepare(args.url.as_str(), cli)?;
    let crawl = crawl::crawl(crawler).await;
    let message = crawl::failure_message(&crawl, &shown(args.url));
    // The pages of the origin where the crawl landed, in the order of the
    // crawl.
    let inventory = Inventory::new(args.url, crawl.pages);
    let pages: Vec<&Url> = inventory
        .pages()
        .iter()
        .filter(|page| page.is_success())
        .map(CrawledPage::location)
        .collect();
    if pages.is_empty() {
        return Err(message);
    }
    let basic_auth = !args.url.username().is_empty() || args.url.password().is_some();
    let mut plan = Plan::new(inventory.origin(), pages).with_basic_auth(basic_auth);
    if let Some(iterations) = args.iterations {
        plan = plan.with_iterations(iterations);
    }
    if let Some(users) = args.users {
        plan = plan.with_users(users);
    }
    write_result(args.output, &plan.to_yaml())?;

    eprintln!(
        "webdiff: the plan has {} requests for {}.",
        plan.len(),
        plan.base()
    );
    if basic_auth {
        eprintln!(
            "webdiff: set {BASIC_AUTH_VARIABLE} to the Base64 form of user:password before `driller run`."
        );
    }
    if !cli.headers.is_empty() || !cli.cookies.is_empty() {
        eprintln!(
            "webdiff: the plan has no header of --header and no cookie of --cookie. Add them to the plan when the load test needs them."
        );
    }
    Ok(())
}
