//! A load test plan for [driller](https://github.com/zoosky/driller) from
//! the pages of a crawl (f0021). The feature `plan`, on by default, gives
//! this module.
//!
//! A migration also needs a load test of the new site before the cutover. A
//! crawl knows the pages of the site, so [`Plan::to_yaml`] writes them as a
//! plan of driller (`benchmark.yml`): one request for each page, with its
//! path and query, against the origin of the site.
//!
//! The plan has no secret. For a site behind Basic Auth, each request gets
//! the header `Authorization: 'Basic {{ WEBDIFF_BASIC_AUTH }}'`, and driller
//! takes the value from the environment variable [`BASIC_AUTH_VARIABLE`].
//!
//! # Example
//!
//! ```
//! use webdiff::plan::Plan;
//! use webdiff::url::Url;
//!
//! let url = |text: &str| Url::parse(text).unwrap();
//! let origin = url("https://www.new.example/");
//! let pages = [url("https://www.new.example/"), url("https://www.new.example/about.html")];
//! let yaml = Plan::new(&origin, pages.iter()).with_users(4).to_yaml();
//! assert!(yaml.contains("base: 'https://www.new.example'"));
//! assert!(yaml.contains("      url: '/about.html'"));
//! ```

use std::collections::HashSet;
use std::fmt::Write as _;

use url::Url;

/// The environment variable of the Basic Auth of a plan. It has the Base64
/// form of `user:password`, for example the output of
/// `printf 'user:password' | base64`.
pub const BASIC_AUTH_VARIABLE: &str = "WEBDIFF_BASIC_AUTH";

/// A load test plan for driller.
#[derive(Clone, Debug)]
pub struct Plan {
    /// The origin of the site, with no credentials.
    base: Url,
    /// The path and the query of each request, in order, each one time.
    paths: Vec<String>,
    /// The `iterations` of the plan, or `None` for the default of driller
    /// (1).
    iterations: Option<u32>,
    /// The `concurrency` of the plan, or `None` for the default of driller.
    users: Option<u32>,
    /// True when each request gets the header of [`BASIC_AUTH_VARIABLE`].
    basic_auth: bool,
}

impl Plan {
    /// The plan of the pages on the origin of `origin`, in their order. A
    /// page on an other origin does not count, and a page that comes two
    /// times counts one time. The fragment of a page does not count.
    pub fn new<'a>(origin: &Url, pages: impl IntoIterator<Item = &'a Url>) -> Self {
        let mut base = origin.clone();
        // An origin URL can have credentials, so these calls do not fail.
        let _ = base.set_username("");
        let _ = base.set_password(None);
        base.set_path("");
        base.set_query(None);
        base.set_fragment(None);
        let mut seen = HashSet::new();
        // The `url` crate keeps a `{` and a `}` of a query, so they are
        // encoded before the check of the duplicates.
        let paths = pages
            .into_iter()
            .filter(|page| page.origin() == origin.origin())
            .map(|page| match page.query() {
                Some(query) => format!("{}?{query}", page.path()),
                None => page.path().to_owned(),
            })
            .map(|path| path.replace('{', "%7B").replace('}', "%7D"))
            .filter(|path| seen.insert(path.clone()))
            .collect();
        Self {
            base,
            paths,
            iterations: None,
            users: None,
            basic_auth: false,
        }
    }

    /// Sets the `iterations` of the plan: how many times driller runs it.
    pub fn with_iterations(mut self, iterations: u32) -> Self {
        self.iterations = Some(iterations);
        self
    }

    /// Sets the `concurrency` of the plan: how many iterations run at the
    /// same time. driller refuses a concurrency higher than the number of
    /// iterations. So the plan has at least `users` iterations: one for each
    /// user, when no number of iterations is given.
    pub fn with_users(mut self, users: u32) -> Self {
        self.users = Some(users);
        self
    }

    /// Gives each request the header of Basic Auth from
    /// [`BASIC_AUTH_VARIABLE`], with `basic_auth`.
    pub fn with_basic_auth(mut self, basic_auth: bool) -> Self {
        self.basic_auth = basic_auth;
        self
    }

    /// The number of requests of the plan.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    /// True when the plan has no request.
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// The origin of the requests, as the `base` of the plan.
    pub fn base(&self) -> &str {
        self.base.as_str().trim_end_matches('/')
    }

    /// The plan as the YAML of driller. Each value is a single-quoted YAML
    /// string. A `{` or a `}` of a path is percent-encoded, so driller does
    /// not read it as the start of a `{{ }}` template. A plan with no
    /// request has the empty list `plan: []`.
    pub fn to_yaml(&self) -> String {
        // A write to a String does not fail.
        let mut out = String::from("---\n");
        let _ = writeln!(
            out,
            "# A load test plan for driller (https://github.com/zoosky/driller), from a"
        );
        let requests = if self.len() == 1 {
            "1 request".to_owned()
        } else {
            format!("{} requests", self.len())
        };
        let _ = writeln!(out, "# crawl of {} with webdiff: {requests}.", self.base());
        if self.basic_auth {
            let _ = writeln!(
                out,
                "# Set {BASIC_AUTH_VARIABLE} to the Base64 form of user:password."
            );
        }
        let _ = writeln!(out, "base: {}", quoted(self.base()));
        let iterations = match (self.iterations, self.users) {
            (iterations, Some(users)) => Some(iterations.unwrap_or(users).max(users)),
            (iterations, None) => iterations,
        };
        if let Some(iterations) = iterations {
            let _ = writeln!(out, "iterations: {iterations}");
        }
        if let Some(users) = self.users {
            let _ = writeln!(out, "concurrency: {users}");
        }
        if self.paths.is_empty() {
            out.push_str("plan: []\n");
            return out;
        }
        out.push_str("plan:\n");
        for path in &self.paths {
            let path = quoted(path);
            let _ = writeln!(out, "  - name: {path}");
            out.push_str("    request:\n");
            let _ = writeln!(out, "      url: {path}");
            if self.basic_auth {
                out.push_str("      headers:\n");
                let _ = writeln!(
                    out,
                    "        Authorization: 'Basic {{{{ {BASIC_AUTH_VARIABLE} }}}}'"
                );
            }
        }
        out
    }
}

/// `text` as a single-quoted YAML string: a `'` becomes `''`.
fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', "''"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn a_plan_has_one_request_for_each_page_of_the_origin() {
        let origin = url("https://review:secret@staging.example/");
        let pages = [
            url("https://staging.example/"),
            url("https://staging.example/about.html"),
            url("https://staging.example/search?q=a#top"),
            // A page two times, and a page on an other origin.
            url("https://staging.example/about.html"),
            url("https://cdn.example/a.html"),
        ];

        let yaml = Plan::new(&origin, pages.iter())
            .with_iterations(4)
            .with_users(2)
            .to_yaml();

        assert_eq!(
            yaml,
            "---
# A load test plan for driller (https://github.com/zoosky/driller), from a
# crawl of https://staging.example with webdiff: 3 requests.
base: 'https://staging.example'
iterations: 4
concurrency: 2
plan:
  - name: '/'
    request:
      url: '/'
  - name: '/about.html'
    request:
      url: '/about.html'
  - name: '/search?q=a'
    request:
      url: '/search?q=a'
"
        );
        assert!(!yaml.contains("secret"));
    }

    #[test]
    fn a_plan_with_basic_auth_names_the_variable_and_no_secret() {
        let origin = url("https://review:secret@staging.example/");
        let pages = [url("https://staging.example/about.html")];

        let yaml = Plan::new(&origin, pages.iter())
            .with_basic_auth(true)
            .to_yaml();

        assert!(yaml.contains("# Set WEBDIFF_BASIC_AUTH to the Base64 form of user:password.\n"));
        assert!(
            yaml.contains(
                "      headers:\n        Authorization: 'Basic {{ WEBDIFF_BASIC_AUTH }}'\n"
            )
        );
        assert!(!yaml.contains("secret") && !yaml.contains("review"));
    }

    #[test]
    fn a_quote_and_a_brace_of_a_path_are_safe() {
        let origin = url("https://www.example.com/");
        let pages = [url("https://www.example.com/it's/{{a}}.html")];

        let yaml = Plan::new(&origin, pages.iter()).to_yaml();

        assert!(
            yaml.contains("      url: '/it''s/%7B%7Ba%7D%7D.html'\n"),
            "{yaml}"
        );
        assert!(!yaml.contains("{{a}}"));
    }

    #[test]
    fn a_plan_of_no_page_is_empty() {
        let origin = url("https://www.example.com/");
        let plan = Plan::new(&origin, std::iter::empty());
        assert!(plan.is_empty());
        assert_eq!(plan.len(), 0);
        // A list, not null: driller can read it.
        assert!(plan.to_yaml().ends_with("\nplan: []\n"));
    }

    #[test]
    fn the_plan_has_at_least_one_iteration_for_each_user() {
        let origin = url("https://www.example.com/");
        let pages = [url("https://www.example.com/")];
        let plan = |iterations: Option<u32>| {
            let plan = Plan::new(&origin, pages.iter()).with_users(4);
            match iterations {
                Some(iterations) => plan.with_iterations(iterations),
                None => plan,
            }
            .to_yaml()
        };

        assert!(plan(None).contains("\niterations: 4\nconcurrency: 4\n"));
        assert!(plan(Some(2)).contains("\niterations: 4\nconcurrency: 4\n"));
        assert!(plan(Some(10)).contains("\niterations: 10\nconcurrency: 4\n"));
    }

    #[test]
    fn two_forms_of_a_brace_in_a_query_are_one_request() {
        let origin = url("https://www.example.com/");
        let pages = [
            url("https://www.example.com/s?q={x}"),
            url("https://www.example.com/s?q=%7Bx%7D"),
        ];

        let plan = Plan::new(&origin, pages.iter());

        assert_eq!(plan.len(), 1);
        assert!(
            plan.to_yaml()
                .contains("# crawl of https://www.example.com with webdiff: 1 request.\n")
        );
    }
}
