//! The sites that keep cookies, as the site data sheet lists them, and what clearing one of them covers.

use std::collections::{BTreeMap, BTreeSet};

use berilo_core::site::domain_of;
use berilo_engine::{DataSession, Engine};
use url::Url;

/// One site of the sheet.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Site {
    /// The registrable domain, or the address of an IP.
    pub name: String,
    /// The hosts its cookies are for, without the leading dot.
    pub hosts: Vec<String>,
    pub cookies: u32,
}

/// The site of a cookie's host.
fn site_of_host(host: &str) -> String {
    Url::parse(&format!("https://{host}/"))
        .ok()
        .and_then(|url| domain_of(&url))
        .unwrap_or_else(|| host.to_owned())
}

/// Groups the cookie domains the engine gives by site.
pub fn group(domains: &[(String, u32)]) -> Vec<Site> {
    let mut sites: BTreeMap<String, Site> = BTreeMap::new();
    for (domain, count) in domains {
        let host = domain.trim_start_matches('.');
        if host.is_empty() {
            continue;
        }
        let name = site_of_host(host);
        let site = sites.entry(name.clone()).or_default();
        site.name = name;
        site.cookies = site.cookies.saturating_add(*count);
        if !site.hosts.iter().any(|h| h == host) {
            site.hosts.push(host.to_owned());
        }
    }
    sites.into_values().collect()
}

/// The origins whose storage goes with `site`: both schemes of its cookie
/// hosts, and every address of `seen` (tabs, history) that is of that site.
pub fn origins<'a>(site: &Site, seen: impl Iterator<Item = &'a str>) -> Vec<String> {
    let mut out: BTreeSet<String> = BTreeSet::new();
    for host in site.hosts.iter().chain([&site.name]) {
        for scheme in ["https", "http"] {
            if let Ok(url) = Url::parse(&format!("{scheme}://{host}/")) {
                out.insert(url.origin().ascii_serialization());
            }
        }
    }
    for url in seen.filter_map(|url| Url::parse(url).ok()) {
        if domain_of(&url).as_deref() == Some(site.name.as_str()) {
            out.insert(url.origin().ascii_serialization());
        }
    }
    out.into_iter().collect()
}

/// Each site of the profile with its cookies; `None` when the engine did not
/// answer in time.
pub fn listed(engine: &mut impl Engine, session: &DataSession) -> Option<Vec<(String, u32)>> {
    let sites = group(&engine.cookie_domains(session)?);
    Some(sites.into_iter().map(|s| (s.name, s.cookies)).collect())
}

/// Deletes the cookies and storage of the site `name` in the profile and
/// nothing else; `false` when not all of it went. `seen` are the addresses
/// open or visited, whose origins go too.
pub fn clear<'a>(
    engine: &mut impl Engine,
    session: &DataSession,
    name: &str,
    seen: impl Iterator<Item = &'a str>,
) -> bool {
    let Some(domains) = engine.cookie_domains(session) else {
        return false;
    };
    let Some(site) = group(&domains).into_iter().find(|s| s.name == name) else {
        return true;
    };
    let origins = origins(&site, seen);
    engine.clear_site(session, &site.hosts, &origins)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_site_covers_its_own_hosts_and_origins_only() {
        let sites = group(&[
            (".a.example".into(), 2),
            ("www.a.example".into(), 1),
            ("b.example".into(), 4),
            ("127.0.0.1".into(), 1),
        ]);
        let names: Vec<&str> = sites.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["127.0.0.1", "a.example", "b.example"]);
        let a = &sites[1];
        assert_eq!((a.cookies, a.hosts.len()), (3, 2));
        let seen = [
            "https://cdn.a.example:8443/x",
            "https://b.example/",
            "https://a.example.evil.test/",
        ];
        let got = origins(a, seen.into_iter());
        assert!(got.contains(&"https://cdn.a.example:8443".to_owned()));
        assert!(got.contains(&"http://www.a.example".to_owned()));
        assert!(got
            .iter()
            .all(|o| !o.contains("b.example") && !o.contains("evil")));
    }
}
