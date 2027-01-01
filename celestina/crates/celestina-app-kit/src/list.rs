//! The virtual list of an application's window (unit LIST of the Hematita
//! plan; design §5.2): a scroll area that builds only the rows in view plus a
//! margin, with a spacer above and one below standing for the rest, and the
//! cursor and keys that go with it.
//!
//! [`ListState`] holds the cursor and the [`ScrollState`]. The product feeds it
//! the list keys of [`celestina_ui::UiEvent::Key`] through [`ListState::key`]:
//! Up, Down, Home, End, Page Up and Page Down move the cursor and bring it
//! into view; Left, Right, Delete and BackSpace are the product's. [`list`]
//! builds the view. Each row is keyed by the product's own identity (a PID, a
//! unit name, a path), so a refresh that keeps the rows keeps the cursor, the
//! selection and the scroll where they were.
//!
//! The cursor is a row's place, not its identity: a product whose rows move
//! between refreshes looks the cursor's row up by its own id and calls
//! [`ListState::set_cursor`].
#![forbid(unsafe_code)]

use std::ops::Range;

use celestina_ui::{
    scrolling::{built, built_varied},
    view, Key, KeyMods, ListKey, View,
};

use crate::scroll::{derived, scroll_area, ScrollState};

/// How many rows are built beyond the visible ones on each side, so a
/// scroll of a few rows meets rows already laid out.
const MARGIN: usize = 4;

/// What the keys of the list's parts are derived with.
const BODY_PART: &str = "celestina-app-list-body";
const ABOVE_PART: &str = "celestina-app-list-above";
const BELOW_PART: &str = "celestina-app-list-below";
/// Keys no row: the ring target of a list whose cursor row is not built.
const NO_ROW_PART: &str = "celestina-app-list-no-row";

/// The rows' heights.
#[derive(Clone, Copy, Debug)]
pub enum Rows<'a> {
    /// `count` rows of one `height`.
    Uniform { count: usize, height: f32 },
    /// Rows of different heights, given as the prefix sums of the heights:
    /// `tops[i]` is where row `i` starts and `tops[count]` is the content's
    /// height, so `tops.len() == count + 1` (see [`Rows::tops`]).
    Varied(&'a [f32]),
}

impl Rows<'_> {
    /// The prefix sums of `heights`, which [`Rows::Varied`] takes. A height
    /// that is not finite or is negative counts as 0.
    pub fn tops(heights: impl IntoIterator<Item = f32>) -> Vec<f32> {
        let mut tops = vec![0.0];
        let mut sum = 0.0_f32;
        for h in heights {
            sum += finite(h);
            tops.push(sum);
        }
        tops
    }

    /// How many rows there are.
    pub fn count(&self) -> usize {
        match *self {
            Rows::Uniform { count, .. } => count,
            Rows::Varied(tops) => tops.len().saturating_sub(1),
        }
    }

    /// Where row `i` starts; the content's height for `i == count`.
    fn top(&self, i: usize) -> f32 {
        match *self {
            Rows::Uniform { height, .. } => i as f32 * finite(height),
            Rows::Varied(tops) => tops.get(i).or(tops.last()).copied().map_or(0.0, finite),
        }
    }

    /// The content's height.
    fn total(&self) -> f32 {
        self.top(self.count())
    }

    /// The row that holds content y `y`, clamped to the last row; `None`
    /// with no rows.
    fn row_at(&self, y: f32) -> Option<usize> {
        let count = self.count();
        if count == 0 {
            return None;
        }
        let y = finite(y);
        let at = match *self {
            Rows::Uniform { height, .. } if finite(height) > 0.0 => {
                (y / finite(height)).floor() as usize
            }
            Rows::Uniform { .. } => 0,
            Rows::Varied(tops) => tops[..count].partition_point(|&t| t <= y).saturating_sub(1),
        };
        Some(at.min(count - 1))
    }

    /// The rows to build for a viewport at `offset`.
    fn built(&self, offset: f32, viewport: f32) -> Range<usize> {
        match *self {
            Rows::Uniform { count, height } => built(offset, height, viewport, count, MARGIN),
            Rows::Varied(tops) => built_varied(offset, tops, viewport, MARGIN),
        }
    }
}

/// A length that is finite and not negative; anything else is 0.
fn finite(x: f32) -> f32 {
    if x.is_finite() {
        x.max(0.0)
    } else {
        0.0
    }
}

/// What [`ListState::key`] did with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListOutcome {
    /// The cursor moved (and the list scrolls to show it): redraw.
    Moved,
    /// The list did nothing with the key: Left, Right, Delete and BackSpace
    /// always, the others when the cursor stays where it is.
    Unused,
}

/// The cursor of a list and how far it is scrolled.
#[derive(Clone, Debug, Default)]
pub struct ListState {
    cursor: Option<usize>,
    scroll: ScrollState,
}

impl ListState {
    /// A list at the top with no cursor.
    pub fn new() -> Self {
        Self::default()
    }

    /// The row the cursor is on.
    pub fn cursor(&self) -> Option<usize> {
        self.cursor
    }

    /// Puts the cursor on a row (or takes it off) without scrolling; the
    /// product does this after a refresh moved the row it was on.
    pub fn set_cursor(&mut self, cursor: Option<usize>) {
        self.cursor = cursor;
    }

    /// The scroll state: feed it the wheel and [`ScrollState::follow`] it from
    /// `celestina_app::App::tick` with the key given to [`list`].
    pub fn scroll_mut(&mut self) -> &mut ScrollState {
        &mut self.scroll
    }

    /// The scroll state, to read the offset.
    pub fn scroll(&self) -> &ScrollState {
        &self.scroll
    }

    /// Scrolls to show the cursor's row, for a cursor the product placed
    /// itself.
    pub fn reveal_cursor(&mut self, rows: Rows<'_>, viewport: f32) {
        let Some(at) = self.cursor.filter(|&at| at < rows.count()) else {
            return;
        };
        self.scroll.set_extent(rows.total(), finite(viewport));
        self.scroll.scroll_to_show(rows.top(at), rows.top(at + 1));
    }

    /// Moves the cursor for a list key and scrolls to show it. Up and Down
    /// move one row (from no cursor, Down lands on the first row and Up on
    /// the last), Home and End go to the ends, Page Up and Page Down a
    /// viewport. Shift and Ctrl change nothing here: selecting is the
    /// product's. The cursor stays inside the rows, so a list that shrank
    /// since the last key is taken back inside it.
    pub fn key(
        &mut self,
        key: ListKey,
        _mods: KeyMods,
        rows: Rows<'_>,
        viewport: f32,
    ) -> ListOutcome {
        if matches!(
            key,
            ListKey::Left
                | ListKey::Right
                | ListKey::Delete
                | ListKey::Backspace
                | ListKey::Char(_)
        ) {
            return ListOutcome::Unused;
        }
        let count = rows.count();
        let viewport = finite(viewport);
        let before = self.cursor;
        let Some(last) = count.checked_sub(1) else {
            // No rows: no cursor either.
            self.cursor = None;
            return if before.is_some() {
                ListOutcome::Moved
            } else {
                ListOutcome::Unused
            };
        };
        let next = match (key, before.map(|c| c.min(last))) {
            (ListKey::Up | ListKey::PageUp, None) => last,
            (ListKey::Down | ListKey::PageDown, None) => 0,
            (ListKey::Up, Some(c)) => c.saturating_sub(1),
            (ListKey::Down, Some(c)) => (c + 1).min(last),
            (ListKey::Home, _) => 0,
            (ListKey::End, _) => last,
            (ListKey::PageUp, Some(c)) => match rows.row_at(rows.top(c) - viewport) {
                Some(to) if to < c => to,
                _ => c.saturating_sub(1),
            },
            (ListKey::PageDown, Some(c)) => match rows.row_at(rows.top(c) + viewport) {
                Some(to) if to > c => to,
                _ => (c + 1).min(last),
            },
            (
                ListKey::Left
                | ListKey::Right
                | ListKey::Delete
                | ListKey::Backspace
                | ListKey::Char(_),
                _,
            ) => return ListOutcome::Unused,
        };
        self.cursor = Some(next);
        self.reveal_cursor(rows, viewport);
        if self.cursor == before {
            ListOutcome::Unused
        } else {
            ListOutcome::Moved
        }
    }
}

/// The list keyed `key`: the rows in view plus [`MARGIN`] on each side, each
/// built by `build_row` (which keys it by its item's identity and gives it the
/// height `rows` says), a spacer above and one below for the rest, inside a
/// [`scroll_area`] `viewport_height` tall.
///
/// The area is the list's one tab stop: it takes the keyboard focus, so the
/// [`celestina_ui::UiEvent::Key`]s and the Activate of a focused list are
/// keyed `key` and the cursor, not a focused row, says which row they are
/// for. Rows that scroll out of the built range take no focus with them. The
/// rows need not be focusable; a click on one is the product's to turn into
/// [`ListState::set_cursor`] and `AppCx::focus(key)`. The focus ring goes
/// around the cursor row, not the list, and only while that row is built;
/// a list with no cursor rings itself.
pub fn list(
    key: Key,
    state: &ListState,
    rows: Rows<'_>,
    viewport_height: f32,
    mut build_row: impl FnMut(usize) -> View,
) -> View {
    let range = rows.built(state.scroll.offset(), viewport_height);
    let cursor = state.cursor();
    let mut ring = cursor.map(|_| derived(key, NO_ROW_PART));
    let mut body = view::col(derived(key, BODY_PART));
    let above = rows.top(range.start);
    if above > 0.0 {
        body = body.child(view::col(derived(key, ABOVE_PART)).height(above).still());
    }
    for i in range.clone() {
        // At once: rows entering or leaving a scroll would fade from or
        // to where they were drawn, leaving a blank or ghost list.
        let row = build_row(i);
        if cursor == Some(i) {
            ring = Some(row.key);
        }
        body = body.child(row.at_once());
    }
    let below = rows.total() - rows.top(range.end);
    if below > 0.0 {
        body = body.child(view::col(derived(key, BELOW_PART)).height(below).still());
    }
    let area = scroll_area(key, &state.scroll, viewport_height, body).focusable();
    match ring {
        Some(row) => area.ring_on(row),
        None => area,
    }
}
