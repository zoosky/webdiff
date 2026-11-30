//! The options of one site: the command line over the `crawl` section of the
//! site (`sites.old.crawl` or `sites.new.crawl`), over the `crawl` section of
//! the file (f0007, f0008).
//!
//! The user decided on 2026-11-29 that the old site and the new site of a
//! CMS migration have different credentials:
//!
//! - The credentials of `--header`, `--cookie`, and the `crawl` section go
//!   only to the new site. A header with no credentials goes to both sites.
//! - `--old-header`, `--old-cookie`, and `sites.old.crawl` give the
//!   credentials of the old site.

use webdiff::reqwest::header::COOKIE;
use webdiff::url::Url;

use super::{Crawl, Project};
use crate::options::Cli;
use crate::options::access::Header;

/// The site of a crawl or a check.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Site {
    /// The site before the migration: `OLD` of `webdiff site`, and the
    /// source of the old URLs of `webdiff redirects`.
    Old,
    /// The site after the migration: `NEW` of `webdiff site`, and `--host`
    /// of `webdiff redirects`.
    New,
}

impl Project {
    /// The options for `site`, from `cmd`, the options of the command line.
    /// `None` is a command with one site, `webdiff crawl`: it gets the `crawl`
    /// section of the file and each credential.
    ///
    /// `start` is the URL that the options are for, for example `NEW` of the
    /// command line, or `None` for no request. The credentials of the section
    /// of a site go only to a URL on the origin of the `url` of that site, as
    /// its `basic_auth` does. So a URL of the command line on an other origin
    /// does not get them.
    ///
    /// An option of the command line overrides the same value of the file,
    /// and a key of the section of the site overrides the same key of
    /// `crawl`. A header overrides the header with the same name. The cookies
    /// are one setting: a cookie, also a `Cookie` header, replaces each cookie
    /// of a lower layer.
    pub fn cli_for(&self, site: Option<Site>, cmd: &Cli, start: Option<&Url>) -> Cli {
        let mut cli = cmd.clone();
        if site == Some(Site::Old) {
            cli.headers = merge(&cmd.old_headers, &public(&cmd.headers));
            cli.cookies.clone_from(&cmd.old_cookies);
        }
        cli.old_headers.clear();
        cli.old_cookies.clear();
        let file = match site {
            None => self.crawl.clone(),
            Some(site) => {
                let url = match site {
                    Site::Old => self.old.as_ref(),
                    Site::New => self.new.as_ref(),
                };
                let own = self.section(site);
                let own = match (url, start) {
                    (Some(url), Some(start)) if url.origin() == start.origin() => own.clone(),
                    _ => own.public(),
                };
                match site {
                    Site::New => own.over(&self.crawl),
                    Site::Old => own.over(&self.crawl.public()),
                }
            }
        };
        file.apply_to(&mut cli);
        cli
    }
}

impl Project {
    /// The `crawl` section of `site`: `sites.old.crawl` or `sites.new.crawl`.
    pub fn section(&self, site: Site) -> &Crawl {
        match site {
            Site::Old => &self.old_crawl,
            Site::New => &self.new_crawl,
        }
    }
}

impl Crawl {
    /// The section with no credentials: no cookie, and no header with
    /// credentials. The old site gets the `crawl` section of the file in this
    /// form.
    fn public(&self) -> Self {
        Self {
            headers: self.headers.as_deref().map(public),
            cookie: None,
            ..self.clone()
        }
    }

    /// `self` over `under`: each key of `self`, else the key of `under`. The
    /// headers merge by name, and a cookie of `self` replaces each cookie of
    /// `under`. A `cookie` key of `self` sets the cookies, also an empty
    /// list: `cookie: []` sends no cookie.
    fn over(&self, under: &Self) -> Self {
        let cookie = self.cookie.is_some() || has_cookie(None, self.headers.as_deref());
        let under_headers = under
            .headers
            .as_deref()
            .map(|headers| without_cookie(headers, cookie));
        let headers = match (&self.headers, under_headers) {
            (Some(own), Some(under)) => Some(merge(own, &under)),
            (Some(own), None) => Some(own.clone()),
            (None, under) => under,
        };
        Self {
            limit: self.limit.or(under.limit),
            delay_ms: self.delay_ms.or(under.delay_ms),
            depth: self.depth.or(under.depth),
            tld: self.tld.or(under.tld),
            exclude: self.exclude.clone().or_else(|| under.exclude.clone()),
            accept_invalid_certs: self.accept_invalid_certs.or(under.accept_invalid_certs),
            include: self.include.clone().or_else(|| under.include.clone()),
            concurrency: self.concurrency.or(under.concurrency),
            user_agent: self.user_agent.clone().or_else(|| under.user_agent.clone()),
            ignore_robots: self.ignore_robots.or(under.ignore_robots),
            from_sitemap: self.from_sitemap.or(under.from_sitemap),
            headers,
            cookie: if cookie {
                self.cookie.clone()
            } else {
                under.cookie.clone()
            },
            resolve: self.resolve.clone().or_else(|| under.resolve.clone()),
        }
    }

    /// Gives `cli` the values of the section that its options do not set. A
    /// flag of the command line can only turn a switch on, so `tld: true` in
    /// the file stays on.
    fn apply_to(&self, cli: &mut Cli) {
        cli.limit = cli.limit.or(self.limit);
        cli.delay = cli.delay.or(self.delay_ms);
        cli.depth = cli.depth.or(self.depth);
        cli.tld |= self.tld.unwrap_or(false);
        cli.accept_invalid_certs |= self.accept_invalid_certs.unwrap_or(false);
        if cli.exclude.is_empty()
            && let Some(exclude) = &self.exclude
        {
            cli.exclude.clone_from(exclude);
        }
        if cli.include.is_empty()
            && let Some(include) = &self.include
        {
            cli.include.clone_from(include);
        }
        cli.concurrency = cli.concurrency.or(self.concurrency);
        if cli.user_agent.is_none() {
            cli.user_agent.clone_from(&self.user_agent);
        }
        cli.ignore_robots |= self.ignore_robots.unwrap_or(false);
        cli.from_sitemap |= self.from_sitemap.unwrap_or(false);
        // A cookie of the command line replaces each cookie of the file, so
        // the two do not give the error "not both".
        let cookie = has_cookie(Some(&cli.cookies), Some(&cli.headers));
        if let Some(headers) = &self.headers {
            cli.headers = merge(&cli.headers, &without_cookie(headers, cookie));
        }
        if !cookie && let Some(cookies) = &self.cookie {
            cli.cookies.clone_from(cookies);
        }
        if cli.resolve.is_empty()
            && let Some(resolve) = &self.resolve
        {
            cli.resolve.clone_from(resolve);
        }
    }
}

/// The headers of `top`, and each header of `under` with an other name. So a
/// header of `top` overrides the header of `under` with the same name.
fn merge(top: &[Header], under: &[Header]) -> Vec<Header> {
    let mut headers: Vec<Header> = under
        .iter()
        .filter(|header| top.iter().all(|other| other.name != header.name))
        .cloned()
        .collect();
    headers.extend(top.iter().cloned());
    headers
}

/// The headers with no credentials (see [`Header::is_credential`]).
fn public(headers: &[Header]) -> Vec<Header> {
    headers
        .iter()
        .filter(|header| !header.is_credential())
        .cloned()
        .collect()
}

/// `headers` with no `Cookie` header when `drop` is true.
fn without_cookie(headers: &[Header], drop: bool) -> Vec<Header> {
    headers
        .iter()
        .filter(|header| !(drop && header.name == COOKIE))
        .cloned()
        .collect()
}

/// True when a layer has a cookie: an item of `cookies`, or a `Cookie`
/// header.
fn has_cookie(cookies: Option<&[String]>, headers: Option<&[Header]>) -> bool {
    cookies.is_some_and(|cookies| !cookies.is_empty())
        || headers.is_some_and(|headers| headers.iter().any(|header| header.name == COOKIE))
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::options::access::parse_header;

    /// The command line `args`, before `site OLD NEW`.
    fn cli(args: &[&str]) -> Cli {
        let mut all = vec!["webdiff"];
        all.extend(args);
        all.extend(["site", "http://a.example/", "http://b.example/"]);
        Cli::parse_from(all)
    }

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    fn headers(texts: &[&str]) -> Vec<Header> {
        texts
            .iter()
            .map(|text| parse_header(text).unwrap())
            .collect()
    }

    /// The headers of `cli` as `name: value` texts, sorted.
    fn texts(cli: &Cli) -> Vec<String> {
        let mut texts: Vec<String> = cli
            .headers
            .iter()
            .map(|header| format!("{}: {}", header.name, header.value.to_str().unwrap()))
            .collect();
        texts.sort();
        texts
    }

    #[test]
    fn the_credentials_of_the_command_line_go_only_to_the_new_site() {
        let cmd = cli(&[
            "-H",
            "X-Debug: 1",
            "-H",
            "Authorization: Bearer new",
            "--cookie",
            "new=1",
            "--old-header",
            "Authorization: Bearer old",
            "--old-cookie",
            "old=1",
        ]);
        let project = Project::default();

        let old = project.cli_for(Some(Site::Old), &cmd, None);
        let new = project.cli_for(Some(Site::New), &cmd, None);

        assert_eq!(texts(&old), ["authorization: Bearer old", "x-debug: 1"]);
        assert_eq!(old.cookies, ["old=1"]);
        assert_eq!(texts(&new), ["authorization: Bearer new", "x-debug: 1"]);
        assert_eq!(new.cookies, ["new=1"]);
        assert!(old.old_headers.is_empty() && new.old_cookies.is_empty());
    }

    #[test]
    fn the_section_of_a_site_overrides_the_crawl_section() {
        let project = Project {
            crawl: Crawl {
                limit: Some(100),
                headers: Some(headers(&["X-Debug: 1", "Authorization: Bearer common"])),
                cookie: Some(vec!["common=1".to_owned()]),
                ..Crawl::default()
            },
            old_crawl: Crawl {
                limit: Some(5),
                headers: Some(headers(&["Authorization: Bearer old"])),
                ..Crawl::default()
            },
            new_crawl: Crawl {
                headers: Some(headers(&["X-Debug: 2"])),
                ..Crawl::default()
            },
            old: Some(url("https://www.old.example/")),
            new: Some(url("https://staging.new.example/")),
            ..Project::default()
        };
        let cmd = cli(&[]);

        let old = project.cli_for(Some(Site::Old), &cmd, project.old.as_ref());
        let new = project.cli_for(Some(Site::New), &cmd, project.new.as_ref());

        assert_eq!(old.limit, Some(5));
        assert_eq!(new.limit, Some(100));
        // The credentials of `crawl` go only to the new site.
        assert_eq!(texts(&old), ["authorization: Bearer old", "x-debug: 1"]);
        assert!(old.cookies.is_empty());
        assert_eq!(texts(&new), ["authorization: Bearer common", "x-debug: 2"]);
        assert_eq!(new.cookies, ["common=1"]);
    }

    #[test]
    fn a_cookie_replaces_each_cookie_of_a_lower_layer() {
        let project = Project {
            crawl: Crawl {
                headers: Some(headers(&["Cookie: common=1"])),
                ..Crawl::default()
            },
            new_crawl: Crawl {
                cookie: Some(vec!["site=1".to_owned()]),
                ..Crawl::default()
            },
            new: Some(url("https://staging.new.example/")),
            ..Project::default()
        };
        let start = project.new.clone();

        let new = project.cli_for(Some(Site::New), &cli(&[]), start.as_ref());
        assert!(texts(&new).is_empty(), "{:?}", texts(&new));
        assert_eq!(new.cookies, ["site=1"]);

        let new = project.cli_for(
            Some(Site::New),
            &cli(&["-H", "Cookie: cli=1"]),
            start.as_ref(),
        );
        assert_eq!(texts(&new), ["cookie: cli=1"]);
        assert!(new.cookies.is_empty());
    }

    #[test]
    fn the_credentials_of_a_section_go_only_to_the_origin_of_its_site() {
        let project = Project {
            new_crawl: Crawl {
                limit: Some(5),
                headers: Some(headers(&["Authorization: Bearer staging", "X-Debug: 1"])),
                cookie: Some(vec!["session=1".to_owned()]),
                ..Crawl::default()
            },
            new: Some(url("https://staging.new.example/")),
            ..Project::default()
        };
        let cmd = cli(&[]);

        // A path of the same origin gets the credentials.
        let same = project.cli_for(
            Some(Site::New),
            &cmd,
            Some(&url("https://staging.new.example/de/")),
        );
        assert_eq!(
            texts(&same),
            ["authorization: Bearer staging", "x-debug: 1"]
        );
        assert_eq!(same.cookies, ["session=1"]);

        // A URL of an other origin, for example NEW of the command line, gets
        // the other settings only.
        for start in [Some(url("https://other.example/")), None] {
            let other = project.cli_for(Some(Site::New), &cmd, start.as_ref());
            assert_eq!(texts(&other), ["x-debug: 1"], "{start:?}");
            assert!(other.cookies.is_empty());
            assert_eq!(other.limit, Some(5));
        }
    }

    #[test]
    fn an_empty_cookie_list_of_a_section_sends_no_cookie() {
        let project = Project {
            crawl: Crawl {
                cookie: Some(vec!["shared=1".to_owned()]),
                headers: Some(headers(&["Cookie: shared=2"])),
                ..Crawl::default()
            },
            new_crawl: Crawl {
                cookie: Some(Vec::new()),
                ..Crawl::default()
            },
            new: Some(url("https://staging.new.example/")),
            ..Project::default()
        };

        let new = project.cli_for(Some(Site::New), &cli(&[]), project.new.as_ref());

        assert!(new.cookies.is_empty(), "{:?}", new.cookies);
        assert!(texts(&new).is_empty(), "{:?}", texts(&new));
    }

    #[test]
    fn a_command_with_one_site_gets_the_crawl_section() {
        let project = Project {
            crawl: Crawl {
                cookie: Some(vec!["common=1".to_owned()]),
                ..Crawl::default()
            },
            old_crawl: Crawl {
                limit: Some(5),
                ..Crawl::default()
            },
            ..Project::default()
        };

        let one = project.cli_for(None, &cli(&[]), None);

        assert_eq!(one.cookies, ["common=1"]);
        assert_eq!(one.limit, None);
    }
}
