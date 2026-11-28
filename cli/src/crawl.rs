//! The crawl of one site with `spider`, as a list of crawled pages.

use std::sync::{Arc, Mutex, PoisonError};

use spider::page::Page;
use spider::website::Website;
use webdiff::inventory::CrawledPage;
use webdiff::url::Url;

use crate::options::Cli;

/// The maximum number of requests that the crawl of one site sends at the
/// same time.
///
/// Without a limit, the crawl opened a new TCP connection for almost each
/// request (b0013). With a limit of N, it opens about N connections. A fixed
/// limit also gives the same load on each machine, which is polite to the
/// site.
///
/// `cli/tests/large_site.rs` has a copy of this value. Change both.
pub const CONCURRENCY: usize = 16;

/// The result of one crawl.
#[derive(Debug, Default)]
pub struct Crawl {
    /// One entry for each URL that the crawl requested.
    pub pages: Vec<CrawledPage>,
    /// The first request error of the crawl, for example "connection
    /// refused".
    pub first_error: Option<String>,
}

impl Crawl {
    /// True when the crawl found a page with a 2xx status.
    pub fn found_a_page(&self) -> bool {
        self.pages.iter().any(CrawledPage::is_success)
    }

    /// The reason why the crawl found no page: the first request error, or
    /// the status of the start URL.
    pub fn failure_reason(&self) -> String {
        match (&self.first_error, self.pages.first()) {
            (Some(error), _) => error.clone(),
            (None, Some(page)) => format!("the start URL gave HTTP {}", page.status),
            (None, None) => "the crawl sent no request".to_owned(),
        }
    }
}

/// The message for a crawl of `start` that found no page, with `reason`
/// from [`Crawl::failure_reason`].
pub fn no_page_message(start: &str, reason: &str) -> String {
    format!(
        "The crawl of {start} found no page: {reason}. Make sure that the URL is correct and that the site is available."
    )
}

/// `text` for a message or for the output, with `***` in place of a
/// password when `text` is a URL.
pub fn shown_text(text: &str) -> String {
    Url::parse(text).map_or_else(|_| text.to_owned(), |url| shown(&url))
}

/// `url` for a message or for the output, with `***` in place of a
/// password. A CI log must not show the credentials of a staging site.
pub fn shown(url: &Url) -> String {
    let mut url = url.clone();
    if url.password().is_some() {
        // This call fails only for a URL that cannot have credentials.
        let _ = url.set_password(Some("***"));
    }
    url.into()
}

/// Builds the crawl of the site at `url` with the global crawl options.
///
/// # Errors
///
/// Returns a message for the user when `spider` cannot parse `url`. This is
/// the only reason why `Website::build` fails, and its error value is the
/// `Website` itself, with no detail.
pub fn website(url: &str, cli: &Cli) -> Result<Website, String> {
    let mut website = Website::new(url);

    website.with_tld(cli.tld);
    website.with_concurrency_limit(Some(CONCURRENCY));

    if let Some(delay) = cli.delay {
        website.with_delay(delay);
    }

    let mut website = website.build().map_err(|_| {
        format!(
            "The crawl of {} cannot start: spider cannot parse the URL.",
            shown_text(url)
        )
    })?;

    // The client of spider, with the redirect policy of webdiff (b0011).
    // `configure_headers` comes first, as in the setup of spider, so the
    // client has the same headers. The start URL is the URL that spider
    // parsed: spider adds `https://` to a URL with no scheme.
    let start = website
        .get_url_parsed()
        .as_deref()
        .cloned()
        .ok_or_else(|| {
            format!(
                "The crawl of {} cannot start: spider cannot parse the URL.",
                shown_text(url)
            )
        })?;
    website.configure_headers();
    let limit = website.configuration.redirect_limit;
    let client = website
        .configure_http_client_builder()
        .redirect(redirect_policy(&start, limit))
        .build()
        .map_err(|error| format!("The crawl of {} cannot start: {error}.", shown_text(url)))?;
    website.set_http_client(client);
    Ok(website)
}

/// The decision of the redirect policy for one redirect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Redirect {
    /// Follow the redirect.
    Follow,
    /// Refuse the redirect, with the reason.
    Refuse(&'static str),
}

/// Decides about a redirect to `target` in a crawl that started at `start`.
///
/// `chain` is the number of URLs that the redirect chain requested so far,
/// with the first URL. So it is 1 at the first redirect, as
/// `Attempt::previous` of reqwest gives it. With `limit` 7, the chain can
/// have 7 redirects.
///
/// The default policy of `spider` refuses each redirect to a loopback or
/// private address, also inside the host of the crawl (b0011). A staging
/// site on an internal address then loses each page behind a redirect. This
/// policy follows a redirect on the host and the port of the crawl (see
/// [`same_service`]), also when they are internal. It keeps the guard of
/// `spider` against a redirect to an other internal service, for example a
/// cloud metadata service, or an other port of the same host.
fn redirect_decision(start: &Url, target: &Url, chain: usize, limit: usize) -> Redirect {
    if chain > limit {
        return Redirect::Refuse("too many redirects");
    }
    if !matches!(target.scheme(), "http" | "https") {
        return Redirect::Refuse("a redirect to a scheme other than http and https");
    }
    if !same_service(start, target) && is_internal(target) {
        return Redirect::Refuse("a redirect to an other internal service");
    }
    Redirect::Follow
}

/// True when `target` is on the host and the port of `start`.
///
/// An other port of the same host is an other site: an old site and a new
/// site can run on one host, and an other port can be an other service, for
/// example the Docker API on port 2375. So a redirect from `http` to `https`
/// on an internal host (port 80 to port 443) leaves the site, too.
fn same_service(start: &Url, target: &Url) -> bool {
    start.host_str().is_some()
        && target.host_str() == start.host_str()
        && target.port_or_known_default() == start.port_or_known_default()
}

/// The redirect policy of the crawl that starts at `start`, with the decision
/// of [`redirect_decision`].
fn redirect_policy(start: &Url, limit: usize) -> spider::reqwest::redirect::Policy {
    let start = start.clone();
    spider::reqwest::redirect::Policy::custom(move |attempt| {
        match redirect_decision(&start, attempt.url(), attempt.previous().len(), limit) {
            Redirect::Follow => attempt.follow(),
            Redirect::Refuse(reason) => attempt.error(reason),
        }
    })
}

/// True when the host of `url` is an internal address: an address that is
/// not a public unicast address, `localhost`, or a cloud metadata host.
///
/// The check is wider than the redirect guard of `spider`. It also covers
/// the shared address space, the reserved and multicast ranges, and IPv4
/// addresses inside IPv6 (IPv4-mapped, IPv4-compatible, NAT64, and 6to4).
/// It looks only at the host of the URL: a host name that resolves to an
/// internal address passes (b0014).
fn is_internal(url: &Url) -> bool {
    use webdiff::url::Host;

    match url.host() {
        None => true,
        Some(Host::Ipv4(ip)) => internal_v4(ip),
        Some(Host::Ipv6(ip)) => internal_v6(ip),
        Some(Host::Domain(name)) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            // A single label (`metadata`, `intranet`) is a name of the local
            // network. `.internal` and `.local` are names of private networks,
            // for example `metadata.google.internal` and
            // `instance-data.ec2.internal`.
            !name.contains('.')
                || name.ends_with(".localhost")
                || name.ends_with(".internal")
                || name.ends_with(".local")
                || name == "metadata.goog"
        }
    }
}

/// True when `ip` is not a public unicast IPv4 address.
fn internal_v4(ip: std::net::Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        // 0.0.0.0/8, "this network".
        || a == 0
        // 100.64.0.0/10, the shared address space of carrier-grade NAT.
        || (a == 100 && (64..128).contains(&b))
        // 192.0.0.0/24, the IETF protocol assignments.
        || (a == 192 && b == 0 && c == 0)
        // 198.18.0.0/15, the benchmark networks.
        || (a == 198 && (b == 18 || b == 19))
        // 240.0.0.0/4, reserved.
        || a >= 240
}

/// True when `ip` is not a public unicast IPv6 address, or when it holds an
/// IPv4 address that is internal.
fn internal_v6(ip: std::net::Ipv6Addr) -> bool {
    let segments = ip.segments();
    let embedded_v4 = |high: u16, low: u16| {
        let [a, b] = high.to_be_bytes();
        let [c, d] = low.to_be_bytes();
        std::net::Ipv4Addr::new(a, b, c, d)
    };
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_unique_local()
        || ip.is_unicast_link_local()
        || ip.is_multicast()
        // fec0::/10, the deprecated site-local addresses.
        || (segments[0] & 0xffc0) == 0xfec0
        // ::ffff:a.b.c.d, IPv4-mapped.
        || ip.to_ipv4_mapped().is_some_and(internal_v4)
        // ::a.b.c.d, IPv4-compatible (deprecated).
        || (segments[..6] == [0; 6] && internal_v4(embedded_v4(segments[6], segments[7])))
        // 64:ff9b::/96, NAT64.
        || (segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0]
            && internal_v4(embedded_v4(segments[6], segments[7])))
        // 64:ff9b:1::/48, the local-use NAT64 prefix (RFC 8215).
        || (segments[..3] == [0x64, 0xff9b, 1]
            && internal_v4(embedded_v4(segments[6], segments[7])))
        // 2001:db8::/32, documentation.
        || segments[..2] == [0x2001, 0xdb8]
        // 100::/64, discard only.
        || segments[..4] == [0x100, 0, 0, 0]
        // 2002::/16, 6to4: the IPv4 address is in the bits 16 to 47.
        || (segments[0] == 0x2002 && internal_v4(embedded_v4(segments[1], segments[2])))
}

/// Crawls `website` and collects each page that the crawl requested.
///
/// The collector is a callback of `spider` that runs in the crawl task of
/// each page, before the crawl follows the links of the page. There is no
/// queue between the crawl and the collector, so no page can get lost, as
/// with the earlier page channel (b0012). Also, `spider` holds no page for a
/// subscriber.
pub async fn crawl(mut website: Website) -> Crawl {
    let collected = Arc::new(Mutex::new(Crawl::default()));
    let sink = Arc::clone(&collected);
    website.with_on_should_crawl_callback_closure(Some(move |page: &Page| {
        let mut crawl = sink.lock().unwrap_or_else(PoisonError::into_inner);
        if crawl.first_error.is_none() {
            crawl.first_error = page.error_status.as_ref().map(ToString::to_string);
        }
        crawl.pages.extend(crawled_page(page));
        // True: follow the links of the page.
        true
    }));

    website.crawl().await;

    // `website` holds the callback, and with it the other `Arc`.
    drop(website);
    let mut crawl = collected.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut *crawl)
}

/// The crawled page of a `spider` page, or `None` when its URL is not
/// valid.
fn crawled_page(page: &Page) -> Option<CrawledPage> {
    let url = Url::parse(page.get_url()).ok()?;
    let redirect = page
        .final_redirect_destination
        .as_deref()
        .and_then(|target| Url::parse(target).ok())
        .filter(|target| *target != url);
    let content_type = page
        .headers
        .as_ref()
        .and_then(|headers| headers.get("content-type"))
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    Some(CrawledPage {
        url,
        status: page.status_code.as_u16(),
        redirect,
        content_type,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    /// The decision for the first redirect of a chain.
    fn first(start: &str, target: &str) -> Redirect {
        redirect_decision(&url(start), &url(target), 1, 7)
    }

    #[test]
    fn a_redirect_on_the_host_and_port_of_the_crawl_is_followed_also_when_internal() {
        for (start, target) in [
            (
                "http://127.0.0.1:9102/",
                "http://127.0.0.1:9102/de/products/",
            ),
            ("https://10.0.0.5/", "https://10.0.0.5/start"),
            ("http://localhost:8080/", "http://localhost:8080/a"),
            (
                "https://www.new.example/",
                "https://www.new.example/about.html",
            ),
        ] {
            assert_eq!(first(start, target), Redirect::Follow, "{target}");
        }
    }

    #[test]
    fn an_other_port_of_the_same_internal_host_is_an_other_site() {
        for (start, target) in [
            (
                "http://10.0.0.5:8080/",
                "http://10.0.0.5:2375/containers/json",
            ),
            ("http://127.0.0.1:9101/", "http://127.0.0.1:9102/"),
            ("http://10.0.0.5/", "https://10.0.0.5/"),
        ] {
            assert!(
                matches!(first(start, target), Redirect::Refuse(_)),
                "{start} -> {target}"
            );
        }
    }

    #[test]
    fn a_redirect_to_an_internal_address_of_an_other_host_is_refused() {
        for target in [
            "http://169.254.169.254/latest/meta-data/",
            "http://192.168.1.10/",
            "http://localhost/",
            "http://app.localhost/",
            "http://metadata/computeMetadata/v1/",
            "http://instance-data/latest/meta-data/",
            "http://instance-data.ec2.internal/",
            "http://metadata.google.internal/",
            "http://printer.local/",
            "http://[::1]/",
            "http://[fd00::1]/",
            "http://0.0.0.0/",
            "http://100.64.0.1/",
            "http://100.127.255.254/",
            "http://192.0.0.8/",
            "http://198.18.0.1/",
            "http://198.19.255.1/",
            "http://240.0.0.1/",
            "http://224.0.0.251/",
            "http://192.0.2.10/",
            "http://[ff02::1]/",
            "http://[fec0::1]/",
            "http://[2001:db8::1]/",
            "http://[100::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::127.0.0.1]/",
            "http://[64:ff9b::a9fe:a9fe]/",
            "http://[64:ff9b:1::a9fe:a9fe]/",
            "http://[2002:a9fe:a9fe::1]/",
            "http://[2002:c0a8:0101::1]/",
        ] {
            assert!(
                matches!(
                    first("https://www.new.example/", target),
                    Redirect::Refuse(_)
                ),
                "{target}"
            );
        }
        // Also from one internal host to an other.
        assert!(matches!(
            first("http://127.0.0.1/", "http://localhost/"),
            Redirect::Refuse(_)
        ));
    }

    #[test]
    fn public_addresses_are_not_internal() {
        for target in [
            "http://8.8.8.8/",
            "http://100.63.255.255/",
            "http://100.128.0.1/",
            "http://198.20.0.1/",
            "http://192.0.1.1/",
            "http://www.new.example/",
            "http://[2001:4860:4860::8888]/",
            "http://[64:ff9b::808:808]/",
            "http://[2002:808:808::1]/",
        ] {
            assert!(!is_internal(&url(target)), "{target}");
        }
    }

    #[test]
    fn a_redirect_to_a_public_host_is_followed() {
        assert_eq!(
            first("https://new.example/", "https://www.new.example/"),
            Redirect::Follow
        );
        assert_eq!(
            first("http://127.0.0.1/", "https://www.new.example/"),
            Redirect::Follow
        );
        // An other port of a public host is public, too.
        assert_eq!(
            first("https://new.example/", "https://new.example:8443/"),
            Redirect::Follow
        );
    }

    #[test]
    fn the_limit_and_the_scheme_refuse_a_redirect() {
        let (start, target) = (url("http://a.example/"), url("http://a.example/x"));
        // The chain holds the first URL, so 8 URLs are 7 redirects.
        assert_eq!(redirect_decision(&start, &target, 7, 7), Redirect::Follow);
        assert_eq!(
            redirect_decision(&start, &target, 8, 7),
            Redirect::Refuse("too many redirects")
        );
        assert!(matches!(
            first("http://a.example/", "ftp://a.example/x"),
            Redirect::Refuse(_)
        ));
    }
}
