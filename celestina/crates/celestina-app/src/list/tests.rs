//! The list's tests: the cursor and the keys are pure; the build runs on the
//! bench (a window host laid out with a fixed-advance measure).

use std::{cell::Cell, rc::Rc, time::Instant};

use celestina_ui::{view, Key, KeyMods, ListKey, UiEvent, View};

use super::*;
use crate::{
    app::{AppCx, ViewCx},
    controls::testing::Bench,
    App,
};

const ROW: f32 = 30.0;
const VIEWPORT: f32 = 90.0;

fn uniform(count: usize) -> Rows<'static> {
    Rows::Uniform { count, height: ROW }
}

fn press(state: &mut ListState, key: ListKey, rows: Rows<'_>) -> ListOutcome {
    state.key(key, KeyMods::default(), rows, VIEWPORT)
}

/// Lets the follower arrive, as reduced motion does, and reads the offset.
fn settled(state: &mut ListState) -> f32 {
    state.scroll_mut().tick(Instant::now(), true);
    state.scroll().offset()
}

fn row_key(i: usize) -> Key {
    Key::indexed("row", i as u64)
}

fn row(i: usize) -> View {
    view::row(row_key(i)).height(ROW).interactive().focusable()
}

#[test]
fn down_moves_the_cursor_and_scrolls_to_show_it() {
    let rows = uniform(10);
    let mut s = ListState::new();
    assert_eq!(press(&mut s, ListKey::Down, rows), ListOutcome::Moved);
    assert_eq!(s.cursor(), Some(0), "the first Down lands on the first row");
    for _ in 0..2 {
        press(&mut s, ListKey::Down, rows);
    }
    assert_eq!(s.cursor(), Some(2));
    assert_eq!(settled(&mut s), 0.0, "row 2 is the last one in view");
    press(&mut s, ListKey::Down, rows);
    assert_eq!(s.cursor(), Some(3));
    assert_eq!(settled(&mut s), 30.0, "row 3 shows at the bottom");
    press(&mut s, ListKey::Up, rows);
    press(&mut s, ListKey::Up, rows);
    press(&mut s, ListKey::Up, rows);
    assert_eq!(s.cursor(), Some(0));
    assert_eq!(settled(&mut s), 0.0, "row 0 shows at the top");
    assert_eq!(press(&mut s, ListKey::Up, rows), ListOutcome::Unused);
    assert_eq!(s.cursor(), Some(0), "stops at the first row");
}

#[test]
fn page_down_moves_a_viewport() {
    let rows = uniform(40);
    let mut s = ListState::new();
    s.set_cursor(Some(0));
    press(&mut s, ListKey::PageDown, rows);
    assert_eq!(s.cursor(), Some(3), "a viewport is three rows");
    press(&mut s, ListKey::PageDown, rows);
    assert_eq!(s.cursor(), Some(6));
    press(&mut s, ListKey::PageUp, rows);
    assert_eq!(s.cursor(), Some(3));
    // Rows of different heights: 52, 34, 52, 34...
    let tops = Rows::tops((0..40).map(|i| if i % 2 == 0 { 52.0 } else { 34.0 }));
    let varied = Rows::Varied(&tops);
    let mut s = ListState::new();
    s.set_cursor(Some(0));
    press(&mut s, ListKey::PageDown, varied);
    assert_eq!(s.cursor(), Some(2), "y 90 is inside row 2");
    // A viewport shorter than a row still moves one row.
    s.key(ListKey::PageDown, KeyMods::default(), varied, 10.0);
    assert_eq!(s.cursor(), Some(3));
}

#[test]
fn home_and_end_reach_the_ends() {
    let rows = uniform(100);
    let mut s = ListState::new();
    assert_eq!(press(&mut s, ListKey::End, rows), ListOutcome::Moved);
    assert_eq!(s.cursor(), Some(99));
    assert_eq!(settled(&mut s), 100.0 * ROW - VIEWPORT);
    assert_eq!(press(&mut s, ListKey::Home, rows), ListOutcome::Moved);
    assert_eq!(s.cursor(), Some(0));
    assert_eq!(settled(&mut s), 0.0);
    // Up from no cursor lands on the last row.
    let mut s = ListState::new();
    press(&mut s, ListKey::Up, rows);
    assert_eq!(s.cursor(), Some(99));
}

#[test]
fn left_right_delete_are_unused() {
    let rows = uniform(10);
    let mut s = ListState::new();
    s.set_cursor(Some(4));
    for key in [
        ListKey::Left,
        ListKey::Right,
        ListKey::Delete,
        ListKey::Backspace,
    ] {
        assert_eq!(press(&mut s, key, rows), ListOutcome::Unused, "{key:?}");
        assert_eq!(s.cursor(), Some(4));
    }
}

#[test]
fn an_empty_or_shrunk_list_never_panics_and_keeps_the_cursor_inside() {
    let mut s = ListState::new();
    s.set_cursor(Some(7));
    assert_eq!(press(&mut s, ListKey::Down, uniform(0)), ListOutcome::Moved);
    assert_eq!(s.cursor(), None);
    for key in [
        ListKey::Up,
        ListKey::Down,
        ListKey::Home,
        ListKey::End,
        ListKey::PageUp,
        ListKey::PageDown,
    ] {
        assert_eq!(press(&mut s, key, uniform(0)), ListOutcome::Unused);
        assert_eq!(s.cursor(), None);
    }
    // A cursor past the end of a list that shrank is taken back inside.
    s.set_cursor(Some(50));
    press(&mut s, ListKey::Down, uniform(5));
    assert_eq!(s.cursor(), Some(4));
    // Rows that are not finite or have no height do not panic.
    let bad = Rows::Uniform {
        count: 5,
        height: f32::NAN,
    };
    press(&mut s, ListKey::PageDown, bad);
    s.key(
        ListKey::PageUp,
        KeyMods::default(),
        uniform(5),
        f32::INFINITY,
    );
}

/// A window that is one list of `count` rows, its rows counted as built.
struct Table {
    state: ListState,
    count: usize,
    built: Rc<Cell<usize>>,
    events: Vec<UiEvent>,
}

fn table_key() -> Key {
    Key::named("table")
}

impl App for Table {
    type Message = ();

    fn view(&self, _cx: &ViewCx<'_>) -> View {
        let built = Rc::clone(&self.built);
        built.set(0);
        list(
            table_key(),
            &self.state,
            uniform(self.count),
            300.0,
            move |i| {
                built.set(built.get() + 1);
                row(i)
            },
        )
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.events.push(ev);
        cx.redraw();
    }

    fn message(&mut self, _msg: (), _cx: &mut AppCx<'_>) {}

    fn shortcut(&mut self, _id: u16, _cx: &mut AppCx<'_>) {}
}

fn table(count: usize) -> Bench<Table> {
    Bench::reduced(Table {
        state: ListState::new(),
        count,
        built: Rc::default(),
        events: Vec::new(),
    })
}

#[test]
fn a_list_of_10000_builds_under_60_rows() {
    let mut bench = table(10_000);
    let built = bench.app().built.get();
    assert!(
        (10..60).contains(&built),
        "{built} rows built for a 300 px viewport"
    );
    assert!(bench.tree().node_by_key(row_key(0)).is_some());
    assert!(bench.tree().node_by_key(row_key(9_999)).is_none());
    // Far down the list the same few rows are built, with the right ones.
    {
        let state = &mut bench.app_mut().state;
        press_to(state, ListKey::End, 10_000);
        settled(state);
    }
    bench.frame();
    bench.advance(1000);
    assert!(bench.app().built.get() < 60);
    assert!(bench.tree().node_by_key(row_key(9_999)).is_some());
    assert!(bench.tree().node_by_key(row_key(0)).is_none());
}

fn press_to(state: &mut ListState, key: ListKey, count: usize) {
    state.key(key, KeyMods::default(), uniform(count), 300.0);
}

#[test]
fn a_refresh_keeps_the_offset_and_cursor() {
    let mut bench = table(500);
    {
        let state = &mut bench.app_mut().state;
        state.set_cursor(Some(300));
        state.scroll_mut().set_extent(500.0 * ROW, 300.0);
        state.scroll_mut().scroll_to_show(300.0 * ROW, 301.0 * ROW);
        settled(state);
    }
    bench.frame();
    bench.frame();
    let offset = bench.app().state.scroll().offset();
    assert!(offset > 0.0);
    let first =
        |bench: &Bench<Table>| (0..500).find(|&i| bench.tree().node_by_key(row_key(i)).is_some());
    let before = (first(&bench), bench.app().built.get());
    // The product refreshes: the same rows, built again.
    for _ in 0..3 {
        bench.frame();
    }
    assert_eq!(bench.app().state.cursor(), Some(300));
    assert_eq!(bench.app().state.scroll().offset(), offset);
    assert_eq!((first(&bench), bench.app().built.get()), before);
    assert!(bench.tree().node_by_key(row_key(300)).is_some());
}

#[test]
fn tab_focuses_the_list_and_its_keys_reach_the_app() {
    let mut bench = table(100);
    bench.tab();
    assert_eq!(bench.focused(), Some(table_key()));
    bench.key(0xff54);
    assert_eq!(
        bench.app().events.last(),
        Some(&UiEvent::Key(
            table_key(),
            ListKey::Down,
            KeyMods::default()
        ))
    );
}

#[test]
fn rows_enter_and_leave_without_a_fade() {
    // A scroll builds new rows and drops old ones in one frame: a fade would
    // leave the list blank or ghosted while it ran.
    let bench = table(100);
    let first = bench.view_of(row_key(0)).expect("the first row is built");
    assert!(first.at_once);
}

#[test]
fn the_list_rings_its_cursor_row_not_itself() {
    let mut state = ListState::new();
    let build = |state: &ListState| list(table_key(), state, uniform(10), VIEWPORT, row);
    assert_eq!(
        build(&state).ring_on,
        None,
        "no cursor: the list rings itself"
    );
    press(&mut state, ListKey::Down, uniform(10));
    press(&mut state, ListKey::Down, uniform(10));
    assert_eq!(build(&state).ring_on, Some(row_key(1)));
    // A cursor scrolled out of the built rows rings no row and not the list.
    state.set_cursor(Some(5_000));
    let far = list(table_key(), &state, uniform(10_000), VIEWPORT, row);
    let target = far.ring_on.expect("a cursor sends its ring");
    assert_ne!(target, table_key());
    assert_ne!(target, row_key(5_000));
}
