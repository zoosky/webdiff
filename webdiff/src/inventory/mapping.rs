//! The mapping of the URLs of the old site to the new site.
//!
//! A migration often changes the host (`www.old.example` to
//! `www.new.example`) and some paths (`/de/produkte/` to `/de/products/`).
//! [`UrlMapper`] gives the URL where the page of an old URL is expected on the
//! new site.

use std::fmt;
use std::str::FromStr;

use regex::Regex;
use url::Url;

/// The error of [`MapRule::from_str`].
#[derive(Debug, thiserror::Error)]
pub enum RuleError {
    /// The rule has no `=` between FROM and TO.
    #[error("the mapping rule `{0}` has no `=`. Write it as FROM=TO")]
    NoSeparator(String),
    /// FROM starts with neither `/` nor `^`.
    #[error(
        "the mapping rule `{0}` must start with `/` (a path prefix) or `^` (a regular expression)"
    )]
    UnknownKind(String),
    /// The TO of a prefix rule does not start with `/`.
    #[error("the target of the prefix rule `{0}` must start with `/`")]
    RelativeTarget(String),
    /// FROM is not a valid regular expression.
    #[error("the regular expression of the mapping rule `{rule}` is not valid: {source}")]
    Regex {
        /// The text of the rule.
        rule: String,
        /// The error of the `regex` crate.
        source: regex::Error,
    },
}

/// One rule that changes the path of an old URL.
///
/// The text form is `FROM=TO`. The first `=` separates FROM and TO, so TO
/// can contain `=`:
///
/// - When FROM starts with `/`, the rule is a path prefix. It matches at a
///   segment boundary: `/de/produkte/=/de/products/` changes
///   `/de/produkte/a.html` to `/de/products/a.html` and `/de/produkte` to
///   `/de/products`, but it does not change `/de/produkte-alt/`.
/// - When FROM starts with `^`, the rule is a regular expression of the
///   [`regex`](https://docs.rs/regex) crate. TO can use the capture groups
///   (`$1`, `${name}`). Write `\x3D` for an `=` in the expression.
///
/// A rule changes only the path. The query of the URL stays as it is.
///
/// # Example
///
/// ```
/// use webdiff::inventory::MapRule;
///
/// let prefix: MapRule = "/de/produkte/=/de/products/".parse().unwrap();
/// assert_eq!(prefix.apply("/de/produkte/tisch.html").as_deref(), Some("/de/products/tisch.html"));
///
/// let regex: MapRule = r"^/news/(\d{4})/(.*)$=/blog/$1-$2".parse().unwrap();
/// assert_eq!(regex.apply("/news/2024/launch.html").as_deref(), Some("/blog/2024-launch.html"));
/// assert_eq!(regex.apply("/about.html"), None);
/// ```
#[derive(Debug, Clone)]
pub struct MapRule {
    text: String,
    kind: Kind,
}

#[derive(Debug, Clone)]
enum Kind {
    Prefix { from: String, to: String },
    Regex { pattern: Regex, replacement: String },
}

impl MapRule {
    /// The new path for `path`, or `None` when the rule does not match.
    pub fn apply(&self, path: &str) -> Option<String> {
        match &self.kind {
            Kind::Prefix { from, to } => {
                let rest = path.strip_prefix(from.as_str())?;
                (rest.is_empty() || rest.starts_with('/')).then(|| format!("{to}{rest}"))
            }
            Kind::Regex {
                pattern,
                replacement,
            } => pattern
                .is_match(path)
                .then(|| pattern.replace(path, replacement.as_str()).into_owned()),
        }
    }
}

/// Removes the trailing slashes of a prefix, so `/de/produkte/` matches the
/// path `/de/produkte` too. The root `/` becomes the empty string, which
/// matches each path.
fn trim_prefix(prefix: &str) -> String {
    prefix.trim_end_matches('/').to_owned()
}

impl FromStr for MapRule {
    type Err = RuleError;

    /// Reads a rule in the form `FROM=TO`. See [`MapRule`].
    ///
    /// # Errors
    ///
    /// See [`RuleError`].
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (from, to) = text
            .split_once('=')
            .ok_or_else(|| RuleError::NoSeparator(text.to_owned()))?;
        let kind = if from.starts_with('/') {
            if !to.starts_with('/') {
                return Err(RuleError::RelativeTarget(text.to_owned()));
            }
            Kind::Prefix {
                from: trim_prefix(from),
                to: trim_prefix(to),
            }
        } else if from.starts_with('^') {
            let pattern = Regex::new(from).map_err(|source| RuleError::Regex {
                rule: text.to_owned(),
                source,
            })?;
            Kind::Regex {
                pattern,
                replacement: to.to_owned(),
            }
        } else {
            return Err(RuleError::UnknownKind(text.to_owned()));
        };
        Ok(Self {
            text: text.to_owned(),
            kind,
        })
    }
}

impl fmt::Display for MapRule {
    /// Writes the rule in its text form `FROM=TO`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Maps the URLs of the old site to the URLs where their pages are expected
/// on the new site.
///
/// [`map`](Self::map) does these steps:
///
/// 1. It replaces the scheme, the host, and the port with those of the new
///    site.
/// 2. It applies the first [`MapRule`] that matches the path. The rules are
///    tried in order. When no rule matches, the path stays as it is.
///
/// # Example
///
/// ```
/// use webdiff::inventory::UrlMapper;
/// use webdiff::url::Url;
///
/// let new_site = Url::parse("https://www.new.example/").unwrap();
/// let mapper = UrlMapper::new(&new_site).with_rule("/de/produkte/=/de/products/".parse().unwrap());
///
/// let old = Url::parse("http://www.old.example/de/produkte/?page=2").unwrap();
/// assert_eq!(mapper.map(&old).as_str(), "https://www.new.example/de/products/?page=2");
/// ```
#[derive(Debug, Clone)]
pub struct UrlMapper {
    target: Url,
    rules: Vec<MapRule>,
}

impl UrlMapper {
    /// A mapper to the site of `target`. Only the scheme, the host, the port,
    /// and the credentials of `target` are used, not its path.
    pub fn new(target: &Url) -> Self {
        let mut target = target.clone();
        target.set_path("/");
        target.set_query(None);
        target.set_fragment(None);
        Self {
            target,
            rules: Vec::new(),
        }
    }

    /// Adds a rule after the rules that the mapper has.
    pub fn with_rule(mut self, rule: MapRule) -> Self {
        self.rules.push(rule);
        self
    }

    /// Adds rules after the rules that the mapper has, in order.
    pub fn with_rules(mut self, rules: impl IntoIterator<Item = MapRule>) -> Self {
        self.rules.extend(rules);
        self
    }

    /// The rules, in the order that [`map`](Self::map) tries them.
    pub fn rules(&self) -> &[MapRule] {
        &self.rules
    }

    /// The URL on the new site where the page of `url` is expected.
    ///
    /// The fragment of `url` is removed. Its query stays as it is.
    pub fn map(&self, url: &Url) -> Url {
        let path = self
            .rules
            .iter()
            .find_map(|rule| rule.apply(url.path()))
            .unwrap_or_else(|| url.path().to_owned());
        let mut mapped = self.target.clone();
        mapped.set_path(&path);
        mapped.set_query(url.query());
        mapped
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn rule(text: &str) -> MapRule {
        text.parse().unwrap()
    }

    #[test]
    fn a_prefix_rule_matches_at_a_segment_boundary() {
        let rule = rule("/de/produkte/=/de/products/");
        assert_eq!(
            rule.apply("/de/produkte/").as_deref(),
            Some("/de/products/")
        );
        assert_eq!(rule.apply("/de/produkte").as_deref(), Some("/de/products"));
        assert_eq!(
            rule.apply("/de/produkte/a/b.html").as_deref(),
            Some("/de/products/a/b.html")
        );
        assert_eq!(rule.apply("/de/produkte-alt/"), None);
        assert_eq!(rule.apply("/en/products/"), None);
    }

    #[test]
    fn a_prefix_rule_without_a_trailing_slash_matches_the_same_paths() {
        let rule = rule("/de/produkte=/de/products");
        assert_eq!(
            rule.apply("/de/produkte/").as_deref(),
            Some("/de/products/")
        );
        assert_eq!(rule.apply("/de/produktex"), None);
    }

    #[test]
    fn a_root_prefix_moves_the_whole_site() {
        assert_eq!(
            rule("/=/shop/").apply("/about.html").as_deref(),
            Some("/shop/about.html")
        );
        assert_eq!(
            rule("/shop/=/").apply("/shop/about.html").as_deref(),
            Some("/about.html")
        );
        assert_eq!(rule("/shop/=/").apply("/shop/").as_deref(), Some("/"));
    }

    #[test]
    fn a_regex_rule_uses_its_capture_groups() {
        let rule = rule(r"^/(de|fr)/produkte/(.*)$=/$1/products/$2");
        assert_eq!(
            rule.apply("/fr/produkte/table.html").as_deref(),
            Some("/fr/products/table.html")
        );
        assert_eq!(rule.apply("/it/produkte/table.html"), None);
    }

    #[test]
    fn a_named_capture_group_works() {
        let rule = rule(r"^/item/(?<id>\d+)$=/products/${id}.html");
        assert_eq!(rule.apply("/item/42").as_deref(), Some("/products/42.html"));
    }

    #[test]
    fn the_first_equals_sign_separates_from_and_to() {
        let rule = rule("/old=/new=1");
        assert_eq!(rule.apply("/old").as_deref(), Some("/new=1"));
        assert_eq!(rule.to_string(), "/old=/new=1");
    }

    #[test]
    fn invalid_rules_are_refused() {
        assert!(matches!(
            "/de/produkte/".parse::<MapRule>(),
            Err(RuleError::NoSeparator(_))
        ));
        assert!(matches!(
            "de/produkte/=/de/products/".parse::<MapRule>(),
            Err(RuleError::UnknownKind(_))
        ));
        assert!(matches!(
            "/de/produkte/=de/products/".parse::<MapRule>(),
            Err(RuleError::RelativeTarget(_))
        ));
        assert!(matches!(
            "^/(unclosed=/x".parse::<MapRule>(),
            Err(RuleError::Regex { .. })
        ));
    }

    #[test]
    fn the_error_messages_name_the_rule() {
        let error = "nothing".parse::<MapRule>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "the mapping rule `nothing` has no `=`. Write it as FROM=TO"
        );
    }

    #[test]
    fn the_mapper_replaces_the_host_and_keeps_the_path_and_the_query() {
        let mapper = UrlMapper::new(&url("https://www.new.example:8443/ignored/path?x=1"));
        assert_eq!(
            mapper
                .map(&url("http://www.old.example/about.html?lang=de#team"))
                .as_str(),
            "https://www.new.example:8443/about.html?lang=de"
        );
    }

    #[test]
    fn the_mapper_applies_the_first_rule_that_matches() {
        let mapper = UrlMapper::new(&url("http://new.example/")).with_rules([
            rule("/de/produkte/=/de/products/"),
            rule(r"^/de/(.*)$=/de-ch/$1"),
        ]);
        assert_eq!(
            mapper
                .map(&url("http://old.example/de/produkte/a.html"))
                .as_str(),
            "http://new.example/de/products/a.html"
        );
        assert_eq!(
            mapper
                .map(&url("http://old.example/de/kontakt.html"))
                .as_str(),
            "http://new.example/de-ch/kontakt.html"
        );
        assert_eq!(
            mapper
                .map(&url("http://old.example/en/contact.html"))
                .as_str(),
            "http://new.example/en/contact.html"
        );
    }

    #[test]
    fn a_regex_result_without_a_leading_slash_becomes_an_absolute_path() {
        let mapper = UrlMapper::new(&url("http://new.example/")).with_rule(rule(r"^/old/(.*)$=$1"));
        assert_eq!(
            mapper.map(&url("http://old.example/old/a.html")).as_str(),
            "http://new.example/a.html"
        );
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        /// One to three path segments, as `/a/b`.
        fn segments() -> impl Strategy<Value = String> {
            prop::collection::vec("[a-z0-9-]{1,8}", 1..4).prop_map(|s| format!("/{}", s.join("/")))
        }

        proptest! {
            #[test]
            fn a_prefix_rule_keeps_the_rest_of_the_path(
                from in segments(),
                to in segments(),
                rest in prop::option::of(segments()),
                slash in any::<bool>(),
            ) {
                let rule = rule(&format!("{from}/={to}/"));
                let rest = rest.unwrap_or_default();
                let tail = if slash { "/" } else { "" };
                prop_assert_eq!(
                    rule.apply(&format!("{from}{rest}{tail}")),
                    Some(format!("{to}{rest}{tail}"))
                );
            }

            #[test]
            fn a_prefix_rule_does_not_match_inside_a_segment(
                from in segments(),
                to in segments(),
                suffix in "[a-z0-9-]{1,8}",
            ) {
                let rule = rule(&format!("{from}={to}"));
                prop_assert_eq!(rule.apply(&format!("{from}{suffix}")), None);
            }

            #[test]
            fn the_mapper_keeps_the_query(path in segments(), query in "[a-z]{1,4}=[a-z0-9]{0,4}") {
                let mapper = UrlMapper::new(&url("https://new.example/"));
                let mapped = mapper.map(&url(&format!("http://old.example{path}?{query}")));
                prop_assert_eq!(mapped.query(), Some(query.as_str()));
                prop_assert_eq!(mapped.path(), path.as_str());
                prop_assert_eq!(mapped.host_str(), Some("new.example"));
            }
        }
    }
}
