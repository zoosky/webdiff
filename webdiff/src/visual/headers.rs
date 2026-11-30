//! The headers of the requests of Chrome (f0012). As in the crawl, a
//! credential header goes only to the origin of the page.

use chromiumoxide::Page;
use chromiumoxide::cdp::browser_protocol::fetch::{
    ContinueRequestParams, EnableParams, EventRequestPaused, FailRequestParams, HeaderEntry,
    RequestPattern, RequestStage,
};
use chromiumoxide::cdp::browser_protocol::network::{
    ErrorReason, Headers, SetExtraHttpHeadersParams,
};
use futures_util::StreamExt;
use reqwest::header::{HeaderName, HeaderValue};
use url::Url;

use super::AbortOnDrop;

/// True for a header that carries credentials: `Authorization`, `Cookie`,
/// or `Proxy-Authorization`, as in the crawl.
pub(super) fn is_credential(name: &str) -> bool {
    ["authorization", "cookie", "proxy-authorization"]
        .iter()
        .any(|credential| name.eq_ignore_ascii_case(credential))
}

/// Checks the name and the value of each header, as the crawl does. Chrome
/// refuses a request with an invalid header, so the screenshot would wait
/// until its timeout.
///
/// # Errors
///
/// Returns the reason for the first header that is not valid, for example
/// a value with a line break.
pub(super) fn check(headers: &[(String, String)]) -> Result<(), String> {
    for (name, value) in headers {
        HeaderName::from_bytes(name.as_bytes())
            .map_err(|_| format!("the header name {name:?} is not valid"))?;
        HeaderValue::from_str(value)
            .map_err(|_| format!("the value of the header {name} is not valid"))?;
    }
    Ok(())
}

/// Sets the headers of `page`: the public headers go with each request.
/// The credential headers go only to the origin of `url`. Chrome pauses each
/// request (`Fetch.requestPaused`), and a task continues it with the
/// headers of [`rewrite`]. The task ends when the guard drops.
pub(super) async fn apply(
    page: &Page,
    url: &Url,
    headers: &[(String, String)],
) -> Result<Option<AbortOnDrop>, chromiumoxide::error::CdpError> {
    let (private, public): (Vec<_>, Vec<_>) = headers
        .iter()
        .cloned()
        .partition(|(name, _)| is_credential(name));
    if !public.is_empty() {
        let headers: serde_json::Map<String, serde_json::Value> = public
            .into_iter()
            .map(|(name, value)| (name, serde_json::Value::from(value)))
            .collect();
        page.execute(SetExtraHttpHeadersParams::new(Headers::new(headers)))
            .await?;
    }
    if private.is_empty() {
        return Ok(None);
    }
    let mut paused = page.event_listener::<EventRequestPaused>().await?;
    page.execute(
        EnableParams::builder()
            .pattern(
                RequestPattern::builder()
                    .url_pattern("*")
                    .request_stage(RequestStage::Request)
                    .build(),
            )
            .build(),
    )
    .await?;
    let page = page.clone();
    let origin = url.origin();
    let task = tokio::spawn(async move {
        while let Some(event) = paused.next().await {
            let same =
                Url::parse(&event.request.url).is_ok_and(|request| request.origin() == origin);
            let mut params = ContinueRequestParams::new(event.request_id.clone());
            if let Some(headers) = rewrite(event.request.headers.inner(), same, &private) {
                params.headers = Some(
                    headers
                        .into_iter()
                        .map(|(name, value)| HeaderEntry::new(name, value))
                        .collect(),
                );
            }
            if page.execute(params).await.is_err() {
                // A request that stays paused blocks the page until the
                // timeout, so it fails at once.
                let _ = page
                    .execute(FailRequestParams::new(
                        event.request_id.clone(),
                        ErrorReason::Failed,
                    ))
                    .await;
            }
        }
    });
    Ok(Some(AbortOnDrop(task)))
}

/// The headers of a paused request with the request headers `headers` (a
/// JSON object), or `None` to continue the request with no change:
///
/// - A request on the origin of the page (`same_origin`) gets the
///   credential headers `private`, in place of a header with the same name.
///   A `Cookie` adds its cookies to those of the browser, so the cookies that
///   the site sets stay. A cookie of `private` replaces a browser cookie with
///   the same name.
/// - A request of an other origin loses the credentials of `private`: each
///   header with the name of a credential header, but of a `Cookie` only the
///   cookies of `private`. Chrome can keep the headers of a request across a
///   redirect, so a redirect to an other origin could carry them. A request
///   with no such header has no change.
pub(super) fn rewrite(
    headers: &serde_json::Value,
    same_origin: bool,
    private: &[(String, String)],
) -> Option<Vec<(String, String)>> {
    let mut list: Vec<(String, String)> = headers
        .as_object()
        .map(|map| {
            map.iter()
                .filter_map(|(name, value)| Some((name.clone(), value.as_str()?.to_owned())))
                .collect()
        })
        .unwrap_or_default();
    let is_private = |name: &str| {
        private
            .iter()
            .any(|(credential, _)| credential.eq_ignore_ascii_case(name))
    };
    let ours: Vec<(String, String)> = private
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("cookie"))
        .flat_map(|(_, value)| cookies(value))
        .collect();
    let mut jar = Vec::new();
    let mut removed = false;
    list.retain(|(name, value)| {
        if !is_private(name) {
            return true;
        }
        if name.eq_ignore_ascii_case("cookie") {
            jar.extend(cookies(value));
        } else {
            removed = true;
        }
        false
    });
    let jar: Vec<(String, String)> = if same_origin {
        let mut jar: Vec<_> = jar
            .into_iter()
            .filter(|(name, _)| !ours.iter().any(|(own, _)| own == name))
            .collect();
        jar.extend(ours.iter().cloned());
        list.extend(
            private
                .iter()
                .filter(|(name, _)| !name.eq_ignore_ascii_case("cookie"))
                .cloned(),
        );
        jar
    } else {
        let count = jar.len();
        let jar: Vec<_> = jar
            .into_iter()
            .filter(|cookie| !ours.contains(cookie))
            .collect();
        removed |= jar.len() != count;
        jar
    };
    if !jar.is_empty() {
        let line = jar
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        list.push(("Cookie".to_owned(), line));
    }
    (same_origin || removed).then_some(list)
}

/// The cookies of a `Cookie` header as name and value, for example
/// `a=1; b=2`. A part with no `=` is a cookie with an empty name.
fn cookies(line: &str) -> Vec<(String, String)> {
    line.split(';')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(|part| {
            let (name, value) = part.split_once('=').unwrap_or(("", part));
            (name.to_owned(), value.to_owned())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private(headers: &[(&str, &str)]) -> Vec<(String, String)> {
        headers
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    fn sorted(mut headers: Vec<(String, String)>) -> Vec<(String, String)> {
        headers.sort();
        headers
    }

    #[test]
    fn a_request_of_the_page_origin_gets_the_credentials() {
        let headers = serde_json::json!({"Accept": "*/*", "authorization": "Basic old"});

        let rewritten = rewrite(
            &headers,
            true,
            &private(&[("Authorization", "Basic c2VjcmV0")]),
        );

        assert_eq!(
            sorted(rewritten.unwrap()),
            private(&[("Accept", "*/*"), ("Authorization", "Basic c2VjcmV0")])
        );
    }

    #[test]
    fn a_cookie_of_the_options_joins_the_cookies_of_the_site() {
        let headers = serde_json::json!({"Cookie": "consent=0; session=old"});

        let rewritten = rewrite(&headers, true, &private(&[("Cookie", "session=secret")]));

        assert_eq!(
            rewritten.unwrap(),
            private(&[("Cookie", "consent=0; session=secret")])
        );
    }

    #[test]
    fn a_request_of_an_other_origin_loses_a_carried_credential() {
        let headers = serde_json::json!({
            "Accept": "*/*",
            "AUTHORIZATION": "Basic c2VjcmV0",
            "Cookie": "jar=1; session=secret",
        });
        let private = private(&[
            ("Authorization", "Basic c2VjcmV0"),
            ("Cookie", "session=secret"),
        ]);

        let rewritten = rewrite(&headers, false, &private);

        assert_eq!(
            sorted(rewritten.unwrap()),
            [
                ("Accept".to_owned(), "*/*".to_owned()),
                ("Cookie".to_owned(), "jar=1".to_owned()),
            ]
        );
    }

    #[test]
    fn a_request_of_an_other_origin_with_no_credential_has_no_change() {
        // A cookie of the browser is not a cookie of the options, so it stays.
        let headers = serde_json::json!({"Accept": "*/*", "Cookie": "jar=1"});
        let private = private(&[
            ("Authorization", "Basic c2VjcmV0"),
            ("Cookie", "session=secret"),
        ]);

        assert_eq!(rewrite(&headers, false, &private), None);
    }

    #[test]
    fn an_invalid_header_is_an_error() {
        assert!(check(&private(&[("Authorization", "Bearer token")])).is_ok());
        let error = check(&private(&[("Authorization", "Bearer token\n")])).unwrap_err();
        assert!(error.contains("Authorization"), "{error}");
        assert!(check(&private(&[("Bad Name", "1")])).is_err());
    }
}
