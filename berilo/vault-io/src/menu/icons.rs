//! The site icons (favicons) of the vault menu's rows: which item addresses have one, where it is asked, and the ones held in memory until the vault locks.

use std::{collections::BTreeMap, sync::Arc};

use url::{Host, Url};

use berilo_engine::FetchId;

use super::super::matching;

/// Bitwarden's icon service, for an account of its cloud.
const CLOUD: &str = "https://icons.bitwarden.net";

/// The host of an item address whose icon may be asked for: `https` or
/// without a scheme, and a name of the public Internet (never an address, a
/// local name or an onion service). Whoever serves the icons learns it.
pub fn eligible(uri: &str) -> Option<String> {
    let url: Url = matching::item_url(uri)?;
    if url.scheme() != "https" {
        return None;
    }
    let Some(Host::Domain(name)) = url.host() else {
        return None;
    };
    let name = name.trim_end_matches('.');
    // It becomes a path segment of the icon's address.
    let plain = name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_'));
    let onion = name.rsplit('.').next() == Some("onion");
    (plain && !onion && berilo_core::site::is_public_name(name)).then(|| name.to_owned())
}

/// Where `host`'s icon is: on the person's own `server`, else on Bitwarden's.
pub fn url(server: Option<&str>, host: &str) -> String {
    match server {
        Some(server) => format!("{server}/icons/{host}/icon.png"),
        None => format!("{CLOUD}/{host}/icon.png"),
    }
}

/// An icon's RGBA pixels and size.
pub type Picture = Arc<(Vec<u8>, (u32, u32))>;

enum Icon {
    /// The fetch's id, once the engine gave it.
    Asked(Option<FetchId>),
    /// No picture came; not asked again until the next unlock.
    Missing,
    Ready(Picture),
}

/// The icons asked for and received, by host. Memory only.
#[derive(Default)]
pub struct Icons(BTreeMap<String, Icon>);

impl Icons {
    /// Whether `host`'s icon has to be asked for now; it then counts as asked.
    pub fn ask(&mut self, host: &str) -> bool {
        let new = !self.0.contains_key(host);
        if new {
            self.0.insert(host.to_owned(), Icon::Asked(None));
        }
        new
    }

    /// The engine's id for the fetch of `host`'s icon.
    pub fn sent(&mut self, host: &str, id: FetchId) {
        if let Some(icon @ Icon::Asked(None)) = self.0.get_mut(host) {
            *icon = Icon::Asked(Some(id));
        }
    }

    /// A fetch ended; `true` when a picture was taken. One asked before the
    /// last lock is dropped.
    pub fn arrived(&mut self, id: FetchId, picture: Option<(Vec<u8>, (u32, u32))>) -> bool {
        let waiting = self
            .0
            .values_mut()
            .find(|icon| matches!(icon, Icon::Asked(Some(asked)) if *asked == id));
        let Some(icon) = waiting else {
            return false;
        };
        let taken = picture.is_some();
        *icon = picture.map_or(Icon::Missing, |p| Icon::Ready(Arc::new(p)));
        taken
    }

    pub fn ready(&self) -> impl Iterator<Item = (&str, &Picture)> {
        self.0.iter().filter_map(|(host, icon)| match icon {
            Icon::Ready(picture) => Some((host.as_str(), picture)),
            _ => None,
        })
    }

    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_public_https_name_has_an_icon() {
        for (uri, host) in [
            ("https://bank.example.com/login", "bank.example.com"),
            ("bank.example.com", "bank.example.com"),
            ("HTTPS://Shop.Example.CO.UK:8443", "shop.example.co.uk"),
            ("https://bank.example.com./", "bank.example.com"),
        ] {
            assert_eq!(eligible(uri).as_deref(), Some(host), "{uri}");
        }
    }

    #[test]
    fn plain_http_and_other_schemes_are_refused() {
        for uri in [
            "http://example.com",
            "ftp://example.com",
            "androidapp://com.example",
            "",
        ] {
            assert_eq!(eligible(uri), None, "{uri}");
        }
    }

    #[test]
    fn an_ip_address_is_refused() {
        for uri in [
            "https://192.168.1.1",
            "8.8.8.8",
            "https://[::1]/",
            "https://[2001:db8::1]",
            "https://2130706433",
        ] {
            assert_eq!(eligible(uri), None, "{uri}");
        }
    }

    #[test]
    fn a_name_without_a_public_suffix_is_refused() {
        for uri in [
            "router",
            "https://com",
            "https://co.uk",
            "https://nas.invented",
        ] {
            assert_eq!(eligible(uri), None, "{uri}");
        }
    }

    macro_rules! refused {
        ($($test:ident: $uri:literal,)+) => {$(
            #[test]
            fn $test() {
                assert_eq!(eligible($uri), None);
            }
        )+};
    }

    refused! {
        localhost_is_refused: "https://localhost:8080",
        a_dot_localhost_name_is_refused: "https://app.localhost",
        a_dot_local_name_is_refused: "https://printer.local",
        a_dot_lan_name_is_refused: "https://nas.lan",
        a_dot_internal_name_is_refused: "https://git.corp.internal",
        a_home_arpa_name_is_refused: "https://box.home.arpa",
        an_onion_name_is_refused: "https://abcdefgh.onion",
    }

    #[test]
    fn an_own_server_serves_its_icons() {
        assert_eq!(
            url(Some("https://vault.example:8443"), "bank.example.com"),
            "https://vault.example:8443/icons/bank.example.com/icon.png"
        );
        assert_eq!(
            url(None, "bank.example.com"),
            "https://icons.bitwarden.net/bank.example.com/icon.png"
        );
    }

    #[test]
    fn an_answer_nobody_waits_for_is_dropped() {
        let mut icons = Icons::default();
        assert!(icons.ask("a.example.com"));
        icons.sent("a.example.com", FetchId(1));
        icons.clear();
        assert!(!icons.arrived(FetchId(1), Some((vec![0; 4], (1, 1)))));
        assert_eq!(icons.ready().count(), 0);
    }
}
