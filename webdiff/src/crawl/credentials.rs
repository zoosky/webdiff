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

use crate::reqwest::header::{AUTHORIZATION, COOKIE, HeaderMap, HeaderValue};
use crate::url::Url;
use base64::Engine;
use percent_encoding::percent_decode_str;

use super::Header;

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

/// The headers of a crawl or a check, from [`Options::headers`] and
/// [`Options::cookies`], and the Basic Auth of a start URL (f0008, b0021).
///
/// [`Options::headers`]: super::Options::headers
/// [`Options::cookies`]: super::Options::cookies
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

/// Why [`Access::new`] refuses the headers.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AccessError {
    /// A header name comes two times. The default headers of reqwest keep
    /// one value for each name, so a second value would replace the first
    /// with no message.
    #[error("the header `{0}` comes two times. Give it one time")]
    DuplicateHeader(String),
    /// The start URL has Basic Auth, and an `Authorization` header comes too.
    #[error(
        "the start URL has a user name or a password, and an Authorization header comes too. Give the credentials one time"
    )]
    TwoAuthorizations,
    /// The cookies come as cookies and as a `Cookie` header.
    #[error(
        "the cookies come as a cookie option and as a Cookie header. Give them in one form only, not both"
    )]
    TwoCookies,
    /// The joined cookies are not a valid header value.
    #[error("the cookies are not a valid header value")]
    InvalidCookie,
    /// The header is one that the options of the crawl or HTTP set:
    /// `Host`, `User-Agent`, `Content-Length`, `Transfer-Encoding`, or
    /// `Connection`. A `User-Agent` header would replace the user agent of
    /// the options, but the crawl would read `robots.txt` for the other one.
    #[error("the header `{0}` is not permitted: an option of the crawl or HTTP sets it")]
    NotPermitted(String),
}

/// The headers that [`Access::new`] refuses (see [`AccessError::NotPermitted`]).
const REFUSED: [&str; 5] = [
    "host",
    "user-agent",
    "content-length",
    "transfer-encoding",
    "connection",
];

impl Access {
    /// The headers of `headers` and `cookies`, with `basic`, the Basic Auth
    /// of a start URL (see [`split`]). The cookies are one `Cookie` header.
    /// Each value is sensitive, so no log shows it.
    ///
    /// # Errors
    ///
    /// Returns [`AccessError`] when a header name comes two times, when a
    /// header is not permitted, or when the credentials come two times:
    /// Basic Auth and an `Authorization` header, or cookies and a `Cookie`
    /// header.
    pub fn new(
        headers: &[Header],
        cookies: &[String],
        basic: Option<HeaderValue>,
    ) -> Result<Self, AccessError> {
        let mut access = Self::default();
        for (index, header) in headers.iter().enumerate() {
            if headers[..index]
                .iter()
                .any(|other| other.name == header.name)
            {
                return Err(AccessError::DuplicateHeader(header.name.to_string()));
            }
            if REFUSED.contains(&header.name.as_str()) {
                return Err(AccessError::NotPermitted(header.name.to_string()));
            }
            let map = if header.is_credential() {
                &mut access.private
            } else {
                &mut access.public
            };
            let mut value = header.value.clone();
            value.set_sensitive(true);
            map.append(header.name.clone(), value);
        }
        if let Some(basic) = basic {
            if access.private.contains_key(AUTHORIZATION) {
                return Err(AccessError::TwoAuthorizations);
            }
            access.private.insert(AUTHORIZATION, basic);
        }
        if !cookies.is_empty() {
            if access.private.contains_key(COOKIE) {
                return Err(AccessError::TwoCookies);
            }
            let mut cookie = HeaderValue::from_str(&cookies.join("; "))
                .map_err(|_| AccessError::InvalidCookie)?;
            cookie.set_sensitive(true);
            access.private.insert(COOKIE, cookie);
        }
        Ok(access)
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
    fn a_header_that_the_options_set_is_not_permitted() {
        for name in REFUSED {
            let header = Header {
                name: crate::reqwest::header::HeaderName::from_static(name),
                value: HeaderValue::from_static("x"),
            };
            assert_eq!(
                Access::new(&[header], &[], None).err(),
                Some(AccessError::NotPermitted(name.to_owned()))
            );
        }
        let header = Header {
            name: crate::reqwest::header::HeaderName::from_static("x-debug"),
            value: HeaderValue::from_static("1"),
        };
        let access = Access::new(&[header], &[], None).unwrap();
        assert!(access.public.get("x-debug").unwrap().is_sensitive());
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
