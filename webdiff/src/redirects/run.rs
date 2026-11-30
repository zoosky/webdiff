//! The redirect check of a list of old URLs (f0005): [`Check::run`] reads
//! the old URLs, sends the path of each one to the host, and follows each
//! redirect chain with [`check`](super::check). The guard of the crawl
//! decides about each step, so a chain cannot reach an internal service
//! (b0011, b0014).

use std::fmt;
use std::sync::Arc;

use futures_util::StreamExt;
use regex::RegexSet;
use reqwest::ClientBuilder;
use reqwest::redirect::Policy;
use url::Url;

use super::{Chain, Options, Outcome, Source, check, report, source};
use crate::Error;
use crate::crawl::credentials::{self, Access};
use crate::crawl::{self, NotStarted, Notice, guard};
use crate::inventory::{MapRule, Normalizer, TrailingSlash, UrlMapper};
use crate::utils::{DEFAULT_TIMEOUT, shown};

/// The number of redirects that a check follows at least (see
/// [`Options::max_steps`]).
const MAX_STEPS: usize = 10;

/// The options of a redirect check of a list of old URLs. Its `Debug` form
/// hides the passwords and the secrets.
#[derive(Clone)]
pub struct CheckOptions {
    /// The origin where each chain must end, or `None` for the host. It
    /// must be an `http` or `https` URL with a host.
    pub target: Option<Url>,
    /// The mapping rules of the old URLs to the target, in order.
    pub rules: Vec<MapRule>,
    /// The largest number of redirects of a chain that is `ok`. The default
    /// is 2.
    pub max_redirects: usize,
    /// The rule for a trailing slash: by default, `/blog/` and `/blog` are
    /// the same page.
    pub trailing_slash: TrailingSlash,
    /// The outcomes that make the check fail: an outcome with a chain is in
    /// [`Report::failing`]. An empty list never fails. [`Outcome::Ok`] does
    /// not count.
    pub fail_on: Vec<Outcome>,
    /// The options of the requests to the host and the target. The check
    /// uses these fields:
    ///
    /// - `headers` and `cookies`. A header with credentials goes only to the
    ///   origin of the host.
    /// - `exclude`, `resolve`, `user_agent`, and `accept_invalid_certs`.
    /// - `concurrency`: the number of checks at the same time.
    ///
    /// The other fields apply only to a crawl source on the origin of the
    /// host. For example, the checks have no `delay`.
    pub host_options: crawl::Options,
    /// The options of the source of the old URLs, when it is not on the
    /// origin of the host: the options of the old site.
    pub source_options: crawl::Options,
}

impl fmt::Debug for CheckOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CheckOptions")
            .field("target", &self.target.as_ref().map(shown))
            .field("rules", &self.rules)
            .field("max_redirects", &self.max_redirects)
            .field("trailing_slash", &self.trailing_slash)
            .field("fail_on", &self.fail_on)
            .field("host_options", &self.host_options)
            .field("source_options", &self.source_options)
            .finish()
    }
}

impl Default for CheckOptions {
    fn default() -> Self {
        Self {
            target: None,
            rules: Vec::new(),
            max_redirects: 2,
            trailing_slash: TrailingSlash::default(),
            fail_on: Vec::new(),
            host_options: crawl::Options::default(),
            source_options: crawl::Options::default(),
        }
    }
}

/// A callback of the notices of a redirect check (see [`Check::on_notice`]).
type Callback = Arc<dyn Fn(&Notice) + Send + Sync>;

/// The callback of the notices of a redirect check, or none.
#[derive(Clone, Default)]
pub(super) struct Notify(Option<Callback>);

impl Notify {
    /// Gives `notice` to the callback.
    pub(super) fn send(&self, notice: &Notice) {
        if let Some(callback) = &self.0 {
            callback(notice);
        }
    }
}

/// A redirect check of a list of old URLs that is ready to start.
///
/// # Example
///
/// ```no_run
/// use webdiff::redirects::{Check, CheckOptions, Source};
/// use webdiff::url::Url;
///
/// # async fn run() -> webdiff::Result<()> {
/// let old = Source::of("https://www.example.com/sitemap.xml");
/// let host = Url::parse("https://new.example.com/").unwrap();
/// let options = CheckOptions {
///     rules: vec!["/de/produkte/=/de/products/".parse()?],
///     ..CheckOptions::default()
/// };
/// let report = Check::new(old, host, options).run().await?;
/// print!("{}", report.text());
/// # Ok(())
/// # }
/// ```
pub struct Check {
    /// The source of the old URLs.
    from: Source,
    /// The origin that receives the path of each old URL.
    host: Url,
    /// The options.
    options: CheckOptions,
    /// The callback of the notices.
    notify: Notify,
}

impl Check {
    /// The check of the old URLs of `from` on `host`, with `options`. A user
    /// name and a password in `host` go with each request to its origin, as
    /// Basic Auth.
    pub fn new(from: Source, host: Url, options: CheckOptions) -> Self {
        Self {
            from,
            host,
            options,
            notify: Notify::default(),
        }
    }

    /// Gives each notice of a crawl of the source to `callback`, at the time
    /// that it occurs. See [`Notice`].
    pub fn on_notice(mut self, callback: impl Fn(&Notice) + Send + Sync + 'static) -> Self {
        self.notify = Notify(Some(Arc::new(callback)));
        self
    }

    /// Reads the old URLs, and checks the redirect chain of each one. The
    /// checks run at the same time, at most
    /// [`crawl::Options::concurrency`] of the host options, and the report
    /// keeps the order of the old URLs. An old URL whose request matches a
    /// pattern of `exclude` gets no request.
    ///
    /// # Errors
    ///
    /// - [`Error::NotHttp`]: the host or the target is not an `http` or
    ///   `https` URL with a host.
    /// - [`Error::RedirectsNotStarted`]: the headers or the patterns of
    ///   `exclude` are not valid. The check finds this before it reads the
    ///   source.
    /// - The error of the source when it cannot be read or has no URL, for
    ///   example [`Error::Sitemap`], [`Error::UrlLine`],
    ///   [`Error::Snapshot`], or [`Error::NoOldUrl`].
    pub async fn run(self) -> Result<Report, Error> {
        let Self {
            from,
            host,
            options,
            notify,
        } = self;
        let target = options.target.clone().unwrap_or_else(|| host.clone());
        for url in [&host, &target] {
            if !super::is_http(url) {
                return Err(Error::NotHttp { url: shown(url) });
            }
        }
        let normalizer = Normalizer::new().with_trailing_slash(options.trailing_slash);
        let user = RegexSet::new(&options.host_options.exclude)
            .map_err(|error| super::not_started(NotStarted::Exclude(error)))?;
        let requests = UrlMapper::new(&host);
        let expected = UrlMapper::new(&target).with_rules(options.rules.iter().cloned());
        // The check must follow a chain of the limit, and one more redirect.
        let max_steps = MAX_STEPS.max(options.max_redirects.saturating_add(1));
        // A header with credentials goes only to the requests on the origin
        // of the host. An other header goes to each step (f0008). The Basic
        // Auth of the host comes into the check, so an Authorization header
        // with it is an error, as in a crawl.
        let host_options = &options.host_options;
        let (_, basic) = credentials::split(host.as_str());
        let access = Access::new(&host_options.headers, &host_options.cookies, basic)
            .map_err(|error| super::not_started(error.into()))?;
        let origin_headers = access.private.clone();

        // The check follows the redirects itself, so the client does not.
        // The guard of the crawl decides about each step. It trusts the host
        // and the target, which the caller named.
        let builder = ClientBuilder::new()
            .danger_accept_invalid_certs(host_options.accept_invalid_certs)
            .user_agent(host_options.user_agent.as_str())
            .default_headers(access.public)
            .timeout(DEFAULT_TIMEOUT);
        let trusted_target = (target.origin() != host.origin()).then_some(&target);
        let (builder, guard) = guard::apply(
            builder,
            &host,
            trusted_target,
            max_steps,
            guard::proxy_hosts(),
            user.clone(),
            &host_options.resolve,
        );
        let client = builder
            .redirect(Policy::none())
            .build()
            .map_err(|error| super::not_started(NotStarted::Client(error)))?;

        // The source comes after each check of the options, because it can
        // be a crawl of the whole old site.
        let old_urls = source::old_urls(
            &from,
            &options.source_options,
            host_options,
            &host,
            &normalizer,
            &notify,
        )
        .await?;
        let chain_options = Options {
            limit: options.max_redirects,
            max_steps,
            normalizer,
            origin_headers,
            timeout: Some(DEFAULT_TIMEOUT),
        };
        let (skipped, old_urls): (Vec<Url>, Vec<Url>) = old_urls
            .into_iter()
            .partition(|old| user.is_match(requests.map(old).as_str()));
        guard.learn().await;
        let allow = |next: &Url, chain: usize| {
            guard
                .check_redirect(next, chain)
                .map_err(|refusal| refusal.to_string())
        };

        let (client, chain_options, allow) = (&client, &chain_options, &allow);
        let checked: Vec<Checked> = futures_util::stream::iter(old_urls)
            .map(|old| {
                let request = with_credentials(requests.map(&old), &host);
                let expected = expected.map(&old);
                async move {
                    let chain = check(client, &request, &expected, chain_options, allow).await;
                    Checked { old, chain }
                }
            })
            .buffered(host_options.concurrency.max(1))
            .collect()
            .await;

        let mut report = Report {
            source: from.describe(),
            skipped: skipped.len(),
            host,
            target,
            rules: options.rules,
            max_redirects: options.max_redirects,
            trailing_slash: options.trailing_slash,
            fail_on: Vec::new(),
            failing: Vec::new(),
            checked,
        };
        for outcome in options.fail_on {
            // A correct chain is no failure.
            if outcome != Outcome::Ok && !report.fail_on.contains(&outcome) {
                report.fail_on.push(outcome);
            }
        }
        report.failing = report
            .fail_on
            .iter()
            .copied()
            .filter(|outcome| report.count(*outcome) > 0)
            .collect();
        Ok(report)
    }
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

/// One checked old URL. Its chain holds the credentials of the host. The
/// `Debug` form hides the password.
#[derive(Clone)]
#[non_exhaustive]
pub struct Checked {
    /// The old URL.
    pub old: Url,
    /// Its checked chain.
    pub chain: Chain,
}

impl fmt::Debug for Checked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Checked")
            .field("old", &shown(&self.old))
            .field("chain", &self.chain)
            .finish()
    }
}

/// The results of a redirect check of a list of old URLs.
pub struct Report {
    /// The source of the old URLs, for a message.
    pub(super) source: String,
    /// The number of old URLs that match a pattern of `exclude`.
    pub(super) skipped: usize,
    /// The origin that received the requests.
    pub(super) host: Url,
    /// The origin where the chains must end.
    pub(super) target: Url,
    /// The mapping rules.
    pub(super) rules: Vec<MapRule>,
    /// The largest number of redirects of a chain that is `ok`.
    pub(super) max_redirects: usize,
    /// The rule for a trailing slash.
    pub(super) trailing_slash: TrailingSlash,
    /// The outcomes of [`CheckOptions::fail_on`], each one time.
    pub(super) fail_on: Vec<Outcome>,
    /// The outcomes of `fail_on` with a chain.
    pub(super) failing: Vec<Outcome>,
    /// The checked old URLs, in their order.
    pub(super) checked: Vec<Checked>,
}

impl fmt::Debug for Report {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Report")
            .field("source", &self.source)
            .field("host", &shown(&self.host))
            .field("target", &shown(&self.target))
            .field("urls", &self.checked.len())
            .field("skipped", &self.skipped)
            .field("failing", &self.failing)
            .finish_non_exhaustive()
    }
}

impl Report {
    /// The checked old URLs, in their order. The URLs of a chain on the
    /// origin of the host hold its credentials. Give them to the user with
    /// [`shown`](crate::utils::shown).
    pub fn checked(&self) -> &[Checked] {
        &self.checked
    }

    /// The number of old URLs that match a pattern of `exclude`, which got
    /// no request.
    pub fn skipped(&self) -> usize {
        self.skipped
    }

    /// The number of chains with `outcome`.
    pub fn count(&self, outcome: Outcome) -> usize {
        self.checked
            .iter()
            .filter(|item| item.chain.outcome == outcome)
            .count()
    }

    /// The outcomes of [`CheckOptions::fail_on`] that have a chain, in their
    /// order.
    pub fn failing(&self) -> &[Outcome] {
        &self.failing
    }

    /// True when an outcome of [`CheckOptions::fail_on`] has a chain.
    pub fn failed(&self) -> bool {
        !self.failing.is_empty()
    }

    /// The report as pretty JSON, with a final newline. `cli/README.md`
    /// describes the schema. Each URL hides its password.
    pub fn to_json(&self) -> String {
        report::json(self)
    }

    /// The text summary: a header line, each chain that is not `ok` with
    /// its steps (the first [`TEXT_LIST_LIMIT`](super::TEXT_LIST_LIMIT)),
    /// and the counts. Each URL hides its password.
    pub fn text(&self) -> String {
        report::text(self)
    }
}
