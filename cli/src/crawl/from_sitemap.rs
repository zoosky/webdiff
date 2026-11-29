//! The second run of a crawl with `--from-sitemap` (f0008): the crawl also
//! requests the URLs of `/sitemap.xml` that no link reaches.

use spider::CaseInsensitiveString;
use spider::hashbrown::HashSet;
use spider::website::Website;
use webdiff::url::Url;

use super::shown;

/// The settings of `--from-sitemap` for one crawl.
pub struct Sitemap {
    /// The start URL, in the form that spider stores, with the credentials
    /// that the user gave.
    pub start: Url,
    /// The patterns of `--exclude`.
    pub exclude: regex::RegexSet,
    /// True for `--accept-invalid-certs`.
    pub accept_invalid_certs: bool,
    /// The `User-Agent` header.
    pub user_agent: String,
}

/// The second run of a crawl with `--from-sitemap`: `website` crawls the
/// URLs of the sitemap that the first run did not reach, and the links of
/// their pages. So the crawl finds the pages that no link reaches. `crawled`
/// is the number of pages of the first run.
///
/// The sitemap is `/sitemap.xml` of the origin where the start page landed,
/// so a start URL that redirects, for example from `http://` to
/// `https://www.`, gets the sitemap of the site that the first run crawled.
///
/// The run uses the chained crawl of `spider` (`persist_links`): it keeps
/// the visited URLs, and it does not request the start URL again. Each URL
/// passes the checks of `spider`, so `robots.txt`, `--exclude`, `--include`,
/// `--depth`, and the guard apply. With `--limit`, the two runs together
/// request no more pages than the limit.
///
/// A sitemap that cannot be read, or that lists no URL on the origin of the
/// crawl, gives a message on stderr. Then the crawl keeps the pages of the
/// first run.
pub async fn crawl(website: &mut Website, sitemap: &Sitemap, limit: Option<u32>, crawled: usize) {
    let remaining = limit.map(|limit| (limit as usize).saturating_sub(crawled));
    if remaining == Some(0) {
        return;
    }
    let base = landed(website.get_url_parsed().as_deref(), &sitemap.start);
    let Ok(location) = base.join("/sitemap.xml") else {
        return;
    };
    // The guard of the sitemap has the start URL of the user as its start, so
    // the landed origin gets no trust of its own.
    let urls = match crate::sitemap::urls(
        &location,
        &sitemap.start,
        sitemap.accept_invalid_certs,
        &sitemap.user_agent,
        &sitemap.exclude,
    )
    .await
    {
        Ok(urls) => urls,
        Err(message) => {
            eprintln!("webdiff: {message} The crawl uses no URL of the sitemap.");
            return;
        }
    };
    let listed = urls.len();
    let (links, other_origins) = links(urls, &base, &website.get_links());
    if listed > 0 && other_origins == listed {
        eprintln!(
            "webdiff: the sitemap {} lists no URL on {}, so the crawl uses none of its {listed} URLs.",
            shown(&location),
            base.origin().ascii_serialization()
        );
    }
    // With no extra links, `spider` would crawl the start URL again.
    if links.is_empty() {
        return;
    }
    if let Some(remaining) = remaining {
        // The budget of `spider` counts the start URL of a run, and this run
        // has none, so it needs one more.
        website.with_limit(u32::try_from(remaining + 1).unwrap_or(u32::MAX));
    }
    website.set_extra_links(links);
    website.persist_links();
    website.crawl().await;
}

/// The base of the sitemap: `landed`, the start URL of `spider` after the
/// first run, or `start` when spider has none. On the origin of `start`, it
/// gets the credentials of `start`, so a staging site behind Basic Auth gets
/// them. On an other origin, it gets no credentials: they belong to the
/// start host.
fn landed(landed: Option<&Url>, start: &Url) -> Url {
    let mut base = landed.cloned().unwrap_or_else(|| start.clone());
    base.set_path("/");
    base.set_query(None);
    base.set_fragment(None);
    if base.origin() == start.origin() {
        with_credentials_of(&mut base, start);
    }
    base
}

/// The links of the second run: the URLs of the sitemap on the origin of
/// `base`, with the credentials of `base`, that are not in `visited`. Also
/// gives the number of URLs on other origins.
///
/// A link gets the credentials, so its request has Basic Auth. `visited` has
/// the start URL with its credentials, but `spider` removes them from the
/// links that it finds (b0021). So the check looks for both forms, and the
/// run requests no visited page again.
fn links(
    urls: Vec<Url>,
    base: &Url,
    visited: &HashSet<CaseInsensitiveString>,
) -> (HashSet<CaseInsensitiveString>, usize) {
    let mut other_origins = 0;
    let mut links = HashSet::new();
    for mut url in urls {
        if url.origin() != base.origin() {
            other_origins += 1;
            continue;
        }
        let plain = CaseInsensitiveString::from(url.as_str());
        with_credentials_of(&mut url, base);
        let link = CaseInsensitiveString::from(url.as_str());
        if !visited.contains(&link) && !visited.contains(&plain) {
            links.insert(link);
        }
    }
    (links, other_origins)
}

/// Gives `url` the user name and the password of `from`, when `url` has
/// none. Call it only for two URLs on the same origin.
fn with_credentials_of(url: &mut Url, from: &Url) {
    if url.username().is_empty() && url.password().is_none() {
        // The URLs are on the same origin, so `url` can have credentials,
        // and these calls do not fail.
        let _ = url.set_username(from.username());
        let _ = url.set_password(from.password());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn the_base_is_the_origin_where_the_start_page_landed() {
        let start = url("http://new.example/");
        let landed_url = url("https://www.new.example/");

        assert_eq!(
            landed(Some(&landed_url), &start).as_str(),
            "https://www.new.example/"
        );
        assert_eq!(landed(None, &start).as_str(), "http://new.example/");
    }

    #[test]
    fn the_base_gets_the_credentials_only_on_the_start_origin() {
        let start = url("https://review:secret@staging.example/de/");

        assert_eq!(
            landed(Some(&url("https://staging.example/")), &start).as_str(),
            "https://review:secret@staging.example/"
        );
        assert_eq!(
            landed(Some(&url("https://www.staging.example/")), &start).as_str(),
            "https://www.staging.example/"
        );
    }

    #[test]
    fn the_links_have_the_credentials_and_skip_the_visited_urls() {
        let base = url("https://review:secret@staging.example/");
        let mut visited = HashSet::new();
        visited.insert(CaseInsensitiveString::from(
            "https://review:secret@staging.example/",
        ));
        visited.insert(CaseInsensitiveString::from(
            "https://staging.example/about.html",
        ));
        let urls = vec![
            url("https://staging.example/"),
            url("https://staging.example/about.html"),
            url("https://staging.example/orphan.html"),
            url("https://other.example/away.html"),
        ];

        let (links, other_origins) = links(urls, &base, &visited);

        let links: Vec<&str> = links.iter().map(|link| link.inner().as_str()).collect();
        assert_eq!(links, ["https://review:secret@staging.example/orphan.html"]);
        assert_eq!(other_origins, 1);
    }
}
