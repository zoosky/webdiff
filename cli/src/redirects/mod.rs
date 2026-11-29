//! The `redirects` command (f0005): check that each old URL reaches its
//! page on the new site with a permanent redirect.
//!
//! The command reads the old URLs from `--from` ([`source`]), sends the path
//! of each one to `--host`, and follows each redirect chain with
//! [`webdiff::redirects::check`]. The guard of the crawl decides about each
//! step, so a chain cannot reach an internal service (b0011, b0014).

mod report;
mod source;

use std::path::PathBuf;
use std::time::Duration;

use futures_util::StreamExt;
use regex::RegexSet;
use webdiff::inventory::{MapRule, Normalizer, TrailingSlash, UrlMapper};
use webdiff::redirects::{self, Options, Outcome};
use webdiff::reqwest::ClientBuilder;
use webdiff::reqwest::redirect::Policy;
use webdiff::url::Url;

use crate::options::Cli;
use crate::options::sub_command::{Format, RedirectClass};
use crate::site::{check_output_dir, write_result};
use report::Checked;
use source::Source;
use webdiff::crawl::guard;

/// The number of redirects that a check follows (see
/// [`Options::max_steps`]).
const MAX_STEPS: usize = 10;

/// The time limit of one request, also of a sitemap.
const TIMEOUT: Duration = Duration::from_secs(30);

/// The arguments of the `redirects` command.
pub struct RedirectArgs<'a> {
    /// The source of the old URLs (`--from`).
    pub from: &'a str,
    /// The origin that receives the path of each old URL (`--host`).
    pub host: &'a Url,
    /// The origin where each chain must end (`--target`), or `None` for the
    /// host.
    pub target: Option<&'a Url>,
    /// The mapping rules, in order.
    pub rules: &'a [MapRule],
    /// The largest number of redirects of a chain that is `ok`.
    pub max_redirects: usize,
    /// True when `/blog/` and `/blog` are different pages.
    pub strict_trailing_slash: bool,
    /// The output format.
    pub format: Format,
    /// The output file, or `None` for stdout.
    pub output: Option<PathBuf>,
    /// The results that give exit status 1.
    pub fail_on: &'a [RedirectClass],
    /// The options of the source of the old URLs, the old site (see
    /// `Project::cli_for`). The check has the options of the new site.
    pub source_options: &'a Cli,
}

/// Checks the redirects of the old URLs, and writes the report to stdout or
/// to the output file.
///
/// Returns `true` when a result of `--fail-on` occurs, so the exit status
/// is 1.
///
/// # Errors
///
/// Returns a message for the user when the arguments are not valid, when
/// the source has no URL, or when the report cannot be written. Then the
/// exit status is 2.
pub async fn run(cli: &Cli, args: &RedirectArgs<'_>) -> Result<bool, String> {
    let fail_on = fail_results(args.fail_on)?;
    if let Some(path) = &args.output {
        check_output_dir(path)?;
    }
    let normalizer = Normalizer::new().with_trailing_slash(if args.strict_trailing_slash {
        TrailingSlash::Keep
    } else {
        TrailingSlash::Ignore
    });
    let user = RegexSet::new(&cli.exclude)
        .map_err(|error| format!("The patterns of --exclude are not valid: {error}."))?;
    let source = Source::of(args.from);
    let old_urls =
        source::old_urls(&source, args.source_options, cli, args.host, &normalizer).await?;

    let target = args.target.unwrap_or(args.host);
    let requests = UrlMapper::new(args.host);
    let expected = UrlMapper::new(target).with_rules(args.rules.iter().cloned());
    // The check must follow a chain of the limit, and one more redirect.
    let max_steps = MAX_STEPS.max(args.max_redirects.saturating_add(1));
    // A header with credentials goes only to the requests on the origin of
    // --host. An other header goes to each step (f0008).
    // The Basic Auth of --host comes into the check, so an Authorization
    // header with it is an error, as in a crawl.
    let (_, basic) = webdiff::crawl::credentials::split(args.host.as_str());
    let access = crate::crawl::access(cli, basic)
        .map_err(|reason| format!("The redirect check cannot start: {reason}."))?;
    let options = Options {
        limit: args.max_redirects,
        max_steps,
        normalizer,
        origin_headers: access.private.clone(),
        timeout: Some(TIMEOUT),
    };

    // A URL that matches --exclude gets no request.
    let (skipped, old_urls): (Vec<Url>, Vec<Url>) = old_urls
        .into_iter()
        .partition(|old| user.is_match(requests.map(old).as_str()));

    // The check follows the redirects itself, so the client does not. The
    // guard of the crawl decides about each step. It trusts --host and
    // --target, which the user named.
    let builder = ClientBuilder::new()
        .danger_accept_invalid_certs(cli.accept_invalid_certs)
        .user_agent(crate::crawl::user_agent(cli))
        .default_headers(access.public)
        .timeout(TIMEOUT);
    let trusted_target = (target.origin() != args.host.origin()).then_some(target);
    let (builder, guard) = guard::apply(
        builder,
        args.host,
        trusted_target,
        max_steps,
        guard::proxy_hosts(),
        user,
        &cli.resolve,
    );
    let client = builder
        .redirect(Policy::none())
        .build()
        .map_err(|error| format!("The redirect check cannot start: {error}."))?;
    guard.learn().await;
    let allow = |next: &Url, chain: usize| {
        guard
            .check_redirect(next, chain)
            .map_err(|refusal| refusal.to_string())
    };

    let (client, options, allow) = (&client, &options, &allow);
    let checked: Vec<Checked> = futures_util::stream::iter(old_urls)
        .map(|old| {
            let request = with_credentials(requests.map(&old), args.host);
            let expected = expected.map(&old);
            async move {
                let chain = redirects::check(client, &request, &expected, options, allow).await;
                Checked { old, chain }
            }
        })
        .buffered(crate::crawl::concurrency(cli))
        .collect()
        .await;

    let failing: Vec<RedirectClass> = fail_on
        .iter()
        .copied()
        .filter(|class| {
            class
                .outcome()
                .is_some_and(|outcome| report::count(&checked, outcome) > 0)
        })
        .collect();
    let input = report::Input {
        source: source::describe(&source),
        skipped: skipped.len(),
        host: args.host,
        target,
        rules: args.rules.iter().map(ToString::to_string).collect(),
        max_redirects: args.max_redirects,
        strict_trailing_slash: args.strict_trailing_slash,
        fail_on: fail_on.iter().map(|class| class.name()).collect(),
        failed: !failing.is_empty(),
    };
    let rendered = match args.format {
        Format::Text => report::text(&input, &checked),
        Format::Json => report::json(&input, &checked),
    };
    write_result(args.output.as_ref(), &rendered)?;

    if !failing.is_empty() {
        let found: Vec<String> = failing
            .iter()
            .filter_map(|class| class.outcome())
            .map(|outcome| format!("{} {}", report::count(&checked, outcome), outcome.name()))
            .collect();
        let names: Vec<&str> = failing.iter().map(|class| class.name()).collect();
        eprintln!(
            "webdiff: the check found {}. The exit status is 1, because of --fail-on {}.",
            found.join(", "),
            names.join(",")
        );
    }
    Ok(!failing.is_empty())
}

/// `request` with the user name and the password of `host`. The mapper
/// removes them, but a staging host behind Basic Auth needs them. reqwest
/// sends them as Basic Auth.
fn with_credentials(mut request: Url, host: &Url) -> Url {
    if !host.username().is_empty() || host.password().is_some() {
        // The request has the host of `host`, so it can have credentials,
        // and these calls do not fail.
        let _ = request.set_username(host.username());
        let _ = request.set_password(host.password());
    }
    request
}

/// The results of `--fail-on`, each one time. `none` gives no result.
///
/// # Errors
///
/// Returns a message when `none` comes with an other result.
fn fail_results(classes: &[RedirectClass]) -> Result<Vec<RedirectClass>, String> {
    if classes.contains(&RedirectClass::None) {
        if classes.iter().any(|class| *class != RedirectClass::None) {
            return Err("Do not use --fail-on none with an other result.".to_owned());
        }
        return Ok(Vec::new());
    }
    let mut unique = Vec::new();
    for class in classes {
        if !unique.contains(class) {
            unique.push(*class);
        }
    }
    Ok(unique)
}

impl RedirectClass {
    /// The outcome of the class, or `None` for `none`.
    fn outcome(self) -> Option<Outcome> {
        match self {
            Self::Loop => Some(Outcome::Loop),
            Self::Broken => Some(Outcome::Broken),
            Self::ChainTooLong => Some(Outcome::ChainTooLong),
            Self::WrongTarget => Some(Outcome::WrongTarget),
            Self::NotPermanent => Some(Outcome::NotPermanent),
            Self::None => None,
        }
    }

    /// The name of the class in the output and in the JSON report.
    fn name(self) -> &'static str {
        self.outcome().map_or("none", Outcome::name)
    }
}
