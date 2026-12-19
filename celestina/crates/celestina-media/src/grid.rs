//! The virtual grid of media cells: rows of cells over `celestina-app`'s
//! virtual list, with its 2-D cursor and keys. Fluorita's gallery and
//! Siderita's icon views.
#![forbid(unsafe_code)]

use std::hash::{DefaultHasher, Hash, Hasher};

use celestina_app::list::{list, ListOutcome, ListState, Rows};
use celestina_app::ScrollState;
use celestina_ui::{view, Key, ListKey, View};

/// The least columns of a grid, however narrow it is.
const MIN_COLUMNS: usize = 2;

/// How a grid lays its cells out: a cell at least `min_cell` wide, `gap`
/// between cells and between rows, `aspect` = width ÷ height (1 is square).
/// Token candidates in the product that uses it: cell min 170, gap 8.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridLayout {
    pub min_cell: f32,
    pub gap: f32,
    pub aspect: f32,
}

impl GridLayout {
    /// How many cells fit a row `width` px wide: `max(2, floor((width + gap)
    /// / (min_cell + gap)))`.
    pub fn columns(&self, width: f32) -> usize {
        let per = self.min_cell.max(0.0) + self.gap.max(0.0);
        if !width.is_finite() || per <= 0.0 {
            return MIN_COLUMNS;
        }
        let fit = ((width.max(0.0) + self.gap.max(0.0)) / per).floor() as usize;
        fit.max(MIN_COLUMNS)
    }

    /// A cell's (width, height) in a row `width` px wide: the columns share
    /// the width less their gaps, to a whole pixel.
    pub fn cell_size(&self, width: f32) -> (f32, f32) {
        let cols = self.columns(width) as f32;
        let gap = self.gap.max(0.0);
        let w = ((width.max(0.0) - gap * (cols - 1.0)) / cols)
            .floor()
            .max(0.0);
        let aspect = if self.aspect.is_finite() && self.aspect > 0.0 {
            self.aspect
        } else {
            1.0
        };
        (w, (w / aspect).round())
    }

    /// A row's height with the gap under it: what the list scrolls by.
    fn row_height(&self, width: f32) -> f32 {
        self.cell_size(width).1 + self.gap.max(0.0)
    }
}

/// The cursor (a cell's place, not its identity) and the scroll of a grid.
#[derive(Clone, Debug, Default)]
pub struct GridState {
    cursor: Option<usize>,
    // Its own cursor stays empty: the grid rings the cursor's cell, not a row.
    rows: ListState,
}

impl GridState {
    pub fn new() -> Self {
        Self::default()
    }

    /// The cell the cursor is on.
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    /// Puts the cursor on a cell (or takes it off) without scrolling; the
    /// product does this after a refresh moved the cell it was on.
    pub fn set_cursor(&mut self, cursor: Option<usize>) {
        self.cursor = cursor;
    }

    /// The scroll state: feed it the wheel and `follow` it from the app's
    /// tick with the key given to [`grid`].
    pub fn scroll_mut(&mut self) -> &mut ScrollState {
        self.rows.scroll_mut()
    }

    pub fn scroll(&self) -> &ScrollState {
        self.rows.scroll()
    }

    /// Moves the cursor for a list key and scrolls to show it, for a grid of
    /// `count` cells in `cols` columns whose viewport is `viewport_h` tall and
    /// `width` wide. Left and Right move one cell; Up and Down one row (Down
    /// from the last row stays, from the row above a short one lands on its
    /// last cell); Page Up and Page Down the rows in view; Home and End go to
    /// the ends. From no cursor, Down, Right and Page Down land on the first
    /// cell and the other keys on the last. Delete and BackSpace are the
    /// product's. A cursor past the end is taken back inside.
    pub fn key(
        &mut self,
        key: ListKey,
        cols: usize,
        count: usize,
        viewport_h: f32,
        layout: &GridLayout,
        width: f32,
    ) -> ListOutcome {
        if matches!(key, ListKey::Delete | ListKey::Backspace) {
            return ListOutcome::Unused;
        }
        let before = self.cursor;
        let Some(last) = count.checked_sub(1) else {
            self.cursor = None;
            return moved(before.is_some());
        };
        let cols = cols.max(1);
        let row_h = layout.row_height(width).max(1.0);
        let in_view = if viewport_h.is_finite() {
            ((viewport_h / row_h).floor() as usize).max(1)
        } else {
            1
        };
        let next = match (key, before.map(|c| c.min(last))) {
            (ListKey::Down | ListKey::Right | ListKey::PageDown, None) => 0,
            (ListKey::Up | ListKey::Left | ListKey::PageUp, None) => last,
            (ListKey::Home, _) => 0,
            (ListKey::End, _) => last,
            (ListKey::Left, Some(c)) => c.saturating_sub(1),
            (ListKey::Right, Some(c)) => (c + 1).min(last),
            (ListKey::Up, Some(c)) => c.checked_sub(cols).unwrap_or(c),
            (ListKey::Down, Some(c)) if c / cols == last / cols => c,
            (ListKey::Down, Some(c)) => (c + cols).min(last),
            (ListKey::PageUp, Some(c)) => c.checked_sub(in_view * cols).unwrap_or(c % cols),
            (ListKey::PageDown, Some(c)) => (c + in_view * cols).min(last),
            (ListKey::Delete | ListKey::Backspace, _) => return ListOutcome::Unused,
        };
        self.cursor = Some(next);
        let rows = count.div_ceil(cols);
        let scroll = self.rows.scroll_mut();
        scroll.set_extent(rows as f32 * row_h, viewport_h);
        let top = (next / cols) as f32 * row_h;
        scroll.scroll_to_show(top, top + row_h);
        moved(self.cursor != before)
    }
}

fn moved(yes: bool) -> ListOutcome {
    if yes {
        ListOutcome::Moved
    } else {
        ListOutcome::Unused
    }
}

/// The grid keyed `key` in a viewport of `viewport` (width, height): `count`
/// cells in rows of [`GridLayout::columns`], each built by `build_cell(index,
/// cell_size)`, of which only the rows in view plus a margin exist.
///
/// A cell is keyed by the product's identity for its item (never by its
/// place), so a refresh or a resize that keeps the item keeps the cell's
/// hover, press and picture. The grid is the one tab stop and the keyboard
/// ring goes around the cursor's cell while it is built; see
/// [`celestina_app::list::list`] for the focus and the keys, which reach the
/// app as `UiEvent::Key(key, ..)` and go to [`GridState::key`].
pub fn grid(
    key: Key,
    state: &GridState,
    count: usize,
    layout: &GridLayout,
    viewport: (f32, f32),
    mut build_cell: impl FnMut(usize, (f32, f32)) -> View,
) -> View {
    let (width, height) = viewport;
    let cols = layout.columns(width);
    let size = layout.cell_size(width);
    let row_h = layout.row_height(width);
    let rows = Rows::Uniform {
        count: count.div_ceil(cols),
        height: row_h,
    };
    let mut ring = None;
    let area = list(key, &state.rows, rows, height, |r| {
        let mut line = view::row(row_key(key, r))
            .height(row_h)
            .gap(layout.gap.max(0.0));
        for i in r * cols..count.min((r + 1) * cols) {
            let cell = build_cell(i, size);
            if state.cursor == Some(i) {
                ring = Some(cell.key);
            }
            line = line.child(cell);
        }
        line
    });
    match ring {
        Some(cell) => area.ring_on(cell),
        None => area,
    }
}

/// The key of grid row `r`, distinct per grid.
fn row_key(key: Key, r: usize) -> Key {
    let mut hasher = DefaultHasher::new();
    (key, r).hash(&mut hasher);
    Key::indexed("celestina-media-grid-row", hasher.finish())
}
