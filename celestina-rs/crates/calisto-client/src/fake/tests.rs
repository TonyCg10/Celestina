//! The fake source: its data, and `act`/`undo` on it.

use super::*;
use crate::proto::{EntryMode, PermSource};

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
    assert_eq!(source.actions().len(), 7);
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
