//! The Storage piece and its sheet on the Island (CEL-I-044): the piece is on
//! the bar only while a device is mounted, a click opens the sheet, the sheet
//! follows the state it is given and closes with its last device, and the
//! row choices leave as actions.

use celestina_shell::storage::{EjectError, FsState, Kind, StorageState};

use super::*;
use crate::{
    pieces::{tests_support::storage_device, SheetKind},
    storage::view::{self as storage_view, StorageAction, Usage, UsageMap},
};

fn piece() -> Key {
    Key::named("storage")
}

fn mounted() -> FsState {
    FsState::Mounted(vec!["/run/media/toni/x".into()])
}

fn with(names: &[&str]) -> (StorageState, UsageMap) {
    let mut state = StorageState::default();
    let mut usage = UsageMap::new();
    for name in names {
        let device = storage_device(name, Kind::Usb, mounted());
        usage.insert(
            device.drive.clone(),
            Usage {
                free: 19_500_000_000,
                total: 31_914_983_424,
            },
        );
        state.devices.push(device);
    }
    (state, usage)
}

/// The bar with the piece placed, after `names` were mounted.
fn mounted_island(names: &[&str]) -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    let (state, usage) = with(names);
    assert!(island.set_storage(&state, &usage, t0));
    step(&mut island, t0);
    // The new piece has slid into its place.
    let t = t0 + ms(1000);
    step(&mut island, t);
    (island, t)
}

/// The piece clicked and the frames until the sheet rests.
fn opened(island: &mut Island, t: Instant) -> Instant {
    let at = centre(bar_rect(island, piece()));
    assert_eq!(click_at(island, at, BTN_LEFT, t), []);
    step(island, t);
    let t = t + ms(500);
    step(island, t);
    t
}

#[test]
fn the_piece_is_on_the_bar_only_while_a_device_is_mounted() {
    let (mut island, t0) = bar_island(1920.0);
    assert!(island
        .bar
        .as_ref()
        .and_then(|b| b.node_rect(piece()))
        .is_none());
    let (state, usage) = with(&["KINGSTON"]);
    assert!(island.set_storage(&state, &usage, t0));
    assert!(!island.set_storage(&state, &usage, t0), "nothing new");
    step(&mut island, t0);
    step(&mut island, t0 + ms(1000));
    assert!(island
        .bar
        .as_ref()
        .and_then(|b| b.node_rect(piece()))
        .is_some());
    // The piece's own view is gone with the last mounted device (the piece's
    // tests); the Island's copy of the state is what it reads.
    assert!(island.set_storage(&StorageState::default(), &UsageMap::new(), t0 + ms(1000)));
    assert!(island.storage.devices.is_empty());
}

#[test]
fn the_piece_opens_the_storage_sheet_and_the_sheet_follows_the_state() {
    let (mut island, t0) = mounted_island(&["KINGSTON"]);
    let t = opened(&mut island, t0);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Storage));
    let theme = island.theme.clone();
    assert_eq!(
        island.sheets.body_size(),
        Some(storage_view::list_size(&theme, 1, 0))
    );
    // A second device mounts: a row appears.
    let (two, usage2) = with(&["KINGSTON", "WD Elements"]);
    assert!(island.set_storage(&two, &usage2, t));
    step(&mut island, t);
    assert_eq!(
        island.sheets.body_size(),
        Some(storage_view::list_size(&theme, 2, 0))
    );
    assert!(island
        .sheets
        .body_node_rect(storage_view::row_key(1))
        .is_some());
    // A failed eject adds its note.
    let mut failed = two.clone();
    failed
        .failed
        .insert(failed.devices[0].drive.clone(), EjectError::Busy);
    island.set_storage(&failed, &usage2, t);
    step(&mut island, t);
    assert_eq!(
        island.sheets.body_size(),
        Some(storage_view::list_size(&theme, 2, 1))
    );
    // The first goes: one row left.
    let (one, usage1) = with(&["WD Elements"]);
    island.set_storage(&one, &usage1, t);
    step(&mut island, t);
    assert_eq!(
        island.sheets.body_size(),
        Some(storage_view::list_size(&theme, 1, 0))
    );
    assert!(island.sheets.is_open());
    // The last one goes: the sheet closes with its piece.
    island.set_storage(&StorageState::default(), &UsageMap::new(), t);
    assert!(!island.sheets.is_open(), "the sheet is closing");
    assert!(!island.sheets.any_on_screen(t + ms(3000)));
}

#[test]
fn a_click_on_the_piece_again_closes_the_sheet() {
    let (mut island, t0) = mounted_island(&["KINGSTON"]);
    let t = opened(&mut island, t0);
    let at = centre(bar_rect(&island, piece()));
    assert_eq!(click_at(&mut island, at, BTN_LEFT, t), []);
    assert!(!island.sheets.is_open());
}

#[test]
fn the_rows_leave_as_actions_and_only_the_openers_close_the_sheet() {
    let (mut island, t0) = mounted_island(&["KINGSTON"]);
    let t = opened(&mut island, t0);
    let sheet = shown_rect(&island, t);
    let at = |island: &Island, key| {
        let r = island.sheets.body_node_rect(key).expect("a node");
        (sheet.x + r.x + r.w / 2.0, sheet.y + r.y + r.h / 2.0)
    };
    let drive = storage_device("KINGSTON", Kind::Usb, mounted()).drive;
    let eject = at(&island, storage_view::eject_key(0));
    assert_eq!(
        click_at(&mut island, eject, BTN_LEFT, t),
        [IslandAction::Storage(StorageAction::Eject(drive.clone()))]
    );
    assert!(island.sheets.is_open(), "an eject keeps the sheet");
    let row = at(&island, storage_view::row_key(0));
    assert_eq!(
        click_at(&mut island, row, BTN_LEFT, t),
        [IslandAction::Storage(StorageAction::Open(drive))]
    );
    assert!(!island.sheets.is_open(), "an open closes the sheet");
    // Open all, from a fresh sheet.
    let (mut island, t0) = mounted_island(&["KINGSTON"]);
    let t = opened(&mut island, t0);
    let sheet = shown_rect(&island, t);
    let r = island
        .sheets
        .body_node_rect(storage_view::open_all_key())
        .expect("the header button");
    let all = (sheet.x + r.x + r.w / 2.0, sheet.y + r.y + r.h / 2.0);
    assert_eq!(
        click_at(&mut island, all, BTN_LEFT, t),
        [IslandAction::Storage(StorageAction::OpenAll)]
    );
    assert!(!island.sheets.is_open());
}

#[test]
fn reduced_motion_stops_the_spinner() {
    for (reduced, turns) in [(false, true), (true, false)] {
        let (mut island, t0) = mounted_island(&["KINGSTON"]);
        island.reduced = reduced;
        let t = opened(&mut island, t0);
        let (mut state, usage) = with(&["KINGSTON"]);
        state.ejecting.insert(state.devices[0].drive.clone());
        island.set_storage(&state, &usage, t);
        step(&mut island, t);
        assert!(
            island
                .sheets
                .body_node_rect(storage_view::spinner_key(0))
                .is_some(),
            "the spinner is drawn either way"
        );
        // A reduced Island's core was built before the flag was set here, so
        // the check below is on a core built under it.
        let core =
            crate::storage::view::StorageCore::new(&island.theme, reduced, &state, &usage, t);
        assert_eq!(core.wait(t).is_some(), turns, "reduced: {reduced}");
    }
}

#[test]
fn a_sheet_asked_for_with_nothing_mounted_does_not_open() {
    let (mut island, t0) = bar_island(1920.0);
    island.sheet_request(piece(), SheetKind::Storage, t0, &mut fake_measure);
    assert!(!island.sheets.is_open());
}
