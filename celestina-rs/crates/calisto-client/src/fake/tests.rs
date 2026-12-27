//! The fake source: its data, and `act`/`undo` on it.

use super::*;
use crate::proto::{
    EngineItem, EngineState, EntryMode, PermSource, QuarantineEntry, QuarantineItem,
    QuarantineState, ScanKind, ScanWhat, ScansItem, Scope, ServiceItem, UnitOp, WatchKind,
};

fn flatpak(source: &FakeSource, key: &str) -> Option<FlatpakItem> {
    source
        .area(Area::Flatpak)
        .items
        .into_iter()
        .find_map(|item| match item {
            Item::Flatpak(item) if item.key == key => Some(item),
            _ => None,
        })
}

fn grant(app: &str, permission: Permission, entry: &str) -> Action {
    Action::FlatpakEntry {
        app: app.to_owned(),
        permission,
        entry: entry.to_owned(),
        mode: None,
        state: EntryState::Grant,
    }
}

#[test]
fn the_fixtures_fill_every_area() {
    let source = FakeSource::from_fixtures();
    assert_eq!(source.link(), Link::Ready);
    for area in Area::ALL {
        let view = source.area(area);
        assert_eq!(view.state, AreaState::Ready, "{area:?}");
        assert!(!view.items.is_empty(), "{area:?}");
    }
    assert_eq!(source.actions().len(), 35);
}

#[test]
fn the_preview_has_the_numbers_of_the_approved_artifact() {
    let source = FakeSource::preview();
    assert_eq!(source.area(Area::Vulnerabilities).items.len(), 22);
    assert_eq!(source.area(Area::Drift).items.len(), 3);
    let portal_without_app = source
        .area(Area::Permissions)
        .items
        .iter()
        .filter(|item| matches!(item, Item::Permission(p) if p.source == PermSource::Portal && p.app.id.is_empty()))
        .count();
    assert_eq!(portal_without_app, 29);
    let all = source.area(Area::Flatpak).items;
    let leftovers = all
        .iter()
        .filter(|i| matches!(i, Item::Flatpak(f) if !f.installed && f.key != "global"))
        .count();
    let installed = all
        .iter()
        .filter(|i| matches!(i, Item::Flatpak(f) if f.installed))
        .count();
    assert_eq!((leftovers, installed), (7, 16));
    let lutris = flatpak(&source, "net.lutris.Lutris").expect("lutris");
    assert!(!lutris.installed && lutris.has_override);
    assert!(lutris
        .raw
        .as_deref()
        .unwrap_or_default()
        .contains("filesystems=!/run/media;!/media;"));
    let global = flatpak(&source, "global").expect("global");
    assert_eq!(global.env.len(), 4);
    let bottles = flatpak(&source, "com.usebottles.bottles").expect("bottles");
    assert!(bottles
        .bus
        .iter()
        .any(|b| b.name == "org.freedesktop.Flatpak" && b.origin == Origin::User && b.broad));
    let postman = flatpak(&source, "com.getpostman.Postman").expect("postman");
    assert!(postman
        .context
        .iter()
        .any(|e| e.entry == "home" && !e.on && e.origin == Origin::User));
}

#[test]
fn a_broad_grant_warns_in_the_dry_run_and_writes_nothing() {
    let source = FakeSource::preview();
    let action = grant("com.stremio.Stremio", Permission::Filesystems, "home");
    let result = source.act(&[action], true).expect("result");
    assert_eq!(result.status, ResultStatus::Applied);
    assert_eq!(result.warnings, [Warning::Broad]);
    assert_eq!(result.undo_id, None);
    let [Effect::FlatpakOverride { before, after, .. }] = result.effects.as_slice() else {
        panic!("one override effect, got {:?}", result.effects);
    };
    assert_eq!(before, &None);
    assert_eq!(after.as_deref(), Some("[Context]\nfilesystems=home;\n"));
    assert!(
        !flatpak(&source, "com.stremio.Stremio")
            .expect("item")
            .has_override
    );
    assert!(source.area(Area::Journal).items.is_empty());
}

#[test]
fn an_applied_change_is_journaled_and_undo_can_be_undone() {
    let source = FakeSource::preview();
    let action = grant("com.stremio.Stremio", Permission::Sockets, "gpg-agent");
    let applied = source.act(&[action], false).expect("result");
    let id = applied.undo_id.expect("undo id");
    let item = flatpak(&source, "com.stremio.Stremio").expect("item");
    assert!(item.has_override && item.raw.as_deref() == Some("[Context]\nsockets=gpg-agent;\n"));
    assert_eq!(source.area(Area::Journal).items.len(), 1);

    let undone = source.undo(&id).expect("undo");
    assert_eq!(undone.status, ResultStatus::Applied);
    assert!(
        !flatpak(&source, "com.stremio.Stremio")
            .expect("item")
            .has_override
    );
    let journal = source.area(Area::Journal).items;
    assert!(
        matches!(&journal[0], Item::Journal(j) if j.state == JournalState::Undone && !j.undoable)
    );

    let redone = source
        .undo(&undone.undo_id.expect("undo of the undo"))
        .expect("undo again");
    assert_eq!(redone.status, ResultStatus::Applied);
    assert!(
        flatpak(&source, "com.stremio.Stremio")
            .expect("item")
            .has_override
    );
    assert_eq!(
        source.undo(&id).expect("old record").status,
        ResultStatus::Already
    );
}

#[test]
fn undo_refuses_when_the_override_changed_since() {
    let source = FakeSource::preview();
    let first = source
        .act(
            &[grant(
                "com.stremio.Stremio",
                Permission::Sockets,
                "ssh-auth",
            )],
            false,
        )
        .expect("first");
    source
        .act(
            &[grant("com.stremio.Stremio", Permission::Sockets, "pcsc")],
            false,
        )
        .expect("second");
    let refused = source.undo(&first.undo_id.expect("id")).expect("undo");
    assert_eq!(
        (refused.status, refused.reason),
        (ResultStatus::Refused, Some(Reason::ChangedSince))
    );
    assert!(
        flatpak(&source, "com.stremio.Stremio")
            .expect("item")
            .has_override
    );
}

#[test]
fn deny_default_and_already_follow_the_override_rules() {
    let source = FakeSource::preview();
    let deny = |state| Action::FlatpakEntry {
        app: "com.valvesoftware.Steam".to_owned(),
        permission: Permission::Devices,
        entry: "all".to_owned(),
        mode: None,
        state,
    };
    let denied = source.act(&[deny(EntryState::Deny)], false).expect("deny");
    assert_eq!(denied.status, ResultStatus::Applied);
    let steam = flatpak(&source, "com.valvesoftware.Steam").expect("steam");
    assert!(steam
        .context
        .iter()
        .any(|e| e.entry == "all" && !e.on && !e.broad));
    assert!(steam
        .raw
        .as_deref()
        .unwrap_or_default()
        .contains("devices=!all;"));
    assert_eq!(
        source
            .act(&[deny(EntryState::Deny)], false)
            .expect("again")
            .status,
        ResultStatus::Already
    );
    let back = source
        .act(&[deny(EntryState::Default)], false)
        .expect("default");
    assert_eq!(back.status, ResultStatus::Applied);
    let steam = flatpak(&source, "com.valvesoftware.Steam").expect("steam");
    assert!(steam
        .context
        .iter()
        .any(|e| e.entry == "all" && e.on && e.origin == Origin::App));
    let mode = Action::FlatpakEntry {
        app: "com.stremio.Stremio".to_owned(),
        permission: Permission::Filesystems,
        entry: "/mnt/x".to_owned(),
        mode: Some(EntryMode::Ro),
        state: EntryState::Grant,
    };
    source.act(&[mode], false).expect("mode");
    let raw = flatpak(&source, "com.stremio.Stremio").expect("item").raw;
    assert_eq!(raw.as_deref(), Some("[Context]\nfilesystems=/mnt/x:ro;\n"));
}

#[test]
fn bus_env_and_reset_edit_one_override() {
    let source = FakeSource::preview();
    let app = "com.stremio.Stremio".to_owned();
    let batch = [
        Action::FlatpakBus {
            app: app.clone(),
            bus: Bus::Session,
            name: "org.freedesktop.Flatpak".to_owned(),
            policy: BusPolicy::Talk,
        },
        Action::FlatpakEnv {
            app: app.clone(),
            name: "GTK_THEME".to_owned(),
            value: Some("Adwaita".to_owned()),
        },
    ];
    let result = source.act(&batch, false).expect("batch");
    assert_eq!(result.effects.len(), 1, "one file, one effect");
    let raw = flatpak(&source, &app)
        .expect("item")
        .raw
        .unwrap_or_default();
    assert_eq!(
        raw,
        "[Session Bus Policy]\norg.freedesktop.Flatpak=talk\n\n[Environment]\nGTK_THEME=Adwaita\n"
    );
    let reset = source
        .act(&[Action::FlatpakReset { app: app.clone() }], false)
        .expect("reset");
    assert_eq!(reset.status, ResultStatus::Applied);
    assert!(
        !flatpak(&source, &app)
            .expect("still installed")
            .has_override
    );
    // A leftover disappears with its file.
    source
        .act(
            &[Action::FlatpakReset {
                app: "net.lutris.Lutris".to_owned(),
            }],
            false,
        )
        .expect("reset lutris");
    assert!(flatpak(&source, "net.lutris.Lutris").is_none());
}

#[test]
fn portal_and_drift_actions_change_their_areas() {
    let source = FakeSource::preview();
    let perms = |source: &FakeSource| source.area(Area::Permissions).items.len();
    let start = perms(&source);
    let delete = Action::PortalDelete {
        table: "screencast".to_owned(),
        id: "3MwVsUwdvm5d6hNZFWJyUw".to_owned(),
        app: String::new(),
    };
    let result = source.act(&[delete], false).expect("delete");
    assert!(
        matches!(result.effects.as_slice(), [Effect::Portal { table, after: None, .. }] if table == "screencast")
    );
    assert_eq!(perms(&source), start - 1);
    let set = Action::PortalSet {
        table: "notifications".to_owned(),
        id: "notification".to_owned(),
        app: "com.stremio.Stremio".to_owned(),
        value: vec!["no".to_owned()],
    };
    assert_eq!(
        source.act(&[set], false).expect("set").status,
        ResultStatus::Applied
    );
    assert_eq!(perms(&source), start);
    let key = match &source.area(Area::Drift).items[0] {
        Item::Drift(d) => d.key.clone(),
        other => panic!("drift item expected, got {other:?}"),
    };
    let ack = source
        .act(&[Action::DriftAck { key: key.clone() }], false)
        .expect("ack");
    assert_eq!(ack.effects, [Effect::Drift { key: key.clone() }]);
    assert_eq!(source.area(Area::Drift).items.len(), 2);
    let undo = source.undo(&ack.undo_id.expect("id")).expect("undo");
    assert_eq!(undo.status, ResultStatus::Applied);
    assert_eq!(source.area(Area::Drift).items.len(), 3);
    let unknown = source
        .act(
            &[Action::DriftAck {
                key: "nope".to_owned(),
            }],
            false,
        )
        .expect("unknown");
    assert_eq!(
        (unknown.status, unknown.reason),
        (ResultStatus::Refused, Some(Reason::InvalidTarget))
    );
}

#[test]
fn a_batch_is_all_or_none_and_bad_text_is_refused() {
    let source = FakeSource::preview();
    let good = grant("com.stremio.Stremio", Permission::Devices, "all");
    let bad = grant("com.stremio.Stremio", Permission::Filesystems, "a;b");
    let refused = source.act(&[good, bad], false).expect("batch");
    assert_eq!(
        (refused.status, refused.reason),
        (ResultStatus::Refused, Some(Reason::InvalidTarget))
    );
    assert!(
        !flatpak(&source, "com.stremio.Stremio")
            .expect("item")
            .has_override
    );
    assert!(matches!(source.act(&[], false), Err(CallError::Invalid(_))));
}

#[test]
fn with_actions_off_a_change_is_refused_as_disabled() {
    let source = FakeSource::preview().with_link(Link::ReadOnly);
    assert!(source.actions().is_empty());
    let result = source
        .act(&[grant("a.b.C", Permission::Devices, "all")], false)
        .expect("result");
    assert_eq!(
        (result.status, result.reason),
        (ResultStatus::Refused, Some(Reason::Disabled))
    );
}

#[test]
fn the_clock_writes_rfc3339() {
    let at = now_rfc3339();
    assert_eq!(at.len(), 20);
    assert!(at.starts_with("20") && at.ends_with('Z'), "{at}");
}

#[test]
fn deny_on_persistent_is_refused_and_global_deny_writes_the_bang() {
    let source = FakeSource::preview();
    let deny = |app: &str, permission| Action::FlatpakEntry {
        app: app.to_owned(),
        permission,
        entry: ".steam".to_owned(),
        mode: None,
        state: EntryState::Deny,
    };
    let refused = source
        .act(
            &[deny("com.valvesoftware.Steam", Permission::Persistent)],
            false,
        )
        .expect("persistent");
    assert_eq!(
        (refused.status, refused.reason),
        (ResultStatus::Refused, Some(Reason::InvalidTarget))
    );
    let global = source
        .act(&[deny("global", Permission::Filesystems)], false)
        .expect("global");
    assert_eq!(global.status, ResultStatus::Applied);
    let raw = flatpak(&source, "global").and_then(|g| g.raw);
    assert!(raw.unwrap_or_default().contains("filesystems=!.steam;"));
}

#[test]
fn an_env_value_may_hold_semicolons_up_to_1024_bytes() {
    let source = FakeSource::preview();
    let env = |value: String| Action::FlatpakEnv {
        app: "com.stremio.Stremio".to_owned(),
        name: "PATH".to_owned(),
        value: Some(value),
    };
    let long = "x".repeat(1024);
    for ok in ["/a;/b".to_owned(), long] {
        assert_eq!(
            source.act(&[env(ok)], false).expect("env").status,
            ResultStatus::Applied
        );
    }
    for bad in ["x".repeat(1025), "a\\b".to_owned(), "a\nb".to_owned()] {
        let refused = source.act(&[env(bad)], false).expect("env");
        assert_eq!(refused.reason, Some(Reason::InvalidTarget));
    }
    let backslash = grant("com.stremio.Stremio", Permission::Filesystems, "a\\b");
    assert_eq!(
        source.act(&[backslash], false).expect("entry").reason,
        Some(Reason::InvalidTarget)
    );
}

fn connection(source: &FakeSource, key: &str) -> ConnectionItem {
    source
        .area(Area::Connections)
        .items
        .into_iter()
        .find_map(|item| match item {
            Item::Connection(item) if item.key == key => Some(item),
            _ => None,
        })
        .expect("connection")
}

fn overview_new(source: &FakeSource) -> u32 {
    match source.area(Area::Overview).items.first() {
        Some(Item::Overview(o)) => o.connections.as_ref().map_or(u32::MAX, |c| c.new),
        _ => u32::MAX,
    }
}

const FLOORP: &str = "flatpak:one.ablaze.floorp";

#[test]
fn the_preview_has_the_connections_of_the_approved_artifact() {
    let source = FakeSource::preview();
    let apps = source.area(Area::Connections).items;
    assert_eq!(apps.len(), 8);
    let floorp = connection(&source, FLOORP);
    assert_eq!(
        (
            floorp.destinations,
            floorp.new,
            floorp.loopback,
            floorp.learning_until
        ),
        (53, 3, 4, None)
    );
    assert_eq!(
        connection(&source, "user:magnetitad.service")
            .programs
            .len(),
        2
    );
    assert_eq!(connection(&source, "exe:unresolved").app.id, "unresolved");
    assert_eq!(overview_new(&source), 3);
    // Destinations follow the focus.
    assert!(source.area(Area::Destinations).items.is_empty());
    source.focus_destinations(Some(FLOORP));
    let destinations = source.area(Area::Destinations).items;
    assert_eq!(destinations.len(), 53);
    assert!(destinations.iter().all(|i| matches!(i, Item::Destination(d)
        if d.app == FLOORP && d.name.as_deref().is_none_or(|n| n.ends_with("example.com") || n.ends_with("example.net")))));
    source.focus_destinations(None);
    assert!(source.area(Area::Destinations).items.is_empty());
}

#[test]
fn ack_clears_new_and_undo_restores_it() {
    let source = FakeSource::preview();
    source.focus_destinations(Some(FLOORP));
    let new_keys = |source: &FakeSource| -> Vec<String> {
        source
            .area(Area::Destinations)
            .items
            .iter()
            .filter_map(|i| match i {
                Item::Destination(d) if d.new => Some(d.key.clone()),
                _ => None,
            })
            .collect()
    };
    let keys = new_keys(&source);
    assert_eq!(keys.len(), 3);
    let one = Action::DestinationAck {
        app: FLOORP.to_owned(),
        keys: Some(vec![keys[0].clone()]),
    };
    let first = source.act(&[one], false).expect("result");
    assert_eq!(first.status, ResultStatus::Applied);
    assert_eq!(new_keys(&source).len(), 2);
    assert_eq!(
        (connection(&source, FLOORP).new, overview_new(&source)),
        (2, 2)
    );
    let all = Action::DestinationAck {
        app: FLOORP.to_owned(),
        keys: None,
    };
    let second = source
        .act(std::slice::from_ref(&all), false)
        .expect("result");
    assert!(new_keys(&source).is_empty());
    assert_eq!(
        (connection(&source, FLOORP).new, overview_new(&source)),
        (0, 0)
    );
    assert_eq!(
        source.act(&[all], false).expect("result").status,
        ResultStatus::Already
    );
    let undo = second.undo_id.expect("undo id");
    assert_eq!(
        source.undo(&undo).expect("result").status,
        ResultStatus::Applied
    );
    assert_eq!(new_keys(&source).len(), 2);
    assert_eq!(
        (connection(&source, FLOORP).new, overview_new(&source)),
        (2, 2)
    );
    let undo = first.undo_id.expect("undo id");
    source.undo(&undo).expect("result");
    assert_eq!(new_keys(&source).len(), 3);
    let journal = source.area(Area::Journal).items;
    assert!(journal.iter().any(|i| matches!(i, Item::Journal(j)
        if j.summary.first().is_some_and(|s| s.kind == ActionKind::DestinationAck
            && s.app.as_deref() == Some(FLOORP)))));
}

#[test]
fn ack_of_an_unknown_key_or_application_is_refused() {
    let source = FakeSource::preview();
    let bad_key = Action::DestinationAck {
        app: FLOORP.to_owned(),
        keys: Some(vec!["nope".to_owned()]),
    };
    let bad_app = Action::DestinationAck {
        app: "flatpak:nope".to_owned(),
        keys: None,
    };
    for action in [bad_key, bad_app] {
        assert_eq!(
            source.act(&[action], false).expect("result").status,
            ResultStatus::Refused
        );
    }
    let too_many = Action::DestinationAck {
        app: FLOORP.to_owned(),
        keys: Some(vec!["k".to_owned(); 65]),
    };
    assert!(matches!(
        source.act(&[too_many], false),
        Err(CallError::Invalid(_))
    ));
}

#[test]
fn notify_sets_the_switch_and_null_returns_to_the_default() {
    let source = FakeSource::preview();
    assert!(connection(&source, FLOORP).notify);
    let set = |on| Action::ConnectionNotify {
        app: FLOORP.to_owned(),
        on,
    };
    assert_eq!(
        source
            .act(&[set(Some(true))], false)
            .expect("result")
            .status,
        ResultStatus::Already
    );
    let cleared = source.act(&[set(None)], false).expect("result");
    assert!(
        !connection(&source, FLOORP).notify,
        "null falls back to notify_default"
    );
    let id = cleared.undo_id.expect("undo id");
    source.undo(&id).expect("result");
    assert!(connection(&source, FLOORP).notify);
    let off = source.act(&[set(Some(false))], false).expect("result");
    assert!(!connection(&source, FLOORP).notify);
    source.undo(&off.undo_id.expect("undo id")).expect("result");
    assert!(connection(&source, FLOORP).notify);
}

#[test]
fn the_v3_fixtures_fill_connections_and_destinations() {
    let source = FakeSource::from_fixtures();
    assert!(!source.area(Area::Connections).items.is_empty());
    source.focus_destinations(Some(FLOORP));
    assert!(!source.area(Area::Destinations).items.is_empty());
}

fn service(source: &FakeSource, key: &str) -> ServiceItem {
    source
        .area(Area::Services)
        .items
        .into_iter()
        .find_map(|item| match item {
            Item::Service(item) if item.key == key => Some(item),
            _ => None,
        })
        .expect("service")
}

fn unit(kind: ActionKind, unit: &str) -> Action {
    let (scope, unit) = (Scope::System, unit.to_owned());
    match kind {
        ActionKind::UnitDisable => Action::UnitDisable { scope, unit },
        ActionKind::UnitMask => Action::UnitMask { scope, unit },
        _ => Action::UnitStop { scope, unit },
    }
}

fn avahi_batch() -> Vec<Action> {
    vec![
        unit(ActionKind::UnitDisable, "avahi-daemon.service"),
        unit(ActionKind::UnitDisable, "avahi-daemon.socket"),
        unit(ActionKind::UnitStop, "avahi-daemon.service"),
        unit(ActionKind::UnitStop, "avahi-daemon.socket"),
    ]
}

fn states(source: &FakeSource, key: &str) -> (String, String) {
    let item = service(source, key);
    (item.enabled, item.active)
}

#[test]
fn the_preview_carries_the_v5_service_fields() {
    let source = FakeSource::preview();
    let avahi = service(&source, "system:avahi-daemon.service");
    assert_eq!(
        avahi.triggered_by.as_deref(),
        Some(&["avahi-daemon.socket".to_owned()][..])
    );
    assert!(source.actions().contains(&ActionKind::UnitMask));
}

#[test]
fn a_unit_batch_gives_one_effect_per_unit_one_record_and_an_undo() {
    let source = FakeSource::preview();
    let dry = source.act(&avahi_batch(), true).expect("result");
    assert_eq!(dry.status, ResultStatus::Applied);
    assert_eq!(dry.warnings, [Warning::Stopping]);
    assert_eq!(dry.effects.len(), 2);
    let Effect::Unit {
        unit,
        ops,
        after,
        stops_with,
        wanted_by,
        triggered_by,
        ..
    } = &dry.effects[0]
    else {
        panic!("a unit effect");
    };
    assert_eq!(unit, "avahi-daemon.service");
    assert_eq!(ops, &[UnitOp::Disable, UnitOp::Stop]);
    assert_eq!(
        (after.enabled.as_str(), after.active.as_str()),
        ("disabled", "inactive")
    );
    assert!(
        stops_with.is_empty() && triggered_by.is_empty(),
        "the batch holds the socket"
    );
    assert_eq!(wanted_by, &["multi-user.target".to_owned()]);
    assert_eq!(
        states(&source, "system:avahi-daemon.service"),
        ("enabled".to_owned(), "active".to_owned()),
        "a dry run changes nothing"
    );
    let applied = source.act(&avahi_batch(), false).expect("result");
    assert_eq!(applied.effects, dry.effects);
    assert_eq!(
        states(&source, "system:avahi-daemon.socket"),
        ("disabled".to_owned(), "inactive".to_owned())
    );
    let id = applied.undo_id.expect("undo id");
    let journal = source.area(Area::Journal).items;
    let Some(Item::Journal(record)) = journal.iter().find(|i| i.key() == id) else {
        panic!("one record");
    };
    assert_eq!(record.summary.len(), 4);
    assert_eq!(record.summary[2].kind, ActionKind::UnitStop);
    assert_eq!(
        record.summary[1].unit.as_deref(),
        Some("system:avahi-daemon.socket")
    );
    let undone = source.undo(&id).expect("result");
    assert_eq!(undone.status, ResultStatus::Applied);
    assert_eq!(
        states(&source, "system:avahi-daemon.service"),
        ("enabled".to_owned(), "active".to_owned())
    );
    assert_eq!(
        states(&source, "system:avahi-daemon.socket"),
        ("enabled".to_owned(), "active".to_owned())
    );
}

#[test]
fn a_unit_outside_the_batch_shows_in_the_effect_lists() {
    let source = FakeSource::preview();
    let result = source
        .act(&[unit(ActionKind::UnitStop, "avahi-daemon.socket")], true)
        .expect("result");
    let Some(Effect::Unit { stops_with, .. }) = result.effects.first() else {
        panic!("a unit effect");
    };
    assert_eq!(stops_with, &["avahi-daemon.service".to_owned()]);
}

#[test]
fn a_stop_that_reaches_protected_units_is_refused_with_them_sorted() {
    let source = FakeSource::preview();
    let result = source
        .act(&[unit(ActionKind::UnitStop, "dbus.socket")], false)
        .expect("result");
    assert_eq!(result.status, ResultStatus::Refused);
    assert_eq!(result.reason, Some(Reason::Protected));
    assert_eq!(
        result.protected_by,
        [
            "NetworkManager.service",
            "dbus-broker.service",
            "wpa_supplicant.service"
        ]
    );
    assert_eq!(
        states(&source, "system:dbus.socket").1,
        "active",
        "nothing changed"
    );
}

#[test]
fn a_static_unit_cannot_be_disabled_and_the_table_says_so() {
    let source = FakeSource::preview();
    let found = source
        .area(Area::Services)
        .items
        .into_iter()
        .find_map(|item| match item {
            Item::Service(s) if s.enabled == "static" && !s.protected => Some(s),
            _ => None,
        })
        .expect("a static unit");
    let result = source
        .act(&[unit(ActionKind::UnitDisable, &found.unit)], false)
        .expect("result");
    assert_eq!(result.status, ResultStatus::Refused);
    assert_eq!(result.reason, Some(Reason::InvalidTarget));
    let unknown = source
        .act(&[unit(ActionKind::UnitStop, "nope.service")], false)
        .expect("result");
    assert_eq!(unknown.reason, Some(Reason::InvalidTarget));
}

#[test]
fn undo_after_an_outside_change_is_changed_since_and_writes_nothing() {
    let source = FakeSource::preview();
    let first = source
        .act(
            &[unit(ActionKind::UnitDisable, "avahi-daemon.service")],
            false,
        )
        .expect("result");
    source
        .act(&[unit(ActionKind::UnitMask, "avahi-daemon.service")], false)
        .expect("result");
    let undone = source
        .undo(&first.undo_id.expect("undo id"))
        .expect("result");
    assert_eq!(undone.status, ResultStatus::Refused);
    assert_eq!(undone.reason, Some(Reason::ChangedSince));
    assert_eq!(states(&source, "system:avahi-daemon.service").0, "masked");
}

#[test]
fn an_injected_outcome_answers_once_and_changes_nothing() {
    let source = FakeSource::preview();
    source.set_outcome(Some((ResultStatus::Denied, None)));
    let dry = source.act(&avahi_batch(), true).expect("result");
    assert_eq!(
        dry.status,
        ResultStatus::Applied,
        "a dry run is not touched"
    );
    let denied = source.act(&avahi_batch(), false).expect("result");
    assert_eq!(denied.status, ResultStatus::Denied);
    assert!(denied.effects.is_empty() && denied.undo_id.is_none());
    assert_eq!(states(&source, "system:avahi-daemon.service").0, "enabled");
    let next = source.act(&avahi_batch(), false).expect("result");
    assert_eq!(next.status, ResultStatus::Applied);
    source.set_outcome(Some((ResultStatus::Failed, Some(Reason::Bus))));
    let failed = source
        .undo(&next.undo_id.expect("undo id"))
        .expect("result");
    assert_eq!(
        (failed.status, failed.reason),
        (ResultStatus::Failed, Some(Reason::Bus))
    );
    assert_eq!(states(&source, "system:avahi-daemon.service").0, "disabled");
}

#[test]
fn a_source_without_unit_actions_lists_no_unit_kind() {
    let kinds = |source: &FakeSource| source.actions();
    let unit = |kind: &ActionKind| {
        matches!(
            kind,
            ActionKind::UnitDisable | ActionKind::UnitMask | ActionKind::UnitStop
        )
    };
    let full = kinds(&FakeSource::preview());
    let v3 = kinds(&FakeSource::preview().without_unit_actions());
    assert!(full.iter().any(unit));
    assert!(!v3.iter().any(unit));
    assert_eq!(v3.len() + 3, full.len());
}

const EICAR: &str = "q-000001";
const EICAR_PATH: &str = "/home/user/Descargas/eicar.com";
const EICAR_SHA: &str = "275a021bbfb6489e54d471899f7db9d1663fc695ec2fe2a2c4538aabf651fd0f";
const EICAR_SIG: &str = "Eicar-Test-Signature";
const EICAR_DATA: &str = "/home/user/.local/share/calisto/quarantine/q-000001/data";
const FIXTURE_SHA: &str = "9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08";

fn quarantine_keys(source: &FakeSource) -> Vec<String> {
    source
        .area(Area::Quarantine)
        .items
        .iter()
        .map(|item| item.key().to_owned())
        .collect()
}

fn quarantine_entry(source: &FakeSource, key: &str) -> Option<QuarantineEntry> {
    source
        .area(Area::Quarantine)
        .items
        .into_iter()
        .find_map(|item| match item {
            Item::Quarantine(QuarantineItem::Entry(entry)) if entry.key == key => Some(entry),
            _ => None,
        })
}

fn engine(source: &FakeSource) -> EngineItem {
    source
        .area(Area::Scans)
        .items
        .into_iter()
        .find_map(|item| match item {
            Item::Scans(ScansItem::Engine(engine)) => Some(engine),
            _ => None,
        })
        .expect("engine item")
}

fn quarantined_in_overview(source: &FakeSource) -> Option<u32> {
    source
        .area(Area::Overview)
        .items
        .into_iter()
        .find_map(|item| match item {
            Item::Overview(o) => o.antivirus.map(|a| a.quarantined),
            _ => None,
        })
}

fn restore(id: &str, allow: bool) -> Action {
    Action::QuarantineRestore {
        id: id.to_owned(),
        allow,
    }
}

fn journal_kinds(source: &FakeSource) -> Vec<ActionKind> {
    source
        .area(Area::Journal)
        .items
        .into_iter()
        .filter_map(|item| match item {
            Item::Journal(j) => j.summary.first().map(|s| s.kind.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn the_preview_has_the_antivirus_of_the_f8_artifact() {
    let source = FakeSource::preview();
    let engine = engine(&source);
    assert_eq!(engine.state, EngineState::Idle);
    assert_eq!(engine.clamav.as_deref(), Some("1.5.5"));
    assert_eq!(engine.signatures.count, 3_643_949);
    assert_eq!(engine.signatures.daily, Some(28_221));
    let watched: Vec<(&str, u64, bool)> = engine
        .watched
        .iter()
        .map(|w| (w.path.as_str(), w.files, w.exists))
        .collect();
    assert_eq!(
        watched,
        [
            ("/home/user/Descargas", 0, true),
            ("/home/user/Documentos", 30, true),
            ("/home/user/.local/share/calisto/appimages", 0, false),
        ]
    );
    let runs = source
        .area(Area::Scans)
        .items
        .iter()
        .filter(|item| matches!(item, Item::Scans(ScansItem::Run(_))))
        .count();
    assert_eq!(runs, 4);
    let keys = quarantine_keys(&source);
    assert_eq!(keys.len(), 2);
    assert!(keys.contains(&EICAR.to_owned()));
    assert!(keys.iter().any(|k| k.starts_with("allow:")));
    assert_eq!(quarantined_in_overview(&source), Some(1));
    assert!(source.actions().contains(&ActionKind::QuarantineRestore));
}

#[test]
fn a_restore_moves_the_file_back_and_undo_puts_it_in_quarantine_again() {
    let source = FakeSource::preview();
    let result = source.act(&[restore(EICAR, false)], false).expect("result");
    assert_eq!(result.status, ResultStatus::Applied);
    assert_eq!(
        result.effects,
        [Effect::Quarantine {
            id: EICAR.to_owned(),
            from: EICAR_DATA.to_owned(),
            to: EICAR_PATH.to_owned(),
        }]
    );
    assert!(quarantine_entry(&source, EICAR).is_none());
    assert_eq!(quarantine_keys(&source).len(), 1);
    assert_eq!(quarantined_in_overview(&source), Some(0));
    assert_eq!(journal_kinds(&source), [ActionKind::QuarantineRestore]);

    let undone = source
        .undo(&result.undo_id.expect("undo id"))
        .expect("result");
    assert_eq!(undone.status, ResultStatus::Applied);
    assert_eq!(
        undone.effects,
        [Effect::Quarantine {
            id: EICAR.to_owned(),
            from: EICAR_PATH.to_owned(),
            to: EICAR_DATA.to_owned(),
        }]
    );
    let back = quarantine_entry(&source, EICAR).expect("item is back");
    assert_eq!(back.state, QuarantineState::Quarantined);
    assert_eq!(quarantined_in_overview(&source), Some(1));
}

#[test]
fn a_restore_with_allow_adds_the_exemption_in_the_same_record() {
    let source = FakeSource::preview();
    let result = source.act(&[restore(EICAR, true)], false).expect("result");
    assert_eq!(result.status, ResultStatus::Applied);
    assert_eq!(result.effects.len(), 2);
    let Effect::ScanAllow {
        sha256,
        signature,
        before,
        after,
    } = &result.effects[1]
    else {
        panic!("second effect is the exemption: {:?}", result.effects);
    };
    assert_eq!(
        (sha256.as_str(), signature.as_str()),
        (EICAR_SHA, EICAR_SIG)
    );
    let after = after.as_ref().expect("after");
    assert!(before.is_none());
    assert_eq!(
        (after.name.as_str(), after.from.as_str()),
        ("eicar.com", EICAR_PATH)
    );
    let key = format!("allow:{EICAR_SHA}:{EICAR_SIG}");
    assert!(quarantine_keys(&source).contains(&key));
    assert_eq!(journal_kinds(&source).len(), 1);

    source
        .undo(&result.undo_id.expect("undo id"))
        .expect("result");
    assert!(!quarantine_keys(&source).contains(&key));
    assert!(quarantine_entry(&source, EICAR).is_some());
}

#[test]
fn an_occupied_path_gets_devuelto_before_the_extension() {
    let source = FakeSource::preview();
    source.set_occupied(EICAR_PATH);
    let result = source.act(&[restore(EICAR, false)], false).expect("result");
    let Some(Effect::Quarantine { to, .. }) = result.effects.first() else {
        panic!("quarantine effect: {:?}", result.effects);
    };
    assert_eq!(to, "/home/user/Descargas/eicar (devuelto).com");
}

#[test]
fn the_returned_name_keeps_the_directory_and_handles_no_extension() {
    assert_eq!(scans::returned_path("/a/b/tool"), "/a/b/tool (devuelto)");
    assert_eq!(scans::returned_path("/a/.bashrc"), "/a/.bashrc (devuelto)");
    assert_eq!(
        scans::returned_path("/a/x.tar.gz"),
        "/a/x.tar (devuelto).gz"
    );
}

fn pending(source: &FakeSource, pkgbase: &str) -> Option<PendingReview> {
    source
        .pending_reviews()
        .into_iter()
        .find(|r| r.pkgbase == pkgbase)
}

fn refused(source: &FakeSource, action: Action) -> Option<Reason> {
    let result = source.act(&[action], false).expect("a result");
    assert_eq!(result.status, ResultStatus::Refused, "{result:?}");
    assert!(result.undo_id.is_none());
    result.reason
}

#[test]
fn the_v4_fixture_gives_a_serious_and_a_payload_review() {
    let source = FakeSource::from_fixtures();
    let reviews = source.pending_reviews();
    assert_eq!(reviews.len(), 2);
    let serious = pending(&source, "example-bin").expect("example-bin");
    assert!(serious.is_serious());
    assert_eq!(serious.kind, PendingKind::Gate);
    assert!(serious.hosts.iter().any(|h| h.new));
    let payload = pending(&source, "toy-helper").expect("toy-helper");
    assert_eq!(payload.kind, PendingKind::Payload);
    assert_eq!(payload.payload_kinds, ["setuid"]);
    assert!(!payload.is_serious());
}

#[test]
fn approving_a_serious_review_needs_the_typed_name_and_writes_the_approval_and_drops_the_review() {
    let source = FakeSource::from_fixtures();
    let review = pending(&source, "example-bin").expect("example-bin");
    assert_eq!(
        refused(&source, review.approve_action(None)),
        Some(Reason::TypedMismatch)
    );
    assert_eq!(
        refused(&source, review.approve_action(Some("example-bi"))),
        Some(Reason::TypedMismatch)
    );
    assert!(pending(&source, "example-bin").is_some(), "nothing changed");
    let dry = source
        .act(&[review.approve_action(Some("example-bin"))], true)
        .expect("dry run");
    assert_eq!(dry.status, ResultStatus::Applied);
    assert!(
        pending(&source, "example-bin").is_some(),
        "a dry run writes nothing"
    );
    let done = source
        .act(&[review.approve_action(Some("example-bin"))], false)
        .expect("approved");
    assert_eq!(done.status, ResultStatus::Applied);
    assert!(done.undo_id.is_some());
    assert_eq!(
        done.effects,
        [
            Effect::AurApproval {
                pkgbase: "example-bin".to_owned(),
                version: "2.4.1-1".to_owned(),
                accepted: vec![
                    "network_after_fetch".to_owned(),
                    "unverified_source".to_owned()
                ],
                // The approval the fixture already holds keeps its payload kinds.
                payload: vec!["systemd_unit".to_owned(), "setuid".to_owned()],
            },
            Effect::AurPending {
                pkgbase: "example-bin".to_owned()
            },
        ]
    );
    assert!(pending(&source, "example-bin").is_none());
    assert_eq!(
        refused(&source, review.approve_action(Some("example-bin"))),
        Some(Reason::NotPending)
    );
}

#[test]
fn a_dry_run_restore_shows_the_effect_and_changes_nothing() {
    let source = FakeSource::preview();
    source.set_occupied(EICAR_PATH);
    let areas_before = (source.area(Area::Quarantine), source.area(Area::Journal));
    let result = source.act(&[restore(EICAR, true)], true).expect("result");
    assert_eq!(result.status, ResultStatus::Applied);
    assert!(result.dry_run && result.undo_id.is_none());
    assert_eq!(result.effects.len(), 2);
    let Some(Effect::Quarantine { to, .. }) = result.effects.first() else {
        panic!("quarantine effect");
    };
    assert_ne!(to, EICAR_PATH, "the dry run says the place is taken");
    assert_eq!(
        (source.area(Area::Quarantine), source.area(Area::Journal)),
        areas_before
    );
}

#[test]
fn restoring_what_is_not_quarantined_is_invalid_target() {
    let source = FakeSource::from_fixtures();
    // 000008 is held, 000006 is gone, 999999 does not exist.
    for id in ["q-000008", "q-000006", "q-999999"] {
        let result = source.act(&[restore(id, false)], false).expect("result");
        assert_eq!(
            (result.status, result.reason),
            (ResultStatus::Refused, Some(Reason::InvalidTarget)),
            "{id}"
        );
    }
    assert_eq!(quarantine_keys(&source).len(), 4);
}

#[test]
fn a_held_item_moves_into_quarantine_and_undo_holds_it_again() {
    let source = FakeSource::from_fixtures();
    let held = quarantine_entry(&source, "q-000008").expect("held item");
    assert_eq!(held.state, QuarantineState::Held);
    let action = Action::QuarantineMove {
        id: "q-000008".to_owned(),
    };
    let result = source
        .act(std::slice::from_ref(&action), false)
        .expect("result");
    assert_eq!(result.status, ResultStatus::Applied);
    let moved = quarantine_entry(&source, "q-000008").expect("item");
    assert_eq!(moved.state, QuarantineState::Quarantined);
    assert!(moved.reason.is_none());

    let again = source
        .act(std::slice::from_ref(&action), false)
        .expect("result");
    assert_eq!(
        (again.status, again.reason),
        (ResultStatus::Refused, Some(Reason::InvalidTarget))
    );
    let other = Action::QuarantineMove {
        id: "q-000007".to_owned(),
    };
    let refused = source.act(&[other], false).expect("result");
    assert_eq!(refused.reason, Some(Reason::InvalidTarget));

    source
        .undo(&result.undo_id.expect("undo id"))
        .expect("result");
    assert_eq!(
        quarantine_entry(&source, "q-000008").map(|e| e.state),
        Some(QuarantineState::Held)
    );
}

#[test]
fn revoking_an_exemption_removes_it_and_undo_brings_it_back() {
    let source = FakeSource::from_fixtures();
    let key = format!("allow:{FIXTURE_SHA}:Win.Trojan.Agent-123");
    assert!(quarantine_keys(&source).contains(&key));
    let action = Action::ScanAllowRevoke {
        sha256: FIXTURE_SHA.to_owned(),
        signature: "Win.Trojan.Agent-123".to_owned(),
    };
    let result = source
        .act(std::slice::from_ref(&action), false)
        .expect("result");
    assert_eq!(result.status, ResultStatus::Applied);
    assert!(matches!(
        result.effects.as_slice(),
        [Effect::ScanAllow {
            before: Some(_),
            after: None,
            ..
        }]
    ));
    assert!(!quarantine_keys(&source).contains(&key));
    let missing = source.act(&[action], false).expect("result");
    assert_eq!(missing.reason, Some(Reason::InvalidTarget));
    source
        .undo(&result.undo_id.expect("undo id"))
        .expect("result");
    assert!(quarantine_keys(&source).contains(&key));
}

#[test]
fn watched_folders_are_added_removed_and_defaults_stay() {
    let source = FakeSource::preview();
    let path = "/home/user/src/tools";
    let add = Action::ScanPathAdd {
        path: path.to_owned(),
    };
    let result = source
        .act(std::slice::from_ref(&add), false)
        .expect("result");
    assert_eq!(result.status, ResultStatus::Applied);
    assert_eq!(
        result.effects,
        [Effect::ScanPath {
            path: path.to_owned(),
            before: false,
            after: true
        }]
    );
    let added = engine(&source)
        .watched
        .into_iter()
        .find(|w| w.path == path)
        .expect("watched");
    assert_eq!(added.kind, WatchKind::Added);
    let twice = source.act(&[add], false).expect("result");
    assert_eq!(twice.status, ResultStatus::Already);

    let remove = Action::ScanPathRemove {
        path: path.to_owned(),
    };
    let removed = source.act(&[remove], false).expect("result");
    assert_eq!(removed.status, ResultStatus::Applied);
    assert!(engine(&source).watched.iter().all(|w| w.path != path));

    let default = Action::ScanPathRemove {
        path: "/home/user/Descargas".to_owned(),
    };
    let refused = source.act(&[default], false).expect("result");
    assert_eq!(
        (refused.status, refused.reason),
        (ResultStatus::Refused, Some(Reason::InvalidTarget))
    );

    // Undo of the add after the remove no longer holds; undo the remove first.
    source
        .undo(&removed.undo_id.expect("undo id"))
        .expect("result");
    assert!(engine(&source).watched.iter().any(|w| w.path == path));
    source
        .undo(&result.undo_id.expect("undo id"))
        .expect("result");
    assert!(engine(&source).watched.iter().all(|w| w.path != path));
}

#[test]
fn a_scan_sets_the_job_and_busy_refuses_a_second_until_it_stops() {
    let source = FakeSource::preview();
    let started = source.scan(&ScanWhat::Quick).expect("result");
    assert_eq!(started.status, ResultStatus::Applied);
    let running = engine(&source);
    assert_eq!(running.state, EngineState::Running);
    assert_eq!(
        running.job.as_ref().map(|j| j.kind.clone()),
        Some(ScanKind::Quick)
    );

    for what in [ScanWhat::Daily, ScanWhat::Path("/home/user/x".to_owned())] {
        let busy = source.scan(&what).expect("result");
        assert_eq!(
            (busy.status, busy.reason),
            (ResultStatus::Refused, Some(Reason::Busy))
        );
    }
    assert_eq!(
        engine(&source).job.map(|j| j.kind),
        Some(ScanKind::Quick),
        "a refused scan leaves the job alone"
    );

    let stopped = source.scan_stop().expect("result");
    assert_eq!(stopped.status, ResultStatus::Applied);
    let idle = engine(&source);
    assert_eq!((idle.state, idle.job), (EngineState::Idle, None));
    let again = source.scan_stop().expect("result");
    assert_eq!(again.status, ResultStatus::Applied);

    let path = source
        .scan(&ScanWhat::Path("/home/user/Descargas/a.zip".to_owned()))
        .expect("result");
    assert_eq!(path.status, ResultStatus::Applied);
    assert_eq!(engine(&source).job.map(|j| j.kind), Some(ScanKind::Path));
}

#[test]
fn a_scan_path_out_of_bounds_is_invalid_and_a_disabled_link_is_refused() {
    let source = FakeSource::preview();
    assert!(matches!(
        source.scan(&ScanWhat::Path(String::new())),
        Err(CallError::Invalid(_))
    ));
    assert!(engine(&source).job.is_none());
    let off = FakeSource::preview().with_link(Link::Disabled);
    let refused = off.scan(&ScanWhat::Daily).expect("result");
    assert_eq!(refused.reason, Some(Reason::Disabled));
}

#[test]
fn an_injected_outcome_also_answers_antivirus_actions_and_their_undo() {
    let source = FakeSource::preview();
    source.set_outcome(Some((ResultStatus::Denied, None)));
    let dry = source.act(&[restore(EICAR, false)], true).expect("result");
    assert_eq!(
        dry.status,
        ResultStatus::Applied,
        "a dry run is not touched"
    );
    let denied = source.act(&[restore(EICAR, false)], false).expect("result");
    assert_eq!(denied.status, ResultStatus::Denied);
    assert!(
        quarantine_entry(&source, EICAR).is_some(),
        "nothing changed"
    );

    let done = source.act(&[restore(EICAR, false)], false).expect("result");
    assert_eq!(done.status, ResultStatus::Applied);
    source.set_outcome(Some((ResultStatus::Refused, Some(Reason::ChangedSince))));
    let refused = source
        .undo(&done.undo_id.expect("undo id"))
        .expect("result");
    assert_eq!(refused.reason, Some(Reason::ChangedSince));
    assert!(
        quarantine_entry(&source, EICAR).is_none(),
        "undo did not run"
    );
}

#[test]
fn a_mild_or_payload_review_needs_no_typed_name() {
    let source = FakeSource::from_fixtures();
    let payload = pending(&source, "toy-helper").expect("toy-helper");
    let done = source
        .act(&[payload.approve_action(None)], false)
        .expect("approved");
    assert_eq!(done.status, ResultStatus::Applied);
    assert_eq!(
        done.effects.first(),
        Some(&Effect::AurApproval {
            pkgbase: "toy-helper".to_owned(),
            version: "1.0-2".to_owned(),
            accepted: Vec::new(),
            payload: vec!["setuid".to_owned()],
        })
    );
}

#[test]
fn a_scan_waits_behind_the_arrivals_and_only_another_scan_makes_it_busy() {
    let source = FakeSource::preview();
    let running = || engine(&source).job.map(|job| job.kind);
    let ask = || source.scan(&ScanWhat::Quick).expect("a result");
    source.set_arriving(true);
    assert_eq!(ask().status, ResultStatus::Applied);
    assert_eq!(running(), Some(ScanKind::Arrival));
    assert_eq!(ask().reason, Some(Reason::Busy));
    // The stop forgets the waiting scan and leaves the arrivals.
    assert_eq!(
        source.scan_stop().expect("a result").status,
        ResultStatus::Applied
    );
    assert_eq!(running(), Some(ScanKind::Arrival));
    assert_eq!(ask().status, ResultStatus::Applied);
    source.set_arriving(false);
    assert_eq!(running(), Some(ScanKind::Quick));
    assert_eq!(ask().reason, Some(Reason::Busy));
}

#[test]
fn approve_refuses_on_hash_mismatch() {
    let source = FakeSource::from_fixtures();
    let review = pending(&source, "toy-helper").expect("toy-helper");
    assert!(source.edit_pending("toy-helper"));
    assert_eq!(
        refused(&source, review.approve_action(None)),
        Some(Reason::Changed)
    );
    assert_eq!(
        refused(&source, review.reject_action()),
        Some(Reason::Changed)
    );
    let live = pending(&source, "toy-helper").expect("still pending");
    assert_ne!(live.content_hash, review.content_hash);
    assert_eq!(
        source.area(Area::Reviews).items.len(),
        FakeSource::from_fixtures().area(Area::Reviews).items.len(),
        "no approval was written"
    );
}

#[test]
fn a_review_with_more_hosts_than_fit_is_not_approved_from_a_client() {
    let source = FakeSource::from_fixtures();
    {
        let mut state = source.lock();
        if let Some(Item::AurPending(review)) = state
            .areas
            .get_mut(&Area::AurPending)
            .and_then(|store| store.items.get_mut("toy-helper"))
        {
            review.hosts_more = 3;
        }
    }
    let review = pending(&source, "toy-helper").expect("toy-helper");
    assert!(review.needs_terminal());
    assert_eq!(
        refused(&source, review.approve_action(None)),
        Some(Reason::InvalidTarget)
    );
    let rejected = source
        .act(&[review.reject_action()], false)
        .expect("rejected");
    assert_eq!(rejected.status, ResultStatus::Applied);
}

#[test]
fn rejecting_drops_the_review_only_and_undo_brings_it_back() {
    let source = FakeSource::from_fixtures();
    let review = pending(&source, "example-bin").expect("example-bin");
    let rejected = source
        .act(&[review.reject_action()], false)
        .expect("rejected");
    assert_eq!(
        rejected.effects,
        [Effect::AurPending {
            pkgbase: "example-bin".to_owned()
        }]
    );
    assert!(pending(&source, "example-bin").is_none());
    let undone = source
        .undo(rejected.undo_id.as_deref().expect("undo id"))
        .expect("undone");
    assert_eq!(undone.status, ResultStatus::Applied);
    assert_eq!(pending(&source, "example-bin"), Some(review));
}

#[test]
fn undoing_an_approval_puts_the_review_back() {
    let source = FakeSource::from_fixtures();
    let review = pending(&source, "toy-helper").expect("toy-helper");
    let done = source
        .act(&[review.approve_action(None)], false)
        .expect("approved");
    assert!(pending(&source, "toy-helper").is_none());
    source
        .undo(done.undo_id.as_deref().expect("undo id"))
        .expect("undone");
    assert_eq!(pending(&source, "toy-helper"), Some(review));
}
