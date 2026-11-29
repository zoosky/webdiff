//! The options of a crawl ([`Options`]), with the HTTP headers ([`Header`])
//! and the address overrides ([`Resolve`]) of a staging site (f0008).

use std::fmt;
use std::net::IpAddr;

use reqwest::header::{AUTHORIZATION, COOKIE, HeaderName, HeaderValue, PROXY_AUTHORIZATION};

/// The `User-Agent` header of a crawl with no [`Options::user_agent`]:
/// `webdiff/<version>`.
pub const USER_AGENT: &str = concat!("webdiff/", env!("CARGO_PKG_VERSION"));

/// The maximum number of requests that the crawl of one site sends at the
/// same time, by default.
///
/// Without a limit, the crawl opened a new TCP connection for almost each
/// request (b0013). With a limit of N, it opens about N connections. A fixed
/// limit also gives the same load on each machine, which is polite to the
/// site.
///
/// `cli/tests/large_site.rs` uses this value.
pub const CONCURRENCY: usize = 16;

/// The smallest [`Options::concurrency`] of a crawl. With a limit of 1,
/// `spider` 2.54.2 can end a crawl before it requests each page: when the
/// one running page adds no new link, the other links of its batch are lost
/// (b0020, spider-rs/spider#460).
pub const MIN_CONCURRENCY: usize = 2;

/// The options of the crawl of one site. Its `Debug` form shows no value of
/// a header or a cookie.
///
/// `Options::default()` crawls each page of the site that a link reaches,
/// with [`CONCURRENCY`] requests at the same time, and with respect for
/// `robots.txt`.
///
/// # Example
///
/// ```
/// use webdiff::crawl::Options;
///
/// let options = Options {
///     limit: Some(500),
///     exclude: vec!["/search".to_owned()],
///     ..Options::default()
/// };
/// assert!(options.respect_robots);
/// ```
#[derive(Clone)]
pub struct Options {
    /// The largest number of pages, or `None` for no limit. It must be 1 or
    /// more.
    pub limit: Option<u32>,
    /// The largest number of path segments of a URL that the crawl
    /// requests, except the start URL. `Some(2)` crawls `/blog/post.html`,
    /// but not `/blog/2024/post.html`. `Some(0)` means no limit, and `None`
    /// uses the default of the crawler, 25.
    pub depth: Option<usize>,
    /// The wait between two requests, in milliseconds. A `Crawl-delay` of
    /// `robots.txt` can make it longer.
    pub delay: Option<u64>,
    /// The maximum number of requests at the same time. It must be
    /// [`MIN_CONCURRENCY`] or more.
    pub concurrency: usize,
    /// The `User-Agent` header of each request. The default is
    /// [`USER_AGENT`].
    pub user_agent: String,
    /// True to crawl also the other hosts of the root domain of the start
    /// host: its last two labels. For `www.example.com`, this is each host
    /// that ends in `.example.com`. For `example.com`, it is `example` with
    /// each top-level domain, for example `example.de`. For
    /// `www.example.co.uk`, it is each host that ends in `.co.uk`, also the
    /// hosts of other owners.
    pub tld: bool,
    /// Regular expressions: when the list is not empty, the crawl follows
    /// only the links that match one. The start URL always passes.
    pub include: Vec<String>,
    /// Regular expressions of the URLs that the crawl does not request. A
    /// redirect to such a URL is refused too.
    pub exclude: Vec<String>,
    /// True to obey `robots.txt` (the default). Disable it only for a site
    /// that you operate.
    pub respect_robots: bool,
    /// True to request also the URLs of `/sitemap.xml` that no link reaches.
    pub from_sitemap: bool,
    /// True to accept a TLS certificate that is not valid, for example the
    /// self-signed certificate of a staging site.
    pub accept_invalid_certs: bool,
    /// The headers of each request. A [`Header::is_credential`] header goes
    /// only to the origin of the start URL. A header name must come one time.
    /// The headers that the options or HTTP set are not permitted: `Host`,
    /// `User-Agent`, `Content-Length`, `Transfer-Encoding`, and
    /// `Connection`.
    pub headers: Vec<Header>,
    /// The cookies of each request, each in the form `name=value`. They go
    /// as one `Cookie` header, only to the origin of the start URL.
    pub cookies: Vec<String>,
    /// The addresses that replace the DNS answers of their hosts. The guard
    /// checks them as DNS answers.
    pub resolve: Vec<Resolve>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            limit: None,
            depth: None,
            delay: None,
            concurrency: CONCURRENCY,
            user_agent: USER_AGENT.to_owned(),
            tld: false,
            include: Vec::new(),
            exclude: Vec::new(),
            respect_robots: true,
            from_sitemap: false,
            accept_invalid_certs: false,
            headers: Vec::new(),
            cookies: Vec::new(),
            resolve: Vec::new(),
        }
    }
}

impl fmt::Debug for Options {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The cookies are secrets: only their number shows.
        f.debug_struct("Options")
            .field("limit", &self.limit)
            .field("depth", &self.depth)
            .field("delay", &self.delay)
            .field("concurrency", &self.concurrency)
            .field("user_agent", &self.user_agent)
            .field("tld", &self.tld)
            .field("include", &self.include)
            .field("exclude", &self.exclude)
            .field("respect_robots", &self.respect_robots)
            .field("from_sitemap", &self.from_sitemap)
            .field("accept_invalid_certs", &self.accept_invalid_certs)
            .field("headers", &self.headers)
            .field("cookies", &format_args!("[{} hidden]", self.cookies.len()))
            .field("resolve", &self.resolve)
            .finish()
    }
}

/// An HTTP header for each request of a crawl. The crawl makes its value
/// sensitive ([`HeaderValue::set_sensitive`]), so no log shows it. Its
/// `Debug` form shows no value.
#[derive(Clone, PartialEq, Eq)]
pub struct Header {
    /// The name, in lower case.
    pub name: HeaderName,
    /// The value.
    pub value: HeaderValue,
}

impl fmt::Debug for Header {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Header")
            .field("name", &self.name)
            .field("value", &"***")
            .finish()
    }
}

impl Header {
    /// True for a header that carries credentials: `Authorization`,
    /// `Cookie`, or `Proxy-Authorization`. reqwest removes these on a
    /// redirect to an other origin. A crawl with one of them stays on the
    /// origin of its start URL, as a crawl with Basic Auth does (b0021).
    /// The user decided on 2026-11-29 that an other header goes to each host
    /// of the crawl.
    pub fn is_credential(&self) -> bool {
        self.name == AUTHORIZATION || self.name == COOKIE || self.name == PROXY_AUTHORIZATION
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_debug_form_shows_no_secret() {
        let options = Options {
            headers: vec![Header {
                name: AUTHORIZATION,
                value: HeaderValue::from_static("Bearer token-1"),
            }],
            cookies: vec!["session=cookie-1".to_owned()],
            ..Options::default()
        };

        let text = format!("{options:?}");

        assert!(text.contains("authorization"), "{text}");
        assert!(
            !text.contains("token-1") && !text.contains("cookie-1"),
            "{text}"
        );
    }
}

/// The addresses that replace the DNS answer of a host, as `--resolve` of
/// curl gives them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolve {
    /// The host name, in lower case, in its ASCII form.
    pub host: String,
    /// The port of the entry. The `reqwest` override of a DNS answer has no
    /// port, so the addresses apply to each port of the host. The user
    /// decided this on 2026-11-29.
    pub port: u16,
    /// The addresses, in their order.
    pub addresses: Vec<IpAddr>,
}
