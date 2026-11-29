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
fn matches_from(pattern: &[u8], path: &[u8], anchored: bool) -> bool {
    match pattern.split_first() {
        None => !anchored || path.is_empty(),
        Some((b'*', rest)) => {
            (0..=path.len()).any(|skip| matches_from(rest, &path[skip..], anchored))
        }
        Some((first, rest)) => path
            .split_first()
            .is_some_and(|(byte, path)| byte == first && matches_from(rest, path, anchored)),
    }
}

impl Robots {
    /// Reads the text of a `robots.txt` file. A line that the parser does
    /// not know, for example `Sitemap:`, has no effect. An empty `Disallow:`
    /// is no rule.
    pub fn parse(text: &str) -> Self {
        let mut groups: Vec<Group> = Vec::new();
        // True when the last line was a user agent, so a next user agent
        // joins the same group.
        let mut in_agents = false;
        for line in text.lines() {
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
                        group.agents.push(value.to_ascii_lowercase());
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
                            pattern: value.to_owned(),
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
        let token = user_agent
            .split(['/', ' '])
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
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
            .filter(|rule| rule.matches(path))
            .max_by_key(|rule| (rule.pattern.len(), rule.allow))
    }

    /// True when the file allows `path` for `user_agent` (see
    /// [`Robots::decision`]).
    pub fn allows(&self, user_agent: &str, path: &str) -> bool {
        self.decision(user_agent, path)
            .is_none_or(|rule| rule.allow)
    }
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
    fn an_empty_file_or_an_empty_disallow_allows_each_path() {
        assert!(Robots::parse("").allows("webdiff", "/"));
        let robots = Robots::parse(
            "User-agent: *\nDisallow:\n# comment\nSitemap: https://a.example/s.xml\n",
        );
        assert!(robots.allows("webdiff", "/"));
        assert_eq!(robots.decision("webdiff", "/"), None);
    }
}
