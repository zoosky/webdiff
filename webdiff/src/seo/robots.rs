//! The rules of a `robots.txt` file, as RFC 9309 defines them (f0023).
//!
//! A migration can block the search engines on the new site with a
//! `robots.txt` of the staging site, for example `Disallow: /`. [`Robots`]
//! reads a file, and [`Robots::decision`] gives the rule that decides about
//! a path for a user agent.
//!
//! # Example
//!
//! ```
//! use webdiff::seo::robots::Robots;
//!
//! let robots = Robots::parse("User-agent: *\nDisallow: /private/\nAllow: /private/open.html\n");
//!
//! assert!(robots.allows("webdiff/0.1", "/about.html"));
//! assert!(!robots.allows("webdiff/0.1", "/private/a.html"));
//! assert!(robots.allows("webdiff/0.1", "/private/open.html"));
//! ```

/// The size of a `robots.txt` file that [`Robots::parse`] reads: 500 KiB. RFC
/// 9309 asks a crawler to parse at least this size, and a larger file can
/// only make the parse slow.
pub const MAX_SIZE: usize = 500 * 1024;

/// The rules of a `robots.txt` file, in groups of user agents.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Robots {
    /// The groups, in the order of the file.
    groups: Vec<Group>,
}

/// A group of the file: its user agents, in lower case, and its rules.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Group {
    agents: Vec<String>,
    rules: Vec<Rule>,
}

/// An `Allow` or a `Disallow` rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    /// True for `Allow`, false for `Disallow`.
    pub allow: bool,
    /// The path pattern, with `*` for each sequence of characters and a
    /// final `$` for the end of the path.
    pub pattern: String,
}

impl Rule {
    /// The rule as a line of the file, for example `Disallow: /`.
    pub fn line(&self) -> String {
        let kind = if self.allow { "Allow" } else { "Disallow" };
        format!("{kind}: {}", self.pattern)
    }

    /// True when the pattern matches `path`, from its start.
    fn matches(&self, path: &str) -> bool {
        let (pattern, anchored) = match self.pattern.strip_suffix('$') {
            Some(pattern) => (pattern, true),
            None => (self.pattern.as_str(), false),
        };
        matches_from(pattern.as_bytes(), path.as_bytes(), anchored)
    }
}

/// True when `pattern` matches the start of `path`, or all of `path` when
/// `anchored` is true. A `*` matches each sequence of bytes.
///
/// The match goes back only to the last `*`, so its time is at most the
/// length of `pattern` times the length of `path`. A recursive match takes
/// an exponential time for a pattern such as `/*a*a*a*b`, and a hostile site
/// can write one into its `robots.txt`.
fn matches_from(pattern: &[u8], path: &[u8], anchored: bool) -> bool {
    let (mut p, mut s) = (0, 0);
    // The position after the last `*`, and the path position that it takes.
    let mut star: Option<(usize, usize)> = None;
    loop {
        if p == pattern.len() {
            if !anchored || s == path.len() {
                return true;
            }
        } else if s == path.len() {
            return pattern[p..].iter().all(|byte| *byte == b'*');
        } else if pattern[p] == b'*' {
            star = Some((p + 1, s));
            p += 1;
            continue;
        } else if pattern[p] == path[s] {
            p += 1;
            s += 1;
            continue;
        }
        // A mismatch: the last `*` takes one more byte of the path.
        match star {
            Some((after, taken)) if taken < path.len() => {
                star = Some((after, taken + 1));
                (p, s) = (after, taken + 1);
            }
            _ => return false,
        }
    }
}

impl Robots {
    /// The rules of a file that disallows each path for each user agent, as
    /// `User-agent: *` and `Disallow: /`. RFC 9309 takes them for a
    /// `robots.txt` that gives a 5xx status.
    pub fn disallow_all() -> Self {
        Self {
            groups: vec![Group {
                agents: vec!["*".to_owned()],
                rules: vec![Rule {
                    allow: false,
                    pattern: "/".to_owned(),
                }],
            }],
        }
    }

    /// Reads the text of a `robots.txt` file. A line that the parser does
    /// not know, for example `Sitemap:`, has no effect. An empty `Disallow:`
    /// is no rule. The parse reads the first [`MAX_SIZE`] bytes of a larger
    /// file, as RFC 9309 permits.
    pub fn parse(text: &str) -> Self {
        // A file that a Windows editor saved can start with a BOM.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        // The limit cuts at the last line end before it, so no rule loses a
        // part of its pattern.
        let text = if text.len() > MAX_SIZE {
            let mut end = MAX_SIZE;
            while !text.is_char_boundary(end) {
                end -= 1;
            }
            let head = &text[..end];
            &head[..head.rfind(['\r', '\n']).unwrap_or(0)]
        } else {
            text
        };
        let mut groups: Vec<Group> = Vec::new();
        // True when the last line was a user agent, so a next user agent
        // joins the same group.
        let mut in_agents = false;
        // RFC 9309 permits CR, LF, and CRLF as a line end.
        for line in text.split(['\r', '\n']) {
            let line = line.split('#').next().unwrap_or_default().trim();
            let Some((key, value)) = line.split_once(':') else {
                continue;
            };
            let (key, value) = (key.trim().to_ascii_lowercase(), value.trim());
            match key.as_str() {
                "user-agent" => {
                    if !in_agents || groups.is_empty() {
                        groups.push(Group::default());
                    }
                    if let Some(group) = groups.last_mut() {
                        group.agents.push(product_token(value));
                    }
                    in_agents = true;
                }
                "allow" | "disallow" => {
                    in_agents = false;
                    if value.is_empty() {
                        continue;
                    }
                    if let Some(group) = groups.last_mut() {
                        group.rules.push(Rule {
                            allow: key == "allow",
                            pattern: normal_encoding(value),
                        });
                    }
                }
                _ => {}
            }
        }
        Self { groups }
    }

    /// The rule that decides about `path` (the path and the query of a URL)
    /// for `user_agent`, or `None` when no rule matches, so the path is
    /// allowed.
    ///
    /// The groups of the product token of `user_agent` apply, for example
    /// `webdiff` for `webdiff/0.1`, else the groups of `*`. The longest
    /// pattern that matches wins, and `Allow` wins on the same length.
    pub fn decision(&self, user_agent: &str, path: &str) -> Option<&Rule> {
        let token = product_token(user_agent);
        let path = normal_encoding(path);
        let named: Vec<&Group> = self
            .groups
            .iter()
            .filter(|group| group.agents.contains(&token))
            .collect();
        let groups = if named.is_empty() {
            self.groups
                .iter()
                .filter(|group| group.agents.iter().any(|agent| agent == "*"))
                .collect()
        } else {
            named
        };
        groups
            .into_iter()
            .flat_map(|group| &group.rules)
            .filter(|rule| rule.matches(&path))
            .max_by_key(|rule| (rule.pattern.len(), rule.allow))
    }

    /// True when the file allows `path` for `user_agent` (see
    /// [`Robots::decision`]).
    pub fn allows(&self, user_agent: &str, path: &str) -> bool {
        self.decision(user_agent, path)
            .is_none_or(|rule| rule.allow)
    }
}

/// The product token of a user agent, in lower case: the characters up to
/// the first one that is not a letter, `_`, or `-`. So `WebDiff/0.1` and
/// `webdiff` match, as RFC 9309 matches the product tokens. `*` stays `*`.
fn product_token(agent: &str) -> String {
    let agent = agent.trim();
    if agent.starts_with('*') {
        return "*".to_owned();
    }
    agent
        .chars()
        .take_while(|c| c.is_ascii_alphabetic() || *c == '_' || *c == '-')
        .collect::<String>()
        .to_ascii_lowercase()
}

/// `text` in one percent-encoding, for the comparison of a pattern with a
/// path (RFC 9309, section 2.2.2): each byte that is not ASCII as `%XX`, an
/// encoded unreserved character (a letter, a digit, `-`, `.`, `_`, or `~`)
/// as the character, and each other `%xx` in upper case. So the rule
/// `Disallow: /über/` matches the path `/%C3%BCber/`, and `/%7Euser`
/// matches `/~user`.
fn normal_encoding(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        let hex = (byte == b'%' && index + 2 < bytes.len())
            .then(|| std::str::from_utf8(&bytes[index + 1..(index + 3).min(bytes.len())]).ok())
            .flatten()
            .filter(|hex| hex.len() == 2)
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(value) = hex {
            if value.is_ascii_alphanumeric() || b"-._~".contains(&value) {
                out.push(char::from(value));
            } else {
                out.push_str(&format!("%{value:02X}"));
            }
            index += 3;
        } else if byte.is_ascii() {
            out.push(char::from(byte));
            index += 1;
        } else {
            out.push_str(&format!("%{byte:02X}"));
            index += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_rule_wins_and_allow_wins_a_tie() {
        let robots = Robots::parse(
            "User-agent: *\nDisallow: /shop\nAllow: /shop/open\nDisallow: /a\nAllow: /a\n",
        );

        assert!(!robots.allows("webdiff", "/shop/cart"));
        assert!(robots.allows("webdiff", "/shop/open/x"));
        assert!(robots.allows("webdiff", "/a"));
        assert_eq!(
            robots
                .decision("webdiff", "/shop/cart")
                .map(Rule::line)
                .as_deref(),
            Some("Disallow: /shop")
        );
    }

    #[test]
    fn the_group_of_the_product_token_wins_over_the_star() {
        let robots = Robots::parse(
            "User-agent: *\nDisallow: /\n\nUser-agent: Other\nUser-agent: WebDiff\nDisallow: /private/\n",
        );

        assert!(robots.allows("webdiff/0.1.0", "/about.html"));
        assert!(!robots.allows("webdiff/0.1.0", "/private/a"));
        assert!(!robots.allows("someone-else/1.0", "/about.html"));
    }

    #[test]
    fn a_star_and_a_dollar_in_a_pattern() {
        let robots = Robots::parse("User-agent: *\nDisallow: /*.pdf$\nDisallow: /tmp*/x\n");

        assert!(!robots.allows("webdiff", "/docs/a.pdf"));
        assert!(robots.allows("webdiff", "/docs/a.pdf?download=1"));
        assert!(!robots.allows("webdiff", "/tmp-2024/x"));
        assert!(robots.allows("webdiff", "/tmp/y"));
    }

    #[test]
    fn a_pattern_with_many_stars_takes_little_time() {
        let pattern = format!("/{}b", "*a".repeat(40));
        let robots = Robots::parse(&format!("User-agent: *\nDisallow: {pattern}\n"));
        let path = format!("/{}", "a".repeat(10_000));

        let start = std::time::Instant::now();
        assert!(robots.allows("webdiff", &path));
        assert!(!robots.allows("webdiff", &format!("{path}b")));
        assert!(
            start.elapsed() < std::time::Duration::from_secs(1),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn the_match_of_a_pattern() {
        let rule = |pattern: &str| Rule {
            allow: false,
            pattern: pattern.to_owned(),
        };
        for (pattern, path, expected) in [
            ("/a", "/abc", true),
            ("/a$", "/abc", false),
            ("/a$", "/a", true),
            ("/*c", "/abc", true),
            ("/*c$", "/abcd", false),
            ("/*b*d", "/abcd", true),
            ("/a*", "/a", true),
            ("/*", "/", true),
            ("/x", "/", false),
            ("*", "", true),
            ("/a*b$", "/aXbYb", true),
        ] {
            assert_eq!(rule(pattern).matches(path), expected, "{pattern} {path}");
        }
    }

    #[test]
    fn a_large_file_is_read_up_to_the_limit() {
        let mut text = String::from("User-agent: *\nDisallow: /first\n");
        text.push_str(&"#".repeat(MAX_SIZE));
        text.push_str("\nDisallow: /after-the-limit\n");

        let robots = Robots::parse(&text);

        assert!(!robots.allows("webdiff", "/first"));
        assert!(robots.allows("webdiff", "/after-the-limit"));
    }

    #[test]
    fn a_bom_cr_line_ends_and_a_version_of_the_agent() {
        let robots = Robots::parse("\u{feff}User-agent: *\rDisallow: /\r");
        assert!(!robots.allows("webdiff/0.1", "/a.html"));

        let robots =
            Robots::parse("User-agent: WebDiff/1.0\nDisallow: /\n\nUser-agent: *\nDisallow:\n");
        assert!(!robots.allows("webdiff/0.1", "/a.html"));
        assert!(robots.allows("other/1", "/a.html"));
    }

    #[test]
    fn a_rule_and_a_path_compare_in_one_encoding() {
        let robots = Robots::parse("User-agent: *\nDisallow: /über/\nDisallow: /%7euser\n");

        assert!(!robots.allows("webdiff", "/%C3%BCber/a.html"));
        assert!(!robots.allows("webdiff", "/%c3%bcber/a.html"));
        assert!(!robots.allows("webdiff", "/~user/a"));
        assert!(robots.allows("webdiff", "/uber/a.html"));
    }

    #[test]
    fn the_limit_cuts_at_a_line_end() {
        let mut text = String::from("User-agent: *\n");
        text.push_str(&"#".repeat(MAX_SIZE - text.len() - 10));
        text.push_str("\nDisallow: /private-area/\n");

        let robots = Robots::parse(&text);

        // The rule crosses the limit, so it is not in the parse at all.
        assert!(robots.allows("webdiff", "/privacy.html"));
        assert!(robots.allows("webdiff", "/private-area/a"));
    }

    #[test]
    fn an_empty_file_or_an_empty_disallow_allows_each_path() {
        assert!(Robots::parse("").allows("webdiff", "/"));
        let robots = Robots::parse(
            "User-agent: *\nDisallow:\n# comment\nSitemap: https://a.example/s.xml\n",
        );
        assert!(robots.allows("webdiff", "/"));
        assert_eq!(robots.decision("webdiff", "/"), None);
    }
}
