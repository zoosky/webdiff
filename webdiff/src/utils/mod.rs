use crate::Client;
use bytes::{BufMut, BytesMut};
use reqwest::{StatusCode, Url};
use tokio_stream::StreamExt;

/// The response of a web page.
#[derive(Debug)]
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
}

/// The error of [`fetch_page_html_raw`].
///
/// Each message has the requested URL with its password hidden (`***`).
/// The cause is in [`std::error::Error::source`], for a report of the whole
/// chain.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FetchError {
    /// The URL is not a valid absolute URL.
    #[error("the URL `{url}` is not valid")]
    Url {
        /// The URL that the caller gave, with its password hidden.
        url: String,
        /// The error of the URL parser.
        source: url::ParseError,
    },
    /// The URL is valid, but it is not an `http` or `https` URL with a host,
    /// for example `mailto:a@example.com` or `ftp://example.com/`.
    #[error("the URL `{url}` is not an http or https URL with a host")]
    NotHttp {
        /// The URL that the caller gave, with its password hidden.
        url: String,
    },
    /// The request failed before a response: DNS, connection, TLS, timeout,
    /// or too many redirects.
    #[error("the request for {url} failed")]
    Request {
        /// The requested URL, with its password hidden.
        url: String,
        /// The error of reqwest.
        source: reqwest::Error,
    },
    /// The response started, but its body could not be read. For example,
    /// the server closed the connection, or the compressed body was not
    /// valid.
    #[error("the body of {url} could not be read")]
    Body {
        /// The requested URL, with its password hidden.
        url: String,
        /// The error of reqwest.
        source: reqwest::Error,
    },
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
/// # async fn run() -> Result<(), webdiff::utils::FetchError> {
/// let page = fetch_page_html_raw("https://www.example.com/", &Client::new()).await?;
/// println!("{} {:?}", page.status_code, page.final_url);
/// # Ok(())
/// # }
/// ```
///
/// # Errors
///
/// See [`FetchError`]. An error status, for example 404, is not an error:
/// the result has the status.
pub async fn fetch_page_html_raw(
    target_url: &str,
    client: &Client,
) -> Result<PageResponse, FetchError> {
    let shown = hide_password(target_url);
    let requested = Url::parse(target_url).map_err(|source| FetchError::Url {
        url: shown.clone(),
        source,
    })?;
    if !matches!(requested.scheme(), "http" | "https") || !requested.has_host() {
        return Err(FetchError::NotHttp { url: shown });
    }
    let response = client
        .get(requested.clone())
        .send()
        .await
        .map_err(|source| FetchError::Request {
            url: shown.clone(),
            source,
        })?;
    let status_code = response.status();
    let final_url = redirected(&requested, response.url());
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
        });
    }

    let mut data = BytesMut::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|source| FetchError::Body {
            url: shown.clone(),
            source,
        })?;
        data.put(chunk);
    }
    Ok(PageResponse {
        content: Some(data.into()),
        status_code,
        final_url,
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

/// `url` with `***` in place of its password, for a message.
///
/// A URL that parses gets the password of the parser, which also reads the
/// lenient forms that a request uses, for example `http:\\u:p@host/` or
/// `http:u:p@host/`. A URL that does not parse gets a search in its text.
fn hide_password(url: &str) -> String {
    match Url::parse(url) {
        Ok(mut parsed) => {
            if parsed.password().is_some() {
                // A URL with a password has a host, so this call does not
                // fail.
                let _ = parsed.set_password(Some("***"));
            }
            parsed.to_string()
        }
        Err(_) => hide_password_in_text(url),
    }
}

/// [`hide_password`] for a text that does not parse as a URL. The user
/// information starts after the scheme and its slashes (`/` or `\`), and it
/// ends at the last `@` before the path. The password starts at its first
/// `:`.
fn hide_password_in_text(text: &str) -> String {
    let Some(colon) = text.find(':') else {
        return text.to_owned();
    };
    let rest = &text[colon + 1..];
    let start = colon + 1 + (rest.len() - rest.trim_start_matches(['/', '\\']).len());
    let end = text[start..]
        .find(['/', '\\', '?', '#'])
        .map_or(text.len(), |index| start + index);
    let Some(at) = text[start..end].rfind('@').map(|index| start + index) else {
        return text.to_owned();
    };
    match text[start..at].find(':').map(|index| start + index) {
        Some(password) => format!("{}:***{}", &text[..password], &text[at..]),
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
            // Texts that do not parse.
            ("http://u:p@[bad/", "http://u:***@[bad/"),
            (r"http:\\u:p@[bad\x", r"http:\\u:***@[bad\x"),
            ("not a url", "not a url"),
        ] {
            let hidden = hide_password(text);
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
