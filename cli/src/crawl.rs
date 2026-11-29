//! The crawl of the CLI: the options of the command line for the crawl of
//! the library ([`webdiff::crawl`]), and the messages of a crawl for the
//! user.
//!
//! The library names the fields of [`Options`] in its messages. The messages
//! here name the options of the command line, which the user knows. A key of
//! the project file has the same name as its option.

use webdiff::crawl::credentials::{Access, AccessError};
use webdiff::crawl::{CONCURRENCY, Crawl, Crawler, NotStarted, Notice, Options, USER_AGENT};
use webdiff::reqwest::header::HeaderValue;
use webdiff::site;
pub use webdiff::utils::{shown, shown_text};

use crate::options::Cli;

/// The crawl options of `cli`.
pub fn options(cli: &Cli) -> Options {
    Options {
        limit: cli.limit,
        depth: cli.depth,
        delay: cli.delay,
        concurrency: concurrency(cli),
        user_agent: user_agent(cli).to_owned(),
        tld: cli.tld,
        include: cli.include.clone(),
        exclude: cli.exclude.clone(),
        respect_robots: !cli.ignore_robots,
        from_sitemap: cli.from_sitemap,
        accept_invalid_certs: cli.accept_invalid_certs,
        headers: cli.headers.clone(),
        cookies: cli.cookies.clone(),
        resolve: cli.resolve.clone(),
    }
}

/// The concurrency limit of each crawl and check: `--concurrency`, else
/// [`CONCURRENCY`].
pub fn concurrency(cli: &Cli) -> usize {
    cli.concurrency.map_or(CONCURRENCY, usize::from)
}

/// The `User-Agent` header of each request: `--user-agent`, else
/// `webdiff/<version>`.
pub fn user_agent(cli: &Cli) -> &str {
    cli.user_agent.as_deref().unwrap_or(USER_AGENT)
}

/// The headers of `--header` and `--cookie`, with `basic`, the Basic Auth
/// of a start URL (see [`webdiff::crawl::credentials::split`]).
///
/// # Errors
///
/// Returns the reason for the user when a header name comes two times, or
/// when the credentials come two times.
pub fn access(cli: &Cli, basic: Option<HeaderValue>) -> Result<Access, AccessError> {
    Access::new(&cli.headers, &cli.cookies, basic)
}

/// Builds the crawl of the site at `url` with the options of `cli`. Each
/// notice of the crawl goes to stderr at the time that it occurs.
///
/// # Errors
///
/// Returns a message for the user when the crawl cannot start.
pub fn prepare(url: &str, cli: &Cli) -> Result<Crawler, String> {
    Crawler::new(url, &options(cli))
        .map(|crawler| crawler.on_notice(print_notice))
        .map_err(|error| error_message(&error))
}

/// The message of `error` for the user, with the names of the options of
/// the command line for a crawl that cannot start.
pub fn error_message(error: &webdiff::Error) -> String {
    match error {
        webdiff::Error::NotStarted { url, reason } => {
            format!("The crawl of {url} cannot start: {}.", self::reason(reason))
        }
        webdiff::Error::NoPage { url, reason, hint } => format!(
            "The crawl of {url} found no page: {reason}. {}.",
            hint.unwrap_or(NO_PAGE_ADVICE)
        ),
        other => sentence(other),
    }
}

/// The advice for a crawl that found no page, when webdiff knows no cause.
const NO_PAGE_ADVICE: &str = "Make sure that the URL is correct and that the site is available";

/// Runs the crawl of `crawler`.
pub async fn crawl(crawler: Crawler) -> Crawl {
    crawler.run().await
}

/// The message for a crawl of `start` that found no page. A crawl that did
/// not start gives its reason, and no advice about the URL.
pub fn failure_message(crawl: &Crawl, start: &str) -> String {
    match &crawl.not_started {
        Some(reason) => format!(
            "The crawl of {start} cannot start: {}.",
            self::reason(reason)
        ),
        None => format!(
            "The crawl of {start} found no page: {}. {}.",
            crawl.failure_reason(),
            crawl.hint.unwrap_or(NO_PAGE_ADVICE)
        ),
    }
}

/// The reason why a crawl cannot start, with the names of the options of
/// the command line.
fn reason(reason: &NotStarted) -> String {
    match reason {
        NotStarted::Concurrency { min } => format!(
            "--concurrency must be {min} or more for a crawl. With less, a crawl loses pages (b0020)"
        ),
        NotStarted::CredentialsWithTld => "credentials do not permit --tld or `crawl.tld` of the project file. The crawl would send them to the other top-level domains. Credentials are a user name or a password in the URL, a cookie, or an Authorization header".to_owned(),
        NotStarted::Exclude(error) => format!("the patterns of --exclude are not valid: {error}"),
        NotStarted::StartExcluded { pattern } => {
            format!("its start URL matches the pattern `{pattern}` of --exclude")
        }
        NotStarted::Include(error) => format!("the patterns of --include are not valid: {error}"),
        NotStarted::RobotsDisallow { .. } => {
            format!("{reason}. Use --ignore-robots for a site that you operate")
        }
        other => other.to_string(),
    }
}

/// Writes `notice` to stderr, with advice that names the options of the
/// command line.
fn print_notice(notice: &Notice) {
    match notice {
        Notice::CrawlDelay { .. } | Notice::RobotsBlocked { .. } => {
            eprintln!("webdiff: {notice}. Use --ignore-robots for a site that you operate.");
        }
        Notice::SitemapUnreadable { reason } => {
            eprintln!(
                "webdiff: {} The crawl uses no URL of the sitemap.",
                sentence(reason)
            );
        }
        other => eprintln!("webdiff: {other}."),
    }
}

/// Writes a notice of a site comparison to stderr.
pub fn print_site_notice(notice: &site::Notice) {
    match notice {
        site::Notice::Crawl(notice) => print_notice(notice),
        site::Notice::RobotsUnreadable { reason } => eprintln!(
            "webdiff: {} The comparison of the robots.txt files has no effect.",
            sentence(reason)
        ),
        site::Notice::SitemapUnreadable { reason } => eprintln!(
            "webdiff: {} The comparison of the sitemaps has no effect.",
            sentence(reason)
        ),
        other => eprintln!("webdiff: {other}."),
    }
}

/// The message of `error` as a sentence: with a capital letter at the start
/// and a full stop at the end. The library gives its messages in lower case
/// with no full stop, as the errors of Rust do.
pub fn sentence(error: &impl std::fmt::Display) -> String {
    let text = error.to_string();
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => format!("{}{}.", first.to_uppercase(), chars.as_str()),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentence_starts_with_a_capital_letter_and_ends_with_a_full_stop() {
        let error = webdiff::Error::Sitemap {
            url: "https://a.example/sitemap.xml".to_owned(),
            reason: "HTTP 500".to_owned(),
        };

        assert_eq!(
            sentence(&error),
            "The sitemap https://a.example/sitemap.xml cannot be read: HTTP 500."
        );
    }

    #[test]
    fn a_reason_names_the_option_of_the_command_line() {
        assert_eq!(
            reason(&NotStarted::StartExcluded {
                pattern: "/a".to_owned()
            }),
            "its start URL matches the pattern `/a` of --exclude"
        );
        assert!(
            reason(&NotStarted::RobotsDisallow {
                user_agent: "webdiff".to_owned()
            })
            .ends_with(". Use --ignore-robots for a site that you operate")
        );
    }
}
