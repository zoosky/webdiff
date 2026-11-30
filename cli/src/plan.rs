//! The `plan` command (f0021): a load test plan for driller from a crawl of
//! the new site, with [`webdiff::plan::Plan`].

use std::path::PathBuf;

use webdiff::inventory::{CrawledPage, Inventory};
use webdiff::plan::{BASIC_AUTH_VARIABLE, Plan};
use webdiff::url::Url;

use crate::crawl::{self, shown};
use crate::options::Cli;
use crate::site::{check_output_dir, entries, write_result};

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

/// The `plan` command with the arguments of the command line and the
/// project file. The new site is `url`, else `sites.new`.
///
/// # Errors
///
/// Returns a message for the user, for exit status 2: for `--old-header`
/// or `--old-cookie`, for more users than iterations, for no URL, and as
/// [`run`] does.
pub async fn dispatch(
    project: &crate::project::Project,
    cli: &Cli,
    url: Option<&Url>,
    output: Option<&PathBuf>,
    iterations: Option<u32>,
    users: Option<u32>,
) -> Result<bool, String> {
    if !cli.old_headers.is_empty() || !cli.old_cookies.is_empty() {
        return Err(
            "--old-header and --old-cookie are for the old site of `webdiff site` and `webdiff redirects`. `webdiff plan` crawls the new site: use --header and --cookie."
                .to_owned(),
        );
    }
    if let (Some(iterations), Some(users)) = (iterations, users)
        && users > iterations
    {
        return Err(
            "--users must not be more than --iterations: driller runs at most one iteration for each user."
                .to_owned(),
        );
    }
    let Some(url) = url.cloned().or_else(|| project.new.clone()) else {
        return Err(
            "webdiff plan needs the URL of the new site: give it, or give sites.new in the project file."
                .to_owned(),
        );
    };
    let options = crate::site_options(
        project,
        cli,
        &[(Some(crate::project::Site::New), Some(&url))],
    )?;
    let args = PlanArgs {
        url: &url,
        output,
        iterations,
        users,
    };
    run(&options[0], &args).await.map(|()| false)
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
    let limit_reached = crawl.limit_reached;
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
        "webdiff: the plan has {} for {}.",
        entries(plan.len(), "request"),
        plan.base()
    );
    if let Some(limit) = limit_reached {
        eprintln!(
            "webdiff: the crawl stopped at the limit of {} (--limit). The plan is partial.",
            entries(limit as usize, "page")
        );
    }
    if basic_auth {
        eprintln!(
            "webdiff: set {BASIC_AUTH_VARIABLE} to the Base64 form of user:password before `driller run`."
        );
    }
    for note in notes(cli) {
        eprintln!("webdiff: {note}");
    }
    Ok(())
}

/// The notes about the settings of the crawl that the plan does not have.
/// The settings can come from the command line or from the project file.
fn notes(cli: &Cli) -> Vec<&'static str> {
    let mut notes = Vec::new();
    if !cli.headers.is_empty() || !cli.cookies.is_empty() {
        notes.push(
            "the plan has no header and no cookie of the crawl (--header, --cookie, or the crawl section of the project file). Add them to the plan when the load test needs them.",
        );
    }
    if !cli.resolve.is_empty() {
        notes.push(
            "the plan has no address of --resolve: driller sends its requests to the address that DNS gives for the host. Before a cutover, that can be the old site.",
        );
    }
    if cli.accept_invalid_certs {
        notes.push(
            "the crawl accepted a certificate that is not valid (--accept-invalid-certs). Run driller with --no-check-certificate.",
        );
    }
    if cli.user_agent.is_some() {
        notes.push("the plan has no user agent of --user-agent: driller sends its own.");
    }
    notes
}
