//! The resume of a crawl that ended too early (b0020).
//!
//! `spider` 2.54.2 ends a crawl when it has no new link and no running task,
//! also when links of the current batch still wait for a permit
//! (spider-rs/spider#460). With a concurrency limit of 1, the first page that
//! adds no new link ends the crawl, and the other links of the batch are
//! lost.
//!
//! So the crawl collects the links of each page ([`Found::add`]), and after
//! each run of `spider`, [`resume`] gives the links that the crawl did not
//! request to an other run. Each link passes the checks of `spider` again:
//! `robots.txt`, the patterns of `exclude` and of the guard, `include`, the
//! depth, and the limit. A run that requests no new URL ends the resume.
//!
//! The links have the form that `spider` stores, so a link that the crawl
//! requested is not requested again. The rules of `spider` 2.54.2:
//!
//! - It resolves the `href` of a link with `convert_abs_path`, against the
//!   URL where the page is (after a redirect), or against the `<base>`
//!   element of the page. A page with a `<base>` element gives no links here,
//!   so no rule can differ.
//! - It keeps only `http` and `https` links on a host of the crawl (see
//!   [`in_scope`]), and it gives each link the scheme of the crawl.

use std::sync::{Arc, Mutex, PoisonError};

use spider::CaseInsensitiveString;
use spider::hashbrown::HashSet;
use spider::page::Page;
use spider::website::Website;
use url::Url;

/// The absolute links of the crawled pages, before the scope check.
#[derive(Clone, Default)]
pub(super) struct Found(Arc<Mutex<HashSet<String>>>);

impl Found {
    /// Adds the links of `page`. `spider` keeps the `href` of each link in
    /// `page_links` (see `Website::with_return_page_links`).
    pub(super) fn add(&self, page: &Page) {
        let Some(hrefs) = page.page_links.as_deref() else {
            return;
        };
        let Ok(base) = Url::parse(page.get_url_final()) else {
            return;
        };
        if has_base_element(&page.get_html_cow()) {
            return;
        }
        let links: Vec<String> = hrefs
            .iter()
            .map(|href| spider::utils::abs::convert_abs_path(&base, href.inner()))
            .filter(|url| matches!(url.scheme(), "http" | "https"))
            .map(String::from)
            .collect();
        self.extend(links);
    }

    /// Adds `links`, absolute URLs, for example the URLs of a sitemap.
    pub(super) fn extend(&self, links: impl IntoIterator<Item = String>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(links);
    }

    /// The links in the form that `spider` stores for the crawl of
    /// `website`: on a host of the crawl, with the scheme of the crawl.
    fn links(&self, website: &Website, tld: bool) -> HashSet<CaseInsensitiveString> {
        let selectors = spider::page::get_page_selectors(website.get_url().inner(), false, tld);
        let (Some(parent_host), Some(scheme)) = (selectors.1.first(), selectors.1.get(1)) else {
            return HashSet::new();
        };
        let found = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        found
            .iter()
            .filter_map(|link| Url::parse(link).ok())
            .filter(|url| in_scope(url, &selectors.0, parent_host))
            .map(|mut url| {
                if url.scheme() != scheme.as_str() {
                    // Both schemes are special, so this call does not fail.
                    let _ = url.set_scheme(scheme);
                }
                CaseInsensitiveString::from(String::from(url))
            })
            .collect()
    }
}

/// Gives the links of `found` that the crawl of `website` did not request
/// to new runs of `spider`, until a run requests no new URL. `crawled`
/// gives the number of crawled pages, for the limit.
///
/// The runs use the chained crawl of `spider` (`persist_links`), as the
/// second run of `from_sitemap` does. With a limit, all runs together
/// request no more pages than the limit.
pub(super) async fn resume(
    website: &mut Website,
    found: &Found,
    tld: bool,
    limit: Option<u32>,
    crawled: &(dyn Fn() -> usize + Sync),
) {
    loop {
        let visited = website.get_links();
        let links: HashSet<CaseInsensitiveString> = found
            .links(website, tld)
            .into_iter()
            .filter(|link| !visited.contains(link))
            .collect();
        if links.is_empty() {
            return;
        }
        if let Some(limit) = limit {
            let remaining = (limit as usize).saturating_sub(crawled());
            if remaining == 0 {
                return;
            }
            // The budget of `spider` counts the start URL of a run, and this
            // run has none, so it needs one more.
            website.with_limit(u32::try_from(remaining + 1).unwrap_or(u32::MAX));
        }
        website.set_extra_links(links);
        website.persist_links();
        website.crawl().await;
        // The links that `spider` refused again, for example by
        // `robots.txt`, give no new URL. Then no other run can give one.
        if website.get_links().len() == visited.len() {
            return;
        }
    }
}

/// True when `url` is on a host of the crawl, as `parent_host_match` of
/// `spider` 2.54.2 decides: the host of the crawl (`parent_host`, with the
/// port when the URL has one), or with `tld`, the same root domain
/// (`base_domain`, empty without `tld`).
fn in_scope(url: &Url, base_domain: &str, parent_host: &str) -> bool {
    let Some(host) = url.host_str() else {
        return false;
    };
    let matches = |name: &str| {
        if name == parent_host {
            return true;
        }
        if base_domain.is_empty() {
            return false;
        }
        let root = root_domain(name);
        root_domain(parent_host) == root || root_domain(base_domain) == root
    };
    matches(host)
        || url
            .port()
            .is_some_and(|port| matches(&format!("{host}:{port}")))
}

/// The root domain of `domain`, as `extract_root_domain` of `spider` 2.54.2
/// gives it: the last two labels, or the first label of a domain with two
/// labels. `sub.example.com` gives `example.com`, and `example.com` gives
/// `example`.
fn root_domain(domain: &str) -> &str {
    match domain.rfind('.') {
        Some(last) => match domain[..last].rfind('.') {
            Some(second) => &domain[second + 1..],
            None => &domain[..last],
        },
        None => domain,
    }
}

/// True when `html` has a `<base` element. The test does not parse the
/// HTML, so a `<base` in a comment or a script counts too. That only
/// removes links from the resume.
fn has_base_element(html: &str) -> bool {
    let bytes = html.as_bytes();
    bytes.windows(5).enumerate().any(|(index, window)| {
        window.eq_ignore_ascii_case(b"<base")
            && bytes
                .get(index + 5)
                .is_none_or(|next| next.is_ascii_whitespace() || *next == b'>' || *next == b'/')
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn the_root_domain_is_the_rule_of_spider() {
        assert_eq!(root_domain("www.example.com"), "example.com");
        assert_eq!(root_domain("example.com"), "example");
        assert_eq!(root_domain("www.example.co.uk"), "co.uk");
        assert_eq!(root_domain("localhost"), "localhost");
    }

    #[test]
    fn a_link_is_in_scope_on_the_host_of_the_crawl() {
        // Without `tld`, the base domain is empty.
        assert!(in_scope(
            &url("https://www.example.com/a"),
            "",
            "www.example.com"
        ));
        assert!(!in_scope(
            &url("https://shop.example.com/a"),
            "",
            "www.example.com"
        ));
        // spider compares the host with the port of the crawl.
        assert!(in_scope(
            &url("http://127.0.0.1:8080/a"),
            "",
            "127.0.0.1:8080"
        ));
        assert!(!in_scope(
            &url("http://127.0.0.1:9090/a"),
            "",
            "127.0.0.1:8080"
        ));
        // With `tld`, the root domain counts.
        assert!(in_scope(
            &url("https://shop.example.com/a"),
            "example.com",
            "www.example.com"
        ));
        assert!(!in_scope(
            &url("https://www.other.example/a"),
            "example.com",
            "www.example.com"
        ));
    }

    #[test]
    fn a_base_element_is_found_in_each_case() {
        assert!(has_base_element(r#"<head><BASE href="/x/"></head>"#));
        assert!(has_base_element("<base>"));
        assert!(!has_base_element("<basefont><a href=/a>a</a>"));
        assert!(!has_base_element("<p>no base</p>"));
    }
}
