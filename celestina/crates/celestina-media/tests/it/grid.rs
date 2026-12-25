//! The grid's columns, window of built rows, 2-D keys and keys of its cells.

use std::time::Instant;

use celestina_app::Key;
use celestina_app_kit::grid::GridLayout;
use celestina_media::grid::{grid, GridState};
use celestina_ui::{view, ListKey, View};

use celestina_app::list::ListOutcome;

const LAYOUT: GridLayout = GridLayout {
    min_cell: 170.0,
    max_cell: 240.0,
    gap: 8.0,
    aspect: 1.0,
};

fn grid_key() -> Key {
    Key::named("grid")
}

fn cell_key(i: usize) -> Key {
    Key::indexed("cell", i as u64)
}

fn cell(i: usize, size: (f32, f32)) -> View {
    view::col(cell_key(i)).size(size.0, size.1)
}

/// The keys of the cells under `view`, in tree order.
fn cells(view: &View, out: &mut Vec<Key>) {
    for i in 0..4000 {
        if view_has(view, cell_key(i)) {
            out.push(cell_key(i));
        }
    }
}

fn view_has(view: &View, key: Key) -> bool {
    view.key == key || view.children.iter().any(|c| view_has(c, key))
}

fn built(state: &GridState, count: usize, viewport: (f32, f32)) -> View {
    grid(grid_key(), state, count, &LAYOUT, viewport, cell)
}

fn press(
    state: &mut GridState,
    key: ListKey,
    count: usize,
    width: f32,
    height: f32,
) -> ListOutcome {
    let cols = LAYOUT.columns(width);
    state.key(key, cols, count, height, &LAYOUT, width)
}

#[test]
fn columns_follow_width_with_two_at_least() {
    assert_eq!(LAYOUT.columns(420.0), 2);
    assert_eq!(LAYOUT.columns(100.0), 2);
    assert_eq!(LAYOUT.columns(960.0 - 208.0), 4);
    assert_eq!(LAYOUT.columns(f32::NAN), 2);
    let (w, h) = LAYOUT.cell_size(760.0);
    assert_eq!((w, h), (184.0, 184.0));
    let wide = GridLayout {
        aspect: 2.0,
        ..LAYOUT
    };
    assert_eq!(wide.cell_size(760.0), (184.0, 92.0));
}

#[test]
fn only_visible_rows_are_built() {
    let state = GridState::new();
    let mut seen = Vec::new();
    cells(&built(&state, 2000, (760.0, 400.0)), &mut seen);
    assert!(seen.contains(&cell_key(0)), "the first row is built");
    assert!(!seen.contains(&cell_key(1999)), "the last row is not");
    // Two rows in view plus four of margin below: at most 7 rows of 4.
    assert!(seen.len() <= 28, "built {} cells", seen.len());
    assert!(seen.len() >= 8);
}

#[test]
fn arrows_move_in_two_dimensions() {
    let mut s = GridState::new();
    assert_eq!(
        press(&mut s, ListKey::Down, 40, 760.0, 400.0),
        ListOutcome::Moved
    );
    assert_eq!(
        s.cursor(),
        Some(0),
        "the first Down lands on the first cell"
    );
    press(&mut s, ListKey::Right, 40, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(1));
    press(&mut s, ListKey::Down, 40, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(5), "one row down is one row of columns");
    press(&mut s, ListKey::Left, 40, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(4));
    press(&mut s, ListKey::Up, 40, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(0));
    assert_eq!(
        press(&mut s, ListKey::Up, 40, 760.0, 400.0),
        ListOutcome::Unused
    );
    assert_eq!(
        press(&mut s, ListKey::Left, 40, 760.0, 400.0),
        ListOutcome::Unused
    );
    press(&mut s, ListKey::End, 40, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(39));
    press(&mut s, ListKey::Home, 40, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(0));
    assert_eq!(
        press(&mut s, ListKey::Delete, 40, 760.0, 400.0),
        ListOutcome::Unused
    );
}

#[test]
fn down_from_last_row_stays() {
    // 10 cells in rows of 4: 4, 4 and 2.
    let mut s = GridState::new();
    s.set_cursor(Some(9));
    assert_eq!(
        press(&mut s, ListKey::Down, 10, 760.0, 400.0),
        ListOutcome::Unused
    );
    assert_eq!(s.cursor(), Some(9));
    s.set_cursor(Some(8));
    assert_eq!(
        press(&mut s, ListKey::Down, 10, 760.0, 400.0),
        ListOutcome::Unused
    );
    assert_eq!(s.cursor(), Some(8));
    // From the row above a short last row, Down lands on its last cell.
    s.set_cursor(Some(7));
    press(&mut s, ListKey::Down, 10, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(9));
    // A grid that shrank takes the cursor back inside.
    s.set_cursor(Some(50));
    press(&mut s, ListKey::Left, 10, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(8));
}

#[test]
fn page_down_moves_by_visible_rows() {
    // Rows are 192 px with the gap: 400 px show two of them.
    let mut s = GridState::new();
    s.set_cursor(Some(1));
    press(&mut s, ListKey::PageDown, 100, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(9), "two rows of four down, same column");
    press(&mut s, ListKey::PageUp, 100, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(1));
    press(&mut s, ListKey::PageUp, 100, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(1), "stops on the first row, same column");
    s.set_cursor(Some(96));
    press(&mut s, ListKey::PageDown, 100, 760.0, 400.0);
    assert_eq!(s.cursor(), Some(99));
}

#[test]
fn the_cursor_scrolls_into_view() {
    let mut s = GridState::new();
    s.set_cursor(Some(0));
    for _ in 0..3 {
        press(&mut s, ListKey::Down, 100, 760.0, 400.0);
    }
    s.scroll_mut().tick(Instant::now(), true);
    // Row 3 ends at 4 * 192 = 768 px; the viewport shows 400 of them.
    assert_eq!(s.scroll().offset(), 768.0 - 400.0);
}

#[test]
fn cells_keep_their_key_across_refresh() {
    let state = GridState::new();
    let mut before = Vec::new();
    cells(&built(&state, 10, (760.0, 400.0)), &mut before);
    let mut after = Vec::new();
    cells(&built(&state, 11, (760.0, 400.0)), &mut after);
    assert_eq!(before.len(), 10);
    assert_eq!(&after[..10], &before[..], "the first ten keep their keys");
    assert_eq!(after.len(), 11);
    // A resize regroups the cells into other rows; their keys stay.
    let mut narrow = Vec::new();
    cells(&built(&state, 10, (420.0, 400.0)), &mut narrow);
    assert_eq!(narrow, before);
}
