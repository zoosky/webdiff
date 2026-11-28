//! The route table of a fixture site.
//!
//! A site can define the behaviors that static files cannot give in an
//! optional `_routes.toml` file in its directory:
//!
//! ```toml
//! [[redirect]]
//! from = "/de/produkte/"
//! to = "/de/products/"
//! status = 301
//!
//! [[status]]
//! path = "/error"
//! code = 500
//!
//! [[status]]
//! path = "/themed-404"
//! code = 404
//! body = "_themed-404.html"
//!
//! [[delay]]
//! path = "/slow.html"
//! ms = 400
//!
//! [[truncate]]
//! path = "/truncated.html"
//! after_bytes = 100
//!
//! [basic_auth]
//! user = "review"
//! password = "fixture"
//! ```
//!
//! In a redirect target, `{{origin}}` is the origin of the request, and
//! `{{port}}` is the port of the server, for example for a target on an
//! other host name of the same server: `http://localhost:{{port}}/new.html`.
//!
//! A redirect target with letters outside ASCII goes out as raw UTF-8 bytes
//! in the `Location` header, as many servers send it.
//!
//! A status rule answers with a short HTML page, or with the file `body` of
//! the site directory, for example a large themed error page.
//!
//! Each rule matches one exact request path. The server applies them in this
//! order: Basic Auth (the whole site), redirect, status, delay, and truncate.
//! An unknown key, a redirect status that is not a redirect, or a path with
//! two rules of the same kind is an error, so a typing error in a fixture
//! cannot pass silently.

use std::collections::HashMap;
use std::path::Path;
use std::time::Duration;

use axum::http::StatusCode;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;

use crate::Error;

/// The name of the route table file in a site directory.
pub const ROUTES_FILE: &str = "_routes.toml";

/// The redirect status codes that a `[[redirect]]` rule accepts.
const REDIRECT_CODES: [u16; 5] = [301, 302, 303, 307, 308];

/// The parsed and checked route table of one site.
#[derive(Debug, Default)]
pub(crate) struct Routes {
    redirects: HashMap<String, (StatusCode, String)>,
    /// The status of each path, and the file of its body, if the rule names
    /// one.
    statuses: HashMap<String, (StatusCode, Option<String>)>,
    delays: HashMap<String, Duration>,
    truncates: HashMap<String, usize>,
    /// The complete expected `Authorization` header value, for example
    /// `Basic cmV2aWV3OmZpeHR1cmU=`.
    basic_auth: Option<String>,
}

/// The file format of `_routes.toml`.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RouteFile {
    #[serde(default)]
    redirect: Vec<RedirectRule>,
    #[serde(default)]
    status: Vec<StatusRule>,
    #[serde(default)]
    delay: Vec<DelayRule>,
    #[serde(default)]
    truncate: Vec<TruncateRule>,
    basic_auth: Option<BasicAuthRule>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RedirectRule {
    from: String,
    to: String,
    status: u16,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StatusRule {
    path: String,
    code: u16,
    /// A file of the site directory for the body.
    #[serde(default)]
    body: Option<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DelayRule {
    path: String,
    ms: u64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TruncateRule {
    path: String,
    after_bytes: usize,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BasicAuthRule {
    user: String,
    password: String,
}

impl Routes {
    /// Loads `_routes.toml` from `site_dir`. A site with no route table has
    /// no rules.
    ///
    /// # Errors
    ///
    /// [`Error::Routes`] when the file cannot be read or is not a valid
    /// route table.
    pub(crate) fn load(site_dir: &Path) -> Result<Self, Error> {
        let path = site_dir.join(ROUTES_FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let text = std::fs::read_to_string(&path).map_err(|e| Error::Routes {
            path: path.clone(),
            message: e.to_string(),
        })?;
        Self::parse(&text).map_err(|message| Error::Routes { path, message })
    }

    /// Parses and checks the text of a route table.
    fn parse(text: &str) -> Result<Self, String> {
        let file: RouteFile = toml::from_str(text).map_err(|e| e.to_string())?;
        let mut routes = Self::default();

        for rule in file.redirect {
            if !REDIRECT_CODES.contains(&rule.status) {
                return Err(format!(
                    "redirect from {:?}: status {} is not a redirect status ({REDIRECT_CODES:?})",
                    rule.from, rule.status
                ));
            }
            let code = status_code(rule.status)?;
            insert_once(
                &mut routes.redirects,
                "redirect",
                rule.from,
                (code, rule.to),
            )?;
        }
        for rule in file.status {
            let code = status_code(rule.code)?;
            insert_once(&mut routes.statuses, "status", rule.path, (code, rule.body))?;
        }
        for rule in file.delay {
            insert_once(
                &mut routes.delays,
                "delay",
                rule.path,
                Duration::from_millis(rule.ms),
            )?;
        }
        for rule in file.truncate {
            insert_once(
                &mut routes.truncates,
                "truncate",
                rule.path,
                rule.after_bytes,
            )?;
        }
        routes.basic_auth = file.basic_auth.map(|auth| {
            let credentials = STANDARD.encode(format!("{}:{}", auth.user, auth.password));
            format!("Basic {credentials}")
        });
        Ok(routes)
    }

    /// The redirect status and target of `path`, if a rule defines one.
    pub(crate) fn redirect(&self, path: &str) -> Option<&(StatusCode, String)> {
        self.redirects.get(path)
    }

    /// The status code of `path`, if a rule defines one.
    pub(crate) fn status(&self, path: &str) -> Option<(StatusCode, Option<&str>)> {
        self.statuses
            .get(path)
            .map(|(code, body)| (*code, body.as_deref()))
    }

    /// The extra delay of `path`. Zero when no rule defines one.
    pub(crate) fn delay(&self, path: &str) -> Duration {
        self.delays.get(path).copied().unwrap_or_default()
    }

    /// The number of body bytes after which the server closes the
    /// connection, if a rule defines it for `path`.
    pub(crate) fn truncate(&self, path: &str) -> Option<usize> {
        self.truncates.get(path).copied()
    }

    /// The expected `Authorization` header value, when the site uses Basic
    /// Auth.
    pub(crate) fn basic_auth(&self) -> Option<&str> {
        self.basic_auth.as_deref()
    }
}

fn status_code(code: u16) -> Result<StatusCode, String> {
    StatusCode::from_u16(code).map_err(|_| format!("{code} is not a valid HTTP status code"))
}

/// Inserts a rule, or fails when the path already has a rule of this kind.
fn insert_once<V>(
    map: &mut HashMap<String, V>,
    kind: &str,
    path: String,
    value: V,
) -> Result<(), String> {
    if !path.starts_with('/') {
        return Err(format!("{kind} path {path:?} must start with '/'"));
    }
    if map.contains_key(&path) {
        return Err(format!("{kind} path {path:?} has more than one rule"));
    }
    map.insert(path, value);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_rule_kind() {
        let routes = Routes::parse(
            r#"
            [[redirect]]
            from = "/a"
            to = "/b"
            status = 308

            [[status]]
            path = "/gone"
            code = 410

            [[delay]]
            path = "/slow"
            ms = 250

            [[truncate]]
            path = "/cut"
            after_bytes = 7

            [basic_auth]
            user = "review"
            password = "fixture"
            "#,
        )
        .expect("valid route table");

        assert_eq!(
            routes.redirect("/a"),
            Some(&(StatusCode::PERMANENT_REDIRECT, "/b".to_owned()))
        );
        assert_eq!(routes.status("/gone"), Some((StatusCode::GONE, None)));
        assert_eq!(routes.delay("/slow"), Duration::from_millis(250));
        assert_eq!(routes.delay("/other"), Duration::ZERO);
        assert_eq!(routes.truncate("/cut"), Some(7));
        // "review:fixture" in base64.
        assert_eq!(routes.basic_auth(), Some("Basic cmV2aWV3OmZpeHR1cmU="));
    }

    #[test]
    fn an_empty_table_has_no_rules() {
        let routes = Routes::parse("").expect("an empty table is valid");
        assert!(routes.redirect("/").is_none());
        assert!(routes.basic_auth().is_none());
    }

    #[test]
    fn rejects_an_unknown_key() {
        let error = Routes::parse("[[status]]\npath = \"/x\"\ncode = 500\ncolor = \"red\"\n")
            .expect_err("an unknown key is an error");
        assert!(error.contains("color"), "{error}");
    }

    #[test]
    fn rejects_a_redirect_status_that_is_not_a_redirect() {
        let error = Routes::parse("[[redirect]]\nfrom = \"/a\"\nto = \"/b\"\nstatus = 200\n")
            .expect_err("200 is not a redirect");
        assert!(error.contains("not a redirect status"), "{error}");
    }

    #[test]
    fn rejects_two_rules_of_one_kind_for_one_path() {
        let error =
            Routes::parse("[[delay]]\npath = \"/a\"\nms = 1\n\n[[delay]]\npath = \"/a\"\nms = 2\n")
                .expect_err("a duplicate path is an error");
        assert!(error.contains("more than one rule"), "{error}");
    }

    #[test]
    fn rejects_a_path_without_a_leading_slash() {
        let error = Routes::parse("[[status]]\npath = \"error\"\ncode = 500\n")
            .expect_err("a relative path is an error");
        assert!(error.contains("must start with '/'"), "{error}");
    }
}
