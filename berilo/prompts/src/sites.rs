//! The decisions a profile holds, one row per site and kind or protocol, for the settings page: listing them and taking them back.

use berilo_core::permissions::{Decision, Kind};

use crate::{Action, Prompts};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Kind(Kind),
    /// The scheme of links another app opens.
    Protocol(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SiteRow {
    pub site: String,
    pub what: What,
    pub allowed: bool,
}

/// The kinds `permisos.toml` is read for.
const LISTED: [(Kind, &str); 4] = [
    (Kind::Camera, "camera"),
    (Kind::Microphone, "microphone"),
    (Kind::Notifications, "notifications"),
    (Kind::ClipboardRead, "clipboard_read"),
];

impl SiteRow {
    /// Names the row in [`Prompts::forget_row`].
    pub fn key(&self) -> String {
        let what = match &self.what {
            What::Kind(kind) => LISTED
                .iter()
                .find(|(k, _)| k == kind)
                .map_or("", |(_, word)| word),
            // No kind's word holds a colon.
            What::Protocol(scheme) => return format!("{} {scheme}:", self.site),
        };
        format!("{} {what}", self.site)
    }
}

impl Prompts {
    pub fn site_rows(&self) -> Vec<SiteRow> {
        let kinds = self.stored.sites().flat_map(|(site, held)| {
            LISTED.iter().filter_map(move |(kind, _)| {
                Some(SiteRow {
                    site: site.to_owned(),
                    what: What::Kind(*kind),
                    allowed: held.get(*kind)? == Decision::Allow,
                })
            })
        });
        let protocols = self
            .protocols
            .iter()
            .map(|(site, scheme, decision)| SiteRow {
                site: site.to_owned(),
                what: What::Protocol(scheme.to_owned()),
                allowed: decision == Decision::Allow,
            });
        let mut rows: Vec<SiteRow> = kinds.chain(protocols).collect();
        // Stable: a site's kinds stay before its protocols.
        rows.sort_by(|a, b| a.site.cmp(&b.site));
        rows
    }

    /// Takes one decision back. A "once" of the same site goes with it; a
    /// camera already on stays on until the page lets it go.
    pub fn forget_row(&mut self, key: &str) -> Vec<Action> {
        let Some((site, what)) = key.rsplit_once(' ') else {
            return Vec::new();
        };
        if let Some(scheme) = what.strip_suffix(':') {
            return if self.protocols.forget(site, scheme) {
                vec![Action::SaveProtocols]
            } else {
                Vec::new()
            };
        }
        let Some((kind, _)) = LISTED.iter().find(|(_, word)| *word == what) else {
            return Vec::new();
        };
        if *kind == Kind::Notifications {
            self.end_once(Some(site));
        }
        if self.stored.forget(site, *kind) {
            vec![Action::SavePermissions]
        } else {
            Vec::new()
        }
    }

    pub fn forget_all(&mut self) -> Vec<Action> {
        self.stored.clear();
        self.protocols.clear();
        self.end_once(None);
        vec![Action::SavePermissions, Action::SaveProtocols]
    }
}
