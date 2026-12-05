//! The session sheet's updates step on the Island (CEL-I-043): the sheet
//! grows from the menu's 240 px to the step's 420 and back, the step's
//! outcomes leave as actions, and a snapshot that arrives while it is open
//! reshapes it.

use celestina_shell::updates::{Origin, Package, Snapshot, Trigger};

use super::*;
use crate::session_menu::{
    back_key, list_size, retry_key, terminal_key, updates_row_key, updates_size,
};

/// `n` repository updates, checked at some time.
fn waiting(n: usize) -> Snapshot {
    Snapshot {
        packages: (0..n)
            .map(|i| Package {
                name: format!("pkg{i}"),
                from: "1.0-1".to_owned(),
                to: "1.1-1".to_owned(),
                origin: Origin::Repo,
            })
            .collect(),
        checked_at_unix: Some(1_000),
        failed_at_unix: None,
    }
}

/// The session sheet open and settled on an Island that knows `snapshot`.
fn sheet_with(snapshot: &Snapshot) -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    island.updates = snapshot.clone();
    island.invalidate_bar();
    step(&mut island, t0);
    let session = Key::named("session");
    let at = centre(bar_rect(&island, session));
    assert!(click_at(&mut island, at, BTN_LEFT, t0).is_empty());
    step(&mut island, t0);
    let t = t0 + ms(500);
    step(&mut island, t);
    (island, t)
}

/// The row clicked, the step open and settled; the action the click made.
fn open_the_step(island: &mut Island, t: Instant) -> (Vec<IslandAction>, Instant) {
    let at = session_node_at(island, updates_row_key(), t);
    let actions = click_at(island, at, BTN_LEFT, t);
    let later = t + ms(700);
    step(island, later);
    (actions, later)
}

#[test]
fn the_session_sheet_grows_to_420_and_back() {
    let snapshot = waiting(3);
    let (mut island, t) = sheet_with(&snapshot);
    let menu = island.sheets.body_size().expect("a body");
    assert_eq!(menu.0, 240.0);
    assert_eq!(
        menu.1,
        list_size(&island.theme).1
            + crate::session_menu::updates_row_extra(&island.theme, &snapshot),
        "the list has the row and its divider"
    );
    let before = shown_rect(&island, t);
    assert_eq!(before.w, 240.0);

    let (actions, later) = open_the_step(&mut island, t);
    assert_eq!(
        actions,
        [IslandAction::CheckUpdates(Trigger::ListOpened)],
        "opening the step asks for a check, once"
    );
    assert!(island.sheets.is_open(), "the sheet stays");
    assert_eq!(
        island.sheets.body_size(),
        Some(updates_size(&island.theme, 3))
    );
    let wide = shown_rect(&island, later);
    assert_eq!(wide.w, 420.0, "the window follows the body's width");
    assert_eq!(wide.y, geometry::WINDOW_TOP, "the top edge stays");
    assert!(
        wide.x >= 0.0 && wide.x + wide.w <= island.size.0,
        "inside the surface: {wide:?}"
    );

    // Escape goes back to the menu, which shrinks the window again.
    assert!(feed(&mut island, escape(), later).is_empty());
    assert!(island.sheets.is_open(), "Escape on the step only goes back");
    assert_eq!(island.sheets.body_size(), Some(menu));
    let end = later + ms(700);
    step(&mut island, end);
    let back = shown_rect(&island, end);
    assert_eq!((back.w, back.h), (before.w, before.h));
    // Escape on the menu closes.
    assert!(feed(&mut island, escape(), end).is_empty());
    assert!(!island.sheets.is_open());
}

#[test]
fn the_terminal_button_leaves_as_one_action_and_the_sheet_closes() {
    let (mut island, t) = sheet_with(&waiting(3));
    let (_, later) = open_the_step(&mut island, t);
    let at = session_node_at(&island, terminal_key(), later);
    assert_eq!(
        click_at(&mut island, at, BTN_LEFT, later),
        [IslandAction::UpdateInTerminal]
    );
    assert!(!island.sheets.is_open(), "the sheet is closing");
    assert!(!island.sheets.has_queued());
}

#[test]
fn the_retry_button_leaves_as_a_retry_check_and_the_sheet_stays() {
    let failed = Snapshot {
        failed_at_unix: Some(2_000),
        ..waiting(3)
    };
    let (mut island, t) = sheet_with(&failed);
    let (_, later) = open_the_step(&mut island, t);
    let at = session_node_at(&island, retry_key(), later);
    assert_eq!(
        click_at(&mut island, at, BTN_LEFT, later),
        [IslandAction::CheckUpdates(Trigger::Retry)]
    );
    assert!(island.sheets.is_open());
}

#[test]
fn the_back_control_returns_without_asking_for_anything() {
    let (mut island, t) = sheet_with(&waiting(3));
    let (_, later) = open_the_step(&mut island, t);
    let at = session_node_at(&island, back_key(), later);
    assert!(click_at(&mut island, at, BTN_LEFT, later).is_empty());
    assert_eq!(island.sheets.body_size().map(|s| s.0), Some(240.0));
}

#[test]
fn a_snapshot_that_arrives_while_the_menu_is_open_reshapes_it() {
    let (mut island, t) = sheet_with(&Snapshot::default());
    assert_eq!(island.sheets.body_size(), Some(list_size(&island.theme)));
    let five = waiting(5);
    assert!(island.sheets.set_updates(&five, t));
    let with_row = island.sheets.body_size().expect("a body");
    assert!(with_row.1 > list_size(&island.theme).1, "the row came");
    assert!(
        !island.sheets.set_updates(&five, t),
        "the same snapshot changes nothing"
    );
    // The step follows the list's length.
    let t = t + ms(700);
    step(&mut island, t);
    let at = session_node_at(&island, updates_row_key(), t);
    click_at(&mut island, at, BTN_LEFT, t);
    assert_eq!(
        island.sheets.body_size(),
        Some(updates_size(&island.theme, 5))
    );
    assert!(island.sheets.set_updates(&waiting(2), t));
    assert_eq!(
        island.sheets.body_size(),
        Some(updates_size(&island.theme, 2))
    );
}

#[test]
fn the_terminal_button_is_inside_the_sheet() {
    for n in [1, 3, 8, 40] {
        let snapshot = waiting(n);
        let (mut island, t) = sheet_with(&snapshot);
        let (_, later) = open_the_step(&mut island, t);
        let sheet = shown_rect(&island, later);
        let button = island
            .sheets
            .body_node_rect(terminal_key())
            .expect("the terminal button");
        let body = island.sheets.body_size().expect("a body");
        assert!(
            button.y + button.h <= body.1,
            "{n} updates: the button ends at {} in a body {} tall",
            button.y + button.h,
            body.1
        );
        assert!(
            button.y + button.h <= sheet.h,
            "{n} updates: the button ends at {} in a sheet {} tall: {sheet:?}",
            button.y + button.h,
            sheet.h
        );
    }
}

#[test]
fn the_terminal_button_is_inside_the_sheet_under_the_error_panel() {
    let mut snapshot = waiting(40);
    snapshot.failed_at_unix = Some(2_000);
    let (mut island, t) = sheet_with(&snapshot);
    let (_, later) = open_the_step(&mut island, t);
    let sheet = shown_rect(&island, later);
    let button = island
        .sheets
        .body_node_rect(terminal_key())
        .expect("the terminal button");
    assert!(
        button.y + button.h <= sheet.h,
        "the button ends at {} in a sheet {} tall",
        button.y + button.h,
        sheet.h
    );
}
