//! The switches answered by name in the default search.

use celestina_core::desktop_entry::DesktopEntry;
use celestina_shell::launcher::{score, Match};

use super::bounded;
use crate::launcher::commands::Switch;

/// The most switches the default search lists; its caller cuts to it.
pub const MAX_ACTIONS: usize = 2;

/// A switch that answers a query by its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionHit {
    pub switch: Switch,
    pub quality: Match,
}

/// Every switch whose name `query` matches, best first (the caller filters
/// them and keeps [`MAX_ACTIONS`]); none for a blank query. The caller
/// passes the names
/// (the product copy), so this module holds no text.
#[must_use]
pub fn hits(query: &str, name: &dyn Fn(Switch) -> &'static str) -> Vec<ActionHit> {
    let query = bounded(query.trim());
    if query.is_empty() {
        return Vec::new();
    }
    let mut found: Vec<ActionHit> = Switch::ALL
        .into_iter()
        .filter_map(|switch| {
            let probe = DesktopEntry {
                name: name(switch).to_owned(),
                ..DesktopEntry::default()
            };
            let quality = score(&probe, &query)?;
            Some(ActionHit { switch, quality })
        })
        .collect();
    // Stable: equal tiers keep the switches' own order.
    found.sort_by_key(|hit| std::cmp::Reverse(hit.quality));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn name(switch: Switch) -> &'static str {
        match switch {
            Switch::Notificaciones => "Notifications",
            Switch::NoMolestar => "Do not disturb",
            Switch::Actividad => "Activity",
            Switch::Bandeja => "Tray",
            Switch::Sistema => "System",
            Switch::Reloj => "Clock",
        }
    }

    fn switches(hits: &[ActionHit]) -> Vec<Switch> {
        hits.iter().map(|hit| hit.switch).collect()
    }

    #[test]
    fn a_switch_answers_by_its_name_best_first() {
        let got = hits("not", &name);
        // "Notifications" starts with it; "Do not disturb" has a word that does.
        assert_eq!(switches(&got), [Switch::Notificaciones, Switch::NoMolestar]);
        assert_eq!(got[0].quality, Match::Prefix);
        assert_eq!(got[1].quality, Match::WordStart);
        assert_eq!(switches(&hits("CLOCK", &name)), [Switch::Reloj]);
        assert!(hits("zzz", &name).is_empty());
    }

    #[test]
    fn every_switch_that_matches_answers_and_a_blank_query_none() {
        // The caller cuts to `MAX_ACTIONS` after its own filter.
        assert!(hits("t", &name).len() > MAX_ACTIONS);
        assert!(hits("", &name).is_empty());
        assert!(hits("   ", &name).is_empty());
        assert!(hits(&"t".repeat(10_000), &name).is_empty());
    }
}
