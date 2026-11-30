//! The mini mission control (CEL-D-022) on the Island: the workspaces
//! piece's right click, the toggle, the travel from and to the list, the
//! window's actions and what a change of the model does to it.

use celestina_ui::{ViewKind, ELLIPSIS};

use celestina_paint::{Role, Weight};

use super::*;
use crate::{
    island::{
        view::text_style,
        workspaces::{mission_rows, MissionRow, MAX_TILES},
    },
    pieces::SheetKind,
    sheet::{
        geometry::{self, Edge},
        mission::{
            count_key, layout, number_key, picture_key, row_key, tile_key, TITLE_GAP, TITLE_ICON,
        },
        subtitle, MissionBody,
    },
};

const TAB_KEY: u32 = 0xff09;
const SHIFT_TAB_KEY: u32 = 0xfe20;
const ENTER_KEY: u32 = 0xff0d;

fn piece() -> Key {
    workspaces_piece::key()
}

/// A window of 16 by 10 on `workspace`, in `column`.
fn window(id: u64, workspace: u64, column: u16) -> Window {
    Window {
        id,
        title: Some(format!("window {id} with a title too long for its tile")),
        workspace_id: Some(workspace),
        tile_size: (1600, 1000),
        column: Some(column),
        row: Some(1),
        ..Window::default()
    }
}

/// DP-1's workspaces 1 and 3 with two and one windows, 101 focused, and a
/// window on another output.
fn windowed() -> NiriModel {
    let mut m = model("DP-1", 2);
    m.workspaces.push(Workspace {
        id: 31,
        idx: 1,
        name: None,
        output: Some("HDMI-A-1".to_owned()),
        is_active: true,
        is_focused: false,
        columns: 1,
    });
    let mut focused = window(101, 1, 1);
    focused.is_focused = true;
    m.windows = vec![
        focused,
        window(102, 1, 2),
        window(301, 3, 1),
        window(901, 31, 1),
    ];
    m
}

/// Hands the Island `m` as a frame does: the model, the rows and the stale
/// views.
fn set_model(island: &mut Island, m: NiriModel) {
    island.rows = rows_for(&m, "DP-1");
    island.model = Some(m);
    island.stale = true;
    island.invalidate_bar();
}

/// Delivers `m` as the app does: the Island takes every model, and a frame
/// runs only for one it says changes what it shows. Whether a frame was asked
/// for.
fn deliver(island: &mut Island, m: NiriModel, now: Instant) -> bool {
    let shows = island.shows_a_change(Some(&m));
    island.note_model(Some(&m));
    if shows {
        step(island, now);
    }
    shows
}

/// [`windowed`] with DP-1's windows all floating, so that none of them counts
/// in a workspace's columns and a change of them leaves the bar's rows alone.
fn floating() -> NiriModel {
    let mut m = windowed();
    for w in &mut m.windows {
        w.column = None;
        w.row = None;
    }
    m
}

fn with_windows(island: &mut Island) {
    set_model(island, windowed());
}

fn rows_of(island: &Island) -> Vec<MissionRow> {
    match island.model.as_ref() {
        Some(m) => mission_rows(m, "DP-1"),
        None => panic!("no model"),
    }
}

/// A click of `button` on the workspaces piece, which asks no action, then
/// the frames until the window settles.
fn click_piece(island: &mut Island, button: u32, t: Instant) -> Instant {
    let at = centre(bar_rect(island, piece()));
    assert!(click_at(island, at, button, t).is_empty());
    step(island, t);
    let t = t + ms(500);
    step(island, t);
    t
}

/// The mission control open over the windows of [`windowed`] and settled.
fn mission() -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    with_windows(&mut island);
    let t = click_piece(&mut island, BTN_RIGHT, t0);
    assert_eq!(island.sheets.kind(), Some(SheetKind::MissionControl));
    (island, t)
}

/// The rect of the open body's node `key`, in surface coordinates.
fn node_rect(island: &Island, key: Key, t: Instant) -> Rect {
    let sheet = shown_rect(island, t);
    let Some(r) = island.sheets.body_node_rect(key) else {
        panic!("no mission control node {key:?}");
    };
    Rect {
        x: sheet.x + r.x,
        y: sheet.y + r.y,
        ..r
    }
}

fn body(island: &mut Island) -> &mut MissionBody {
    match island.sheets.mission_body_mut() {
        Some(body) => body,
        None => panic!("no open mission control"),
    }
}

/// Whether the picture of `window` has a stroke: the focused one's outline.
fn outlined(island: &mut Island, window: u64) -> bool {
    let view = body(island).shown_view();
    let mut stack = vec![&view];
    while let Some(v) = stack.pop() {
        if v.key == picture_key(window) {
            return matches!(
                v.kind,
                ViewKind::Box {
                    stroke: Some(Role::Accent),
                    ..
                }
            );
        }
        stack.extend(v.children.iter());
    }
    panic!("no picture of window {window}");
}

/// The count beside the subtitle.
fn count_shown(island: &mut Island) -> String {
    let view = body(island).shown_view();
    let mut stack = vec![&view];
    while let Some(v) = stack.pop() {
        if let ViewKind::Text { text, .. } = &v.kind {
            if v.key == count_key() {
                return text.to_string();
            }
        }
        stack.extend(v.children.iter());
    }
    panic!("no count of windows");
}

/// Every title shown is cut to the room its tile leaves it.
fn assert_titles_cut(island: &mut Island) {
    let widths: Vec<f32> = layout(&rows_of(island))
        .tiles
        .iter()
        .map(|&(_, width)| width)
        .collect();
    let titles = body(island).titles().to_vec();
    assert_eq!(titles.len(), widths.len());
    let style = text_style(
        island.theme.type_scale.caption,
        Weight::Regular,
        false,
        Role::TextHi,
    );
    for (title, width) in titles.iter().zip(widths) {
        let room = width - TITLE_ICON - TITLE_GAP;
        assert!(title.ends_with(ELLIPSIS), "{title:?} is whole");
        assert!(
            fake_measure(title, &style, None).0 <= room,
            "{title:?} does not fit {room}"
        );
    }
}

#[test]
fn a_right_click_on_the_piece_opens_mission_control() {
    let (island, t) = mission();
    assert_eq!(island.sheets.piece(), Some(piece()));
    assert!(!island.state.is_open(), "no page opened");
    assert_eq!(
        island.sheets.body_size(),
        Some(layout(&rows_of(&island)).size)
    );
    // Next to the piece, as a window of the start capsule.
    let Some(anchor) = island.sheet_anchor(t) else {
        panic!("no anchor");
    };
    assert_eq!(anchor.edge, Edge::Start);
    let size = layout(&rows_of(&island)).size;
    assert_eq!(
        shown_rect(&island, t),
        geometry::window(
            anchor.capsule,
            anchor.edge,
            anchor.pill,
            size,
            anchor.surface
        )
    );
}

#[test]
fn a_second_right_click_closes_it() {
    let (mut island, t) = mission();
    let at = centre(bar_rect(&island, piece()));
    assert!(click_at(&mut island, at, BTN_RIGHT, t).is_empty());
    assert!(!island.sheets.is_open(), "the sheet is closing");
    assert!(!island.sheets.has_queued());
}

#[test]
fn a_right_click_with_no_window_does_nothing() {
    let (mut island, t0) = bar_island(1920.0);
    let at = centre(bar_rect(&island, piece()));
    assert!(click_at(&mut island, at, BTN_RIGHT, t0).is_empty());
    step(&mut island, t0);
    assert!(!island.sheets.is_open() && !island.sheets.has_queued());
    // The list stays under it.
    let t = click_piece(&mut island, BTN_LEFT, t0 + ms(100));
    let t = click_piece(&mut island, BTN_RIGHT, t);
    assert!(island.sheets.is_open());
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    // And so does the Island's page.
    island.close_sheet(t);
    step(&mut island, t + ms(500));
    let t = t + ms(600);
    island.open(PageId::ACTIVITY, t);
    step(&mut island, t + ms(500));
    click_piece(&mut island, BTN_RIGHT, t + ms(500));
    assert!(island.state.is_open(), "the page stays");
    assert!(!island.sheets.is_open() && !island.sheets.has_queued());
}

#[test]
fn the_list_and_mission_control_travel_into_each_other() {
    let (mut island, t0) = bar_island(1920.0);
    with_windows(&mut island);
    let mut t = click_piece(&mut island, BTN_LEFT, t0);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    for (button, kind) in [
        (BTN_RIGHT, SheetKind::MissionControl),
        (BTN_LEFT, SheetKind::Workspaces),
    ] {
        let at = centre(bar_rect(&island, piece()));
        assert!(click_at(&mut island, at, button, t).is_empty());
        assert!(island.sheets.is_open() && !island.sheets.is_leaving());
        assert_eq!(island.sheets.kind(), Some(kind));
        assert!(island.sheets.is_swapping(), "the window travels");
        step(&mut island, t);
        assert!(island.sheets.is_open() && !island.sheets.is_leaving());
        t += ms(500);
        step(&mut island, t);
        assert_eq!(island.sheets.piece(), Some(piece()));
    }
    click_piece(&mut island, BTN_LEFT, t);
    assert!(!island.sheets.is_open(), "the same kind again closes");
}

#[test]
fn a_click_on_a_tile_focuses_its_window_and_closes() {
    let (mut island, t) = mission();
    let at = centre(node_rect(&island, tile_key(101), t));
    assert_eq!(
        click_at(&mut island, at, BTN_LEFT, t),
        [IslandAction::FocusWindow(101)]
    );
    assert!(!island.sheets.is_open(), "the sheet is closing");
    assert!(!island.sheets.has_queued());
}

#[test]
fn the_subtitle_rows_and_numbers_take_no_click() {
    let (mut island, t) = mission();
    let row = node_rect(&island, row_key(1), t);
    for at in [
        centre(node_rect(&island, subtitle::row_key(), t)),
        centre(node_rect(&island, number_key(1), t)),
        (row.x + 3.0, row.y + 3.0),
    ] {
        assert!(click_at(&mut island, at, BTN_LEFT, t).is_empty(), "{at:?}");
        assert!(island.sheets.is_open(), "{at:?}");
        assert_eq!(island.sheets.kind(), Some(SheetKind::MissionControl));
    }
}

#[test]
fn windows_update_in_place_and_the_last_one_closes_it() {
    let (mut island, t) = mission();
    let before = island.sheets.body_size();
    let mut more = windowed();
    let mut wide = window(302, 3, 2);
    wide.tile_size = (3000, 1000);
    more.windows.push(wide);
    set_model(&mut island, more.clone());
    step(&mut island, t);
    assert!(island.sheets.is_open());
    let after = island.sheets.body_size();
    assert_eq!(after, Some(layout(&rows_of(&island)).size));
    assert!(
        after.zip(before).is_some_and(|(a, b)| a.0 > b.0),
        "{before:?} -> {after:?}"
    );
    assert!(island.sheets.body_node_rect(tile_key(302)).is_some());

    assert!(outlined(&mut island, 101) && !outlined(&mut island, 102));
    for w in &mut more.windows {
        w.is_focused = w.id == 102;
    }
    set_model(&mut island, more);
    step(&mut island, t + ms(16));
    assert!(outlined(&mut island, 102) && !outlined(&mut island, 101));

    // Only the other output's window is left.
    let mut none = windowed();
    none.windows.retain(|w| w.id == 901);
    set_model(&mut island, none);
    step(&mut island, t + ms(32));
    assert!(!island.sheets.is_open(), "no window left: it closes");
    assert!(!island.sheets.has_queued());

    // The output's workspaces vanish.
    let (mut island, t) = mission();
    let mut gone = windowed();
    gone.workspaces.retain(|w| w.id == 31);
    set_model(&mut island, gone);
    step(&mut island, t);
    assert!(!island.sheets.is_open() && !island.sheets.has_queued());
}

/// Mission control with six workspaces of seven windows, taller than its
/// window, open and settled.
fn tall() -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    let mut m = model("DP-1", 2);
    m.workspaces = (1..=6).map(celestina_shell_workspace).collect();
    m.windows = (1..=6u16)
        .flat_map(|ws| {
            (1..=7u16).map(move |n| window(u64::from(ws) * 100 + u64::from(n), u64::from(ws), n))
        })
        .collect();
    set_model(&mut island, m);
    let t = click_piece(&mut island, BTN_RIGHT, t0);
    (island, t)
}

/// Whether the tile of `window` and its focus ring lie inside the window.
fn in_view(island: &Island, window: u64, t: Instant) -> bool {
    let sheet = shown_rect(island, t);
    let Some(anchor) = island.sheet_anchor(t) else {
        panic!("no anchor");
    };
    let Some(tile) = island.sheets.body_rect(tile_key(window), &anchor) else {
        panic!("no tile of window {window}");
    };
    tile.y - 4.0 >= sheet.y && tile.y + tile.h + 4.0 <= sheet.y + sheet.h
}

#[test]
fn the_menu_follows_the_keyboard_focus() {
    let (mut island, t) = tall();
    let ids: Vec<u64> = rows_of(&island)
        .iter()
        .flat_map(|row| &row.windows)
        .map(|window| window.id)
        .collect();
    let last = ids[ids.len() - 1];
    assert!(!in_view(&island, last, t), "the last tile starts below");
    for &id in &ids {
        feed(&mut island, key_event(TAB_KEY), t);
        assert_eq!(island.sheets.body_focused_key(), Some(tile_key(id)));
        assert!(in_view(&island, id, t), "Tab to {id}");
    }
    // Round to the first: the top again, the subtitle with it.
    feed(&mut island, key_event(TAB_KEY), t);
    assert!(in_view(&island, ids[0], t));
    assert_eq!(island.sheets.scroll().offset(), 0.0);
    // And backwards, from the end up.
    for &id in ids.iter().rev() {
        feed(&mut island, key_event(SHIFT_TAB_KEY), t);
        assert_eq!(island.sheets.body_focused_key(), Some(tile_key(id)));
        assert!(in_view(&island, id, t), "Shift+Tab to {id}");
    }
    assert_eq!(island.sheets.scroll().offset(), 0.0);
}

#[test]
fn only_a_change_of_focus_moves_the_menu() {
    let (mut island, t) = tall();
    feed(&mut island, key_event(TAB_KEY), t);
    let Some(anchor) = island.sheet_anchor(t) else {
        panic!("no anchor");
    };
    let over = centre(shown_rect(&island, t));
    let wheel = InputEvent::Axis {
        x: over.0,
        y: over.1,
        horizontal: 0.0,
        vertical: 600.0,
    };
    feed(&mut island, wheel, t);
    let scrolled = island.sheets.scroll().offset();
    assert!(scrolled > 0.0 && island.sheets.body_overflows(&anchor));
    // The focus stays on the first tile, out of view: neither the pointer
    // nor a key that moves no focus brings it back.
    feed(
        &mut island,
        InputEvent::PointerMotion {
            x: over.0,
            y: over.1,
        },
        t,
    );
    feed(&mut island, key_event(0x0061), t);
    assert_eq!(island.sheets.scroll().offset(), scrolled);
}

#[test]
fn a_tall_mission_control_scrolls() {
    let (island, t) = tall();
    let size = island.size;
    assert_eq!(shown_rect(&island, t).h, geometry::max_height(size));
    let Some(anchor) = island.sheet_anchor(t) else {
        panic!("no anchor");
    };
    assert!(island.sheets.body_overflows(&anchor));
}

#[test]
fn the_keyboard_reaches_a_tile() {
    let (mut island, t) = mission();
    assert!(feed(&mut island, key_event(TAB_KEY), t).is_empty());
    assert_eq!(
        feed(&mut island, key_event(ENTER_KEY), t),
        [IslandAction::FocusWindow(101)]
    );
    assert!(!island.sheets.is_open());
}

#[test]
fn the_titles_are_cut_before_the_first_frame_that_shows_them() {
    let (mut island, t0) = bar_island(1920.0);
    with_windows(&mut island);
    let at = centre(bar_rect(&island, piece()));
    assert!(click_at(&mut island, at, BTN_RIGHT, t0).is_empty());
    // The one frame after the click.
    step(&mut island, t0);
    assert_titles_cut(&mut island);
    // A title changes and a window opens while it shows: the frame that
    // takes the model in paints them cut, with no second frame to rely on.
    let t = t0 + ms(500);
    step(&mut island, t);
    let mut more = windowed();
    more.windows[1].title = Some("another title, also far too long to show".to_owned());
    more.windows.push(window(302, 3, 2));
    set_model(&mut island, more);
    step(&mut island, t + ms(16));
    assert_titles_cut(&mut island);
}

/// The Island's page open and the mission control asked for behind it.
fn queued_behind_the_page() -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    with_windows(&mut island);
    island.open(PageId::ACTIVITY, t0);
    step(&mut island, t0);
    let t = t0 + ms(500);
    step(&mut island, t);
    let at = centre(bar_rect(&island, piece()));
    assert!(click_at(&mut island, at, BTN_RIGHT, t).is_empty());
    assert!(island.sheets.has_queued() && !island.sheets.is_open());
    assert_eq!(island.sheets.kind(), Some(SheetKind::MissionControl));
    (island, t)
}

/// Frames until what waited behind the page has opened.
fn open_the_waiting(island: &mut Island, asked: Instant) {
    step(island, asked + ms(50));
    assert!(island.sheets.has_queued(), "the page is still closing");
    step(island, asked + ms(600));
}

#[test]
fn a_waiting_mission_control_opens_with_the_windows_of_that_moment() {
    let (mut island, t) = queued_behind_the_page();
    let mut more = windowed();
    more.windows.push(window(201, 2, 1));
    // No stale mark: opening the request is what builds the list again.
    island.model = Some(more);
    open_the_waiting(&mut island, t);
    assert!(island.sheets.is_open());
    assert_eq!(island.sheets.kind(), Some(SheetKind::MissionControl));
    assert_eq!(
        island.sheets.body_size(),
        Some(layout(&rows_of(&island)).size)
    );
    assert!(island.sheets.body_node_rect(tile_key(201)).is_some());
    assert_titles_cut(&mut island);
}

#[test]
fn a_right_click_while_it_waits_keeps_one_request_with_the_new_list() {
    let (mut island, t) = queued_behind_the_page();
    let mut more = windowed();
    more.windows.push(window(201, 2, 1));
    set_model(&mut island, more);
    // The page is still closing.
    let t = t + ms(16);
    let at = centre(bar_rect(&island, piece()));
    assert!(click_at(&mut island, at, BTN_RIGHT, t).is_empty());
    assert!(island.sheets.has_queued(), "it still waits");
    open_the_waiting(&mut island, t);
    assert!(island.sheets.is_open() && !island.sheets.has_queued());
    assert!(island.sheets.body_node_rect(tile_key(201)).is_some());
}

#[test]
fn a_waiting_mission_control_with_no_window_left_does_not_stay_open() {
    let (mut island, t) = queued_behind_the_page();
    island.model = Some(model("DP-1", 2));
    open_the_waiting(&mut island, t);
    assert!(!island.sheets.is_open() && !island.sheets.has_queued());
}

#[test]
fn a_change_the_bars_rows_do_not_show_reaches_the_open_mission_control() {
    let (mut island, t0) = bar_island(1920.0);
    set_model(&mut island, floating());
    let t = click_piece(&mut island, BTN_RIGHT, t0);
    let rows = island.rows.clone();

    let mut m = floating();
    m.windows[1].title = Some("renamed".to_owned());
    assert_eq!(rows_for(&m, "DP-1"), rows, "the bar shows no change");
    assert!(deliver(&mut island, m.clone(), t));
    assert!(body(&mut island).titles().contains(&"renamed".to_owned()));

    m.windows.retain(|w| w.id != 102);
    assert!(deliver(&mut island, m.clone(), t + ms(16)));
    assert_eq!(body(&mut island).titles().len(), 2);
    assert_eq!(
        island.sheets.body_size(),
        Some(layout(&rows_of(&island)).size)
    );

    // Only the other output's window is left.
    m.windows.retain(|w| w.id == 901);
    assert_eq!(rows_for(&m, "DP-1"), rows, "the bar shows no change");
    assert!(deliver(&mut island, m, t + ms(32)));
    assert!(!island.sheets.is_open(), "no window left: it closes");
    assert!(!island.sheets.has_queued());
}

#[test]
fn a_change_the_bars_rows_do_not_show_reaches_the_open_list() {
    let (mut island, t0) = bar_island(1920.0);
    set_model(&mut island, floating());
    let t = click_piece(&mut island, BTN_LEFT, t0);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    let icon = Key::indexed("ws-icon", 201);
    assert!(island.sheets.body_node_rect(icon).is_none());

    let mut m = floating();
    let mut opened = window(201, 2, 1);
    opened.column = None;
    opened.row = None;
    m.windows.push(opened);
    assert_eq!(rows_for(&m, "DP-1"), island.rows, "the bar shows no change");
    assert!(deliver(&mut island, m, t));
    assert!(island.sheets.body_node_rect(icon).is_some());
}

#[test]
fn a_right_click_reads_a_model_that_asked_for_no_frame() {
    let (mut island, t0) = bar_island(1920.0);
    let empty = model("DP-1", 2);
    set_model(&mut island, empty.clone());
    // The first window is floating: the bar's rows stay as they are, so no
    // frame runs before the click.
    let mut first = empty.clone();
    let mut opened = window(201, 2, 1);
    opened.column = None;
    opened.row = None;
    first.windows.push(opened);
    assert_eq!(rows_for(&first, "DP-1"), island.rows);
    assert!(!deliver(&mut island, first, t0));
    let t = click_piece(&mut island, BTN_RIGHT, t0 + ms(16));
    assert_eq!(island.sheets.kind(), Some(SheetKind::MissionControl));
    // And the last one: the click does nothing.
    let t = click_piece(&mut island, BTN_RIGHT, t);
    assert!(!island.sheets.is_open());
    assert!(!deliver(&mut island, empty, t));
    let at = centre(bar_rect(&island, piece()));
    assert!(click_at(&mut island, at, BTN_RIGHT, t).is_empty());
    assert!(!island.sheets.is_open() && !island.sheets.has_queued());
}

#[test]
fn a_change_nothing_shows_asks_for_no_frame() {
    let (mut island, t0) = bar_island(1920.0);
    set_model(&mut island, floating());
    let mut m = floating();
    m.windows[1].title = Some("renamed".to_owned());
    assert!(!deliver(&mut island, m.clone(), t0));

    // While the menu is open the same kind of change is worth one.
    let t = click_piece(&mut island, BTN_RIGHT, t0);
    let mut again = m.clone();
    again.windows[1].title = Some("renamed again".to_owned());
    assert!(island.shows_a_change(Some(&again)));
    assert!(
        !island.shows_a_change(island.model.as_ref()),
        "the same model"
    );
    // Nor once the menu is closed again.
    let t = click_piece(&mut island, BTN_RIGHT, t);
    assert!(!island.sheets.is_open());
    assert!(!deliver(&mut island, again, t));
}

#[test]
fn the_count_is_every_window_of_the_output_past_the_tile_bound() {
    let (mut island, t0) = bar_island(1920.0);
    // 70 windows on workspace 1, 3 on workspace 3, one on the other output
    // and one with no workspace.
    let mut m = windowed();
    m.windows = (1..=70u16)
        .map(|n| window(u64::from(n), 1, n))
        .chain((1..=3u16).map(|n| window(300 + u64::from(n), 3, n)))
        .chain([window(901, 31, 1)])
        .collect();
    let mut homeless = window(902, 1, 1);
    homeless.workspace_id = None;
    m.windows.push(homeless);
    set_model(&mut island, m.clone());
    let t = click_piece(&mut island, BTN_RIGHT, t0);
    assert_eq!(body(&mut island).titles().len(), MAX_TILES);
    assert_eq!(count_shown(&mut island), copy::window_count(73));

    // A window past the bound goes: the same tiles, one fewer counted.
    m.windows.retain(|w| w.id != 303);
    assert!(deliver(&mut island, m, t));
    assert_eq!(body(&mut island).titles().len(), MAX_TILES);
    assert_eq!(count_shown(&mut island), copy::window_count(72));
}
