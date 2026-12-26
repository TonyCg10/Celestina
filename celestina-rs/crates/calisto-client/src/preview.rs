//! The approved Barita preview's data as areas: real snapshots of Calisto 0.2 on the author's
//! machine (paths anonymized), a `flatpak` area derived from the override files, and synthetic
//! `connections`, `destinations` and `aur_pending` (documentation names and addresses only), and the
//! antivirus areas `scans` and `quarantine` (the F8 preview's values) and synthetic `net_rules`. Profiles,
//! candidates and `AppImage`s are the F5 previews' examples over the author's desktop entries.

use std::collections::{BTreeMap, BTreeSet};

use crate::client::AreaStore;
use crate::fake::{is_broad_entry, refresh, store_from};
use crate::proto::{
    AppKind, AppRef, Area, AreaState, Bus, BusEntry, BusPolicy, ContextEntry, EntryMode, EnvEntry,
    FlatpakItem, Item, Origin, OverviewAntivirus, OverviewConnections, PermSource, Permission,
    QuarantineItem, QuarantineState, ScansItem, ENGINE_KEY,
};

/// Override files by application id (`global` is the all-applications override).
const OVERRIDES: &[(&str, &str)] = &[
    (
        "app.twintaillauncher.ttl",
        include_str!("../preview/overrides/app.twintaillauncher.ttl"),
    ),
    (
        "app.xmcl.voxelum",
        include_str!("../preview/overrides/app.xmcl.voxelum"),
    ),
    (
        "com.brave.Browser",
        include_str!("../preview/overrides/com.brave.Browser"),
    ),
    (
        "com.getpostman.Postman",
        include_str!("../preview/overrides/com.getpostman.Postman"),
    ),
    (
        "com.github.tchx84.Flatseal",
        include_str!("../preview/overrides/com.github.tchx84.Flatseal"),
    ),
    (
        "com.google.AndroidStudio",
        include_str!("../preview/overrides/com.google.AndroidStudio"),
    ),
    (
        "com.modrinth.ModrinthApp",
        include_str!("../preview/overrides/com.modrinth.ModrinthApp"),
    ),
    (
        "com.rtosta.zapzap",
        include_str!("../preview/overrides/com.rtosta.zapzap"),
    ),
    (
        "com.slack.Slack",
        include_str!("../preview/overrides/com.slack.Slack"),
    ),
    (
        "com.usebottles.bottles",
        include_str!("../preview/overrides/com.usebottles.bottles"),
    ),
    (
        "com.valvesoftware.Steam",
        include_str!("../preview/overrides/com.valvesoftware.Steam"),
    ),
    (
        "com.vscodium.codium",
        include_str!("../preview/overrides/com.vscodium.codium"),
    ),
    (
        "com.vysp3r.ProtonPlus",
        include_str!("../preview/overrides/com.vysp3r.ProtonPlus"),
    ),
    ("global", include_str!("../preview/overrides/global")),
    (
        "io.dbeaver.DBeaverCommunity",
        include_str!("../preview/overrides/io.dbeaver.DBeaverCommunity"),
    ),
    (
        "io.gitlab.librewolf-community",
        include_str!("../preview/overrides/io.gitlab.librewolf-community"),
    ),
    (
        "io.lmms.LMMS",
        include_str!("../preview/overrides/io.lmms.LMMS"),
    ),
    (
        "net.lutris.Lutris",
        include_str!("../preview/overrides/net.lutris.Lutris"),
    ),
    (
        "net.retrodeck.retrodeck",
        include_str!("../preview/overrides/net.retrodeck.retrodeck"),
    ),
    (
        "one.ablaze.floorp",
        include_str!("../preview/overrides/one.ablaze.floorp"),
    ),
];

/// Installed Flatpak applications: id, name, version and runtime, tab separated.
const APPS: &str = include_str!("../preview/flatpak-apps.tsv");

const PERMISSIONS: [Permission; 6] = [
    Permission::Shared,
    Permission::Sockets,
    Permission::Devices,
    Permission::Features,
    Permission::Filesystems,
    Permission::Persistent,
];

pub(crate) fn build() -> BTreeMap<Area, AreaStore> {
    let files = [
        (Area::Overview, include_str!("../preview/overview.jsonl")),
        (
            Area::Vulnerabilities,
            include_str!("../preview/vulns.jsonl"),
        ),
        (Area::Sensors, include_str!("../preview/sensors.jsonl")),
        (
            Area::Permissions,
            include_str!("../preview/permissions.jsonl"),
        ),
        (Area::Reviews, include_str!("../preview/reviews.jsonl")),
        (Area::Listeners, include_str!("../preview/listeners.jsonl")),
        (Area::Services, include_str!("../preview/services.jsonl")),
        (Area::Drift, include_str!("../preview/drift.jsonl")),
        (
            Area::Connections,
            include_str!("../preview/connections.jsonl"),
        ),
        (
            Area::Destinations,
            include_str!("../preview/destinations.jsonl"),
        ),
        (
            Area::AurPending,
            include_str!("../preview/aur_pending.jsonl"),
        ),
        (Area::NetRules, include_str!("../preview/net_rules.jsonl")),
        (Area::Profiles, include_str!("../preview/profiles.jsonl")),
        (
            Area::ProfileCandidates,
            include_str!("../preview/profile_candidates.jsonl"),
        ),
        (Area::Appimages, include_str!("../preview/appimages.jsonl")),
        (Area::Scans, include_str!("../preview/scans.jsonl")),
        (
            Area::Quarantine,
            include_str!("../preview/quarantine.jsonl"),
        ),
    ];
    let mut areas: BTreeMap<Area, AreaStore> = files
        .into_iter()
        .map(|(area, text)| (area, store_from(area, text)))
        .collect();
    summarize_connections(&mut areas);
    summarize_antivirus(&mut areas);
    let flatpak = flatpak_items(areas.get(&Area::Permissions));
    let items = flatpak
        .into_iter()
        .map(|item| (item.key.clone(), Item::Flatpak(item)))
        .collect();
    let store = AreaStore {
        state: Some(AreaState::Ready),
        revision: 1,
        items,
        reason: None,
    };
    areas.insert(Area::Flatpak, store);
    areas
}

/// Fills `overview.connections` from the connection items, as the service does.
fn summarize_connections(areas: &mut BTreeMap<Area, AreaStore>) {
    let mut counts = OverviewConnections {
        apps: 0,
        destinations: 0,
        new: 0,
        learning: false,
    };
    for item in areas
        .get(&Area::Connections)
        .map(|store| store.items.values())
        .into_iter()
        .flatten()
    {
        if let Item::Connection(c) = item {
            counts.apps += 1;
            counts.destinations += c.destinations;
            counts.new += c.new;
            counts.learning |= c.learning_until.is_some();
        }
    }
    let overview = areas
        .get_mut(&Area::Overview)
        .map(|store| store.items.values_mut())
        .into_iter()
        .flatten();
    for item in overview {
        if let Item::Overview(o) = item {
            o.connections = Some(counts.clone());
        }
    }
}

/// Fills `overview.antivirus` from the engine and quarantine items, as the service does.
fn summarize_antivirus(areas: &mut BTreeMap<Area, AreaStore>) {
    let quarantined = areas
        .get(&Area::Quarantine)
        .map(|store| {
            store
                .items
                .values()
                .filter(|item| {
                    matches!(item, Item::Quarantine(QuarantineItem::Entry(e))
                        if e.state == QuarantineState::Quarantined)
                })
                .count()
        })
        .unwrap_or_default();
    let engine = areas
        .get(&Area::Scans)
        .and_then(|store| match store.items.get(ENGINE_KEY) {
            Some(Item::Scans(ScansItem::Engine(engine))) => Some(engine.clone()),
            _ => None,
        });
    let Some(engine) = engine else { return };
    let summary = OverviewAntivirus {
        state: engine.state,
        quarantined: u32::try_from(quarantined).unwrap_or(u32::MAX),
        old: engine.old,
        late: engine.daily.late,
    };
    let overview = areas
        .get_mut(&Area::Overview)
        .map(|store| store.items.values_mut())
        .into_iter()
        .flatten();
    for item in overview {
        if let Item::Overview(o) = item {
            o.antivirus = Some(summary.clone());
        }
    }
}

/// One word of a `[Context]` list: entry, mode, and whether it grants (`false` = `!entry`).
type Word = (String, Option<EntryMode>, bool);

/// One override file: `[Section]` then `key=value` lines.
#[derive(Default)]
struct Override {
    context: Vec<(Permission, Vec<Word>)>,
    bus: Vec<(Bus, String, BusPolicy)>,
    env: Vec<(String, String)>,
}

fn parse_override(text: &str) -> Override {
    let mut parsed = Override::default();
    let mut section = "";
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match section {
            "Context" => {
                let permission = Permission::from_word(key);
                if PERMISSIONS.contains(&permission) {
                    let entries: Vec<_> = value
                        .split(';')
                        .filter(|w| !w.is_empty())
                        .map(|word| {
                            let (negated, word) =
                                word.strip_prefix('!').map_or((false, word), |w| (true, w));
                            let (entry, mode) = split_entry(&permission, word);
                            (entry, mode, !negated)
                        })
                        .collect();
                    parsed.context.push((permission, entries));
                }
            }
            "Session Bus Policy" => {
                parsed
                    .bus
                    .push((Bus::Session, key.to_owned(), BusPolicy::from_word(value)))
            }
            "System Bus Policy" => {
                parsed
                    .bus
                    .push((Bus::System, key.to_owned(), BusPolicy::from_word(value)))
            }
            "Environment" => parsed.env.push((key.to_owned(), value.to_owned())),
            _ => {}
        }
    }
    parsed
}

/// `path:ro` is a filesystem entry with a mode; every other word is an entry as is.
fn split_entry(permission: &Permission, word: &str) -> (String, Option<EntryMode>) {
    if *permission == Permission::Filesystems {
        if let Some((entry, mode)) = word.rsplit_once(':') {
            let mode = EntryMode::from_word(mode);
            if !matches!(mode, EntryMode::Other(_)) {
                return (entry.to_owned(), Some(mode));
            }
        }
    }
    (word.to_owned(), None)
}

fn app_ref(id: &str, name: &str) -> AppRef {
    AppRef {
        kind: if id == "global" {
            AppKind::Unknown
        } else {
            AppKind::Flatpak
        },
        id: id.to_owned(),
        name: name.to_owned(),
        exe: None,
        unit: None,
        package: None,
    }
}

fn flatpak_items(permissions: Option<&AreaStore>) -> Vec<FlatpakItem> {
    let overrides: BTreeMap<&str, Override> = OVERRIDES
        .iter()
        .map(|(id, text)| (*id, parse_override(text)))
        .collect();
    let mut items = Vec::new();
    let mut installed = BTreeSet::new();
    for line in APPS.lines() {
        let mut cols = line.split('\t');
        let (Some(id), Some(name), Some(version), Some(runtime)) =
            (cols.next(), cols.next(), cols.next(), cols.next())
        else {
            continue;
        };
        installed.insert(id);
        let mut item = base_item(id, name, permissions);
        item.version = Some(version.to_owned());
        item.runtime = Some(runtime.to_owned());
        if let Some(over) = overrides.get(id) {
            layer(&mut item, over);
        }
        refresh(&mut item);
        items.push(item);
    }
    for (id, over) in &overrides {
        if installed.contains(id) {
            continue;
        }
        let mut item = base_item_empty(id);
        item.installed = false;
        layer_own(&mut item, over);
        refresh(&mut item);
        items.push(item);
    }
    items
}

fn base_item_empty(id: &str) -> FlatpakItem {
    FlatpakItem {
        key: id.to_owned(),
        app: app_ref(id, id),
        installed: false,
        version: None,
        runtime: None,
        has_override: false,
        context: Vec::new(),
        bus: Vec::new(),
        env: Vec::new(),
        raw: None,
        raw_truncated: false,
    }
}

/// An installed application with what the metadata and portal data say it has.
fn base_item(id: &str, name: &str, permissions: Option<&AreaStore>) -> FlatpakItem {
    let mut item = base_item_empty(id);
    item.installed = true;
    item.app = app_ref(id, name);
    let Some(store) = permissions else {
        return item;
    };
    for stored in store.items.values() {
        let Item::Permission(perm) = stored else {
            continue;
        };
        if perm.source != PermSource::Flatpak || perm.app.id != id {
            continue;
        }
        let permission = Permission::from_word(&perm.permission);
        if PERMISSIONS.contains(&permission) {
            for word in &perm.value {
                let (entry, mode) = split_entry(&permission, word);
                item.context.push(ContextEntry {
                    broad: is_broad_entry(&permission, &entry),
                    permission: permission.clone(),
                    entry,
                    mode,
                    on: true,
                    declared: true,
                    origin: Origin::App,
                });
            }
        } else if perm.permission == "session_bus" || perm.permission == "system_bus" {
            let bus = if perm.permission == "session_bus" {
                Bus::Session
            } else {
                Bus::System
            };
            for word in &perm.value {
                if let Some((name, policy)) = word.split_once('=') {
                    let policy = BusPolicy::from_word(policy);
                    item.bus.push(BusEntry {
                        bus: bus.clone(),
                        name: name.to_owned(),
                        broad: name == "org.freedesktop.Flatpak" && policy == BusPolicy::Talk,
                        policy,
                        origin: Origin::App,
                    });
                }
            }
        }
    }
    item
}

/// Puts an override on top of an installed application. The permission list already shows the
/// effective state, so a grant is found there; a denial is the entry that is missing.
fn layer(item: &mut FlatpakItem, over: &Override) {
    for (permission, entries) in &over.context {
        for (entry, mode, on) in entries {
            let found = item
                .context
                .iter_mut()
                .find(|e| e.permission == *permission && e.entry == *entry);
            match (found, on) {
                (Some(existing), true) => {
                    existing.origin = Origin::User;
                    existing.declared = false;
                }
                (Some(existing), false) => {
                    existing.on = false;
                    existing.origin = Origin::User;
                    existing.broad = false;
                }
                (None, _) => item.context.push(user_entry(permission, entry, mode, *on)),
            }
        }
    }
    layer_bus_env(item, over);
}

/// An override with no application under it: its own entries only.
fn layer_own(item: &mut FlatpakItem, over: &Override) {
    for (permission, entries) in &over.context {
        for (entry, mode, on) in entries {
            item.context.push(user_entry(permission, entry, mode, *on));
        }
    }
    layer_bus_env(item, over);
}

fn user_entry(
    permission: &Permission,
    entry: &str,
    mode: &Option<EntryMode>,
    on: bool,
) -> ContextEntry {
    ContextEntry {
        permission: permission.clone(),
        entry: entry.to_owned(),
        mode: mode.clone(),
        on,
        declared: !on,
        origin: Origin::User,
        broad: on && is_broad_entry(permission, entry),
    }
}

fn layer_bus_env(item: &mut FlatpakItem, over: &Override) {
    for (bus, name, policy) in &over.bus {
        let broad =
            name == "org.freedesktop.Flatpak" && matches!(policy, BusPolicy::Talk | BusPolicy::Own);
        match item
            .bus
            .iter_mut()
            .find(|e| e.bus == *bus && e.name == *name)
        {
            Some(existing) => {
                existing.policy = policy.clone();
                existing.origin = Origin::User;
                existing.broad = broad;
            }
            None => item.bus.push(BusEntry {
                bus: bus.clone(),
                name: name.clone(),
                policy: policy.clone(),
                origin: Origin::User,
                broad,
            }),
        }
    }
    for (name, value) in &over.env {
        item.env.push(EnvEntry {
            name: name.clone(),
            value: value.clone(),
            origin: Origin::User,
        });
    }
}
