//! The mapping of the URLs of the old site to the new site.
//!
//! A migration often changes the host (`www.old.example` to
//! `www.new.example`) and some paths (`/de/produkte/` to `/de/products/`).
//! [`UrlMapper`] gives the expected URL on the new site for each URL of the
//! old site.

use std::borrow::Cow;
use std::fmt;
use std::str::FromStr;

use percent_encoding::percent_decode_str;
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
    /// TO has a query, a fragment, or a host. A rule changes only the path.
    #[error(
        "the target of the mapping rule `{0}` must be a path, with no `?`, no `#`, and no host"
    )]
    NotAPath(String),
    /// FROM is not a valid regular expression.
    #[error("the regular expression of the mapping rule `{rule}` is not valid: {source}")]
    Regex {
        /// The text of the rule.
        rule: String,
        /// The error of the `regex` crate.
        source: regex::Error,
    },
    /// TO of a regex rule refers to a group that the regular expression does
    /// not have, for example `$2` with one group, or `${}`.
    ///
    /// The `regex` crate replaces such a reference with an empty string, and
    /// gives no error. The expected URL is then wrong for each page.
    #[error(
        "the mapping rule `{rule}` refers to `{reference}`, but its regular expression has no such group"
    )]
    UnknownGroup {
        /// The text of the rule.
        rule: String,
        /// The reference in TO, for example `$2`.
        reference: String,
    },
    /// TO of a regex rule has a reference with no braces that names no
    /// group, but a group is near. The `regex` crate reads `$1x` as the
    /// group `1x`, not as the group `1` and the text `x`. It reads `$größe`
    /// as the group `gr` and the text `öße`.
    #[error(
        "the mapping rule `{rule}` refers to `{reference}`, but its regular expression has no such group. To refer to the group in the braces, write `{suggestion}`"
    )]
    UnclearReference {
        /// The text of the rule.
        rule: String,
        /// The reference in TO, as the `regex` crate reads it, for example
        /// `$1x`.
        reference: String,
        /// The form with braces, for example `${1}x` or `${größe}`.
        suggestion: String,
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
///   (`$1`, `${name}`). Write `\x3D` for an `=` in the expression. Write
///   `${1}x` for the group 1 and the text `x`, because `$1x` is the group
///   `1x`. A name with no braces has only ASCII letters, digits, and `_`, so
///   write `${größe}` for a group with other letters. Write `$$` for a `$`.
///   Each group in TO must exist in FROM.
///
/// A rule changes only the path. The query of the URL stays as it is, so TO
/// cannot have a `?`, a `#`, or a host.
///
/// A rule matches the decoded path: write `/de/größe/` or `/my page/`, not
/// `/de/gr%C3%B6%C3%9Fe/`. A prefix rule also accepts the encoded form.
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

/// The two kinds of [`MapRule`].
#[derive(Debug, Clone)]
enum Kind {
    /// A path prefix. `from` and `to` are decoded, with no trailing slash
    /// (see [`trim_prefix`]).
    Prefix { from: String, to: String },
    /// A regular expression, and the replacement with its group references.
    Regex { pattern: Regex, replacement: String },
}

impl MapRule {
    /// The new path for `path`, or `None` when the rule does not match.
    ///
    /// `path` is a path as [`Url::path`] gives it, with percent-encoding.
    /// The rule matches the decoded path, and the result is decoded too.
    /// [`Url::set_path`] encodes it again.
    pub fn apply(&self, path: &str) -> Option<String> {
        let path = decode(path);
        match &self.kind {
            Kind::Prefix { from, to } => {
                let rest = path.strip_prefix(from.as_str())?;
                (rest.is_empty() || rest.starts_with('/')).then(|| format!("{to}{rest}"))
            }
            Kind::Regex {
                pattern,
                replacement,
            } => pattern
                .is_match(&path)
                .then(|| pattern.replace(&path, replacement.as_str()).into_owned()),
        }
    }

    /// The old path that a prefix rule maps to `path`, or `None` for a
    /// regular expression rule and for a path that does not start with the
    /// TO of the rule. The result is a candidate only: an earlier rule can
    /// map it to an other path, so check it with [`UrlMapper::map`]. The
    /// site comparison uses it (f0022).
    #[cfg(all(feature = "crawl", feature = "seo"))]
    pub(crate) fn reverse(&self, path: &str) -> Option<String> {
        let Kind::Prefix { from, to } = &self.kind else {
            return None;
        };
        let path = decode(path);
        let rest = path.strip_prefix(to.as_str())?;
        (rest.is_empty() || rest.starts_with('/')).then(|| format!("{from}{rest}"))
    }
}

/// The percent-decoded form of `text`. When the decoded bytes are not valid
/// UTF-8, `text` stays as it is.
fn decode(text: &str) -> Cow<'_, str> {
    percent_decode_str(text)
        .decode_utf8()
        .unwrap_or(Cow::Borrowed(text))
}

/// True when the TO of a rule is a path: no query, no fragment, and no
/// scheme or host.
fn is_path(to: &str) -> bool {
    !to.contains(['?', '#']) && !to.contains("://") && !to.starts_with("//")
}

/// Removes the trailing slashes of a prefix, so `/de/produkte/` matches the
/// path `/de/produkte` too. The root `/` becomes the empty string, which
/// matches each path.
fn trim_prefix(prefix: &str) -> String {
    prefix.trim_end_matches('/').to_owned()
}

impl FromStr for MapRule {
    type Err = crate::Error;

    /// Reads a rule in the form `FROM=TO`. See [`MapRule`].
    ///
    /// # Errors
    ///
    /// See [`RuleError`].
    fn from_str(text: &str) -> Result<Self, Self::Err> {
        parse_rule(text).map_err(crate::Error::Rule)
    }
}

/// The parse of [`MapRule::from_str`], with the error of the rule.
fn parse_rule(text: &str) -> Result<MapRule, RuleError> {
    let (from, to) = text
        .split_once('=')
        .ok_or_else(|| RuleError::NoSeparator(text.to_owned()))?;
    if !is_path(to) {
        return Err(RuleError::NotAPath(text.to_owned()));
    }
    let kind = if from.starts_with('/') {
        if !to.starts_with('/') {
            return Err(RuleError::RelativeTarget(text.to_owned()));
        }
        Kind::Prefix {
            from: trim_prefix(&decode(from)),
            to: trim_prefix(&decode(to)),
        }
    } else if from.starts_with('^') {
        let pattern = Regex::new(from).map_err(|source| RuleError::Regex {
            rule: text.to_owned(),
            source,
        })?;
        check_references(text, &pattern, to)?;
        Kind::Regex {
            pattern,
            replacement: to.to_owned(),
        }
    } else {
        return Err(RuleError::UnknownKind(text.to_owned()));
    };
    Ok(MapRule {
        text: text.to_owned(),
        kind,
    })
}

/// A piece of TO of a regex rule, as `Regex::replace` reads it.
#[derive(Debug, PartialEq, Eq)]
enum Piece<'a> {
    /// Text that stays as it is. `$$` gives the text `$`.
    Text(&'a str),
    /// A group reference.
    Reference(Reference<'a>),
}

/// A group reference in TO of a regex rule.
#[derive(Debug, PartialEq, Eq)]
struct Reference<'a> {
    /// The reference as TO has it, for example `$1x` or `${name}`.
    text: &'a str,
    /// The group: the text after `$`, or between `${` and `}`.
    name: &'a str,
    /// True for the form `${name}`.
    braced: bool,
}

/// The pieces of `replacement`, with the rules of `Regex::replace` of the
/// `regex` crate 1.13 (`util::interpolate` of `regex-automata` 0.4):
///
/// - `$$` is the text `$`.
/// - `${name}` is a reference. It ends at the first `}`. An unclosed `${`
///   is text.
/// - `$name` is a reference. The name is the longest run of ASCII letters,
///   digits, and `_`. So `$1x` is the group `1x`, and `$1-x` is the group
///   `1` and the text `-x`.
/// - A `$` with no name after it is text.
///
/// A name that is only digits is a group number (see [`refers_to_group`]).
fn pieces(replacement: &str) -> Vec<Piece<'_>> {
    let mut pieces = Vec::new();
    let mut rest = replacement;
    while let Some(dollar) = rest.find('$') {
        if dollar > 0 {
            pieces.push(Piece::Text(&rest[..dollar]));
        }
        rest = &rest[dollar..];
        let after = &rest[1..];
        if let Some(escaped) = after.strip_prefix('$') {
            pieces.push(Piece::Text("$"));
            rest = escaped;
        } else if let Some(braced) = after.strip_prefix('{')
            && let Some(close) = braced.find('}')
        {
            let end = "${".len() + close + "}".len();
            pieces.push(Piece::Reference(Reference {
                text: &rest[..end],
                name: &braced[..close],
                braced: true,
            }));
            rest = &rest[end..];
        } else {
            let len = after
                .bytes()
                .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
                .count();
            if len == 0 {
                pieces.push(Piece::Text("$"));
                rest = after;
            } else {
                pieces.push(Piece::Reference(Reference {
                    text: &rest[..1 + len],
                    name: &after[..len],
                    braced: false,
                }));
                rest = &after[len..];
            }
        }
    }
    if !rest.is_empty() {
        pieces.push(Piece::Text(rest));
    }
    pieces
}

/// True when `name` is a group of `pattern`. As in the `regex` crate, a
/// name that parses as a number is a group number: `$0` is the whole match,
/// and `$01` is the group 1.
fn refers_to_group(pattern: &Regex, name: &str) -> bool {
    match name.parse::<usize>() {
        Ok(index) => index < pattern.captures_len(),
        Err(_) => pattern.capture_names().flatten().any(|group| group == name),
    }
}

/// Checks that each group reference in `to` refers to a group of `pattern`.
///
/// # Errors
///
/// - [`RuleError::UnclearReference`] for a reference with no braces that
///   names no group, when a group is near (see [`braced_form`]). Examples
///   are `$1x`, and `$idd` with the group `id`.
/// - [`RuleError::UnknownGroup`] for each other reference to a group that
///   does not exist, also `${}`.
fn check_references(rule: &str, pattern: &Regex, to: &str) -> Result<(), RuleError> {
    let pieces = pieces(to);
    for (index, piece) in pieces.iter().enumerate() {
        let Piece::Reference(reference) = piece else {
            continue;
        };
        if refers_to_group(pattern, reference.name) {
            continue;
        }
        let suggestion = if reference.braced {
            None
        } else {
            braced_form(pattern, reference.name, pieces.get(index + 1))
        };
        return Err(match suggestion {
            Some(suggestion) => RuleError::UnclearReference {
                rule: rule.to_owned(),
                reference: reference.text.to_owned(),
                suggestion,
            },
            None => RuleError::UnknownGroup {
                rule: rule.to_owned(),
                reference: reference.text.to_owned(),
            },
        });
    }
    Ok(())
}

/// The form with braces of the reference `$name`, which names no group,
/// when the user probably means a group. `next` is the piece after the
/// reference.
///
/// - The name and the letters after it name a group: `$größe` is the group
///   `gr` and the text `öße`, because a name with no braces has only ASCII
///   letters. So write `${größe}`.
/// - A start of the name names a group: write `${1}x` for `$1x`, and
///   `${1}0` for `$10` with one group.
///
/// Returns `None` when no group is near.
fn braced_form(pattern: &Regex, name: &str, next: Option<&Piece<'_>>) -> Option<String> {
    if let Some(Piece::Text(text)) = next {
        let len: usize = text
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .map(char::len_utf8)
            .sum();
        let longer = format!("{name}{}", &text[..len]);
        if len > 0 && refers_to_group(pattern, &longer) {
            return Some(format!("${{{longer}}}"));
        }
    }
    // A name with no braces has only ASCII bytes (see `pieces`), so each
    // index is a char boundary.
    (1..name.len())
        .rev()
        .find(|&len| refers_to_group(pattern, &name[..len]))
        .map(|len| {
            let (group, text) = name.split_at(len);
            format!("${{{group}}}{text}")
        })
}

impl fmt::Display for MapRule {
    /// Writes the rule in its text form `FROM=TO`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// Maps each URL of the old site to the expected URL of its page on the new
/// site.
///
/// [`map`](Self::map) does these steps:
///
/// 1. It replaces the scheme, the host, and the port with those of the new
///    site.
/// 2. It applies the first [`MapRule`] that matches the path. It tries the
///    rules in order. When no rule matches, the path stays as it is.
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
    /// A mapper to the site of `target`. The mapper uses only the scheme, the
    /// host, and the port of `target`: not its path, and not its
    /// credentials.
    pub fn new(target: &Url) -> Self {
        let mut target = target.clone();
        target.set_path("/");
        target.set_query(None);
        target.set_fragment(None);
        // These calls fail only for a URL that cannot have credentials.
        let _ = target.set_username("");
        let _ = target.set_password(None);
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

    /// The expected URL of the page of `url` on the new site.
    ///
    /// The result has no fragment. It keeps the query of `url`.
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
    #[cfg(all(feature = "crawl", feature = "seo"))]
    fn a_prefix_rule_gives_the_old_path_of_a_new_path() {
        let rule = rule("/de/produkte/=/de/products/");
        assert_eq!(
            rule.reverse("/de/products/a.html").as_deref(),
            Some("/de/produkte/a.html")
        );
        assert_eq!(rule.reverse("/de/productsx").as_deref(), None);
        let regex: MapRule = "^/a/(.*)$=/b/$1".parse().unwrap();
        assert_eq!(regex.reverse("/b/c"), None);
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
            Err(crate::Error::Rule(RuleError::NoSeparator(_)))
        ));
        assert!(matches!(
            "de/produkte/=/de/products/".parse::<MapRule>(),
            Err(crate::Error::Rule(RuleError::UnknownKind(_)))
        ));
        assert!(matches!(
            "/de/produkte/=de/products/".parse::<MapRule>(),
            Err(crate::Error::Rule(RuleError::RelativeTarget(_)))
        ));
        assert!(matches!(
            "^/(unclosed=/x".parse::<MapRule>(),
            Err(crate::Error::Rule(RuleError::Regex { .. }))
        ));
    }

    #[test]
    fn a_reference_to_a_group_that_does_not_exist_is_refused() {
        // The rows of the table in b0015.
        assert!(matches!(
            parse_rule(r"^/a/(.*)$=/b/$2"),
            Err(RuleError::UnknownGroup { reference, .. }) if reference == "$2"
        ));
        assert!(matches!(
            parse_rule(r"^/a/(.*)$=/b/$1x"),
            Err(RuleError::UnclearReference { reference, suggestion, .. })
                if reference == "$1x" && suggestion == "${1}x"
        ));
        assert!(matches!(
            parse_rule(r"^/a/(?<id>.*)$=/b/$idd"),
            Err(RuleError::UnclearReference { suggestion, .. }) if suggestion == "${id}d"
        ));
        assert_eq!(
            rule(r"^/a/(.*)$=/b/${1}x").apply("/a/x").as_deref(),
            Some("/b/xx")
        );

        // A name with `_` is one name too, and no prefix of `$zz` is a group.
        assert!(matches!(
            parse_rule(r"^/a/(.*)$=/b/$1_x"),
            Err(RuleError::UnclearReference { suggestion, .. }) if suggestion == "${1}_x"
        ));
        for text in [
            r"^/a/(.*)$=/b/$zz",
            r"^/a/(.*)$=/b/${}",
            r"^/a/(.*)$=/b/${1x}",
            r"^/a/(?<id>.*)$=/b/${idd}",
        ] {
            assert!(
                matches!(
                    text.parse::<MapRule>(),
                    Err(crate::Error::Rule(RuleError::UnknownGroup { .. }))
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn a_reference_with_other_letters_does_not_panic() {
        // A braced name can have each letter. No group has the name.
        for text in [
            r"^/a/(.*)$=/b/${grösse}",
            r"^/a/(.*)$=/b/${ü}",
            r"^/a/(.*)$=/b/${ü1x}",
        ] {
            assert!(
                matches!(
                    text.parse::<MapRule>(),
                    Err(crate::Error::Rule(RuleError::UnknownGroup { .. }))
                ),
                "{text}"
            );
        }
        // With no braces, the name has only ASCII letters: `$größe` is the
        // group `gr` and the text `öße`.
        assert!(matches!(
            parse_rule(r"^/de/(?<größe>.*)$=/de/size/$größe"),
            Err(RuleError::UnclearReference { reference, suggestion, .. })
                if reference == "$gr" && suggestion == "${größe}"
        ));
        assert_eq!(
            rule(r"^/de/(?<größe>.*)$=/de/size/${größe}")
                .apply("/de/xl")
                .as_deref(),
            Some("/de/size/xl")
        );
        // `$1ö` is the group 1 and the text `ö`.
        assert_eq!(
            rule(r"^/a/(.*)$=/b/$1ö").apply("/a/x").as_deref(),
            Some("/b/xö")
        );
    }

    #[test]
    fn a_prefix_rule_does_not_read_references() {
        assert_eq!(
            rule("/old/=/a$$b/$1/").apply("/old/x").as_deref(),
            Some("/a$$b/$1/x")
        );
    }

    #[test]
    fn a_dollar_sign_with_no_group_stays_text() {
        for (text, expected) in [
            (r"^/a/(.*)$=/b/$$1", "/b/$1"),
            (r"^/a/(.*)$=/b/$-x", "/b/$-x"),
            (r"^/a/(.*)$=/b/x$", "/b/x$"),
            (r"^/a/(.*)$=/b/${1x", "/b/${1x"),
            (r"^/a/(.*)$=/b/$1-x", "/b/x-x"),
            (r"^/a/(.*)$=/b/$0", "/b//a/x"),
            (r"^/a/(.*)$=/b/$01", "/b/x"),
            (r"^/a/(?<id>.*)$=/b/${id}.html", "/b/x.html"),
        ] {
            assert_eq!(
                rule(text).apply("/a/x").as_deref(),
                Some(expected),
                "{text}"
            );
        }
    }

    #[test]
    fn the_pieces_follow_the_rules_of_the_regex_crate() {
        let reference = |text, name, braced| Piece::Reference(Reference { text, name, braced });
        assert_eq!(
            pieces("/b/$1x-${2}$$/$"),
            [
                Piece::Text("/b/"),
                reference("$1x", "1x", false),
                Piece::Text("-"),
                reference("${2}", "2", true),
                Piece::Text("$"),
                Piece::Text("/"),
                Piece::Text("$"),
            ]
        );
        assert_eq!(pieces("${1x"), [Piece::Text("$"), Piece::Text("{1x")]);
        assert_eq!(pieces("/b/"), [Piece::Text("/b/")]);
        assert!(pieces("").is_empty());
    }

    #[test]
    fn the_reference_errors_say_what_to_write() {
        let error = r"^/a/(.*)$=/b/$1x".parse::<MapRule>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "the mapping rule `^/a/(.*)$=/b/$1x` refers to `$1x`, but its regular expression has \
             no such group. To refer to the group in the braces, write `${1}x`"
        );
        // `$10` is the group 10. The error also gives the group 1.
        let error = r"^/a/(.*)$=/b/$10".parse::<MapRule>().unwrap_err();
        assert!(
            error
                .to_string()
                .contains("refers to `$10`, but its regular expression has no such group"),
            "{error}"
        );
        assert!(error.to_string().ends_with("write `${1}0`"), "{error}");
        let error = r"^/a/(.*)$=/b/$2".parse::<MapRule>().unwrap_err();
        assert_eq!(
            error.to_string(),
            "the mapping rule `^/a/(.*)$=/b/$2` refers to `$2`, but its regular expression has no such group"
        );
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

    #[test]
    fn a_rule_matches_the_decoded_path() {
        let expected = Some("/de/size/a.html");
        assert_eq!(
            rule("/de/größe/=/de/size/")
                .apply("/de/gr%C3%B6%C3%9Fe/a.html")
                .as_deref(),
            expected
        );
        // A prefix rule also accepts the encoded form.
        assert_eq!(
            rule("/de/gr%C3%B6%C3%9Fe/=/de/size/")
                .apply("/de/gr%C3%B6%C3%9Fe/a.html")
                .as_deref(),
            expected
        );
        assert_eq!(
            rule(r"^/de/größe/(.*)$=/de/size/$1")
                .apply("/de/gr%C3%B6%C3%9Fe/a.html")
                .as_deref(),
            expected
        );
        assert_eq!(
            rule("/my page/=/pages/").apply("/my%20page/x").as_deref(),
            Some("/pages/x")
        );
    }

    #[test]
    fn the_mapper_encodes_a_decoded_result() {
        let mapper =
            UrlMapper::new(&url("http://new.example/")).with_rule(rule("/de/size/=/de/größe/"));
        assert_eq!(
            mapper
                .map(&url("http://old.example/de/size/a b.html"))
                .as_str(),
            "http://new.example/de/gr%C3%B6%C3%9Fe/a%20b.html"
        );
    }

    #[test]
    fn a_target_with_a_query_a_fragment_or_a_host_is_refused() {
        for text in [
            "/old=/new?lang=de",
            "/old=/new#top",
            r"^/shop/(.*)$=https://shop.new.example/$1",
            "/old=//shop.new.example/",
        ] {
            assert!(
                matches!(
                    text.parse::<MapRule>(),
                    Err(crate::Error::Rule(RuleError::NotAPath(_)))
                ),
                "{text}"
            );
        }
    }

    #[test]
    fn the_mapper_drops_the_credentials_of_the_target() {
        let mapper = UrlMapper::new(&url("https://review:secret@staging.new.example/"));
        assert_eq!(
            mapper.map(&url("http://old.example/a")).as_str(),
            "https://staging.new.example/a"
        );
    }

    mod properties {
        use super::*;
        use proptest::prelude::*;

        /// One to three path segments, as `/a/b`.
        fn segments() -> impl Strategy<Value = String> {
            prop::collection::vec("[a-z0-9-]{1,8}", 1..4).prop_map(|s| format!("/{}", s.join("/")))
        }

        /// The text of `pieces` with each reference replaced by its group in
        /// `captures`, or by nothing when the group does not exist.
        fn expand(replacement: &str, captures: &regex::Captures<'_>) -> String {
            pieces(replacement)
                .iter()
                .map(|piece| match piece {
                    Piece::Text(text) => *text,
                    Piece::Reference(reference) => match reference.name.parse::<usize>() {
                        Ok(index) => captures.get(index),
                        Err(_) => captures.name(reference.name),
                    }
                    .map_or("", |group| group.as_str()),
                })
                .collect()
        }

        /// The regular expression of the property tests. It has the groups
        /// 1 to 3, `id`, and `ö`, and it matches `/a/news/2024`.
        const PATTERN: &str = r"^/a/(?<id>[a-z]+)/(\d+)(?<ö>x?)$";

        /// A replacement text from the tokens that the parser treats in a
        /// special way. Tokens, not single characters, so `${`, `$$`, and
        /// names with letters outside ASCII come often.
        fn replacement() -> impl Strategy<Value = String> {
            let tokens = vec![
                "$", "${", "}", "$$", "0", "1", "2", "3", "10", "id", "idd", "x", "_", "-", "/",
                "ö", "größe",
            ];
            prop::collection::vec(prop::sample::select(tokens), 0..10)
                .prop_map(|tokens| tokens.concat())
        }

        proptest! {
            #[test]
            fn the_pieces_expand_as_the_regex_crate_does(replacement in replacement()) {
                let pattern = Regex::new(PATTERN).unwrap();
                let path = "/a/news/2024";
                let captures = pattern.captures(path).unwrap();
                prop_assert_eq!(
                    expand(&replacement, &captures),
                    pattern.replace(path, replacement.as_str()).into_owned()
                );
            }

            #[test]
            fn a_reference_with_any_name_gives_a_result_and_no_panic(
                name in "[a-z0-9_öß]{0,6}",
                braced in any::<bool>(),
            ) {
                let to = if braced { format!("/b/${{{name}}}") } else { format!("/b/${name}") };
                let text = format!("{PATTERN}={to}");
                // The rule parses, or it gives an error of the references.
                match parse_rule(&text) {
                    Ok(_) | Err(RuleError::UnknownGroup { .. } | RuleError::UnclearReference { .. }) => {}
                    Err(other) => prop_assert!(false, "{other}"),
                }
            }

            #[test]
            fn a_rule_parses_when_each_reference_names_a_group(replacement in replacement()) {
                let to = format!("/{replacement}");
                prop_assume!(is_path(&to));
                // The groups of PATTERN: 0 to 3, `id`, and `ö`.
                let exists = |name: &str| {
                    matches!(name, "id" | "ö") || name.parse::<usize>().is_ok_and(|n| n <= 3)
                };
                let all_exist = pieces(&replacement).iter().all(|piece| match piece {
                    Piece::Text(_) => true,
                    Piece::Reference(reference) => exists(reference.name),
                });
                let parsed = format!("{PATTERN}={to}").parse::<MapRule>();
                prop_assert_eq!(parsed.is_ok(), all_exist, "{:?}", parsed.err());
            }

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
