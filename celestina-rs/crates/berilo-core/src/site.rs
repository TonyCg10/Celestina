//! A page's site as Berilo keys its decisions by, and which hosts count as
//! local (threat model 5.3, 5.4 and decision D3).

use std::net::{Ipv4Addr, Ipv6Addr};

use url::{Host, Url};

/// The key of a site's decisions: scheme and registrable domain
/// (`https://example.co.uk`), or the address for an IP. `None` for a URL
/// that is not `http:` or `https:`.
pub fn site_of(url: &Url) -> Option<String> {
    Some(format!("{}://{}", url.scheme(), domain_of(url)?))
}

/// [`site_of`] without the scheme, for what a site keeps over either.
pub fn domain_of(url: &Url) -> Option<String> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    Some(match url.host()? {
        Host::Domain(name) => psl::domain_str(name).unwrap_or(name).to_owned(),
        Host::Ipv4(ip) => ip.to_string(),
        Host::Ipv6(ip) => format!("[{ip}]"),
    })
}

/// Where the registrable domain (eTLD+1) of `host` starts and ends, as
/// byte offsets; `(0, host.len())` when it has none (an IP, a single label,
/// a public suffix itself).
pub fn registrable_span(host: &str) -> (usize, usize) {
    match psl::domain_str(host) {
        Some(domain) if host.ends_with(domain) => (host.len() - domain.len(), host.len()),
        _ => (0, host.len()),
    }
}

/// Whether `domain` is itself a public suffix (`co.uk`, `com`).
pub fn is_public_suffix(domain: &str) -> bool {
    psl::suffix_str(domain).is_some_and(|suffix| suffix == domain)
}

/// Names that never leave the machine or the home network.
const LOCAL_SUFFIXES: &[&str] = &[
    ".localhost",
    ".local",
    ".lan",
    ".home.arpa",
    ".internal",
    ".test",
];

/// A single label that is a public suffix (`com`, `dev`) names a public
/// zone, not an intranet host.
fn is_known_public_suffix(name: &str) -> bool {
    psl::suffix(name.as_bytes()).is_some_and(|s| s.is_known() && s.as_bytes() == name.as_bytes())
}

/// Whether `name` is a host of the public Internet: under a known public
/// suffix, not the suffix itself and not a local name or an address.
pub fn is_public_name(name: &str) -> bool {
    let Ok(Host::Domain(name)) = Host::parse(name) else {
        return false;
    };
    let name = name.trim_end_matches('.');
    !is_local_host(&Host::Domain(name))
        && psl::suffix(name.as_bytes())
            .is_some_and(|s| s.is_known() && s.as_bytes().len() < name.len())
}

/// Whether a certificate error on this host may be passed (D3): loopback and
/// private addresses, `localhost`, single-label names that are not a public
/// suffix, and the local suffixes. Never a public host.
pub fn is_local_host(host: &Host<&str>) -> bool {
    match host {
        Host::Ipv4(ip) => local_v4(*ip),
        Host::Ipv6(ip) => local_v6(ip),
        Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost"
                || (!name.contains('.') && !is_known_public_suffix(&name))
                || LOCAL_SUFFIXES.iter().any(|suffix| name.ends_with(suffix))
        }
    }
}

/// Whether the host is this machine itself.
pub fn is_loopback_host(host: &Host<&str>) -> bool {
    match host {
        Host::Ipv4(ip) => ip.is_loopback(),
        Host::Ipv6(ip) => {
            ip.is_loopback() || ip.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())
        }
        Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name == "localhost" || name.ends_with(".localhost")
        }
    }
}

/// Whether the network cannot have written the page: `https:`, or `http:`
/// from this machine.
pub fn is_authentic(url: &Url) -> bool {
    match url.scheme() {
        "https" => true,
        "http" => url.host().is_some_and(|host| is_loopback_host(&host)),
        _ => false,
    }
}

fn local_v4(ip: Ipv4Addr) -> bool {
    ip.is_loopback() || ip.is_private() || ip.is_link_local()
}

fn local_v6(ip: &Ipv6Addr) -> bool {
    if let Some(v4) = ip.to_ipv4_mapped() {
        return local_v4(v4);
    }
    let first = ip.segments()[0];
    ip.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
}

/// Certificate exceptions (5.4): (host, certificate SHA-256) for one tab, in
/// memory only, until the tab leaves the host or closes.
#[derive(Debug, Default)]
pub struct CertExceptions {
    by_tab: std::collections::HashMap<u64, (String, [u8; 32])>,
}

impl CertExceptions {
    /// The person passed the error on a local host. A public host is never
    /// taken (`is_local_host`).
    pub fn allow(&mut self, tab: u64, url: &Url, fingerprint: [u8; 32]) -> bool {
        url.host().is_some_and(|h| is_local_host(&h)) && self.allow_any(tab, url, fingerprint)
    }

    /// [`Self::allow`] on any host: only where the person's settings let a
    /// public one through.
    pub fn allow_any(&mut self, tab: u64, url: &Url, fingerprint: [u8; 32]) -> bool {
        let Some(host) = url.host() else { return false };
        self.by_tab.insert(tab, (host.to_string(), fingerprint));
        true
    }

    /// Whether `tab` holds an exception for this host and certificate.
    pub fn allows(&self, tab: u64, url: &Url, fingerprint: [u8; 32]) -> bool {
        let host = url.host().map(|h| h.to_string());
        self.by_tab
            .get(&tab)
            .is_some_and(|(h, fp)| Some(h) == host.as_ref() && *fp == fingerprint)
    }

    /// Whether `tab` is on an exception now (the bar stays red, the vault
    /// does not fill).
    pub fn active(&self, tab: u64) -> bool {
        self.by_tab.contains_key(&tab)
    }

    /// The tab committed `url`: leaving the host ends its exception.
    /// Returns whether one ended, so the engine's own memory of it is
    /// cleared too.
    pub fn committed(&mut self, tab: u64, url: &Url) -> bool {
        let host = url.host().map(|h| h.to_string());
        let left = self
            .by_tab
            .get(&tab)
            .is_some_and(|(h, _)| Some(h) != host.as_ref());
        if left {
            self.by_tab.remove(&tab);
        }
        left
    }

    pub fn closed(&mut self, tab: u64) -> bool {
        self.by_tab.remove(&tab).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(url: &str) -> bool {
        let url = Url::parse(url).unwrap();
        is_local_host(&url.host().unwrap())
    }

    #[test]
    fn only_this_machine_is_loopback() {
        let loopback = |url: &str| {
            let url = Url::parse(url).unwrap();
            is_loopback_host(&url.host().unwrap())
        };
        for url in [
            "http://localhost/",
            "http://a.localhost:80/",
            "http://127.8.0.1/",
            "http://[::1]/",
        ] {
            assert!(loopback(url), "{url}");
        }
        for url in [
            "http://192.168.1.1/",
            "http://nas/",
            "http://localhost.example/",
        ] {
            assert!(!loopback(url), "{url}");
        }
    }

    #[test]
    fn public_host_never_bypassable() {
        for url in [
            "https://example.com/",
            "https://bank.example.co.uk/",
            "https://8.8.8.8/",
            "https://[2001:db8::1]/",
            "https://localhost.example.com/",
            "https://test.com/",
        ] {
            assert!(!local(url), "{url}");
        }
    }

    #[test]
    fn local_hosts_are_local() {
        for url in [
            "https://localhost:8443/",
            "https://router/",
            "https://nas.local/",
            "https://printer.lan/",
            "https://x.home.arpa/",
            "https://app.internal/",
            "https://site.test/",
            "https://dev.localhost/",
            "https://127.0.0.1/",
            "https://192.168.1.1/",
            "https://10.0.0.2/",
            "https://[::1]/",
            "https://[fd00::1]/",
            "https://router./",
        ] {
            assert!(local(url), "{url}");
        }
    }

    #[test]
    fn public_names_are_not_local() {
        for url in [
            "https://com/",
            "https://dev/",
            "https://example.com/",
            "https://8.8.8.8/",
            "https://[2001:db8::1]/",
        ] {
            assert!(!local(url), "{url}");
        }
    }

    #[test]
    fn registrable_span_marks_etld_plus_one() {
        let host = "api.m.example.co.uk";
        let (start, end) = registrable_span(host);
        assert_eq!(&host[start..end], "example.co.uk");
        assert_eq!(registrable_span("co.uk"), (0, 5));
        assert!(is_public_suffix("co.uk"));
        assert!(!is_public_suffix("example.co.uk"));
    }

    #[test]
    fn exception_dies_with_tab() {
        let url = Url::parse("https://router.lan/admin").unwrap();
        let mut exceptions = CertExceptions::default();
        assert!(exceptions.allow(7, &url, [1; 32]));
        assert!(exceptions.allows(7, &url, [1; 32]));
        assert!(!exceptions.allows(8, &url, [1; 32]), "another tab");
        assert!(!exceptions.allows(7, &url, [2; 32]), "another certificate");
        assert!(!exceptions.committed(7, &Url::parse("https://router.lan/other").unwrap()));
        assert!(exceptions.committed(7, &Url::parse("https://example.com/").unwrap()));
        assert!(!exceptions.active(7));
        assert!(exceptions.allow(7, &url, [1; 32]));
        assert!(exceptions.closed(7));
        assert!(!exceptions.allows(7, &url, [1; 32]));
        let public = Url::parse("https://bank.example/").unwrap();
        assert!(!exceptions.allow(9, &public, [1; 32]));
    }

    #[test]
    fn site_keys_the_registrable_domain() {
        let site = |u: &str| site_of(&Url::parse(u).unwrap());
        assert_eq!(
            site("https://a.b.example.co.uk/x").as_deref(),
            Some("https://example.co.uk")
        );
        assert_eq!(
            site("http://example.com/").as_deref(),
            Some("http://example.com")
        );
        assert_eq!(
            site("https://192.168.1.1:8443/").as_deref(),
            Some("https://192.168.1.1")
        );
        assert_eq!(site("file:///etc/passwd"), None);
    }
}
