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
    /// The URL of the response, when the redirects led to an other URL than
    /// the requested URL. For each status, also for an error status. `None`
    /// when no redirect occurred.
    pub final_url: Option<String>,
}

/// The error of [`fetch_page_html_raw`].
#[derive(Debug, thiserror::Error)]
pub enum FetchError {
    /// The URL is not a valid absolute URL.
    #[error("the URL `{url}` is not valid: {source}")]
    Url {
        /// The URL that the caller gave.
        url: String,
        /// The error of the URL parser.
        source: url::ParseError,
    },
    /// The request failed before a response: DNS, connection, TLS, timeout,
    /// or too many redirects.
    #[error("the request for {url} failed: {source}")]
    Request {
        /// The requested URL.
        url: String,
        /// The error of reqwest.
        source: reqwest::Error,
    },
    /// The response started, but its body did not arrive completely, for
    /// example because the server closed the connection.
    #[error("the body of {url} did not arrive completely: {source}")]
    Body {
        /// The requested URL.
        url: String,
        /// The error of reqwest.
        source: reqwest::Error,
    },
}

/// Requests `target_url` with `client`, and reads the body of a success
/// response.
///
/// The client follows the redirects of its policy. The result has the status
/// after the redirects, and the final URL when the redirects led to an other
/// URL (see [`PageResponse::final_url`]). A URL in an other form of the same
/// URL is no redirect: `http://Example.com:80` is `http://example.com/`.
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
    let requested = Url::parse(target_url).map_err(|source| FetchError::Url {
        url: target_url.to_owned(),
        source,
    })?;
    let response = client
        .get(requested.clone())
        .send()
        .await
        .map_err(|source| FetchError::Request {
            url: target_url.to_owned(),
            source,
        })?;
    let status_code = response.status();
    let final_url = redirected(&requested, response.url());
    if !status_code.is_success() {
        return Ok(PageResponse {
            content: None,
            status_code,
            final_url,
        });
    }

    let mut stream = response.bytes_stream();
    let mut data = BytesMut::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|source| FetchError::Body {
            url: target_url.to_owned(),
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
/// port, or a missing `/` path gives no difference.
fn redirected(requested: &Url, response: &Url) -> Option<String> {
    (requested != response).then(|| response.to_string())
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
