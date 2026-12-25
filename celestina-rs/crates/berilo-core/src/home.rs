//! Start-page top sites: the hosts a profile visits most, grouped and filtered (pure).

use std::collections::HashMap;

use crate::history::Entry;

/// One tile of the start page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Site {
    /// Host without a leading `www.`.
    pub host: String,
    /// `scheme://host/` of the host's most visited address.
    pub url: String,
    /// First letter of `host`, upper case.
    pub letter: char,
    pub visits: u32,
    /// Seconds since the Unix epoch of the latest visit.
    pub time: u64,
}

struct Acc<'a> {
    site: Site,
    best_visits: u32,
    best_url: &'a str,
}

/// The `n` most visited web hosts, leaving out pinned hosts, the search
/// engine's and `hidden` ones: [`pick`] over [`rank`].
pub fn top_sites(
    history: &[Entry],
    visited: &[Entry],
    pinned_urls: &[&str],
    engine_host: &str,
    hidden: &[String],
    n: usize,
) -> Vec<Site> {
    pick(&rank(history, visited), pinned_urls, engine_host, hidden, n)
}

/// Every web host visited, most visited first (ties: latest, then host).
/// `history` is the file's entries and `visited` this session's; one URL in
/// both counts once, with the larger count, because the file may already hold
/// the session's visits. The costly part: callers keep the result until the
/// visits change.
pub fn rank(history: &[Entry], visited: &[Entry]) -> Vec<Site> {
    let mut per_url: HashMap<&str, (u32, u64)> = HashMap::new();
    for e in history.iter().chain(visited) {
        let slot = per_url.entry(e.url.as_str()).or_insert((0, 0));
        slot.0 = slot.0.max(e.visits);
        slot.1 = slot.1.max(e.time);
    }
    let mut hosts: HashMap<String, Acc<'_>> = HashMap::new();
    for (url, (visits, time)) in per_url {
        let Some((scheme, host)) = web_parts(url) else {
            continue;
        };
        let key = bare(&host);
        if key.is_empty() {
            continue;
        }
        let acc = hosts.entry(key.clone()).or_insert_with(|| Acc {
            site: Site {
                letter: key.chars().next().map_or('?', |c| c.to_ascii_uppercase()),
                host: key,
                url: String::new(),
                visits: 0,
                time: 0,
            },
            best_visits: 0,
            best_url: "",
        });
        acc.site.visits = acc.site.visits.saturating_add(visits);
        acc.site.time = acc.site.time.max(time);
        // Ties on one host: the larger URL string, so the pick is stable.
        if visits > acc.best_visits || (visits == acc.best_visits && acc.best_url < url) {
            acc.best_visits = visits;
            acc.best_url = url;
            acc.site.url = format!("{scheme}://{host}/");
        }
    }
    let mut sites: Vec<Site> = hosts.into_values().map(|a| a.site).collect();
    sites.sort_by(|a, b| {
        b.visits
            .cmp(&a.visits)
            .then(b.time.cmp(&a.time))
            .then(a.host.cmp(&b.host))
    });
    sites
}

/// The first `n` of `ranked` that are not pinned, the engine's or hidden.
pub fn pick(
    ranked: &[Site],
    pinned_urls: &[&str],
    engine_host: &str,
    hidden: &[String],
    n: usize,
) -> Vec<Site> {
    let mut excluded: Vec<String> = hidden.iter().map(|h| bare(h)).collect();
    excluded.push(bare(engine_host));
    excluded.extend(
        pinned_urls
            .iter()
            .filter_map(|u| web_host(u))
            .map(|h| bare(&h)),
    );
    ranked
        .iter()
        .filter(|s| !excluded.contains(&s.host))
        .take(n)
        .cloned()
        .collect()
}

fn bare(host: &str) -> String {
    let lower = host.trim().to_ascii_lowercase();
    lower.strip_prefix("www.").unwrap_or(&lower).to_owned()
}

fn web_parts(url: &str) -> Option<(String, String)> {
    let parsed = url::Url::parse(url).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    // An explicit port is another site (two local servers are two tiles).
    let host = match parsed.port() {
        Some(port) => format!("{}:{port}", parsed.host_str()?),
        None => parsed.host_str()?.to_owned(),
    };
    Some((parsed.scheme().to_owned(), host))
}

fn web_host(url: &str) -> Option<String> {
    web_parts(url).map(|(_, host)| host)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn e(time: u64, url: &str, visits: u32) -> Entry {
        Entry {
            time,
            url: url.into(),
            title: String::new(),
            visits,
        }
    }

    fn hosts(sites: &[Site]) -> Vec<&str> {
        sites.iter().map(|s| s.host.as_str()).collect()
    }

    #[test]
    fn keeps_ports_apart_and_in_the_address() {
        let h = [
            e(1, "http://localhost:3000/a", 3),
            e(1, "http://localhost:8080/", 2),
        ];
        let s = top_sites(&h, &[], &[], "", &[], 8);
        assert_eq!(hosts(&s), ["localhost:3000", "localhost:8080"]);
        assert_eq!(s[0].url, "http://localhost:3000/");
    }

    #[test]
    fn groups_www_and_bare_host() {
        let h = [e(1, "https://www.a.com/x", 2), e(2, "https://a.com/y", 3)];
        let s = top_sites(&h, &[], &[], "", &[], 8);
        assert_eq!(hosts(&s), ["a.com"]);
        assert_eq!(s[0].visits, 5);
        assert_eq!(s[0].letter, 'A');
        assert_eq!(s[0].url, "https://a.com/");
        assert_eq!(s[0].time, 2);
    }

    #[test]
    fn sums_history_and_session_but_not_the_same_url_twice() {
        let h = [e(1, "https://a.com/x", 2), e(1, "https://b.com/", 4)];
        let v = [e(5, "https://a.com/x", 2), e(6, "https://a.com/z", 1)];
        let s = top_sites(&h, &v, &[], "", &[], 8);
        assert_eq!((s[0].host.as_str(), s[0].visits), ("b.com", 4));
        assert_eq!((s[1].host.as_str(), s[1].visits), ("a.com", 3));
    }

    #[test]
    fn excludes_pinned_engine_hidden_and_non_web() {
        let h = [
            e(1, "https://pinned.com/a", 9),
            e(1, "https://www.engine.com/", 9),
            e(1, "https://hid.com/", 9),
            e(1, "about:blank", 9),
            e(1, "file:///tmp/x", 9),
            e(1, "data:text/plain,hi", 9),
            e(1, "https://ok.com/", 1),
        ];
        let s = top_sites(
            &h,
            &[],
            &["https://www.pinned.com/other"],
            "engine.com",
            &["WWW.Hid.com".to_owned()],
            8,
        );
        assert_eq!(hosts(&s), ["ok.com"]);
    }

    #[test]
    fn keeps_only_n() {
        let h = [
            e(1, "https://a.com/", 3),
            e(1, "https://b.com/", 2),
            e(1, "https://c.com/", 1),
        ];
        assert_eq!(
            hosts(&top_sites(&h, &[], &[], "", &[], 2)),
            ["a.com", "b.com"]
        );
    }

    #[test]
    fn ties_go_to_the_latest_visit() {
        let h = [e(1, "https://old.com/", 2), e(9, "https://new.com/", 2)];
        assert_eq!(
            hosts(&top_sites(&h, &[], &[], "", &[], 8)),
            ["new.com", "old.com"]
        );
    }

    #[test]
    fn url_is_the_most_visited_address_root() {
        let h = [e(1, "http://a.com/p", 1), e(1, "https://a.com/q?x=1", 5)];
        assert_eq!(top_sites(&h, &[], &[], "", &[], 8)[0].url, "https://a.com/");
    }
}
