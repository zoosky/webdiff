use std::time::Duration;

use crate::{Client, Error};
use bytes::{BufMut, BytesMut};
use reqwest::{StatusCode, Url};
use tokio_stream::StreamExt;

/// The time limit of each request of the library, when the caller gives
/// none: 30 seconds. A server that does not answer stops the request at this
/// limit. The limit replaces a timeout of the client of the caller: reqwest
/// has no way to read it. [`Limits`] changes it, also to the timeout of the
/// client.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(30);

/// The size limit of the body of a page, when the caller gives none: 64 MiB.
/// A sitemap can have 50 MB, and a larger body can only use up the memory.
pub const DEFAULT_MAX_BYTES: usize = 64 * 1024 * 1024;

/// The limits of the fetch of one page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The time limit, from the start of the connection to the end of the
    /// body. `None` uses the timeout of the client, which has none by
    /// default. The default is [`DEFAULT_TIMEOUT`].
    pub timeout: Option<Duration>,
    /// The size limit of the body of a success response. A larger body is
    /// [`Error::TooLarge`]. `None` reads each body to its end. The default is
    /// [`DEFAULT_MAX_BYTES`].
    pub max_bytes: Option<usize>,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            timeout: Some(DEFAULT_TIMEOUT),
            max_bytes: Some(DEFAULT_MAX_BYTES),
        }
    }
}

/// The response of a web page.
#[derive(Debug)]
#[non_exhaustive]
pub struct PageResponse {
    /// The body of the page, for a success status (2xx). For an other
    /// status, `None`.
    pub content: Option<bytes::Bytes>,
    /// The status of the response, after the redirects.
    pub status_code: StatusCode,
    /// The URL of the response, when it is not the requested URL. For each
    /// status, also for an error status. `None` when the final URL is the
    /// requested URL, also after redirects that lead back to it.
    pub final_url: Option<String>,
    /// The `Content-Type` header of the response, or `None` when the
    /// response has none or its value is not visible ASCII.
    pub content_type: Option<String>,
}

/// The largest part of the body of an error status that the fetch reads and
/// discards. A body that the client reads to its end lets the connection go
/// back to the pool. A longer body closes the connection.
const ERROR_BODY_LIMIT: usize = 64 * 1024;

/// Requests `target_url` with `client`, and reads the body of a success
/// response.
///
/// The client follows the redirects of its policy. The result has the status
/// after the redirects, and the final URL when it is not the requested URL
/// (see [`PageResponse::final_url`]). A URL in an other form of the same URL
/// is no redirect: `http://Example.com:80` is `http://example.com/`. A user
/// name and a password in the URL are no redirect either: reqwest sends them
/// as Basic Auth, and the URL of the response does not have them.
///
/// # Example
///
/// ```no_run
/// use webdiff::Client;
/// use webdiff::utils::fetch_page_html_raw;
///
/// # async fn run() -> Result<(), webdiff::Error> {
/// let page = fetch_page_html_raw("https://www.example.com/", &Client::new()).await?;
/// println!("{} {:?}", page.status_code, page.final_url);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// See [`Error`]: the variants `Url`, `NotHttp`, `Request`, `Body`, and
/// `TooLarge`. An error status, for example 404, is not an error: the result
/// has the status. The fetch has the default [`Limits`]: the time limit
/// replaces a timeout of `client`.
pub async fn fetch_page_html_raw(target_url: &str, client: &Client) -> Result<PageResponse, Error> {
    fetch_page_html_raw_with(target_url, client, Limits::default()).await
}

/// [`fetch_page_html_raw`] with the limits `limits`. For example,
/// `Limits { timeout: None, ..Limits::default() }` uses the timeout of
/// `client`.
///
/// # Errors
///
/// The errors of [`fetch_page_html_raw`]. The time limit gives
/// [`Error::Request`] before the response, and [`Error::Body`] while the
/// body is read. A body over the size limit is [`Error::TooLarge`].
pub async fn fetch_page_html_raw_with(
    target_url: &str,
    client: &Client,
    limits: Limits,
) -> Result<PageResponse, Error> {
    let shown = shown_text(target_url);
    let requested = Url::parse(target_url).map_err(|source| Error::Url {
        url: shown.clone(),
        source,
    })?;
    if !matches!(requested.scheme(), "http" | "https") || !requested.has_host() {
        return Err(Error::NotHttp { url: shown });
    }
    let mut request = client.get(requested.clone());
    if let Some(timeout) = limits.timeout {
        request = request.timeout(timeout);
    }
    let response = request.send().await.map_err(|source| Error::Request {
        url: shown.clone(),
        source,
    })?;
    let status_code = response.status();
    let final_url = redirected(&requested, response.url());
    let content_type = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .map(str::to_owned);
    let mut stream = response.bytes_stream();

    if !status_code.is_success() {
        // Read the body of the error status, so the connection can go back
        // to the pool. The status is the result, so an error of the body
        // does not count.
        let mut read = 0;
        while read <= ERROR_BODY_LIMIT {
            match stream.next().await {
                Some(Ok(chunk)) => read += chunk.len(),
                Some(Err(_)) | None => break,
            }
        }
        return Ok(PageResponse {
            content: None,
            status_code,
            final_url,
            content_type,
        });
    }

    let mut data = BytesMut::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|source| Error::Body {
            url: shown.clone(),
            source,
        })?;
        if limits
            .max_bytes
            .is_some_and(|limit| data.len() + chunk.len() > limit)
        {
            return Err(Error::TooLarge {
                url: shown,
                limit: limits.max_bytes.unwrap_or_default(),
            });
        }
        data.put(chunk);
    }
    Ok(PageResponse {
        content: Some(data.into()),
        status_code,
        final_url,
        content_type,
    })
}

/// The URL of the response, when it is not the requested URL. Both URLs are
/// in the normal form of the URL parser, so a host in upper case, a default
/// port, or a missing `/` path gives no difference. The user name and the
/// password of `requested` do not count: reqwest removes them from the URL
/// of the request, and sends them as Basic Auth.
fn redirected(requested: &Url, response: &Url) -> Option<String> {
    let mut requested = requested.clone();
    // A URL with a host can have a user name and a password, so these
    // calls do not fail.
    let _ = requested.set_username("");
    let _ = requested.set_password(None);
    (&requested != response).then(|| response.to_string())
}

/// `url` with `***` in place of its password, for a message or for the
/// output. A CI log must not show the credentials of a staging site.
///
/// ```
/// use webdiff::url::Url;
/// use webdiff::utils::shown;
///
/// let url = Url::parse("https://review:secret@staging.example/").unwrap();
/// assert_eq!(shown(&url), "https://review:***@staging.example/");
/// ```
pub fn shown(url: &Url) -> String {
    // A URL with no host, for example `review:secret@staging.example/`
    // with the scheme `review`, has no password for the parser. Its text
    // can still hold one.
    if !url.has_host() {
        return after_last_at(url.as_str());
    }
    let mut url = url.clone();
    if url.password().is_some() {
        // This call fails only for a URL that cannot have credentials.
        let _ = url.set_password(Some("***"));
    }
    url.into()
}

/// The text `url` with `***` in place of its password, for a message (see
/// [`shown`]).
///
/// A URL that parses gets the password of the parser, which also reads the
/// lenient forms that a request uses, for example `http:\\u:p@host/` or
/// `http:u:p@host/`. A text that does not parse, or a URL with no host, is
/// not a request, but it can still hold a password. A search in the text
/// cannot know each form that the parser reads, so the text keeps only the
/// part after its last `@`.
pub fn shown_text(url: &str) -> String {
    match Url::parse(url) {
        Ok(parsed) => shown(&parsed),
        Err(_) => after_last_at(url),
    }
}

/// `text` with `***` in place of each character before its last `@`, for a
/// text that can hold a password in a form that the URL parser does not
/// read as one.
fn after_last_at(text: &str) -> String {
    match text.rfind('@') {
        Some(at) => format!("***{}", &text[at..]),
        None => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn an_other_form_of_the_same_url_is_no_redirect() {
        // b0009: the forms that reqwest normalizes.
        for (requested, response) in [
            ("http://127.0.0.1:8080", "http://127.0.0.1:8080/"),
            ("http://Example.com/", "http://example.com/"),
            ("http://example.com:80/", "http://example.com/"),
            ("https://example.com:443/a", "https://example.com/a"),
        ] {
            assert_eq!(
                redirected(&url(requested), &url(response)),
                None,
                "{requested}"
            );
        }
    }

    #[test]
    fn a_user_name_and_a_password_are_no_redirect() {
        assert_eq!(
            redirected(
                &url("http://review:fixture@127.0.0.1:8080/"),
                &url("http://127.0.0.1:8080/")
            ),
            None
        );
    }

    #[test]
    fn the_password_is_hidden_in_a_message() {
        for (text, shown) in [
            (
                "https://ci:s3cret@staging.example/a",
                "https://ci:***@staging.example/a",
            ),
            ("https://ci@staging.example/", "https://ci@staging.example/"),
            ("https://staging.example/a@b", "https://staging.example/a@b"),
            // Lenient forms that the URL parser accepts, and a request uses.
            (
                r"http:\\ci:s3cret@staging.example/",
                "http://ci:***@staging.example/",
            ),
            (
                "http:ci:s3cret@staging.example/",
                "http://ci:***@staging.example/",
            ),
            (
                "HTTP://ci:s3cret@staging.example",
                "http://ci:***@staging.example/",
            ),
            // Texts that do not parse keep only the part after the last `@`.
            ("http://u:p@[bad/", "***@[bad/"),
            (r"http:\\u:p@[bad\x", r"***@[bad\x"),
            ("http://u:p\t@[bad/", "***@[bad/"),
            ("http://u:p@x@[bad/", "***@[bad/"),
            ("http://[bad/", "http://[bad/"),
            ("not a url", "not a url"),
            // A URL with no host: `ci` is its scheme.
            ("ci:s3cret@staging.example/", "***@staging.example/"),
            ("mailto:a@example.com", "***@example.com"),
        ] {
            let hidden = shown_text(text);
            assert_eq!(hidden, shown, "{text}");
            assert!(
                !hidden.contains("s3cret") && !hidden.contains(":p@"),
                "{text}"
            );
        }
    }

    #[test]
    fn an_other_url_is_a_redirect() {
        assert_eq!(
            redirected(
                &url("http://example.com/old"),
                &url("http://example.com/new")
            ),
            Some("http://example.com/new".to_owned())
        );
    }
}
