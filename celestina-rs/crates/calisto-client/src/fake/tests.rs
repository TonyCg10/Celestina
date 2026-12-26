//! The fake source: its data, and `act`/`undo` on it.

use super::*;
use crate::proto::{EntryMode, PermSource, Scope, ServiceItem, UnitOp};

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
    assert_eq!(source.actions().len(), 14);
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
    source.set_unit_outcome(Some((ResultStatus::Denied, None)));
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
    source.set_unit_outcome(Some((ResultStatus::Failed, Some(Reason::Bus))));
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
