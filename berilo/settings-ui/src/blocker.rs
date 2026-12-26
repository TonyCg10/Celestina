//! What the blocker's and packages' rows say that `ajustes.toml` does not: the
//! sites without blocking, the lists' age and failures, the vault's sites.

use std::collections::{BTreeSet, HashSet};

use berilo_blocker::update::When;
use berilo_settings::{ActionId, Settings};

use crate::{lists, Facts, ListData, ListRow};

/// What the window knows about the blocker.
#[derive(Clone, Debug, Default)]
pub struct BlockerShown {
    /// The profile's sites without blocking.
    pub sites: Vec<String>,
    /// Own list addresses whose last fetch failed.
    pub failed: HashSet<String>,
    pub busy: bool,
    pub updated: Option<When>,
}

/// The browser's copy for those rows.
pub struct BlockerWords {
    pub count: fn(usize) -> String,
    /// A site key as the address bar shows it.
    pub site: fn(&str) -> String,
    pub updated: fn(Option<&When>) -> String,
    pub updating: &'static str,
    pub failed: &'static str,
}

/// Adds the rows' notes, busy state and sheets to `facts`.
pub fn blocker_facts(
    facts: &mut Facts,
    shown: &BlockerShown,
    values: &Settings,
    words: &BlockerWords,
) {
    let blocked: Vec<String> = lists::rows(ActionId::PackageBlocked, values, &[])
        .into_iter()
        .map(|row| row.title)
        .collect();
    let updated = if shown.busy {
        words.updating.to_owned()
    } else {
        (words.updated)(shown.updated.as_ref())
    };
    // One row for the `https:` and the `http:` site of a host, taken back
    // together.
    let sites: BTreeSet<String> = shown.sites.iter().map(|s| (words.site)(s)).collect();
    facts.notes.extend([
        ("blocker_sites", (words.count)(sites.len())),
        ("lists_now", updated),
        ("package_blocked", blocked.join(", ")),
    ]);
    if shown.busy {
        facts.disabled.push("lists_now");
    }
    let sites = sites.into_iter().map(|site| ListRow {
        key: site.clone(),
        title: site,
        detail: String::new(),
        removable: true,
    });
    let mut own = lists::rows(ActionId::OwnLists, values, &[]);
    for row in &mut own {
        if shown.failed.contains(&row.key) {
            words.failed.clone_into(&mut row.detail);
        }
    }
    for (action, rows) in [
        (ActionId::BlockerSites, sites.collect()),
        (ActionId::OwnLists, own),
    ] {
        facts.lists.push(ListData {
            action,
            rows,
            extra: Vec::new(),
        });
    }
}
