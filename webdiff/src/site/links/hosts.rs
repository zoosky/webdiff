//! The hosts of the link check (f0011): the old host, and the staging
//! hosts.

use std::collections::HashSet;

use url::Url;

use super::Input;

/// The host and the port of the staging host `value`: a host, or a host and
/// a port, for example `staging.new.example:8443` or `[::1]:8080`. The port
/// comes from the text, so `:443` stays. With no port, each port matches.
///
/// # Errors
///
/// Returns the reason for a value with a scheme, a path, a query, a user,
/// or no host, or with a port that is not a number up to 65535.
pub(crate) fn staging_host(value: &str) -> Result<(String, Option<u16>), &'static str> {
    let value = value.trim();
    if value.contains("://") {
        return Err("give the host with no scheme, for example `staging.new.example`");
    }
    if value.contains(['/', '?', '#', '@']) || value.is_empty() {
        return Err("give only a host, or a host and a port");
    }
    let (host, port) = match value.rsplit_once(':') {
        // A colon in an IPv6 address is not a port.
        Some((host, port)) if !host.contains(':') || host.ends_with(']') => {
            let port = port
                .parse::<u16>()
                .map_err(|_| "the port must be a number from 0 to 65535")?;
            (host, Some(port))
        }
        _ => (value, None),
    };
    let url = Url::parse(&format!("http://{host}/"))
        .map_err(|_| "it is not a host name or an IP address")?;
    let host = url.host_str().ok_or("it has no host")?;
    Ok((host.to_ascii_lowercase(), port))
}

/// The hosts of the old site, of the new site, and of staging.
pub(super) struct Hosts {
    /// The hosts of the start URL and the origin of the old site, when the
    /// new site has an other host.
    old: HashSet<String>,
    /// The staging hosts, with their port when the value has one, when the
    /// new site has an other host.
    staging: Vec<(String, Option<u16>)>,
    /// The hosts of the start URL and the origin of the new site.
    new: HashSet<String>,
}

impl Hosts {
    pub(super) fn new(input: &Input<'_>) -> Self {
        let host = |url: &Url| url.host_str().map(str::to_ascii_lowercase);
        let new: HashSet<String> = [
            &input.new.crawled.start,
            input.new.crawled.inventory.origin(),
        ]
        .into_iter()
        .filter_map(host)
        .collect();
        let old = [&input.old.start, input.old.inventory.origin()]
            .into_iter()
            .filter_map(host)
            .filter(|old| !new.contains(old))
            .collect();
        // `Check::run` refused a value that is not valid.
        let staging = input
            .staging_hosts
            .iter()
            .filter_map(|value| staging_host(value).ok())
            .filter(|(host, _)| !new.contains(host))
            .collect();
        Self { old, staging, new }
    }

    /// The hosts of the new site and the staging hosts. A site with
    /// credentials can need them on these hosts, and the external check
    /// sends none.
    pub(super) fn private(&self) -> HashSet<String> {
        self.new
            .iter()
            .cloned()
            .chain(self.staging.iter().map(|(host, _)| host.clone()))
            .collect()
    }

    /// True for a URL on the host of the old site.
    pub(super) fn is_old(&self, url: &Url) -> bool {
        url.host_str()
            .is_some_and(|host| self.old.contains(&host.to_ascii_lowercase()))
    }

    /// True for a URL on a staging host. A port compares with the port of
    /// the URL, or with the default port of its scheme.
    pub(super) fn is_staging(&self, url: &Url) -> bool {
        let Some(host) = url.host_str().map(str::to_ascii_lowercase) else {
            return false;
        };
        self.staging.iter().any(|(staging, port)| {
            *staging == host && port.is_none_or(|port| url.port_or_known_default() == Some(port))
        })
    }
}
