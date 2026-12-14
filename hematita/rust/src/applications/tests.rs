//! Aplicaciones: the grouped table, folded on first open.

use celestina_paint::{IconKey, Theme};
use celestina_ui::{ListKey, UiEvent, View, ViewKind};

use crate::{
    actions::Actions,
    fake::Mode,
    processes::{
        table::{Handled, Table},
        tests::{listing, no_text, press, reading, snapshot, tap, OWN},
    },
    worker::Workers,
};

fn grouped() -> Table {
    let mut table = Table::applications(Actions::of(Mode::Fake), Workers::new());
    table.snapshot(&snapshot(
        listing(vec![
            reading(2000, "firefox", OWN, 30.0, Some("firefox")),
            reading(2001, "Web Content", OWN, 20.0, Some("firefox")),
            reading(2002, "tool", OWN, 5.0, Some("bare")),
            reading(2003, "loose", OWN, 4.0, None),
        ]),
        1,
    ));
    table
}

fn icons(view: &View, out: &mut Vec<IconKey>) {
    if let ViewKind::Icon { key, .. } = &view.kind {
        out.push(key.clone());
    }
    for child in &view.children {
        icons(child, out);
    }
}

#[test]
fn applications_start_folded() {
    let table = grouped();
    assert_eq!(
        table.group_ids(),
        ["firefox", "bare"],
        "a process with no application forms no group"
    );
    assert_eq!(table.entry_count(), 2, "only the application rows show");
    assert!(table.shown_pids().is_empty());
    assert!(!table.is_open("firefox"));
}

#[test]
fn right_unfolds_left_folds_space_toggles() {
    let mut table = grouped();
    // Down lands on the first application: a place, not a selection.
    press(&mut table, ListKey::Down);
    assert_eq!(table.selected(), None);
    assert_eq!(press(&mut table, ListKey::Right), Handled::Yes);
    assert!(table.is_open("firefox"));
    assert_eq!(table.shown_pids(), [2000, 2001]);
    // Right again changes nothing; Left folds.
    press(&mut table, ListKey::Right);
    assert!(table.is_open("firefox"));
    press(&mut table, ListKey::Left);
    assert!(!table.is_open("firefox"));
    // Space (an activation of the focused list) toggles.
    table.handle_event(&UiEvent::Activate(table.list_key()), &no_text);
    assert!(table.is_open("firefox"));
    table.handle_event(&UiEvent::Activate(table.list_key()), &no_text);
    assert!(!table.is_open("firefox"));
    // A click on the row folds it too, and the cursor stays on it.
    tap(&mut table, |t| t.group_key("firefox"));
    assert!(table.is_open("firefox"));
    // Down walks into the processes, which do select.
    press(&mut table, ListKey::Down);
    assert_eq!(table.selected(), Some(2000));
    // A refresh keeps the fold; an application that left takes it away.
    table.snapshot(&snapshot(
        listing(vec![reading(2002, "tool", OWN, 5.0, Some("bare"))]),
        2,
    ));
    assert!(!table.is_open("firefox"));
    assert_eq!(table.group_ids(), ["bare"]);
    // Terminar works on a process row of the grouped table as on the flat.
    let mut table = grouped();
    press(&mut table, ListKey::Right);
    press(&mut table, ListKey::Down);
    press(&mut table, ListKey::Right);
    tap(&mut table, |t| t.terminate_key());
    assert_eq!(
        table.dialog().map(|d| d.signal),
        None,
        "an application row selects nothing"
    );
}

#[test]
fn an_app_without_an_icon_shows_app_window() {
    let table = grouped();
    let view = table.body(&Theme::dark(), (1000.0, 680.0), false);
    let mut found = Vec::new();
    icons(&view, &mut found);
    assert!(
        found.contains(&IconKey::Semantic("app-window")),
        "the application with no icon falls back: {found:?}"
    );
    assert!(
        found.contains(&IconKey::Theme("firefox".to_owned())),
        "the one with an icon shows it"
    );
}

#[test]
fn the_focus_ring_goes_round_the_cursor_row_not_the_whole_list() {
    // The list is the Tab stop and a click hands it the focus; its ring
    // belongs on the row the cursor is on (the preview's keyboard state).
    let mut table = grouped();
    press(&mut table, ListKey::Down);
    let view = table.body(&Theme::dark(), (1000.0, 680.0), true);
    assert_eq!(view.key, table.list_key());
    assert_eq!(view.ring_on, Some(table.group_key("firefox")));
}
