//! The credentials of a start URL with a user name and a password, for
//! example of a staging site behind Basic Auth (b0021).
//!
//! `spider` removes the credentials from each link that it finds, and
//! reqwest sends Basic Auth only for a URL with credentials. So only the
//! start URL had Basic Auth. Credentials in the URLs of `spider` are no fix.
//! `spider` resolves a relative link against the URL of its request. So a
//! page would have two forms, and the log would show the password.
//!
//! So `spider` gets the start URL with no credentials, and its client sends
//! the Basic Auth of [`split`] with each request, as a default header.
//! The header is sensitive, so no log shows it. The crawl stays on the
//! origin of the start URL (see `Guard::with_credentials`). reqwest removes
//! the header on a redirect to an other host, port, or scheme.

use base64::Engine;
use percent_encoding::percent_decode_str;
use webdiff::reqwest::header::{AUTHORIZATION, COOKIE, HeaderMap, HeaderValue};
use webdiff::url::Url;

use crate::options::Cli;

/// `url` with no user name and no password, and the value of the
/// `Authorization` header of its credentials. A URL with no credentials,
/// or a text that is not a URL, stays as it is, with no header.
///
/// The value is `Basic` and the Base64 form of `user:password`. The `url`
/// crate keeps the user name and the password percent-encoded, so they are
/// decoded first, to their bytes. reqwest sends no Basic Auth for bytes that
/// are not UTF-8, but a server can expect them, for example in ISO-8859-1.
pub fn split(url: &str) -> (String, Option<HeaderValue>) {
    let Ok(mut parsed) = Url::parse(url) else {
        return (url.to_owned(), None);
    };
    if parsed.username().is_empty() && parsed.password().is_none() {
        return (url.to_owned(), None);
    }
    let mut credentials: Vec<u8> = percent_decode_str(parsed.username()).collect();
    credentials.push(b':');
    if let Some(password) = parsed.password() {
        credentials.extend(percent_decode_str(password));
    }
    let token = base64::engine::general_purpose::STANDARD.encode(credentials);
    // Base64 has only visible ASCII characters, so the value is valid.
    let Ok(mut value) = HeaderValue::from_str(&format!("Basic {token}")) else {
        return (url.to_owned(), None);
    };
    value.set_sensitive(true);
    // The URL has a host, because it has credentials, so these calls do not
    // fail.
    let _ = parsed.set_username("");
    let _ = parsed.set_password(None);
    (parsed.into(), Some(value))
}

/// The headers of a crawl or a check, from `--header` and `--cookie`, and
/// the Basic Auth of a start URL (f0008, b0021).
#[derive(Clone, Debug, Default)]
pub struct Access {
    /// The headers that go to each request, also to an other origin. The
    /// user decided on 2026-11-29 that a header with no credentials, for
    /// example `X-Debug: 1`, goes to each host of the crawl.
    pub public: HeaderMap,
    /// The headers with credentials: `Authorization`, `Cookie`, and
    /// `Proxy-Authorization`. They go only to the origin of the start URL.
    pub private: HeaderMap,
}

impl Access {
    /// True when a request has credentials in a header.
    pub fn has_credentials(&self) -> bool {
        !self.private.is_empty()
    }

    /// The public and the private headers in one map.
    pub fn all(&self) -> HeaderMap {
        let mut all = self.public.clone();
        for (name, value) in &self.private {
            all.append(name.clone(), value.clone());
        }
        all
    }
}

/// The headers of `cli` with no credentials, and `basic`, the Basic Auth of
/// a start URL. The source of `webdiff redirects` on an other origin than
/// `--host` gets them: the credential headers and the cookies are for
/// `--host`. The user gave `basic` with the URL of the source, so it stays.
pub fn access_public(cli: &Cli, basic: Option<HeaderValue>) -> Access {
    let mut access = Access::default();
    for header in cli.headers.iter().filter(|header| !header.is_credential()) {
        access
            .public
            .append(header.name.clone(), header.value.clone());
    }
    if let Some(basic) = basic {
        access.private.insert(AUTHORIZATION, basic);
    }
    access
}

/// The headers of `cli`, with `basic`, the Basic Auth of a start URL (see
/// [`split`]). The cookies of `--cookie` are one `Cookie` header. Each value
/// is sensitive, so no log shows it.
///
/// # Errors
///
/// Returns a message for the user when a header name comes two times, or
/// when the credentials come two times: Basic Auth and an `Authorization`
/// header, or `--cookie` and a `Cookie` header.
pub fn access(cli: &Cli, basic: Option<HeaderValue>) -> Result<Access, String> {
    let mut access = Access::default();
    for (index, header) in cli.headers.iter().enumerate() {
        // The default headers of reqwest keep one value for each name, so a
        // second value would replace the first with no message.
        if cli.headers[..index]
            .iter()
            .any(|other| other.name == header.name)
        {
            return Err(format!(
                "the header `{}` comes two times. Give it one time",
                header.name
            ));
        }
        let map = if header.is_credential() {
            &mut access.private
        } else {
            &mut access.public
        };
        map.append(header.name.clone(), header.value.clone());
    }
    if let Some(basic) = basic {
        if access.private.contains_key(AUTHORIZATION) {
            return Err(
                "the start URL has a user name or a password, and --header gives an Authorization header. Give the credentials one time"
                    .to_owned(),
            );
        }
        access.private.insert(AUTHORIZATION, basic);
    }
    if !cli.cookies.is_empty() {
        if access.private.contains_key(COOKIE) {
            return Err(
                "give the cookies with --cookie or with a Cookie header, not both".to_owned(),
            );
        }
        // `parse_cookie` checked each cookie, so the joined text is valid.
        let mut cookie = HeaderValue::from_str(&cli.cookies.join("; "))
            .map_err(|_| "the cookies are not a valid header value".to_owned())?;
        cookie.set_sensitive(true);
        access.private.insert(COOKIE, cookie);
    }
    Ok(access)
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

    /// The bytes of the Basic Auth `value`: the decoded Base64 text after
    /// `Basic `. The tests compare bytes, so they have no encoded value that
    /// looks like a secret to a scanner.
    fn decoded(value: Option<HeaderValue>) -> Vec<u8> {
        let value = value.unwrap();
        let token = value.to_str().unwrap().strip_prefix("Basic ").unwrap();
        base64::engine::general_purpose::STANDARD
            .decode(token)
            .unwrap()
    }

    #[test]
    fn a_url_with_credentials_gives_a_basic_auth_header() {
        let (url, value) = split("https://review:secret@staging.example/de/");

        assert_eq!(url, "https://staging.example/de/");
        assert!(value.as_ref().unwrap().is_sensitive());
        assert_eq!(decoded(value), b"review:secret");
    }

    #[test]
    fn the_credentials_are_decoded_before_the_encoding() {
        // `p@ss:w` in the URL is `p%40ss%3Aw`.
        let (_, value) = split("https://us%20er:p%40ss%3Aw@staging.example/");

        assert_eq!(decoded(value), b"us er:p@ss:w");
    }

    #[test]
    fn a_password_that_is_not_utf_8_keeps_its_bytes() {
        // `caf%E9` is `café` in ISO-8859-1.
        let (_, value) = split("https://review:caf%E9@staging.example/");

        assert_eq!(decoded(value), b"review:caf\xE9");
    }

    #[test]
    fn a_user_name_with_no_password_gives_an_empty_password() {
        let (_, value) = split("https://review@staging.example/");

        assert_eq!(decoded(value), b"review:");
    }

    #[test]
    fn a_url_with_no_credentials_stays_as_it_is() {
        assert_eq!(
            split("https://staging.example/"),
            ("https://staging.example/".to_owned(), None)
        );
        assert_eq!(
            split("staging.example"),
            ("staging.example".to_owned(), None)
        );
    }
}
