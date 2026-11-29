//! The links that the crawl must not follow (b0019).
//!
//! `spider` decides which links of a page to follow, and the guard cannot
//! see that step:
//!
//! - `spider` compares the host of a link with the start host. When the
//!   start URL has no port, the host has no port. So a link to each port of
//!   the start host passes.
//! - With `--tld`, `spider` follows a link to a host with the same root
//!   domain: the last two labels of the host. For an IP address, these are
//!   its last two numbers, so `169.254.169.254` matches `10.20.169.254`. For
//!   a host with two labels, the root is the first label. So `example.com`
//!   matches `example.localhost`, and `staging.corp:8080` matches
//!   `staging.corp:2375`.
//!
//! The resolver does not see ports or IP addresses. Through a proxy, it does
//! not see the names of the targets. The redirect policy sees only
//! redirects. So the crawl gives `spider` a blacklist of regular expressions
//! (the feature `regex` of `spider`), with the rules of the redirect policy.
//! See [`blacklist`].

use std::net::IpAddr;

use webdiff::url::Url;

use super::address::host_ip;
use super::policy::StartClass;

/// The user name and the password before the host, as in
/// `http://user:secret@staging.corp/`. The `url` crate encodes `/`, `?`, `#`,
/// and `@` in them, so the first raw `@` before the path ends them. `spider`
/// keeps them in the URL of a link, and it compares only the host.
const USER: &str = "(?:[^/?#@]*@)?";

/// The end of the host and the port in a URL.
const END: &str = "(?:[/?#]|$)";

/// One digit of a port.
const DIGIT: &str = "[0-9]";

/// One character of an IPv4 address in a URL.
const V4: &str = "[0-9.]";

/// One character of an IPv6 address in a URL, with no brackets.
const V6: &str = "[0-9a-f:.]";

/// One character of a label of a host name: no dot, and no character that
/// ends the host in a URL.
const LABEL: &str = r"[^./?#@:\[\]]";

/// One character of a host name, with the dot.
const NAME: &str = r"[^/?#@:\[\]]";

/// The ends of the names of private networks, as `is_internal` has them.
const INTERNAL_ENDS: [&str; 3] = ["localhost", "internal", "local"];

/// The start host of a crawl, as the guard knows it.
pub(super) struct Start<'a> {
    /// The start URL.
    pub(super) url: &'a Url,
    /// The host of the start URL, as `host_key` gives it.
    pub(super) key: &'a str,
    /// The class of the start host after [`super::Guard::learn`].
    pub(super) class: StartClass,
    /// True when the start host is a proxy host, by its name or by its
    /// address.
    pub(super) is_proxy: bool,
    /// True when the requests have the Basic Auth of the start URL (b0021).
    /// The client sends it to each URL that it requests, so the crawl must
    /// stay on the origin of the start URL.
    pub(super) credentials: bool,
}

/// The patterns of the links that the crawl must not follow. They have the
/// rules of the redirect policy:
///
/// - When the start host is internal, has no known address, is a proxy
///   host, or when the requests have Basic Auth: each other port and each
///   other scheme of it. For a public start host, an other port is a public
///   site. So a public site keeps its links from `http` to `https`.
/// - Each proxy name, except the start host. The resolver lets the proxy
///   names pass with no check.
/// - Each name that is internal by its form (see `is_internal`), except the
///   start host. Examples are `localhost`, `printer.local`, and single
///   labels. Through a proxy, the resolver does not see these names.
/// - Each IP address other than the start host. The resolver does not check
///   an IP address.
///
/// `proxy_hosts` are in the form of `host_key`. The URLs of the links are in
/// the form of the `url` crate: lower case, with no default port, and with
/// an IPv6 address in brackets.
pub(super) fn blacklist(start: &Start<'_>, proxy_hosts: &[String]) -> Vec<String> {
    let mut patterns = Vec::new();
    let Some(host) = start.url.host_str() else {
        return patterns;
    };
    if start.class != StartClass::Public || start.is_proxy || start.credentials {
        patterns.extend(other_services(start.url, host));
    }
    for proxy in proxy_hosts {
        if proxy != start.key && proxy.parse::<IpAddr>().is_err() {
            patterns.push(link_to(&escape(proxy)));
        }
    }
    patterns.extend(internal_names(start.key));
    patterns.extend(other_ip_addresses(start.url, host));
    patterns
}

/// The pattern of a link to a host name that matches the pattern `host`, on
/// each port and scheme. A name matches with a final dot too, because
/// `host_key` removes it.
fn link_to(host: &str) -> String {
    format!(r"(?i)^https?://{USER}{host}\.?(?::[0-9]+)?{END}")
}

/// The patterns of each other port and each other scheme of the host of
/// `start`. `host` is the host of `start`.
fn other_services(start: &Url, host: &str) -> Vec<String> {
    let host = host_pattern(host);
    let scheme = start.scheme();
    let other = if scheme == "https" { "http" } else { "https" };
    let mut patterns = vec![format!("(?i)^{other}://{USER}{host}(?::[0-9]+)?{END}")];
    match start.port() {
        // The `url` crate removes a default port. So each port in a link of
        // the same scheme is an other port.
        None => patterns.push(format!("(?i)^{scheme}://{USER}{host}:[0-9]+{END}")),
        Some(port) => {
            patterns.push(format!("(?i)^{scheme}://{USER}{host}{END}"));
            patterns.push(format!(
                "(?i)^{scheme}://{USER}{host}:{}{END}",
                other_than(&port.to_string(), DIGIT)
            ));
        }
    }
    patterns
}

/// The patterns of the names that are internal by their form, except
/// `start_key`: a single label, a name that ends with one of
/// [`INTERNAL_ENDS`], and `metadata.goog`.
fn internal_names(start_key: &str) -> Vec<String> {
    let is_name = start_key.parse::<IpAddr>().is_err();
    let label = if is_name && !start_key.contains('.') {
        other_than(start_key, LABEL)
    } else {
        format!("{LABEL}+")
    };
    let mut patterns = vec![link_to(&label)];
    for end in INTERNAL_ENDS {
        let before = match start_key.strip_suffix(&format!(".{end}")) {
            Some(before) => other_than(before, NAME),
            None => format!("{NAME}*"),
        };
        patterns.push(link_to(&format!(r"{before}\.{end}")));
    }
    if start_key != "metadata.goog" {
        patterns.push(link_to(r"metadata\.goog"));
    }
    patterns
}

/// The patterns of each IP address other than the start host. `host` is the
/// host of `start`.
fn other_ip_addresses(start: &Url, host: &str) -> Vec<String> {
    let (v4, v6) = match host_ip(start) {
        Some(IpAddr::V4(_)) => (other_than(host, V4), format!("{V6}+")),
        Some(IpAddr::V6(_)) => {
            let inner = host.trim_start_matches('[').trim_end_matches(']');
            (format!("{V4}+"), other_than(inner, V6))
        }
        None => (format!("{V4}+"), format!("{V6}+")),
    };
    vec![
        format!("(?i)^https?://{USER}{v4}(?::[0-9]+)?{END}"),
        format!(r"(?i)^https?://{USER}\[{v6}\](?::[0-9]+)?{END}"),
    ]
}

/// The pattern of the host `host`, as `Url::host_str` gives it. A name
/// matches with a final dot too.
fn host_pattern(host: &str) -> String {
    if host.starts_with('[') || host.parse::<IpAddr>().is_ok() {
        escape(host)
    } else {
        format!(r"{}\.?", escape(host))
    }
}

/// A pattern of each text of the characters of `class` that is not `text`.
/// `class` is a character class, for example `[0-9]`. Each character of
/// `text` is in it.
///
/// A text is other than `text` in three cases:
///
/// - It is shorter.
/// - It is longer.
/// - It has an other character at the first position where it differs.
///
/// The `regex` crate has no look-ahead, so the pattern lists these cases.
fn other_than(text: &str, class: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    let mut cases = vec![format!("{class}{{{},}}", len + 1)];
    if len > 0 {
        cases.push(format!("{class}{{0,{}}}", len - 1));
    }
    for (index, char) in chars.iter().enumerate() {
        let same: String = chars[..index].iter().collect();
        cases.push(format!(
            "{}[{class}--{}]{class}{{{}}}",
            escape(&same),
            escape(&char.to_string()),
            len - index - 1
        ));
    }
    format!("(?:{})", cases.join("|"))
}

/// `text` with a backslash before each ASCII character that is not a letter
/// or a digit, as `regex::escape` does for the meta characters. The `regex`
/// crate accepts an escape of each such character, also in a class. The
/// exceptions are `<` and `>`, which a host does not have.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for char in text.chars() {
        if char.is_ascii_punctuation() {
            escaped.push('\\');
        }
        escaped.push(char);
    }
    escaped
}

#[cfg(test)]
mod tests {
    use regex::RegexSet;

    use super::*;

    /// The blacklist of a crawl of `start`, with the proxy `proxy.corp`.
    fn patterns_of(start: &str, class: StartClass) -> RegexSet {
        patterns_with(start, class, false)
    }

    /// The blacklist of a crawl of `start`, with the proxy `proxy.corp`, when
    /// the start host is a proxy host or not.
    fn patterns_with(start: &str, class: StartClass, is_proxy: bool) -> RegexSet {
        let url = Url::parse(start).unwrap();
        let key = url
            .host_str()
            .unwrap()
            .trim_matches(['[', ']'])
            .trim_end_matches('.')
            .to_owned();
        let start = Start {
            url: &url,
            key: &key,
            class,
            is_proxy,
            credentials: false,
        };
        RegexSet::new(blacklist(&start, &["proxy.corp".to_owned()])).unwrap()
    }

    /// True when the crawl does not follow `link`. The link is in the form
    /// of the `url` crate, as `spider` gives it.
    fn blocked(set: &RegexSet, link: &str) -> bool {
        set.is_match(Url::parse(link).unwrap().as_str())
    }

    #[test]
    fn an_internal_start_host_keeps_its_scheme_and_port() {
        let set = patterns_of("http://staging.corp/", StartClass::Internal);
        for link in [
            "http://staging.corp/",
            "http://staging.corp/a?b=1",
            "http://staging.corp:80/a",
            "http://STAGING.corp/a",
            "https://www.new.example/",
        ] {
            assert!(!blocked(&set, link), "{link}");
        }
        for link in [
            "http://staging.corp:2375/containers/json",
            "https://staging.corp/",
            "https://staging.corp:8443/a",
            "http://staging.corp.:2375/",
            "https://staging.corp",
        ] {
            assert!(blocked(&set, link), "{link}");
        }
    }

    #[test]
    fn a_user_name_in_a_link_does_not_hide_its_host() {
        // `spider` compares only the host, so `user@` does not change it.
        let internal = patterns_of("http://staging.corp/", StartClass::Internal);
        assert!(!blocked(&internal, "http://user@staging.corp/a"));
        for link in [
            "http://user@staging.corp:2375/containers/json",
            "http://user:secret@staging.corp:2375/",
            "http://a%40b@staging.corp:2375/",
            "https://user@staging.corp/",
        ] {
            assert!(blocked(&internal, link), "{link}");
        }
        let port = patterns_of("http://staging.corp:8080/", StartClass::Internal);
        assert!(!blocked(&port, "http://user@staging.corp:8080/a"));
        assert!(blocked(&port, "http://user@staging.corp/"));
        assert!(blocked(&port, "http://user@staging.corp:8081/"));

        let public = patterns_of("http://www.old.example/", StartClass::Public);
        for link in [
            "http://user@proxy.corp:3128/",
            "http://user:secret@169.254.169.254/latest/meta-data/",
            "http://user@[::1]/",
        ] {
            assert!(blocked(&public, link), "{link}");
        }
    }

    #[test]
    fn an_explicit_start_port_is_the_only_port() {
        let set = patterns_of("http://staging.corp:8080/", StartClass::Unknown);
        for link in ["http://staging.corp:8080/a", "http://staging.corp.:8080/"] {
            assert!(!blocked(&set, link), "{link}");
        }
        for link in [
            "http://staging.corp/",
            "http://staging.corp:808/",
            "http://staging.corp:8081/",
            "http://staging.corp:18080/",
            "http://staging.corp:9080/",
            "https://staging.corp:8080/",
        ] {
            assert!(blocked(&set, link), "{link}");
        }
    }

    #[test]
    fn a_start_with_basic_auth_keeps_its_scheme_and_port() {
        let url = Url::parse("https://staging.example/").unwrap();
        let start = Start {
            url: &url,
            key: "staging.example",
            class: StartClass::Public,
            is_proxy: false,
            credentials: true,
        };
        let set = RegexSet::new(blacklist(&start, &[])).unwrap();

        assert!(blocked(&set, "http://staging.example/"));
        assert!(blocked(&set, "https://staging.example:8443/"));
        assert!(!blocked(&set, "https://staging.example/about.html"));
    }

    #[test]
    fn a_public_start_host_keeps_its_links_to_other_schemes_and_ports() {
        let set = patterns_of("http://www.old.example/", StartClass::Public);
        for link in [
            "https://www.old.example/a",
            "http://www.old.example:8080/a",
            "https://shop.old.example/",
        ] {
            assert!(!blocked(&set, link), "{link}");
        }
    }

    #[test]
    fn a_proxy_name_and_other_ip_addresses_are_refused() {
        let set = patterns_of("http://www.old.example/", StartClass::Public);
        for link in [
            "http://proxy.corp/",
            "https://PROXY.corp.:3128/a",
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.113.5:2375/",
            "http://[::1]/",
            "http://[::ffff:203.0.113.5]:3128/",
        ] {
            assert!(blocked(&set, link), "{link}");
        }
        // Names with `-` and `_` escape correctly.
        let set_with_hyphen =
            patterns_of("http://staging-1.my_corp.example/", StartClass::Internal);
        assert!(!blocked(
            &set_with_hyphen,
            "http://staging-1.my_corp.example/a"
        ));
        assert!(blocked(
            &set_with_hyphen,
            "http://staging-1.my_corp.example:2375/"
        ));
        // A name that starts with digits is not an IP address.
        assert!(!blocked(&set, "http://123.old.example/"));
        assert!(!blocked(&set, "http://proxy.corp.example/"));
    }

    #[test]
    fn an_ip_start_host_keeps_its_own_address() {
        let set = patterns_of("http://10.20.169.254/", StartClass::Internal);
        assert!(!blocked(&set, "http://10.20.169.254/a"));
        for link in [
            "http://169.254.169.254/",
            "http://10.20.169.25/",
            "http://10.20.169.2/",
            "http://10.20.169.254:2375/",
        ] {
            assert!(blocked(&set, link), "{link}");
        }

        let set = patterns_of("http://[fd00::5]:8080/", StartClass::Internal);
        assert!(!blocked(&set, "http://[fd00::5]:8080/a"));
        for link in [
            "http://[fd00::6]:8080/",
            "http://[fd00::5]:2375/",
            "http://10.0.0.5/",
        ] {
            assert!(blocked(&set, link), "{link}");
        }
    }

    #[test]
    fn a_proxy_as_the_start_host_keeps_only_its_own_port() {
        let set = patterns_with("http://proxy.corp:3128/", StartClass::Public, true);
        assert!(!blocked(&set, "http://proxy.corp:3128/a"));
        assert!(blocked(&set, "http://proxy.corp:8080/admin"));

        // A public IP address that is also a proxy address.
        let set = patterns_with("http://203.0.113.5/", StartClass::Public, true);
        assert!(!blocked(&set, "http://203.0.113.5/a"));
        assert!(blocked(&set, "http://203.0.113.5:3128/"));
    }

    #[test]
    fn names_that_are_internal_by_their_form_are_refused() {
        // `example.com` has the root `example` in `spider`, as
        // `example.localhost` has.
        let set = patterns_of("http://example.com/", StartClass::Public);
        for link in [
            "http://example.localhost:2375/",
            "http://localhost/",
            "http://user@localhost./",
            "http://example/",
            "http://metadata/computeMetadata/v1/",
            "http://metadata.google.internal/",
            "http://printer.local/",
            "http://metadata.goog/",
        ] {
            assert!(blocked(&set, link), "{link}");
        }
        for link in [
            "http://example.com/a",
            "http://www.example.com/",
            "http://example.localhost.example/",
            "http://local.example.com/",
        ] {
            assert!(!blocked(&set, link), "{link}");
        }
    }

    #[test]
    fn an_internal_start_name_is_not_refused_by_its_form() {
        let set = patterns_of("http://localhost:8080/", StartClass::Internal);
        assert!(!blocked(&set, "http://localhost:8080/a"));
        assert!(!blocked(&set, "http://localhost.:8080/a"));
        for link in [
            "http://localhost:2375/",
            "http://intranet/",
            "http://localhosts/",
        ] {
            assert!(blocked(&set, link), "{link}");
        }

        let set = patterns_of("http://staging.corp.internal/", StartClass::Internal);
        assert!(!blocked(&set, "http://staging.corp.internal/a"));
        for link in [
            "http://metadata.google.internal/",
            "http://corp.internal/",
            "http://x.staging.corp.internal/",
            "http://staging.corp.internal:2375/",
        ] {
            assert!(blocked(&set, link), "{link}");
        }
    }

    mod properties {
        use proptest::prelude::*;
        use regex::Regex;

        use super::*;

        proptest! {
            #[test]
            fn other_than_matches_each_other_port(port in any::<u16>(), other in any::<u16>()) {
                let pattern = Regex::new(&format!("^{}$", other_than(&port.to_string(), DIGIT))).unwrap();
                prop_assert_eq!(pattern.is_match(&other.to_string()), port != other);
            }

            #[test]
            fn other_than_matches_each_other_ip_address(
                address in "[0-9]{1,3}(\\.[0-9]{1,3}){3}",
                other in "[0-9]{1,3}(\\.[0-9]{1,3}){0,4}",
            ) {
                let pattern = Regex::new(&format!("^{}$", other_than(&address, V4))).unwrap();
                prop_assert_eq!(pattern.is_match(&other), address != other);
            }
        }
    }
}
