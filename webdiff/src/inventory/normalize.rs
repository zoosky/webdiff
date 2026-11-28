//! URL normalization for the inventory comparison.
//!
//! Two crawls can write the same page with different URLs: `/a?y=2&x=1` and
//! `/a?x=1&y=2`, or `/blog/` and `/blog`. [`Normalizer`] gives each URL a
//! comparison key, so these URLs compare as the same page.

use url::Url;

/// The rule for a trailing slash at the end of a path.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TrailingSlash {
    /// `/blog/` and `/blog` are the same page. Most sites serve one of them
    /// and redirect the other, so this is the default.
    #[default]
    Ignore,
    /// `/blog/` and `/blog` are different pages.
    Keep,
}

/// Gives URLs a normal form and a comparison key.
///
/// The `url` crate already writes the scheme and the host in lower case and
/// removes the default port (`:80` for `http`, `:443` for `https`).
/// [`normalize`](Self::normalize) also removes the credentials and the
/// fragment, and sorts the query parameters. [`key`](Self::key) then applies
/// the [`TrailingSlash`] rule.
///
/// The path keeps its case, because most servers treat it as case-sensitive.
///
/// # Example
///
/// ```
/// use webdiff::inventory::Normalizer;
/// use webdiff::url::Url;
///
/// let normalizer = Normalizer::new();
/// let a = Url::parse("HTTP://Shop.Example:80/blog/?y=2&x=1#top").unwrap();
/// let b = Url::parse("http://shop.example/blog?x=1&y=2").unwrap();
/// assert_eq!(normalizer.key(&a), normalizer.key(&b));
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Normalizer {
    trailing_slash: TrailingSlash,
}

impl Normalizer {
    /// A normalizer that ignores a trailing slash.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the rule for a trailing slash.
    pub fn with_trailing_slash(mut self, rule: TrailingSlash) -> Self {
        self.trailing_slash = rule;
        self
    }

    /// The rule for a trailing slash.
    pub fn trailing_slash(&self) -> TrailingSlash {
        self.trailing_slash
    }

    /// Removes the credentials and the fragment, and sorts the query
    /// parameters by name.
    ///
    /// Credentials do not identify a page, and a crawl can write a URL with
    /// them or without them. The sort is stable, so two parameters with the
    /// same name keep their order. The function removes an empty query. The
    /// path, and with it the trailing slash, stays as it is, so a mapping
    /// rule sees the path that the site uses.
    pub fn normalize(&self, url: &Url) -> Url {
        let mut url = url.clone();
        // These calls fail only for a URL that cannot have credentials.
        let _ = url.set_username("");
        let _ = url.set_password(None);
        url.set_fragment(None);
        let sorted = url.query().map(|query| {
            let mut params: Vec<&str> = query.split('&').filter(|p| !p.is_empty()).collect();
            params.sort_by_key(|param| param.split_once('=').map_or(*param, |(name, _)| name));
            params.join("&")
        });
        match sorted {
            Some(query) if !query.is_empty() => url.set_query(Some(&query)),
            _ => url.set_query(None),
        }
        url
    }

    /// The comparison key of `url`: its normal form with the trailing-slash
    /// rule applied.
    ///
    /// With [`TrailingSlash::Ignore`], the key of `/blog/` is the key of
    /// `/blog`. The root path `/` stays as it is.
    pub fn key(&self, url: &Url) -> String {
        let mut url = self.normalize(url);
        if self.trailing_slash == TrailingSlash::Ignore {
            let path = url.path();
            if path.len() > 1 && path.ends_with('/') {
                let trimmed = path.trim_end_matches('/').to_owned();
                url.set_path(&trimmed);
            }
        }
        url.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn scheme_and_host_are_lower_case_and_the_default_port_is_removed() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer.normalize(&url("HTTPS://WWW.Old.Example:443/About.html")),
            url("https://www.old.example/About.html")
        );
        // The normalizer removes only the default port of the scheme.
        assert_eq!(
            normalizer
                .normalize(&url("http://old.example:8080/"))
                .as_str(),
            "http://old.example:8080/"
        );
    }

    #[test]
    fn the_credentials_are_removed() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer
                .normalize(&url("https://review:secret@staging.example/a"))
                .as_str(),
            "https://staging.example/a"
        );
    }

    #[test]
    fn the_fragment_is_removed() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer.normalize(&url("http://old.example/faq.html#size")),
            url("http://old.example/faq.html")
        );
    }

    #[test]
    fn query_parameters_are_sorted_by_name_and_keep_their_encoding() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer
                .normalize(&url("http://old.example/s?q=a%20b&page=2&lang=de"))
                .as_str(),
            "http://old.example/s?lang=de&page=2&q=a%20b"
        );
    }

    #[test]
    fn parameters_with_the_same_name_keep_their_order() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer
                .normalize(&url("http://old.example/s?tag=b&a=1&tag=a"))
                .as_str(),
            "http://old.example/s?a=1&tag=b&tag=a"
        );
    }

    #[test]
    fn an_empty_query_is_removed() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer.normalize(&url("http://old.example/a?")).as_str(),
            "http://old.example/a"
        );
        assert_eq!(
            normalizer
                .normalize(&url("http://old.example/a?&&"))
                .as_str(),
            "http://old.example/a"
        );
    }

    #[test]
    fn normalize_keeps_the_trailing_slash() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer
                .normalize(&url("http://old.example/blog/"))
                .as_str(),
            "http://old.example/blog/"
        );
    }

    #[test]
    fn the_key_ignores_a_trailing_slash_by_default() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer.key(&url("http://old.example/blog/")),
            normalizer.key(&url("http://old.example/blog"))
        );
        assert_eq!(
            normalizer.key(&url("http://old.example/blog//?b=1&a=2")),
            "http://old.example/blog?a=2&b=1"
        );
    }

    #[test]
    fn the_key_of_the_root_keeps_its_slash() {
        let normalizer = Normalizer::new();
        assert_eq!(
            normalizer.key(&url("http://old.example")),
            "http://old.example/"
        );
        assert_eq!(
            normalizer.key(&url("http://old.example/")),
            "http://old.example/"
        );
    }

    #[test]
    fn the_keep_rule_keeps_the_trailing_slash() {
        let normalizer = Normalizer::new().with_trailing_slash(TrailingSlash::Keep);
        assert_ne!(
            normalizer.key(&url("http://old.example/blog/")),
            normalizer.key(&url("http://old.example/blog"))
        );
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        /// A path of zero to four segments, with or without a trailing
        /// slash. A segment does not start with a dot, because the `url`
        /// crate resolves the dot segments `.` and `..` when it parses.
        fn path() -> impl Strategy<Value = String> {
            (
                prop::collection::vec("[a-zA-Z0-9_-][a-zA-Z0-9._-]{0,7}", 0..4),
                any::<bool>(),
            )
                .prop_map(|(segments, slash)| {
                    let mut path = format!("/{}", segments.join("/"));
                    if slash && !segments.is_empty() {
                        path.push('/');
                    }
                    path
                })
        }

        /// Query parameters with distinct names.
        fn params() -> impl Strategy<Value = Vec<String>> {
            prop::collection::btree_map("[a-z]{1,6}", "[a-z0-9%]{0,6}", 0..5)
                .prop_map(|map| map.into_iter().map(|(k, v)| format!("{k}={v}")).collect())
        }

        fn page(path: &str, params: &[String]) -> Url {
            Url::parse(&format!(
                "http://old.example{path}?{}#part",
                params.join("&")
            ))
            .unwrap()
        }

        proptest! {
            #[test]
            fn the_key_of_a_key_is_the_same_key(path in path(), params in params()) {
                let normalizer = Normalizer::new();
                let key = normalizer.key(&page(&path, &params));
                prop_assert_eq!(normalizer.key(&Url::parse(&key).unwrap()), key);
            }

            #[test]
            fn the_order_of_the_parameters_does_not_change_the_key(
                path in path(),
                (params, shuffled) in params().prop_flat_map(|p| (Just(p.clone()), Just(p).prop_shuffle())),
            ) {
                let normalizer = Normalizer::new();
                prop_assert_eq!(
                    normalizer.key(&page(&path, &params)),
                    normalizer.key(&page(&path, &shuffled))
                );
            }

            #[test]
            fn normalize_keeps_the_path(path in path(), params in params()) {
                let url = page(&path, &params);
                let normalized = Normalizer::new().normalize(&url);
                prop_assert_eq!(normalized.path(), url.path());
            }

            #[test]
            fn a_trailing_slash_changes_the_key_only_with_the_keep_rule(path in path()) {
                prop_assume!(path != "/");
                let base = path.trim_end_matches('/');
                let without = page(base, &[]);
                let with = page(&format!("{base}/"), &[]);
                let ignore = Normalizer::new();
                let keep = Normalizer::new().with_trailing_slash(TrailingSlash::Keep);
                prop_assert_eq!(ignore.key(&without), ignore.key(&with));
                prop_assert_ne!(keep.key(&without), keep.key(&with));
            }
        }
    }
}
