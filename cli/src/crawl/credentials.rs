//! The credentials of a start URL with a user name and a password, for
//! example of a staging site behind Basic Auth (b0021).
//!
//! `spider` removes the credentials from each link that it finds on a page,
//! and reqwest sends Basic Auth only for a URL with credentials. So only the
//! start URL had Basic Auth. The link callback of [`apply`] gives each link
//! on the origin of the start URL the credentials of the start URL, before
//! its request. A link to an other origin gets none, so the credentials do
//! not leave the start origin.

use std::sync::Arc;

use spider::CaseInsensitiveString;
use spider::website::Website;
use webdiff::url::Url;

/// Gives the requests of `website` the credentials of `start`, when `start`
/// has a user name or a password. `spider` calls the callback in the task
/// of each request, after its checks: the visited URLs keep the form with no
/// credentials, and the request gets the form with them.
pub fn apply(website: &mut Website, start: &Url) {
    if start.username().is_empty() && start.password().is_none() {
        return;
    }
    let start = start.clone();
    website.with_on_link_find_callback(Some(Arc::new(
        move |link: CaseInsensitiveString, html: Option<String>| (with_start(&start, link), html),
    )));
}

/// `link` with the credentials of `start`, when `link` is on the origin of
/// `start` and has none. Else `link` as it is.
fn with_start(start: &Url, link: CaseInsensitiveString) -> CaseInsensitiveString {
    match Url::parse(link.inner()) {
        Ok(mut url) if url.origin() == start.origin() => {
            with_credentials_of(&mut url, start);
            CaseInsensitiveString::from(url.as_str())
        }
        _ => link,
    }
}

/// Gives `url` the user name and the password of `from`, when `url` has
/// none. Call it only for two URLs on the same origin.
pub fn with_credentials_of(url: &mut Url, from: &Url) {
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

    fn link(text: &str) -> CaseInsensitiveString {
        CaseInsensitiveString::from(text)
    }

    #[test]
    fn a_link_on_the_start_origin_gets_the_credentials() {
        let start = Url::parse("https://review:secret@staging.example/").unwrap();

        let result = with_start(&start, link("https://staging.example/about.html?a=1"));

        assert_eq!(
            result.inner(),
            "https://review:secret@staging.example/about.html?a=1"
        );
    }

    #[test]
    fn a_link_on_an_other_origin_gets_no_credentials() {
        let start = Url::parse("https://review:secret@staging.example/").unwrap();

        for other in [
            "https://www.staging.example/about.html",
            "http://staging.example/about.html",
            "https://staging.example:8443/about.html",
            "https://other.example/",
        ] {
            assert_eq!(with_start(&start, link(other)).inner(), other);
        }
    }

    #[test]
    fn a_link_with_its_own_credentials_keeps_them() {
        let start = Url::parse("https://review:secret@staging.example/").unwrap();
        let own = "https://other:pass@staging.example/about.html";

        assert_eq!(with_start(&start, link(own)).inner(), own);
    }
}
