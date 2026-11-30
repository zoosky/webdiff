//! The check of the links and the assets of the new site (f0011).
//!
//! The crawl of the new site reads the links and the assets of each page
//! ([`References`]). The check then gives one [`Problem`] for each URL with
//! a problem, with the pages where it occurs ([`Report::links`]):
//!
//! | Result | Meaning |
//! |--------|---------|
//! | `broken` | A URL on the new site with a 4xx or 5xx status, or no response |
//! | `to_old_host` | A URL on the host of the old site |
//! | `to_staging` | A URL on a staging host ([`Check::with_staging_hosts`](super::Check::with_staging_hosts)) |
//! | `mixed_content` | An `http://` asset on an `https://` page |
//! | `redirected` | A URL on the new site that goes through a redirect |
//!
//! The status of a link comes from the crawl. The crawl does not request the
//! assets, so the check sends one `HEAD` request for each asset on the new
//! site. It also requests a link in the scope of the crawl that the crawl
//! did not request, for example a PDF file. It sends no request that
//! `robots.txt` or `--exclude` disallow.
//!
//! By default, the check sends no request to an other host. With
//! [`Check::with_external_check`](super::Check::with_external_check), it
//! also requests the URLs on other hosts, slowly, and with no credentials.
//! Such a URL can only be `broken`. `redirected` is information only: it does not
//! count for [`FailClass::Links`](super::FailClass::Links).
//!
//! [`Report::links`]: super::Report::links

mod external;
mod fetch;
pub mod parse;
mod text;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use regex::RegexSet;
use url::Url;

pub(crate) use parse::LinkParser;
pub use parse::{Kind, Reference, References};
pub(super) use text::text;

use super::disallowed::Side;
use super::{Crawled, Notify, Site};
use crate::inventory::{CrawledPage, Normalizer};

/// The result of a URL with a problem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[non_exhaustive]
pub enum LinkResult {
    /// A URL on the new site with a 4xx or 5xx status, or no response. With
    /// the external check, also a URL on an other host.
    Broken,
    /// A URL on the host of the old site.
    ToOldHost,
    /// A URL on a staging host.
    ToStaging,
    /// An `http://` asset on an `https://` page. A browser blocks it, or
    /// warns.
    MixedContent,
    /// A URL on the new site that goes through a redirect. It is
    /// information only.
    Redirected,
}

impl LinkResult {
    /// The name of the result in the report.
    pub fn name(self) -> &'static str {
        match self {
            Self::Broken => "broken",
            Self::ToOldHost => "to_old_host",
            Self::ToStaging => "to_staging",
            Self::MixedContent => "mixed_content",
            Self::Redirected => "redirected",
        }
    }

    /// True when the result counts for `--fail-on links`: each result but
    /// [`Redirected`](Self::Redirected).
    pub fn counts(self) -> bool {
        self != Self::Redirected
    }
}

/// One URL with a problem.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// The result.
    pub result: LinkResult,
    /// The URL, with no fragment.
    pub url: Url,
    /// [`Kind::Asset`] when a page loads the URL as an asset, else
    /// [`Kind::Link`]. Each URL has one problem of each result.
    pub kind: Kind,
    /// The HTTP status of a `broken` URL, or `None` with no response.
    pub status: Option<u16>,
    /// The URL after the redirects, for a `redirected` URL and for a
    /// `broken` URL that redirects, or the reason of a request with no
    /// response. The check follows no redirect to an other origin, so the
    /// URL of a `redirected` result can be on an other host.
    pub detail: Option<String>,
    /// The pages of the new site where the URL occurs, sorted.
    pub pages: Vec<Url>,
}

/// The results of the check of the links and the assets.
#[derive(Clone, Debug, Default)]
pub struct Results {
    /// The URLs with a problem, by result, then by URL.
    pub problems: Vec<Problem>,
    /// The number of distinct URLs on the new site that the pages refer to.
    pub internal: usize,
    /// The number of requests of the check: the assets, and the links that
    /// the crawl did not request.
    pub requested: usize,
    /// The number of URLs with no status. On the new site, `robots.txt`, the
    /// scope of the crawl (`--exclude`, `--include`, and `--depth`), or its
    /// page limit stopped each request. On an other host, with the external
    /// check, the guard refused the URL.
    pub unchecked: usize,
    /// The number of requests to other hosts: 0 without the external check.
    pub external: usize,
}

impl Results {
    /// The number of problems that count for `--fail-on links`.
    pub fn count(&self) -> usize {
        self.problems
            .iter()
            .filter(|problem| problem.result.counts())
            .count()
    }
}

/// The inputs of [`check`].
pub(super) struct Input<'a> {
    /// The old site, for its host.
    pub old: &'a Crawled,
    /// The new site, its crawl, and the rules of its `robots.txt`.
    pub new: &'a Side<'a>,
    /// The site of the new crawl, with its options for the requests.
    pub site: &'a Site,
    /// The links and the assets of each page of the new site, by location.
    pub references: &'a HashMap<Url, References>,
    /// The staging hosts.
    pub staging_hosts: &'a [String],
    /// True to request also the URLs on other hosts.
    pub external: bool,
    /// The normalizer of the comparison.
    pub normalizer: &'a Normalizer,
}

/// The status of a URL on the new site.
enum Status {
    /// The final status, and the URL where the redirects stopped when a
    /// redirect changed it.
    Known(u16, Option<Url>),
    /// No response, with the reason.
    Failed(String),
}

/// One URL that the pages of the new site refer to.
#[derive(Default)]
struct Target {
    /// The pages where the URL is a link.
    links: BTreeSet<Url>,
    /// The pages where the URL is an asset.
    assets: BTreeSet<Url>,
}

impl Target {
    /// [`Kind::Asset`] when a page loads the URL as an asset.
    fn kind(&self) -> Kind {
        if self.assets.is_empty() {
            Kind::Link
        } else {
            Kind::Asset
        }
    }

    /// Each page where the URL occurs, sorted.
    fn pages(&self) -> Vec<Url> {
        self.links.union(&self.assets).cloned().collect()
    }
}

/// Checks the links and the assets of the new site. A request that the
/// client cannot send gives a notice, and the URL gets no status.
pub(super) async fn check(input: &Input<'_>, notify: &Notify) -> Results {
    let new = input.new.crawled;
    let origin = new.inventory.origin();
    let mut targets: BTreeMap<Url, Target> = BTreeMap::new();
    for (page, references) in input.references {
        if page.origin() != origin.origin() {
            continue;
        }
        for reference in &references.references {
            let target = targets.entry(reference.url.clone()).or_default();
            match reference.kind {
                Kind::Link => target.links.insert(page.clone()),
                Kind::Asset => target.assets.insert(page.clone()),
            };
        }
    }

    let mut results = Results::default();
    let mut problems = Vec::new();
    let hosts = Hosts::new(input);
    let problem = |result, url: &Url, target: &Target, status, detail, pages| Problem {
        result,
        url: url.clone(),
        kind: target.kind(),
        status,
        detail,
        pages,
    };
    for (url, target) in &targets {
        if hosts.is_old(url) {
            problems.push(problem(
                LinkResult::ToOldHost,
                url,
                target,
                None,
                None,
                target.pages(),
            ));
        }
        if hosts.is_staging(url) {
            problems.push(problem(
                LinkResult::ToStaging,
                url,
                target,
                None,
                None,
                target.pages(),
            ));
        }
        if url.scheme() == "http" {
            let secure: Vec<Url> = target
                .assets
                .iter()
                .filter(|page| page.scheme() == "https")
                .cloned()
                .collect();
            if !secure.is_empty() {
                problems.push(problem(
                    LinkResult::MixedContent,
                    url,
                    target,
                    None,
                    None,
                    secure,
                ));
            }
        }
    }

    // The status of each URL on the new site: from the crawl, or from a
    // request.
    let internal: Vec<(&Url, &Target)> = targets
        .iter()
        .filter(|(url, _)| url.origin() == origin.origin())
        .collect();
    results.internal = internal.len();
    let crawled = Crawl::new(new, input.normalizer);
    let scope = Scope::new(&input.site.options);
    let blocked: HashSet<String> = new
        .robots_disallowed
        .iter()
        .map(|url| input.normalizer.key(url))
        .collect();
    let mut statuses: HashMap<Url, Status> = HashMap::new();
    let mut requests: Vec<Url> = Vec::new();
    for (url, target) in &internal {
        if let Some(status) = crawled.status(url) {
            statuses.insert((*url).clone(), status);
            continue;
        }
        // The crawl requests no link outside its scope, so the check does
        // not either. The crawl requests no asset, so only `--exclude` and
        // `robots.txt` apply to an asset.
        let allowed = !blocked.contains(&input.normalizer.key(url))
            && !input.new.disallows(url)
            && !scope.exclude.is_match(url.as_str());
        let link = !target.links.is_empty() && new.limit_reached.is_none() && scope.includes(url);
        if allowed && (!target.assets.is_empty() || link) {
            requests.push((*url).clone());
        }
    }
    let fetched = fetch::statuses(requests, input.site, origin, notify).await;
    results.requested = fetched.len();
    statuses.extend(fetched);

    for (url, target) in &internal {
        let (result, status, detail) = match statuses.get(*url) {
            Some(Status::Known(status @ 400..=599, redirect)) => (
                LinkResult::Broken,
                Some(*status),
                redirect.as_ref().map(ToString::to_string),
            ),
            Some(Status::Known(_, Some(redirect))) => {
                (LinkResult::Redirected, None, Some(redirect.to_string()))
            }
            Some(Status::Failed(reason)) => (LinkResult::Broken, None, Some(reason.clone())),
            Some(Status::Known(_, None)) => continue,
            // `robots.txt`, the scope, the limit, or a client that cannot
            // be built stopped the request.
            None => {
                results.unchecked += 1;
                continue;
            }
        };
        problems.push(problem(result, url, target, status, detail, target.pages()));
    }
    if input.external {
        let others: Vec<(&Url, &Target)> = targets
            .iter()
            .filter(|(url, _)| url.origin() != origin.origin())
            .collect();
        let mut found: HashMap<Url, Status> = HashMap::new();
        let mut requests = Vec::new();
        for (url, _) in &others {
            // The crawl can have requested it, for example with `--tld`.
            match crawled.status(url) {
                Some(status) => {
                    found.insert((*url).clone(), status);
                }
                None => requests.push((*url).clone()),
            }
        }
        let fetched = external::statuses(requests, input.site, notify).await;
        results.external = fetched.len();
        found.extend(fetched);
        for (url, target) in &others {
            // A redirect on an other host is no result.
            let (status, detail) = match found.get(*url) {
                Some(Status::Known(status @ 400..=599, redirect)) => {
                    (Some(*status), redirect.as_ref().map(ToString::to_string))
                }
                Some(Status::Failed(reason)) => (None, Some(reason.clone())),
                Some(Status::Known(..)) => continue,
                None => {
                    results.unchecked += 1;
                    continue;
                }
            };
            problems.push(problem(
                LinkResult::Broken,
                url,
                target,
                status,
                detail,
                target.pages(),
            ));
        }
    }
    problems.sort_by(|a, b| (a.result, &a.url).cmp(&(b.result, &b.url)));
    results.problems = problems;
    results
}

/// The scope of the crawl of the new site: the patterns of `--exclude` and
/// `--include`, and the depth.
struct Scope {
    /// The patterns of the URLs that the crawl does not request.
    exclude: RegexSet,
    /// The patterns of the links that the crawl follows, or `None` for each
    /// link.
    include: Option<RegexSet>,
    /// The largest number of path segments, or `None` for no limit.
    depth: Option<usize>,
}

impl Scope {
    fn new(options: &crate::crawl::Options) -> Self {
        let set =
            |patterns: &[String]| RegexSet::new(patterns).unwrap_or_else(|_| RegexSet::empty());
        Self {
            exclude: set(&options.exclude),
            include: (!options.include.is_empty()).then(|| set(&options.include)),
            // The default of the crawler is 25, and 0 means no limit.
            depth: Some(options.depth.unwrap_or(25)).filter(|depth| *depth > 0),
        }
    }

    /// True when the crawl can follow a link to `url`: it matches
    /// `--include`, and it is in the depth.
    fn includes(&self, url: &Url) -> bool {
        let segments = url.path_segments().map_or(0, |segments| {
            segments.filter(|segment| !segment.is_empty()).count()
        });
        self.include
            .as_ref()
            .is_none_or(|include| include.is_match(url.as_str()))
            && self.depth.is_none_or(|depth| segments <= depth)
    }
}

/// The host and the port of the staging host `value`: a host, or a host and
/// a port, for example `staging.new.example:8443` or `[::1]:8080`. The port
/// comes from the text, so `:443` stays. With no port, each port matches.
///
/// # Errors
///
/// Returns the reason for a value with a scheme, a path, a query, a user,
/// or no host, or with a port that is not a number up to 65535.
pub(crate) fn staging_host(value: &str) -> Result<(String, Option<u16>), &'static str> {
    let value = value.trim();
    if value.contains("://") {
        return Err("give the host with no scheme, for example `staging.new.example`");
    }
    if value.contains(['/', '?', '#', '@']) || value.is_empty() {
        return Err("give only a host, or a host and a port");
    }
    let (host, port) = match value.rsplit_once(':') {
        // A colon in an IPv6 address is not a port.
        Some((host, port)) if !host.contains(':') || host.ends_with(']') => {
            let port = port
                .parse::<u16>()
                .map_err(|_| "the port must be a number from 0 to 65535")?;
            (host, Some(port))
        }
        _ => (value, None),
    };
    let url = Url::parse(&format!("http://{host}/"))
        .map_err(|_| "it is not a host name or an IP address")?;
    let host = url.host_str().ok_or("it has no host")?;
    Ok((host.to_ascii_lowercase(), port))
}

/// The hosts of the old site, of the new site, and of staging.
struct Hosts {
    /// The hosts of the start URL and the origin of the old site, when the
    /// new site has an other host.
    old: HashSet<String>,
    /// The staging hosts, with their port when the value has one, when the
    /// new site has an other host.
    staging: Vec<(String, Option<u16>)>,
}

impl Hosts {
    fn new(input: &Input<'_>) -> Self {
        let host = |url: &Url| url.host_str().map(str::to_ascii_lowercase);
        let new: HashSet<String> = [
            &input.new.crawled.start,
            input.new.crawled.inventory.origin(),
        ]
        .into_iter()
        .filter_map(host)
        .collect();
        let old = [&input.old.start, input.old.inventory.origin()]
            .into_iter()
            .filter_map(host)
            .filter(|old| !new.contains(old))
            .collect();
        // `Check::run` refused a value that is not valid.
        let staging = input
            .staging_hosts
            .iter()
            .filter_map(|value| staging_host(value).ok())
            .filter(|(host, _)| !new.contains(host))
            .collect();
        Self { old, staging }
    }

    /// True for a URL on the host of the old site.
    fn is_old(&self, url: &Url) -> bool {
        url.host_str()
            .is_some_and(|host| self.old.contains(&host.to_ascii_lowercase()))
    }

    /// True for a URL on a staging host. A port compares with the port of
    /// the URL, or with the default port of its scheme.
    fn is_staging(&self, url: &Url) -> bool {
        let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
            return false;
        };
        self.staging.iter().any(|(staging, port)| {
            *staging == host && port.is_none_or(|port| url.port_or_known_default() == Some(port))
        })
    }
}

/// The pages of the crawl of the new site, also those on other hosts, by
/// the requested URL and by the location. Each map has the normal form of
/// the URL, and the key of the normalizer, which can ignore a trailing
/// slash.
struct Crawl<'a> {
    requested: HashMap<String, &'a CrawledPage>,
    located: HashMap<String, &'a CrawledPage>,
    requested_key: HashMap<String, &'a CrawledPage>,
    located_key: HashMap<String, &'a CrawledPage>,
    normalizer: &'a Normalizer,
}

impl<'a> Crawl<'a> {
    fn new(new: &'a Crawled, normalizer: &'a Normalizer) -> Self {
        let mut crawl = Self {
            requested: HashMap::new(),
            located: HashMap::new(),
            requested_key: HashMap::new(),
            located_key: HashMap::new(),
            normalizer,
        };
        let pages = new
            .inventory
            .pages()
            .iter()
            .chain(new.inventory.other_hosts());
        for page in pages {
            let exact = |url: &Url| normalizer.normalize(url).to_string();
            crawl.requested.entry(exact(&page.url)).or_insert(page);
            crawl.located.entry(exact(page.location())).or_insert(page);
            crawl
                .requested_key
                .entry(normalizer.key(&page.url))
                .or_insert(page);
            crawl
                .located_key
                .entry(normalizer.key(page.location()))
                .or_insert(page);
        }
        crawl
    }

    /// The status of `url` in the crawl, or `None` when the crawl did not
    /// request it. The exact URL comes first: `/blog` and `/blog/` can have
    /// two statuses.
    fn status(&self, url: &Url) -> Option<Status> {
        let exact = self.normalizer.normalize(url).to_string();
        let key = self.normalizer.key(url);
        let requested = self
            .requested
            .get(&exact)
            .or_else(|| self.requested_key.get(&key));
        if let Some(page) = requested {
            let redirect = page
                .redirect
                .as_ref()
                .filter(|location| {
                    self.normalizer.normalize(location) != self.normalizer.normalize(&page.url)
                })
                .cloned();
            return Some(Status::Known(page.status, redirect));
        }
        self.located
            .get(&exact)
            .or_else(|| self.located_key.get(&key))
            .map(|page| Status::Known(page.status, None))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inventory::Inventory;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn crawled(start: &str) -> Crawled {
        Crawled {
            start: url(start),
            inventory: Inventory::new(&url(start), vec![CrawledPage::new(url(start), 200)]),
            limit: None,
            limit_reached: None,
            robots_disallowed: Vec::new(),
            metadata: HashMap::new(),
        }
    }

    fn hosts(old: &str, new: &str, staging: &[&str]) -> Hosts {
        let (old, new) = (crawled(old), crawled(new));
        let side = Side {
            crawled: &new,
            robots: None,
        };
        let site = Site::new(new.start.clone());
        let staging: Vec<String> = staging.iter().map(|host| (*host).to_owned()).collect();
        let references = HashMap::new();
        Hosts::new(&Input {
            old: &old,
            new: &side,
            site: &site,
            references: &references,
            staging_hosts: &staging,
            external: false,
            normalizer: &Normalizer::new(),
        })
    }

    #[test]
    fn the_old_host_and_the_staging_hosts_ignore_the_host_of_the_new_site() {
        let found = hosts(
            "https://www.old.example/",
            "https://staging.new.example/",
            &["staging.new.example", "Preview.New.Example:8443"],
        );
        assert!(found.is_old(&url("http://WWW.old.example:8080/a")));
        assert!(!found.is_old(&url("https://staging.new.example/a")));
        // The new site is a staging host itself, so its links do not count.
        assert!(!found.is_staging(&url("https://staging.new.example/a")));
        assert!(found.is_staging(&url("https://preview.new.example:8443/a")));
        assert!(!found.is_staging(&url("https://preview.new.example/a")));

        // A migration on one host has no old host.
        let same = hosts("https://www.example.com/", "https://www.example.com/", &[]);
        assert!(!same.is_old(&url("https://www.example.com/a")));
    }

    #[test]
    fn the_scope_follows_the_include_patterns_and_the_depth_of_the_crawl() {
        let options = crate::crawl::Options {
            include: vec!["/blog/".to_owned()],
            depth: Some(2),
            exclude: vec!["/cart".to_owned()],
            ..crate::crawl::Options::default()
        };
        let scope = Scope::new(&options);
        assert!(scope.includes(&url("https://a.example/blog/post.html")));
        assert!(!scope.includes(&url("https://a.example/shop/item.html")));
        assert!(!scope.includes(&url("https://a.example/blog/2024/post.html")));
        assert!(scope.exclude.is_match("https://a.example/cart"));
        // The default depth of the crawler is 25, and 0 means no limit.
        let deep = format!("https://a.example/{}x.html", "d/".repeat(30));
        assert!(!Scope::new(&crate::crawl::Options::default()).includes(&url(&deep)));
        let unlimited = crate::crawl::Options {
            depth: Some(0),
            ..crate::crawl::Options::default()
        };
        assert!(Scope::new(&unlimited).includes(&url(&deep)));
    }

    #[test]
    fn a_staging_host_keeps_the_port_of_its_text() {
        assert_eq!(
            staging_host(" Staging.New.Example:443 "),
            Ok(("staging.new.example".to_owned(), Some(443)))
        );
        assert_eq!(
            staging_host("[::1]:8080"),
            Ok(("[::1]".to_owned(), Some(8080)))
        );
        assert_eq!(staging_host("[::1]"), Ok(("[::1]".to_owned(), None)));
        for value in [
            "https://staging.example",
            "staging.example/a",
            "a@b",
            "",
            "x:99999",
        ] {
            assert!(staging_host(value).is_err(), "{value}");
        }
        // :443 matches an https URL with no port, and :80 an http URL only.
        let found = hosts(
            "https://www.old.example/",
            "https://www.new.example/",
            &["staging.example:443", "preview.example:80"],
        );
        assert!(found.is_staging(&url("https://staging.example/a")));
        assert!(!found.is_staging(&url("http://staging.example/a")));
        assert!(found.is_staging(&url("http://preview.example/a")));
        assert!(!found.is_staging(&url("http://preview.example:8443/a")));
    }

    #[test]
    fn the_status_of_the_exact_url_comes_first() {
        let start = url("https://www.example.com/");
        let mut new = crawled("https://www.example.com/");
        new.inventory = Inventory::new(
            &start,
            vec![
                CrawledPage::new(start.clone(), 200),
                CrawledPage::new(url("https://www.example.com/blog/"), 200),
                CrawledPage::new(url("https://www.example.com/blog"), 404),
            ],
        );
        let normalizer = Normalizer::new();
        let crawl = Crawl::new(&new, &normalizer);
        let status = |text: &str| match crawl.status(&url(text)) {
            Some(Status::Known(status, _)) => Some(status),
            _ => None,
        };
        assert_eq!(status("https://www.example.com/blog"), Some(404));
        assert_eq!(status("https://www.example.com/blog/"), Some(200));
        assert_eq!(status("https://www.example.com/other"), None);
    }

    #[test]
    fn only_a_redirect_does_not_count_for_fail_on() {
        let counted: Vec<&str> = [
            LinkResult::Broken,
            LinkResult::ToOldHost,
            LinkResult::ToStaging,
            LinkResult::MixedContent,
            LinkResult::Redirected,
        ]
        .into_iter()
        .filter(|result| result.counts())
        .map(LinkResult::name)
        .collect();
        assert_eq!(
            counted,
            ["broken", "to_old_host", "to_staging", "mixed_content"]
        );
    }
}
