//! The workspaces list's unfolded row on the Island (CEL-D-027): the right
//! click and the menu keys that unfold a row, what the model does to it, the
//! keyboard, the scroll and the list's own window pictures.

use celestina_paint::{PixmapId, Role};
use celestina_shell::thumbnail::Thumb;
use celestina_ui::ViewKind;

use super::super::live::HALO_ROOM;
use super::*;
use crate::{
    capture::windows::ShotReply,
    island::mission_shots::{ShotOrder, ShotTextures},
    pieces::SheetKind,
    sheet::{
        shots::ShotHolder,
        workspaces::{self, picture_key, pill_title_key, row_key, tile_key},
        WorkspacesBody,
    },
};

const TAB_KEY: u32 = 0xff09;
const ENTER_KEY: u32 = 0xff0d;
const ESCAPE_KEY: u32 = 0xff1b;

fn piece() -> Key {
    workspaces_piece::key()
}

/// A window of 16 by 10 on `workspace`, in `column`.
fn window(id: u64, workspace: u64, column: u16) -> Window {
    Window {
        id,
        title: Some(format!("window {id}")),
        workspace_id: Some(workspace),
        tile_size: (1600, 1000),
        column: Some(column),
        row: Some(1),
        ..Window::default()
    }
}

/// DP-1's workspaces 1, 2 and 3 with two, none and one windows, 101 focused.
fn windowed() -> NiriModel {
    let mut m = model("DP-1", 2);
    let mut focused = window(101, 1, 1);
    focused.is_focused = true;
    m.windows = vec![focused, window(102, 1, 2), window(301, 3, 1)];
    m
}

fn set_model(island: &mut Island, m: NiriModel) {
    island.rows = rows_for(&m, "DP-1");
    island.model = Some(m);
    island.stale = true;
    island.invalidate_bar();
}

/// A left click on the piece and the frames until the list settles.
fn click_piece(island: &mut Island, button: u32, t: Instant) -> Instant {
    let at = centre(bar_rect(island, piece()));
    assert!(click_at(island, at, button, t).is_empty());
    step(island, t);
    let t = t + ms(500);
    step(island, t);
    t
}

/// The list open over [`windowed`] and settled.
fn listed() -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    set_model(&mut island, windowed());
    let t = click_piece(&mut island, BTN_LEFT, t0);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    (island, t)
}

fn body(island: &mut Island) -> &mut WorkspacesBody {
    match island.sheets.workspaces_body_mut() {
        Some(body) => body,
        None => panic!("no open workspaces list"),
    }
}

fn unfolded(island: &mut Island) -> Option<u64> {
    body(island).unfolded()
}

/// The rect of the open body's node `key`, in surface coordinates.
fn node_rect(island: &Island, key: Key, t: Instant) -> Rect {
    let sheet = shown_rect(island, t);
    let Some(anchor) = island.sheet_anchor(t) else {
        panic!("no anchor");
    };
    let Some(r) = island.sheets.body_rect(key, &anchor) else {
        panic!("no node {key:?} (sheet {sheet:?})");
    };
    r
}

fn right_click(island: &mut Island, key: Key, t: Instant) -> Vec<IslandAction> {
    let at = centre(node_rect(island, key, t));
    click_at(island, at, BTN_RIGHT, t)
}

/// Frames up to 600 ms after `t`; the new time.
fn settle(island: &mut Island, t: Instant) -> Instant {
    run_frames(island, t, t + ms(600));
    t + ms(600)
}

/// Right click on row `id` and the frames until it settles.
fn unfold_row(island: &mut Island, id: u64, t: Instant) -> Instant {
    assert!(right_click(island, row_key(id), t).is_empty());
    settle(island, t)
}

fn shift_f10() -> InputEvent {
    InputEvent::Key {
        keysym: XKB_KEY_F10,
        code: 0,
        utf8: None,
        modifiers: celestina_wayland::Modifiers {
            shift: true,
            ..celestina_wayland::Modifiers::default()
        },
        pressed: true,
        serial: 0,
    }
}

/// Tabs until `key` holds the focus (bounded).
fn tab_to(island: &mut Island, key: Key, t: Instant) {
    for _ in 0..40 {
        if island.sheets.body_focused_key() == Some(key) {
            return;
        }
        feed(island, key_event(TAB_KEY), t);
    }
    panic!("Tab never reached {key:?}");
}

#[test]
fn a_right_click_on_a_row_unfolds_it() {
    let (mut island, t) = listed();
    assert_eq!(unfolded(&mut island), None);
    assert!(right_click(&mut island, row_key(1), t).is_empty());
    assert_eq!(unfolded(&mut island), Some(1));
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    let t = settle(&mut island, t);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    assert_eq!(body(&mut island).places().len(), 2);
    assert!(node_rect(&island, tile_key(101), t).w > 0.0);
}

#[test]
fn a_right_click_on_an_empty_row_does_nothing() {
    let (mut island, t) = listed();
    assert!(right_click(&mut island, row_key(2), t).is_empty());
    assert_eq!(unfolded(&mut island), None);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    // An empty row does not fold the open one either.
    let t = unfold_row(&mut island, 1, t);
    assert!(right_click(&mut island, row_key(2), t).is_empty());
    assert_eq!(unfolded(&mut island), Some(1));
}

#[test]
fn a_second_right_click_folds_and_another_row_takes_over() {
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    assert!(right_click(&mut island, row_key(1), t).is_empty());
    assert_eq!(unfolded(&mut island), None);
    let t = settle(&mut island, t);
    let t = unfold_row(&mut island, 1, t);
    assert!(right_click(&mut island, row_key(3), t).is_empty());
    assert_eq!(unfolded(&mut island), Some(3));
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
}

#[test]
fn every_toggle_owes_a_frame() {
    // A toggle changes the body behind the sheets' revision; without the
    // stale mark nothing is drawn until the next event (seen in the nest).
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    island.stale = false;
    assert!(right_click(&mut island, row_key(1), t).is_empty());
    assert_eq!(unfolded(&mut island), None);
    assert!(island.stale, "the fold by a right click draws");
    let t = settle(&mut island, t);
    island.stale = false;
    assert!(right_click(&mut island, row_key(3), t).is_empty());
    assert_eq!(unfolded(&mut island), Some(3));
    assert!(island.stale, "the unfold by a right click draws");
    let t = settle(&mut island, t);
    tab_to(&mut island, row_key(3), t);
    island.stale = false;
    assert!(feed(&mut island, key_event(XKB_KEY_MENU), t).is_empty());
    assert_eq!(unfolded(&mut island), None);
    assert!(island.stale, "the fold by the Menu key draws");
    // An empty row changes nothing and owes nothing.
    island.stale = false;
    assert!(right_click(&mut island, row_key(2), t).is_empty());
    assert!(!island.stale);
}

#[test]
fn the_left_click_on_a_row_still_focuses_the_workspace() {
    let (mut island, t) = listed();
    let at = centre(node_rect(&island, row_key(1), t));
    assert_eq!(
        click_at(&mut island, at, BTN_LEFT, t),
        [IslandAction::FocusWorkspace(1)]
    );
    assert!(!island.sheets.is_open(), "the sheet is closing");
    // Unfolded too.
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    let at = centre(node_rect(&island, row_key(3), t));
    assert_eq!(
        click_at(&mut island, at, BTN_LEFT, t),
        [IslandAction::FocusWorkspace(3)]
    );
    assert!(!island.sheets.is_open());
}

#[test]
fn a_click_on_a_picture_focuses_its_window_and_closes() {
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    let at = centre(node_rect(&island, tile_key(101), t));
    assert_eq!(
        click_at(&mut island, at, BTN_LEFT, t),
        [IslandAction::FocusWindow(101)]
    );
    assert!(!island.sheets.is_open(), "the sheet is closing");
    assert!(!island.sheets.has_queued());
}

#[test]
fn menu_and_shift_f10_unfold_the_focused_row() {
    let (mut island, t) = listed();
    tab_to(&mut island, row_key(1), t);
    assert!(feed(&mut island, key_event(XKB_KEY_MENU), t).is_empty());
    assert_eq!(unfolded(&mut island), Some(1));
    assert_eq!(island.sheets.body_focused_key(), Some(row_key(1)));
    assert!(feed(&mut island, shift_f10(), t).is_empty());
    assert_eq!(unfolded(&mut island), None);
    // The empty row's Menu does nothing.
    tab_to(&mut island, row_key(2), t);
    assert!(feed(&mut island, key_event(XKB_KEY_MENU), t).is_empty());
    assert_eq!(unfolded(&mut island), None);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
}

#[test]
fn escape_folds_then_closes() {
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    assert!(feed(&mut island, key_event(ESCAPE_KEY), t).is_empty());
    assert_eq!(unfolded(&mut island), None);
    assert!(island.sheets.is_open(), "the list stays");
    assert!(feed(&mut island, key_event(ESCAPE_KEY), t).is_empty());
    assert!(!island.sheets.is_open(), "the second Escape closes");
}

#[test]
fn the_last_window_gone_folds_and_a_removed_workspace_folds() {
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 3, t);
    let mut m = windowed();
    m.windows.retain(|w| w.id != 301);
    set_model(&mut island, m);
    step(&mut island, t + ms(16));
    assert_eq!(unfolded(&mut island), None);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    // A removed workspace.
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    let mut m = windowed();
    m.workspaces.retain(|w| w.id != 1);
    m.windows.retain(|w| w.workspace_id != Some(1));
    set_model(&mut island, m);
    step(&mut island, t + ms(16));
    assert_eq!(unfolded(&mut island), None);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
}

#[test]
fn a_window_that_opens_on_the_open_row_joins_it_in_place() {
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    let mut m = windowed();
    m.windows.push(window(103, 1, 3));
    set_model(&mut island, m);
    step(&mut island, t + ms(16));
    assert_eq!(unfolded(&mut island), Some(1));
    let t = settle(&mut island, t + ms(16));
    assert_eq!(body(&mut island).places().len(), 3);
    assert!(node_rect(&island, tile_key(103), t).w > 0.0);
    assert!(node_rect(&island, tile_key(101), t).w > 0.0);
}

/// Whether the picture of `window` has the focus outline.
fn outlined(island: &mut Island, window: u64, t: Instant) -> bool {
    let view = body(island).shown_view(t);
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

#[test]
fn focus_moving_moves_the_outline() {
    let (mut island, t0) = bar_island(1920.0);
    set_model(&mut island, windowed());
    let t = click_piece(&mut island, BTN_LEFT, t0);
    let t = unfold_row(&mut island, 1, t);
    assert!(outlined(&mut island, 101, t));
    assert!(!outlined(&mut island, 102, t));
    let mut m = windowed();
    for w in &mut m.windows {
        w.is_focused = w.id == 102;
    }
    set_model(&mut island, m);
    step(&mut island, t + ms(16));
    assert!(!outlined(&mut island, 101, t + ms(16)));
    assert!(outlined(&mut island, 102, t + ms(16)));
}

#[test]
fn a_tall_list_scrolls_to_keep_the_open_row_in_view() {
    let (mut island, t) = long_list(12);
    assert!(right_click(&mut island, row_key(8), t).is_empty());
    assert_eq!(unfolded(&mut island), Some(8));
    let t = settle(&mut island, t);
    let sheet = shown_rect(&island, t);
    assert!(sheet.h <= 1008.0 + 0.01, "{sheet:?}");
    let item = node_rect(&island, row_key(8), t);
    let card = node_rect(&island, tile_key(801), t);
    assert!(
        item.y >= sheet.y && item.y + item.h <= sheet.y + sheet.h,
        "{item:?} in {sheet:?}"
    );
    assert!(
        card.y + card.h <= sheet.y + sheet.h,
        "{card:?} in {sheet:?}"
    );
}

/// `rows` workspaces with a window each on a 1920 by 1072 surface, the list
/// open.
fn long_list(rows: u64) -> (Island, Instant) {
    let t0 = Instant::now();
    let mut island = Island::new("DP-1", (1920.0, 1072.0));
    let mut m = model("DP-1", 2);
    m.workspaces = (1..=rows).map(celestina_shell_workspace).collect();
    m.windows = (1..=rows).map(|ws| window(ws * 100 + 1, ws, 1)).collect();
    island.model = Some(m.clone());
    island.rows = rows_for(&m, "DP-1");
    island.set_bar(&BarLayout::default());
    island.apply_views(t0);
    lay_fake(&mut island, t0);
    let t = click_piece(&mut island, BTN_LEFT, t0 + ms(1000));
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    (island, t)
}

#[test]
fn the_list_keeps_its_share_on_a_surface_a_tray_window_grew() {
    let (mut island, t) = long_list(24);
    island.set_output_height(1080);
    let t = unfold_row(&mut island, 1, t);
    // A tray window before it left the surface at the whole output.
    island.size.1 = 1080.0;
    let t = settle(&mut island, t);
    // 70 % of 1080.
    assert_eq!(shown_rect(&island, t).h, 756.0);
}

#[test]
fn a_list_taller_than_its_window_scrolls_to_the_unfolded_item() {
    let (mut island, t) = long_list(24);
    tab_to(&mut island, row_key(20), t);
    assert!(feed(&mut island, key_event(XKB_KEY_MENU), t).is_empty());
    assert_eq!(unfolded(&mut island), Some(20));
    let t = settle(&mut island, t);
    let sheet = shown_rect(&island, t);
    assert!(sheet.h <= 1008.0 + 0.01, "{sheet:?}");
    assert!(island.sheets.scroll().offset() > 0.0, "the list scrolled");
    let header = node_rect(&island, row_key(20), t);
    let tile = node_rect(&island, tile_key(2001), t);
    assert!(header.y >= sheet.y, "{header:?} in {sheet:?}");
    assert!(
        tile.y + tile.h <= sheet.y + sheet.h,
        "{tile:?} in {sheet:?}"
    );
}

#[test]
fn tab_reaches_a_picture_and_enter_focuses_it() {
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    tab_to(&mut island, tile_key(102), t);
    assert_eq!(
        feed(&mut island, key_event(ENTER_KEY), t),
        [IslandAction::FocusWindow(102)]
    );
    assert!(!island.sheets.is_open());
}

#[test]
fn the_list_and_mission_control_still_travel_into_each_other() {
    let (mut island, t) = listed();
    let mut t = unfold_row(&mut island, 1, t);
    for (button, kind) in [
        (BTN_RIGHT, SheetKind::MissionControl),
        (BTN_LEFT, SheetKind::Workspaces),
    ] {
        let at = centre(bar_rect(&island, piece()));
        assert!(click_at(&mut island, at, button, t).is_empty());
        assert!(island.sheets.is_open() && !island.sheets.is_leaving());
        assert_eq!(island.sheets.kind(), Some(kind));
        step(&mut island, t);
        t += ms(500);
        step(&mut island, t);
        assert_eq!(island.sheets.piece(), Some(piece()));
    }
    assert_eq!(unfolded(&mut island), None, "the list comes back folded");
}

/// Six workspaces with a window each, the list open on a 560 surface of an
/// output `output_h` tall (0: the output never said).
fn six_rows(output_h: u32) -> (Island, Instant) {
    let (mut island, t0) = bar_island(1920.0);
    if output_h > 0 {
        island.set_output_height(output_h);
    }
    let mut m = model("DP-1", 2);
    m.workspaces = (1..=6).map(celestina_shell_workspace).collect();
    m.windows = (1..=6).map(|ws| window(ws * 100 + 1, ws, 1)).collect();
    set_model(&mut island, m);
    let t = click_piece(&mut island, BTN_LEFT, t0);
    assert_eq!(island.sheets.kind(), Some(SheetKind::Workspaces));
    (island, t)
}

#[test]
fn the_surface_asks_for_the_lists_height_and_keeps_it_until_it_closes() {
    let (mut island, t) = six_rows(1440);
    assert_eq!(island.surface_height(t), 560 + HALO_ROOM);
    let t = unfold_row(&mut island, 1, t);
    assert_eq!(island.surface_height(t), 752 + HALO_ROOM);
    let t = unfold_row(&mut island, 1, t);
    assert_eq!(unfolded(&mut island), None);
    assert_eq!(
        island.surface_height(t),
        752 + HALO_ROOM,
        "a fold keeps the room"
    );
    assert!(feed(&mut island, key_event(ESCAPE_KEY), t).is_empty());
    assert!(!island.sheets.is_open());
    step(&mut island, t + ms(16));
    assert_eq!(
        island.surface_height(t + ms(16)),
        752 + HALO_ROOM,
        "the closing list keeps its room"
    );
    let t = settle(&mut island, t + ms(16));
    assert!(!island.sheets.any_on_screen(t));
    assert_eq!(island.surface_height(t), 560);
}

#[test]
fn the_surface_stops_at_seventy_percent_and_the_list_scrolls() {
    // Twelve rows with one unfolded ask 1004: the list needs more to reach
    // the 70 % room.
    let (mut island, t) = long_list(24);
    island.set_output_height(1440);
    let t = unfold_row(&mut island, 1, t);
    assert_eq!(island.surface_height(t), 1072 + HALO_ROOM);
    assert_eq!(shown_rect(&island, t).h, 1008.0);
    let Some(anchor) = island.sheet_anchor(t) else {
        panic!("no anchor");
    };
    assert!(island.sheets.body_overflows(&anchor));
}

#[test]
fn another_menu_never_uses_the_grown_room() {
    let t0 = Instant::now();
    let mut island = Island::new("DP-1", (1920.0, 1072.0));
    island.set_output_height(1440);
    let mut m = model("DP-1", 2);
    m.workspaces = (1..=6).map(celestina_shell_workspace).collect();
    m.windows = (1..=6u16)
        .flat_map(|ws| {
            (1..=7u16).map(move |n| window(u64::from(ws) * 100 + u64::from(n), u64::from(ws), n))
        })
        .collect();
    island.model = Some(m.clone());
    island.rows = rows_for(&m, "DP-1");
    island.set_bar(&BarLayout::default());
    island.apply_views(t0);
    lay_fake(&mut island, t0);
    let t = click_piece(&mut island, BTN_RIGHT, t0 + ms(1000));
    assert_eq!(island.sheets.kind(), Some(SheetKind::MissionControl));
    let t = settle(&mut island, t);
    assert!(
        shown_rect(&island, t).h <= 496.0,
        "{:?}",
        shown_rect(&island, t)
    );
    assert_eq!(page_room(island.size), (STRIP_W, 560.0));
    assert_eq!(island.surface_height(t), 560 + HALO_ROOM);
}

#[test]
fn without_an_output_height_nothing_grows() {
    let (mut island, t) = six_rows(0);
    assert_eq!(island.surface_height(t), 560);
    let t = unfold_row(&mut island, 1, t);
    assert_eq!(island.surface_height(t), 560);
    assert!(feed(&mut island, key_event(ESCAPE_KEY), t).is_empty());
    assert!(feed(&mut island, key_event(ESCAPE_KEY), t).is_empty());
    let t = settle(&mut island, t);
    assert_eq!(island.surface_height(t), 560);
}

#[derive(Debug, Default)]
struct FakeTextures {
    next: u32,
}

impl ShotTextures for FakeTextures {
    fn upload(&mut self, _: &Thumb) -> Option<PixmapId> {
        self.next += 1;
        Some(PixmapId(self.next))
    }

    fn release(&mut self, _: PixmapId) {}
}

fn shot_frame(island: &mut Island, textures: &mut FakeTextures, now: Instant) {
    step(island, now);
    island.sync_window_shots(textures, now);
}

fn shot_frames(island: &mut Island, textures: &mut FakeTextures, from: Instant, to: Instant) {
    let mut t = from;
    while t < to {
        t = (t + ms(16)).min(to);
        shot_frame(island, textures, t);
    }
}

/// The windows each `Shoot` asks for, and the openings ended, in order.
fn orders(island: &mut Island) -> (Vec<(u64, Vec<u64>)>, Vec<u64>) {
    let mut shoots = Vec::new();
    let mut ends = Vec::new();
    for order in island.take_shot_orders() {
        match order {
            ShotOrder::Shoot { opening, wishes } => {
                shoots.push((opening, wishes.iter().map(|w| w.window).collect()));
            }
            ShotOrder::End { opening } => ends.push(opening),
        }
    }
    (shoots, ends)
}

#[test]
fn the_unfolded_list_asks_its_own_pictures_once_landed() {
    let (mut island, t) = listed();
    let mut textures = FakeTextures::default();
    let opening = body(&mut island).opening();
    shot_frames(&mut island, &mut textures, t, t + ms(100));
    assert_eq!(orders(&mut island), (vec![], vec![]), "nothing unfolded");
    // The unfold: nothing until it has landed.
    assert!(right_click(&mut island, row_key(1), t + ms(100)).is_empty());
    shot_frame(&mut island, &mut textures, t + ms(116));
    assert_eq!(orders(&mut island), (vec![], vec![]), "still moving");
    shot_frames(&mut island, &mut textures, t + ms(116), t + ms(900));
    assert_eq!(
        orders(&mut island),
        (vec![(opening, vec![101, 102])], vec![])
    );
    // Fold and unfold again: the pictures are kept, nothing is asked.
    let t = t + ms(900);
    assert!(right_click(&mut island, row_key(1), t).is_empty());
    shot_frames(&mut island, &mut textures, t, t + ms(600));
    assert!(right_click(&mut island, row_key(1), t + ms(600)).is_empty());
    shot_frames(&mut island, &mut textures, t + ms(600), t + ms(1300));
    assert_eq!(orders(&mut island), (vec![], vec![]));
    // Mission control asks for its own: the list's opening ends.
    let t = t + ms(1300);
    let at = centre(bar_rect(&island, piece()));
    assert!(click_at(&mut island, at, BTN_RIGHT, t).is_empty());
    island.settle_window_shots(t);
    assert_eq!(orders(&mut island).1, [opening]);
}

#[test]
fn a_reply_for_the_list_is_taken_and_drawn() {
    let (mut island, t) = listed();
    let mut textures = FakeTextures::default();
    let opening = body(&mut island).opening();
    let t = unfold_row(&mut island, 1, t);
    shot_frames(&mut island, &mut textures, t, t + ms(100));
    let _ = orders(&mut island);
    assert!(island.window_shot(ShotReply {
        opening,
        window: 101,
        picture: Some(Thumb {
            width: 2,
            height: 2,
            rgba: vec![9; 16],
        }),
    }));
    shot_frame(&mut island, &mut textures, t + ms(116));
    assert_eq!(textures.next, 1);
}

fn picture(opening: u64, window: u64) -> ShotReply {
    ShotReply {
        opening,
        window,
        picture: Some(Thumb {
            width: 2,
            height: 2,
            rgba: vec![9; 16],
        }),
    }
}

#[test]
fn a_reply_that_lands_after_a_switch_is_shown_when_its_row_comes_back() {
    let (mut island, t) = listed();
    let mut textures = FakeTextures::default();
    let opening = body(&mut island).opening();
    let t = unfold_row(&mut island, 1, t);
    shot_frames(&mut island, &mut textures, t, t + ms(100));
    assert_eq!(orders(&mut island).0, [(opening, vec![101, 102])]);
    // Another row takes over before the replies of the first come back.
    let t = t + ms(100);
    assert!(right_click(&mut island, row_key(3), t).is_empty());
    assert!(island.window_shot(picture(opening, 101)));
    shot_frames(&mut island, &mut textures, t, t + ms(600));
    assert_eq!(orders(&mut island).0, [(opening, vec![301])]);
    // Back to the first row: the late picture is there.
    let t = t + ms(600);
    assert!(right_click(&mut island, row_key(1), t).is_empty());
    shot_frames(&mut island, &mut textures, t, t + ms(600));
    assert!(body(&mut island).has_shot(101));
    assert_eq!(orders(&mut island), (vec![], vec![]));
}

#[test]
fn a_window_that_moves_to_another_row_is_asked_again_there() {
    let (mut island, t) = listed();
    let mut textures = FakeTextures::default();
    let opening = body(&mut island).opening();
    let t = unfold_row(&mut island, 1, t);
    shot_frames(&mut island, &mut textures, t, t + ms(100));
    assert_eq!(orders(&mut island).0, [(opening, vec![101, 102])]);
    assert!(island.window_shot(picture(opening, 101)));
    assert!(island.window_shot(picture(opening, 102)));
    shot_frame(&mut island, &mut textures, t + ms(116));
    assert!(body(&mut island).has_shot(102));
    // 102 moves to workspace 3: its picture goes once its tile fades.
    let mut m = windowed();
    for w in &mut m.windows {
        if w.id == 102 {
            w.workspace_id = Some(3);
            w.column = Some(2);
        }
    }
    set_model(&mut island, m);
    let t = t + ms(116);
    shot_frames(&mut island, &mut textures, t, t + ms(800));
    assert!(!body(&mut island).has_shot(102));
    let t = t + ms(800);
    assert!(right_click(&mut island, row_key(3), t).is_empty());
    shot_frames(&mut island, &mut textures, t, t + ms(600));
    let asked: Vec<u64> = orders(&mut island)
        .0
        .into_iter()
        .flat_map(|(_, windows)| windows)
        .collect();
    assert!(asked.contains(&102), "asked again: {asked:?}");
}

#[test]
fn a_title_that_grows_while_unfolded_is_cut_in_the_same_frame() {
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    let mut m = windowed();
    for w in &mut m.windows {
        if w.id == 101 {
            w.title = Some("a".repeat(200));
        }
    }
    set_model(&mut island, m);
    let t = t + ms(16);
    step(&mut island, t);
    let Some(place) = body(&mut island)
        .places()
        .iter()
        .find(|p| p.window == 101)
        .copied()
    else {
        panic!("no place for 101");
    };
    let room = place.rect.w
        - 2.0 * workspaces::PILL_PAD
        - workspaces::PILL_ICON
        - workspaces::PILL_ICON_GAP;
    let title = node_rect(&island, pill_title_key(101), t);
    assert!(title.w <= room + 0.01, "{} > {room}", title.w);
}

#[test]
fn folding_from_a_picture_puts_the_focus_on_its_row() {
    let (mut island, t) = listed();
    let t = unfold_row(&mut island, 1, t);
    tab_to(&mut island, tile_key(102), t);
    assert!(feed(&mut island, key_event(ESCAPE_KEY), t).is_empty());
    assert_eq!(unfolded(&mut island), None);
    assert_eq!(island.sheets.body_focused_key(), Some(row_key(1)));
    let t = settle(&mut island, t);
    assert_eq!(island.sheets.body_focused_key(), Some(row_key(1)));
    // The Menu key unfolds it again from there.
    assert!(feed(&mut island, key_event(XKB_KEY_MENU), t).is_empty());
    assert_eq!(unfolded(&mut island), Some(1));
}
