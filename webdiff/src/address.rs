//! The address checks of the guards against requests to internal services:
//! which hosts and IP addresses are internal, and the normal form of a host
//! for a comparison. The guard of the crawl (`crawl::guard`) and the guard
//! of Chrome for the screenshots (`visual`) share them, so the two apply one
//! rule.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

#[cfg(feature = "crawl")]
use crate::url::{Host, Url};

/// The form of a host for a comparison: lower case, with no brackets around
/// an IPv6 address, and with no final dot. So `PROXY.corp.`, `proxy.corp`,
/// and `[::1]` compare as `proxy.corp` and `::1`.
///
/// The resolver and the redirect policy compare each host in this form, so
/// the two checks agree on which host is the start host or a proxy host.
pub(crate) fn host_key(host: &str) -> String {
    let host = host
        .strip_prefix('[')
        .and_then(|inner| inner.strip_suffix(']'))
        .unwrap_or(host);
    host.trim_end_matches('.').to_ascii_lowercase()
}

/// The IP address in the host of `url`, or `None` when the host is a name.
#[cfg(feature = "crawl")]
pub(crate) fn host_ip(url: &Url) -> Option<IpAddr> {
    match url.host() {
        Some(Host::Ipv4(ip)) => Some(IpAddr::V4(ip)),
        Some(Host::Ipv6(ip)) => Some(IpAddr::V6(ip)),
        _ => None,
    }
}

/// True when the host of `url` is an internal address: an address that is
/// not a public unicast address, `localhost`, or a cloud metadata host.
///
/// The check is wider than the redirect guard of `spider`. It also covers
/// the shared address space, the reserved and multicast ranges, and IPv4
/// addresses inside IPv6 (IPv4-mapped, IPv4-compatible, NAT64, and 6to4).
/// It looks only at the host of the URL. The resolver of the guard checks
/// the addresses that a host name resolves to (b0014).
#[cfg(feature = "crawl")]
pub(crate) fn is_internal(url: &Url) -> bool {
    match url.host() {
        None => true,
        Some(Host::Ipv4(ip)) => internal_v4(ip),
        Some(Host::Ipv6(ip)) => internal_v6(ip),
        Some(Host::Domain(name)) => internal_name(name),
    }
}

/// True when the host name `name` is a name of a local or private network,
/// whatever its addresses are.
pub(crate) fn internal_name(name: &str) -> bool {
    let name = name.trim_end_matches('.').to_ascii_lowercase();
    // A single label (`metadata`, `intranet`) is a name of the local
    // network. `.internal` and `.local` are names of private networks, for
    // example `metadata.google.internal` and `instance-data.ec2.internal`.
    !name.contains('.')
        || name.ends_with(".localhost")
        || name.ends_with(".internal")
        || name.ends_with(".local")
        || name == "metadata.goog"
}

/// True when `ip` is not a public unicast address (see [`internal_v4`] and
/// [`internal_v6`]).
pub(crate) fn internal_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => internal_v4(ip),
        IpAddr::V6(ip) => internal_v6(ip),
    }
}

/// True when `ip` is not a public unicast IPv4 address.
fn internal_v4(ip: Ipv4Addr) -> bool {
    let [a, b, c, _] = ip.octets();
    ip.is_loopback()
        || ip.is_private()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || ip.is_documentation()
        // 0.0.0.0/8, "this network".
        || a == 0
        // 100.64.0.0/10, the shared address space of carrier-grade NAT.
        || (a == 100 && (64..128).contains(&b))
        // 192.0.0.0/24, the IETF protocol assignments.
        || (a == 192 && b == 0 && c == 0)
        // 198.18.0.0/15, the benchmark networks.
        || (a == 198 && (b == 18 || b == 19))
        // 240.0.0.0/4, reserved.
        || a >= 240
}

/// True when `ip` is not a public unicast IPv6 address, or when it holds an
/// IPv4 address that is internal (see [`embedded_v4`]).
fn internal_v6(ip: Ipv6Addr) -> bool {
    let segments = ip.segments();
    ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_unique_local()
        || ip.is_unicast_link_local()
        || ip.is_multicast()
        // fec0::/10, the deprecated site-local addresses.
        || (segments[0] & 0xffc0) == 0xfec0
        // 2001:db8::/32, documentation.
        || segments[..2] == [0x2001, 0xdb8]
        // 100::/64, discard only.
        || segments[..4] == [0x100, 0, 0, 0]
        || embedded_v4(ip).is_some_and(internal_v4)
}

/// The IPv4 address inside the IPv6 address `ip`, or `None`. The forms are
/// IPv4-mapped (`::ffff:a.b.c.d`), IPv4-compatible (`::a.b.c.d`), NAT64
/// (`64:ff9b::/96`, and the local-use prefix `64:ff9b:1::/48` of RFC 8215),
/// and 6to4 (`2002::/16`, with the IPv4 address in the bits 16 to 47).
fn embedded_v4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let segments = ip.segments();
    let v4 = |high: u16, low: u16| {
        let [a, b] = high.to_be_bytes();
        let [c, d] = low.to_be_bytes();
        Ipv4Addr::new(a, b, c, d)
    };
    if let Some(mapped) = ip.to_ipv4_mapped() {
        Some(mapped)
    } else if segments[..6] == [0; 6]
        || segments[..6] == [0x64, 0xff9b, 0, 0, 0, 0]
        || segments[..3] == [0x64, 0xff9b, 1]
    {
        Some(v4(segments[6], segments[7]))
    } else if segments[0] == 0x2002 {
        Some(v4(segments[1], segments[2]))
    } else {
        None
    }
}

/// `ip` and the IPv4 address inside it, when it has one (see
/// [`embedded_v4`]). The proxy addresses compare in these forms, so
/// `::ffff:203.0.113.5` is the proxy address `203.0.113.5`.
#[cfg(feature = "crawl")]
pub(crate) fn ip_forms(ip: IpAddr) -> Vec<IpAddr> {
    match ip {
        IpAddr::V4(_) => vec![ip],
        IpAddr::V6(v6) => std::iter::once(ip)
            .chain(embedded_v4(v6).map(IpAddr::V4))
            .collect(),
    }
}

#[cfg(all(test, feature = "crawl"))]
mod tests {
    use super::*;

    fn url(text: &str) -> Url {
        Url::parse(text).unwrap()
    }

    #[test]
    fn public_addresses_are_not_internal() {
        for target in [
            "http://8.8.8.8/",
            "http://100.63.255.255/",
            "http://100.128.0.1/",
            "http://198.20.0.1/",
            "http://192.0.1.1/",
            "http://www.new.example/",
            "http://[2001:4860:4860::8888]/",
            "http://[64:ff9b::808:808]/",
            "http://[2002:808:808::1]/",
        ] {
            assert!(!is_internal(&url(target)), "{target}");
        }
    }

    #[test]
    fn embedded_ipv4_addresses_are_found() {
        let v4 = |text: &str| embedded_v4(text.parse().unwrap());
        let expected = Some("203.0.113.5".parse().unwrap());
        assert_eq!(v4("::ffff:203.0.113.5"), expected);
        assert_eq!(v4("64:ff9b::cb00:7105"), expected);
        assert_eq!(v4("64:ff9b:1::cb00:7105"), expected);
        assert_eq!(v4("2002:cb00:7105::1"), expected);
        assert_eq!(v4("2606:4700::1111"), None);
    }

    #[test]
    fn host_keys_compare_without_case_brackets_and_final_dot() {
        assert_eq!(host_key("PROXY.corp."), "proxy.corp");
        assert_eq!(host_key("[2606:4700::1111]"), "2606:4700::1111");
        assert_eq!(host_key("a.example"), "a.example");
    }

    #[test]
    fn host_ip_gives_the_address_of_an_ip_host_only() {
        assert_eq!(
            host_ip(&url("http://[::1]:8080/")),
            Some("::1".parse().unwrap())
        );
        assert_eq!(
            host_ip(&url("http://10.0.0.5/")),
            Some("10.0.0.5".parse().unwrap())
        );
        assert_eq!(host_ip(&url("http://staging.corp/")), None);
    }
}
