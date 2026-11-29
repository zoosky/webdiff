//! The options of the access to a staging site (f0008, step 2): the HTTP
//! headers of `--header`, the cookies of `--cookie`, and the addresses of
//! `--resolve`. The same readers check the keys `crawl.headers`,
//! `crawl.cookie`, and `crawl.resolve` of the project file.

use std::net::IpAddr;

use webdiff::reqwest::header::{
    AUTHORIZATION, COOKIE, HeaderName, HeaderValue, PROXY_AUTHORIZATION,
};

/// An HTTP header of `--header`, for each request. Its value is sensitive,
/// so no log shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    /// The name, in lower case.
    pub name: HeaderName,
    /// The value.
    pub value: HeaderValue,
}

impl Header {
    /// True for a header that carries credentials: `Authorization`,
    /// `Cookie`, or `Proxy-Authorization`. reqwest removes these on a
    /// redirect to an other origin. A crawl with one of them stays on the
    /// origin of its start URL, as a crawl with Basic Auth does (b0021).
    /// The user decided on 2026-11-29 that an other header goes to each host
    /// of the crawl.
    pub fn is_credential(&self) -> bool {
        self.name == AUTHORIZATION || self.name == COOKIE || self.name == PROXY_AUTHORIZATION
    }
}

/// The headers that an option of webdiff sets, or that HTTP sets. A
/// `--header` with one of them is an error that names the option to use.
const REFUSED: [(&str, &str); 5] = [
    ("host", "use --resolve to reach a host with no DNS entry"),
    ("user-agent", "use --user-agent"),
    ("content-length", "HTTP sets it"),
    ("transfer-encoding", "HTTP sets it"),
    ("connection", "HTTP sets it"),
];

/// Reads a header in the form `Name: value`, for example `X-Debug: 1`.
///
/// # Errors
///
/// Returns a message for clap when the text has no `:`, or when [`header`]
/// refuses the name or the value.
pub fn parse_header(text: &str) -> Result<Header, String> {
    let (name, value) = text
        .split_once(':')
        .ok_or_else(|| "a header must have the form `Name: value`".to_owned())?;
    header(name, value)
}

/// The header `name` with `value`, both with no spaces around them. The
/// key `crawl.headers` of the project file uses it too.
///
/// # Errors
///
/// Returns a message when the name or the value is not valid in HTTP, or
/// when the name is in [`REFUSED`].
pub fn header(name: &str, value: &str) -> Result<Header, String> {
    let name = HeaderName::from_bytes(name.trim().as_bytes())
        .map_err(|_| format!("`{}` is not a valid header name", name.trim()))?;
    if let Some((_, advice)) = REFUSED
        .iter()
        .find(|(refused, _)| *refused == name.as_str())
    {
        return Err(format!("the header `{name}` is not permitted: {advice}"));
    }
    let mut value = HeaderValue::from_str(value.trim())
        .map_err(|_| format!("the value of `{name}` is not a valid header value"))?;
    value.set_sensitive(true);
    Ok(Header { name, value })
}

/// Reads a cookie of `--cookie`, in the form `name=value`.
///
/// # Errors
///
/// Returns a message for clap when the text has no name before a `=`, or
/// when it is not a valid header value.
pub fn parse_cookie(text: &str) -> Result<String, String> {
    match text.split_once('=') {
        Some((name, _)) if !name.trim().is_empty() => {}
        _ => return Err("a cookie must have the form `name=value`".to_owned()),
    }
    HeaderValue::from_str(text)
        .map(|_| text.to_owned())
        .map_err(|_| "the cookie is not a valid header value".to_owned())
}

/// An address of `--resolve`: the host name and the addresses that replace
/// its DNS answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolve {
    /// The host name, in lower case.
    pub host: String,
    /// The port of the entry. The `reqwest` override of a DNS answer has no
    /// port, so the addresses apply to each port of the host. The user
    /// decided this on 2026-11-29.
    pub port: u16,
    /// The addresses, in their order.
    pub addresses: Vec<IpAddr>,
}

/// Reads an entry in the form of curl: `HOST:PORT:ADDRESS`, with more than
/// one address separated by commas. An IPv6 address can have brackets, for
/// example `staging.example:443:[2001:db8::1]`.
///
/// # Errors
///
/// Returns a message for clap when a part is missing, when the host is an
/// IP address, or when the port or an address is not valid.
pub fn parse_resolve(text: &str) -> Result<Resolve, String> {
    let form = "an entry must have the form `HOST:PORT:ADDRESS`";
    let (host, rest) = text.split_once(':').ok_or_else(|| form.to_owned())?;
    let (port, addresses) = rest.split_once(':').ok_or_else(|| form.to_owned())?;
    let host = host.trim().trim_end_matches('.').to_ascii_lowercase();
    if host.is_empty() || host.starts_with('[') || host.parse::<IpAddr>().is_ok() {
        return Err("the host of an entry must be a host name, not an IP address".to_owned());
    }
    let port: u16 = port
        .trim()
        .parse()
        .map_err(|_| format!("`{port}` is not a valid port"))?;
    let addresses = addresses
        .split(',')
        .map(|address| {
            let address = address.trim();
            let bare = address
                .strip_prefix('[')
                .and_then(|address| address.strip_suffix(']'))
                .unwrap_or(address);
            bare.parse::<IpAddr>()
                .map_err(|_| format!("`{address}` is not a valid IP address"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Resolve {
        host,
        port,
        addresses,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_header_has_a_name_and_a_sensitive_value() {
        let header = parse_header("X-Debug:  1 ").unwrap();
        assert_eq!(header.name.as_str(), "x-debug");
        assert_eq!(header.value, "1");
        assert!(header.value.is_sensitive());
        assert!(!header.is_credential());
        assert!(
            parse_header("Authorization: Bearer token")
                .unwrap()
                .is_credential()
        );
        assert!(parse_header("cookie: a=1").unwrap().is_credential());
    }

    #[test]
    fn a_header_that_is_not_valid_or_not_permitted_is_an_error() {
        assert!(
            parse_header("X-Debug 1")
                .unwrap_err()
                .contains("Name: value")
        );
        assert!(
            parse_header("X Debug: 1")
                .unwrap_err()
                .contains("valid header name")
        );
        assert!(
            parse_header("X-Debug: a\u{1}b")
                .unwrap_err()
                .contains("valid header value")
        );
        assert!(
            parse_header("Host: staging.example")
                .unwrap_err()
                .contains("--resolve")
        );
        assert!(
            parse_header("User-Agent: x")
                .unwrap_err()
                .contains("--user-agent")
        );
    }

    #[test]
    fn a_cookie_has_a_name() {
        assert_eq!(parse_cookie("session=abc").unwrap(), "session=abc");
        assert!(parse_cookie("abc").is_err());
        assert!(parse_cookie("=abc").is_err());
        assert!(parse_cookie("a=b\nc").is_err());
    }

    #[test]
    fn an_entry_of_resolve_has_the_form_of_curl() {
        assert_eq!(
            parse_resolve("Staging.Example.:443:10.0.0.5,[2001:db8::1]").unwrap(),
            Resolve {
                host: "staging.example".to_owned(),
                port: 443,
                addresses: vec!["10.0.0.5".parse().unwrap(), "2001:db8::1".parse().unwrap()],
            }
        );
        assert!(parse_resolve("staging.example:10.0.0.5").is_err());
        assert!(parse_resolve("staging.example:https:10.0.0.5").is_err());
        assert!(parse_resolve("staging.example:443:staging").is_err());
        assert!(parse_resolve("10.0.0.1:443:10.0.0.5").is_err());
    }
}
