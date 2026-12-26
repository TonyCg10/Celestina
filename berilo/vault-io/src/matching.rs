//! Which vault items belong to a frame (threat model 7.5): ASCII hosts after
//! IDNA, registrable domain for names, exact host and port for IPs and
//! non-default ports; scheme, path and Bitwarden's match type ignored.

use url::{Host, Url};

use berilo_settings::VaultMatch;

use super::rbw::Item;

/// What two URLs must share for an item to be offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    host: String,
    port: Option<u16>,
    matching: VaultMatch,
}

/// The key of an `http:` or `https:` URL; `None` for anything else.
pub fn key(url: &Url) -> Option<Key> {
    key_by(url, VaultMatch::Domain)
}

/// The key under the person's rule: a name's registrable domain, or the
/// whole host.
pub fn key_by(url: &Url, matching: VaultMatch) -> Option<Key> {
    if !matches!(url.scheme(), "http" | "https") {
        return None;
    }
    let host = match url.host()? {
        Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            if !name.is_ascii() {
                return None;
            }
            match matching {
                VaultMatch::Domain => {
                    let (start, end) = berilo_core::site::registrable_span(&name);
                    name[start..end].to_owned()
                }
                VaultMatch::Host => name,
            }
        }
        Host::Ipv4(ip) => ip.to_string(),
        Host::Ipv6(ip) => format!("[{ip}]"),
    };
    Some(Key {
        host,
        port: url.port(),
        matching,
    })
}

/// An item URI as a URL: one without a scheme is read as a host; other
/// schemes are ignored.
pub fn item_url(uri: &str) -> Option<Url> {
    let uri = uri.trim();
    if uri.is_empty() || uri.len() > 2048 {
        return None;
    }
    let url = if uri.contains("://") {
        Url::parse(uri).ok()?
    } else {
        Url::parse(&format!("https://{uri}")).ok()?
    };
    matches!(url.scheme(), "http" | "https").then_some(url)
}

/// Whether `item` has a URI of the frame's site, by the frame key's rule.
pub fn offered(item: &Item, frame: &Key) -> bool {
    item.uris
        .iter()
        .filter_map(|u| item_url(u))
        .filter_map(|u| key_by(&u, frame.matching))
        .any(|k| &k == frame)
}

/// The items to offer for a frame, in the vault's order.
pub fn for_frame<'a>(items: &'a [Item], frame: &Url) -> Vec<&'a Item> {
    for_frame_by(items, frame, VaultMatch::Domain)
}

/// The same under the person's rule.
pub fn for_frame_by<'a>(items: &'a [Item], frame: &Url, matching: VaultMatch) -> Vec<&'a Item> {
    let Some(frame) = key_by(frame, matching) else {
        return Vec::new();
    };
    items.iter().filter(|item| offered(item, &frame)).collect()
}

/// Search over every item, by name, user or URI, case ignored.
pub fn search<'a>(items: &'a [Item], query: &str) -> Vec<&'a Item> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    items
        .iter()
        .filter(|i| {
            i.name.to_lowercase().contains(&q)
                || i.user.to_lowercase().contains(&q)
                || i.uris.iter().any(|u| u.to_lowercase().contains(&q))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(uris: &[&str]) -> Item {
        Item {
            id: "0b5f7c4e-1a2b-4c3d-8e9f-001122334455".into(),
            name: "x".into(),
            user: "u".into(),
            uris: uris.iter().map(|u| (*u).to_owned()).collect(),
        }
    }

    fn url(s: &str) -> Url {
        Url::parse(s)
            .unwrap_or_else(|_| Url::parse("about:blank").unwrap_or_else(|_| unreachable!()))
    }

    #[test]
    fn fill_matches_frame_origin_only() {
        let bank = item(&["https://www.banco.example/login"]);
        assert_eq!(
            for_frame(
                std::slice::from_ref(&bank),
                &url("https://clientes.banco.example/")
            )
            .len(),
            1
        );
        assert_eq!(
            for_frame(std::slice::from_ref(&bank), &url("http://banco.example/")).len(),
            1,
            "scheme ignored"
        );
        assert!(for_frame(
            std::slice::from_ref(&bank),
            &url("https://banco.example.evil.com/")
        )
        .is_empty());
        assert!(for_frame(
            std::slice::from_ref(&bank),
            &url("https://evilbanco.example/")
        )
        .is_empty());
        let bare = item(&["banco.example"]);
        assert_eq!(
            for_frame(std::slice::from_ref(&bare), &url("https://banco.example/")).len(),
            1
        );
        let ftp = item(&["ftp://banco.example"]);
        assert!(for_frame(std::slice::from_ref(&ftp), &url("https://banco.example/")).is_empty());
    }

    #[test]
    fn idn_lookalike_never_matches() {
        // Cyrillic "a" (U+0430) in place of the Latin one.
        let real = item(&["https://paypal.com"]);
        let fake = url("https://p\u{430}ypal.com/");
        assert!(fake.host_str().is_some_and(|h| h.starts_with("xn--")));
        assert!(for_frame(std::slice::from_ref(&real), &fake).is_empty());
        let stored_fake = item(&["https://p\u{430}ypal.com"]);
        assert!(for_frame(
            std::slice::from_ref(&stored_fake),
            &url("https://paypal.com/")
        )
        .is_empty());
    }

    #[test]
    fn ips_and_ports_match_exactly() {
        let router = item(&["http://192.168.1.1:8080"]);
        assert_eq!(
            for_frame(
                std::slice::from_ref(&router),
                &url("http://192.168.1.1:8080/x")
            )
            .len(),
            1
        );
        assert!(for_frame(std::slice::from_ref(&router), &url("http://192.168.1.1/")).is_empty());
        assert!(for_frame(
            std::slice::from_ref(&router),
            &url("http://192.168.1.2:8080/")
        )
        .is_empty());
        let site = item(&["https://example.com"]);
        assert!(for_frame(
            std::slice::from_ref(&site),
            &url("https://example.com:8443/")
        )
        .is_empty());
    }

    #[test]
    fn the_exact_host_rule_offers_no_sibling_host() {
        let bank = [item(&["https://www.banco.example/login"])];
        let offered = |matching, at: &str| !for_frame_by(&bank, &url(at), matching).is_empty();
        assert!(offered(
            VaultMatch::Domain,
            "https://clientes.banco.example/"
        ));
        for at in ["https://clientes.banco.example/", "https://banco.example/"] {
            assert!(!offered(VaultMatch::Host, at), "{at}");
        }
        assert!(offered(VaultMatch::Host, "https://www.banco.example/x"));
        assert!(!offered(
            VaultMatch::Host,
            "https://www.banco.example:8443/"
        ));
        let router = [item(&["http://192.168.1.1:8080"])];
        for matching in [VaultMatch::Domain, VaultMatch::Host] {
            let rows = |at: &str| for_frame_by(&router, &url(at), matching).len();
            assert_eq!(rows("http://192.168.1.1:8080/x"), 1);
            assert_eq!(rows("http://192.168.1.1/"), 0);
        }
    }

    #[test]
    fn search_covers_every_item() {
        let items = [
            item(&["https://a.example"]),
            Item {
                name: "Banco".into(),
                ..item(&[])
            },
        ];
        assert_eq!(search(&items, "banco").len(), 1);
        assert_eq!(search(&items, "a.example").len(), 1);
        assert!(search(&items, "  ").is_empty());
    }
}
