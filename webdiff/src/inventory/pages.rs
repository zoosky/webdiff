//! The crawled pages of one site.

use url::Url;

use super::Normalizer;

/// One URL that a crawl requested, and the response.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CrawledPage {
    /// The URL that the crawl requested.
    pub url: Url,
    /// The HTTP status code of the final response, after the redirects.
    pub status: u16,
    /// The final URL, when one or more redirects sent the request to a
    /// different URL.
    pub redirect: Option<Url>,
    /// The `Content-Type` header of the final response.
    pub content_type: Option<String>,
}

impl CrawledPage {
    /// A page with no redirect and no content type.
    pub fn new(url: Url, status: u16) -> Self {
        Self {
            url,
            status,
            redirect: None,
            content_type: None,
        }
    }

    /// Sets the final URL after the redirects.
    pub fn with_redirect(mut self, redirect: Url) -> Self {
        self.redirect = Some(redirect);
        self
    }

    /// Sets the content type.
    pub fn with_content_type(mut self, content_type: impl Into<String>) -> Self {
        self.content_type = Some(content_type.into());
        self
    }

    /// The URL where the page is: the final URL after the redirects.
    pub fn location(&self) -> &Url {
        self.redirect.as_ref().unwrap_or(&self.url)
    }

    /// True when the final status is 2xx. Only these responses are pages of
    /// the inventory.
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// The crawl of one site: the origin where the crawl landed, and the pages
/// on that origin.
///
/// # Example
///
/// ```
/// use webdiff::inventory::{CrawledPage, Inventory};
/// use webdiff::url::Url;
///
/// let url = |text: &str| Url::parse(text).unwrap();
/// let start = url("http://new.example/");
/// let pages = vec![
///     // The start URL redirects to https and www.
///     CrawledPage::new(start.clone(), 200).with_redirect(url("https://www.new.example/")),
///     CrawledPage::new(url("https://www.new.example/about.html"), 200),
///     // A link that redirects to another site.
///     CrawledPage::new(url("https://www.new.example/shop"), 200)
///         .with_redirect(url("https://shop.example/")),
/// ];
///
/// let inventory = Inventory::new(&start, pages);
/// assert_eq!(inventory.origin().as_str(), "https://www.new.example/");
/// assert_eq!(inventory.pages().len(), 2);
/// assert_eq!(inventory.other_hosts().len(), 1);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inventory {
    origin: Url,
    pages: Vec<CrawledPage>,
    other_hosts: Vec<CrawledPage>,
}

impl Inventory {
    /// Sorts the pages of the crawl that started at `start`.
    ///
    /// The origin of the site is the scheme, the host, and the port of the
    /// location of the start page. When the start URL redirects, for example
    /// from `http://new.example/` to `https://www.new.example/`, the crawl
    /// continues on the target, so the origin is `https://www.new.example/`.
    /// When `pages` has no entry for `start`, the origin is that of `start`.
    ///
    /// A page with a location on an other origin goes to
    /// [`other_hosts`](Self::other_hosts). Examples are a link that redirects
    /// to another site, and a host that the crawl adds for other top-level
    /// domains. [`compare`](super::compare) ignores these pages, because no
    /// mapping rule can tell where they belong.
    pub fn new(start: &Url, pages: Vec<CrawledPage>) -> Self {
        let normalizer = Normalizer::new();
        let start_key = normalizer.key(start);
        let landed = pages
            .iter()
            .find(|page| normalizer.key(&page.url) == start_key)
            .map_or(start, CrawledPage::location);
        let origin = origin_of(landed);
        let (pages, other_hosts) = pages
            .into_iter()
            .partition(|page| page.location().origin() == origin.origin());
        Self {
            origin,
            pages,
            other_hosts,
        }
    }

    /// The origin of the site, as a URL with the path `/`.
    pub fn origin(&self) -> &Url {
        &self.origin
    }

    /// The pages with a location on the origin of the site, in the order of
    /// the crawl. This list includes the responses with an error status.
    pub fn pages(&self) -> &[CrawledPage] {
        &self.pages
    }

    /// The pages with a location on an other origin.
    pub fn other_hosts(&self) -> &[CrawledPage] {
        &self.other_hosts
    }
}

/// The origin of `url` as a URL: no credentials, the path `/`, no query, and
/// no fragment.
fn origin_of(url: &Url) -> Url {
    let mut origin = url.clone();
    // These calls fail only for a URL that cannot have credentials.
    let _ = origin.set_username("");
    let _ = origin.set_password(None);
    origin.set_path("/");
    origin.set_query(None);
    origin.set_fragment(None);
    origin
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn the_origin_is_the_location_of_the_start_page() {
        let start = url("http://new.example/start");
        let pages = vec![
            CrawledPage::new(url("http://new.example/start"), 200)
                .with_redirect(url("https://www.new.example/home")),
            CrawledPage::new(url("https://www.new.example/about.html"), 200),
        ];

        let inventory = Inventory::new(&start, pages);

        assert_eq!(inventory.origin().as_str(), "https://www.new.example/");
        assert_eq!(inventory.pages().len(), 2);
        assert!(inventory.other_hosts().is_empty());
    }

    #[test]
    fn without_a_start_page_the_origin_is_that_of_the_start_url() {
        let start = url("https://user:secret@new.example:8443/a/b?x=1");
        let inventory = Inventory::new(&start, Vec::new());
        assert_eq!(inventory.origin().as_str(), "https://new.example:8443/");
    }

    #[test]
    fn pages_on_other_hosts_are_set_apart() {
        let start = url("http://old.example/");
        let pages = vec![
            CrawledPage::new(url("http://old.example/"), 200),
            CrawledPage::new(url("http://old.example/go/partner"), 200)
                .with_redirect(url("https://partner.example/landing")),
            CrawledPage::new(url("http://old.example.de/"), 200),
            CrawledPage::new(url("https://old.example/secure"), 200),
        ];

        let inventory = Inventory::new(&start, pages);

        assert_eq!(inventory.pages().len(), 1);
        let others: Vec<&str> = inventory
            .other_hosts()
            .iter()
            .map(|page| page.location().as_str())
            .collect();
        assert_eq!(
            others,
            [
                "https://partner.example/landing",
                "http://old.example.de/",
                "https://old.example/secure",
            ]
        );
    }
}
