//! The multi-line text editor node: a whole document in cosmic-text lines,
//! a cursor and a selection, IME preedit outside the reported changes, a
//! gutter, colours and marks the product sets, and its own scrolling.
//!
//! Edits need no font system, as in the field: keys, paste and IME events
//! edit wherever they arrive, and every change the user makes is queued as
//! an [`EditChange`] for the product (`take_changes`), which keeps the
//! document's real history. Geometry (rows, hits, the caret) comes from the
//! layouts [`TextEditor::prepare`] builds for the visible lines only.
#![forbid(unsafe_code)]

use std::{
    ops::Range,
    time::{Duration, Instant},
};

use celestina_paint::{Rect, Role, TextLines, TextStyle, TextSystem, Weight};
use unicode_segmentation::UnicodeSegmentation;

/// The identity of an editor for the product, as [`crate::FieldId`] is for
/// a field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EditorId(pub u64);

/// How an editor sets its text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditorStyle {
    /// Text size, logical px.
    pub font_px: f32,
    /// Row height as a multiple of the size.
    pub line_height: f32,
    pub wrap: bool,
    /// Line numbers at the left.
    pub gutter: bool,
}

/// A place in the text: line, byte in the line (a char boundary).
pub type Pos = (usize, usize);

/// One change the user made, in the coordinates of the text as it was just
/// before it; applied in order they turn the old text into the new.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EditChange {
    Insert { at: Pos, text: String },
    Delete { from: Pos, to: Pos },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarkKind {
    /// The bracket beside the caret and its partner.
    Bracket,
    /// A search match.
    Match,
    /// The current search match.
    CurrentMatch,
}

/// A range of one line the product wants boxed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mark {
    pub line: usize,
    pub range: Range<usize>,
    pub kind: MarkKind,
}

/// A row on screen: line, row inside the wrapped line, top in logical px
/// from the node's top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisibleRow {
    pub line: usize,
    pub row: usize,
    pub y: f32,
}

/// Room around the line numbers (token candidate: Grafita's gutter pad).
pub const GUTTER_PAD: f32 = 26.0;
/// The gap between a line number and the text (token candidate).
pub(crate) const GUTTER_GAP: f32 = 14.0;
/// The text's left inset without a gutter, and its right inset (token
/// candidate).
// style: allow a fixed inset; Calcita's note sizer mirrors it
const TEXT_INSET: f32 = celestina_tokens::generated::material::layout::INSET;
/// Half a caret blink (1.06 s a cycle).
pub(crate) const BLINK_HALF: Duration = Duration::from_millis(530);
/// A second press this soon and this close counts as a double click.
const MULTI_CLICK: Duration = Duration::from_millis(400);
const MULTI_CLICK_SLOP: f32 = 4.0;

/// One edit of a [`TextEditor`].
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum EditorOp {
    /// Typed or pasted text; replaces the selection.
    Insert(String),
    Backspace,
    Delete,
    DeleteWordBack,
    DeleteWordForward,
    Left {
        select: bool,
        word: bool,
    },
    Right {
        select: bool,
        word: bool,
    },
    Up {
        select: bool,
    },
    Down {
        select: bool,
    },
    Home {
        select: bool,
        doc: bool,
    },
    End {
        select: bool,
        doc: bool,
    },
    PageUp {
        select: bool,
    },
    PageDown {
        select: bool,
    },
    SelectAll,
    Preedit {
        text: String,
        cursor: usize,
    },
    Commit(String),
    /// A left press at node-local (`x`, `y`).
    Press {
        x: f32,
        y: f32,
        now: Instant,
    },
    /// Motion with the press held.
    Drag {
        x: f32,
        y: f32,
    },
    Wheel {
        dx: f32,
        dy: f32,
    },
}

/// The composition shown at the cursor: inserted in the lines, never in the
/// reported changes.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Preedit {
    at: Pos,
    end: Pos,
}

#[derive(Clone, Copy, Debug)]
struct Press {
    at: Instant,
    x: f32,
    y: f32,
    count: u8,
}

/// A multi-line editor.
#[derive(Debug)]
pub struct TextEditor {
    lines: TextLines,
    cursor: Pos,
    anchor: Option<Pos>,
    preedit: Option<Preedit>,
    changes: Vec<EditChange>,
    colours: Vec<Vec<(Range<usize>, Role)>>,
    marks: Vec<Mark>,
    /// First line on screen and how many px of it are scrolled away.
    top: usize,
    top_px: f32,
    reach: f32,
    scroll_x: f32,
    wheel: (f32, f32),
    reveal: bool,
    jump: Option<usize>,
    rows: Vec<VisibleRow>,
    size: (f32, f32),
    gutter_w: f32,
    wrap: bool,
    goal_x: Option<f32>,
    press: Option<Press>,
    /// When the caret last moved: its blink starts there.
    pub(crate) blink_epoch: Instant,
}

impl Default for TextEditor {
    fn default() -> TextEditor {
        TextEditor::new()
    }
}

fn digits(mut n: usize) -> usize {
    let mut d = 1;
    while n >= 10 {
        n /= 10;
        d += 1;
    }
    d
}

fn is_word(segment: &str) -> bool {
    segment
        .chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// `text` with every line break as `\n`.
fn breaks(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// Typed or committed `text` with every line break as `\n` and without
/// other control characters than tab. Text from the document keeps its
/// controls ([`breaks`]), so the editor's bytes stay the document's.
fn clean(text: &str) -> String {
    breaks(text)
        .chars()
        .filter(|&c| c == '\n' || c == '\t' || !c.is_control())
        .collect()
}

fn ordered(a: Pos, b: Pos) -> (Pos, Pos) {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// The gutter's number style at `size`.
pub(crate) fn number_style(size: f32, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight: Weight::Mono,
        tabular: true,
        role,
    }
}

impl TextEditor {
    pub fn new() -> TextEditor {
        TextEditor {
            lines: TextLines::new(),
            cursor: (0, 0),
            anchor: None,
            preedit: None,
            changes: Vec::new(),
            colours: vec![Vec::new()],
            marks: Vec::new(),
            top: 0,
            top_px: 0.0,
            reach: 0.0,
            scroll_x: 0.0,
            wheel: (0.0, 0.0),
            reveal: false,
            jump: None,
            rows: Vec::new(),
            size: (0.0, 0.0),
            gutter_w: TEXT_INSET,
            wrap: true,
            goal_x: None,
            press: None,
            blink_epoch: Instant::now(),
        }
    }

    /// Replaces the text (`\n` between lines): cursor at the start, nothing
    /// selected, no colours, marks or pending changes, scrolled to the top.
    pub fn set_text(&mut self, text: &str) {
        self.lines.set_text(&breaks(text));
        self.colours = vec![Vec::new(); self.lines.len()];
        self.marks.clear();
        self.changes.clear();
        self.preedit = None;
        self.cursor = (0, 0);
        self.anchor = None;
        self.top = 0;
        self.top_px = 0.0;
        self.scroll_x = 0.0;
        self.goal_x = None;
    }

    /// The lines on screen-independent terms, without terminators. While a
    /// composition is shown it is part of its line.
    pub fn text_lines(&self) -> impl Iterator<Item = &str> {
        self.lines.iter()
    }

    pub fn line(&self, i: usize) -> &str {
        self.lines.line(i)
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn cursor(&self) -> Pos {
        self.cursor
    }

    /// Moves the cursor to `at`, clamped to the text and moved to the start
    /// of the char it falls inside; ends the selection.
    pub fn set_cursor(&mut self, at: Pos) {
        self.end_preedit();
        self.cursor = self.lines.clamp(at);
        self.anchor = None;
        self.moved();
    }

    /// Selects `anchor..cursor` (both clamped), the cursor at `cursor`.
    pub fn select(&mut self, anchor: Pos, cursor: Pos) {
        self.end_preedit();
        self.anchor = Some(self.lines.clamp(anchor));
        self.cursor = self.lines.clamp(cursor);
        self.moved();
    }

    /// The selection, its ends in order; `None` when nothing is selected.
    pub fn selection(&self) -> Option<(Pos, Pos)> {
        self.anchor
            .filter(|&a| a != self.cursor)
            .map(|a| ordered(a, self.cursor))
    }

    /// The selected text with `newline` between its lines.
    pub fn selected_text(&self, newline: &str) -> Option<String> {
        let (a, b) = self.selection()?;
        let text = self.lines.slice(a, b);
        Some(if newline == "\n" {
            text
        } else {
            text.replace('\n', newline)
        })
    }

    /// Inserts `text` at the cursor over the selection, as typing does.
    pub fn insert(&mut self, text: &str) -> bool {
        self.edit(EditorOp::Insert(text.to_owned()))
    }

    /// Deletes the selection; `false` when there was none.
    pub fn delete_selection(&mut self) -> bool {
        self.end_preedit();
        let Some((a, b)) = self.selection() else {
            return false;
        };
        self.replace(a, b, "", true);
        true
    }

    /// Replaces `from..to` with `text` without reporting it: the product
    /// mirrors its document's undo and redo. The cursor lands after `text`.
    pub fn apply(&mut self, from: Pos, to: Pos, text: &str) {
        self.end_preedit();
        let end = self.replace(from, to, &breaks(text), false);
        self.cursor = end;
        self.anchor = None;
        self.moved();
    }

    /// The changes since the last call, in order.
    pub fn take_changes(&mut self) -> Vec<EditChange> {
        std::mem::take(&mut self.changes)
    }

    /// Colours line `line`'s byte ranges; the rest of it is plain text.
    pub fn set_colours(&mut self, line: usize, colours: &[(Range<usize>, Role)]) {
        if let Some(slot) = self.colours.get_mut(line) {
            slot.clear();
            slot.extend_from_slice(colours);
        }
    }

    pub fn set_marks(&mut self, marks: Vec<Mark>) {
        self.marks = marks;
    }

    pub fn marks(&self) -> &[Mark] {
        &self.marks
    }

    /// Brings line `line` on screen, a third of the way down.
    pub fn scroll_to(&mut self, line: usize) {
        self.jump = Some(line);
    }

    /// Scrolling asked since the last [`TextEditor::prepare`] (a wheel, a
    /// jump, a caret to reveal): the rows on screen move at the next one.
    pub fn scroll_pending(&self) -> bool {
        self.wheel != (0.0, 0.0) || self.jump.is_some() || self.reveal
    }

    /// The rows on screen after the last [`TextEditor::prepare`].
    pub fn visible_rows(&self) -> &[VisibleRow] {
        &self.rows
    }

    /// The lines with a row on screen.
    pub fn visible_lines(&self) -> Range<usize> {
        match (self.rows.first(), self.rows.last()) {
            (Some(a), Some(b)) => a.line..b.line + 1,
            _ => self.top..self.top,
        }
    }

    pub fn gutter_width(&self) -> f32 {
        self.gutter_w
    }

    /// How many line layouts the editor built: one per line that came on
    /// screen or changed while on it.
    pub fn laid_out(&self) -> u64 {
        self.lines.laid_out()
    }

    /// The composition on its line, when one is shown.
    pub fn preedit_range(&self) -> Option<(usize, Range<usize>)> {
        self.preedit.map(|p| (p.at.0, p.at.1..p.end.1))
    }

    /// The caret's rect, node-local, while its line is on screen.
    pub fn cursor_rect(&self) -> Option<Rect> {
        let (x, row) = self.lines.caret(self.cursor.0, self.cursor.1)?;
        let y = self.row_y(self.cursor.0, row)?;
        Some(Rect {
            x: self.gutter_w + x - self.scroll_x,
            y,
            w: 2.0,
            h: self.lines.row_height(),
        })
    }

    pub(crate) fn lines(&self) -> &TextLines {
        &self.lines
    }

    /// The px of text hidden above and below the rows on screen, for the
    /// scroll edge: past a whole line only that there is more is known.
    pub(crate) fn hidden(&self) -> (f32, f32) {
        let height = self.size.1;
        let above = if self.top == 0 { self.top_px } else { height };
        let row = self.lines.row_height();
        let below = self.rows.last().map_or(0.0, |last| {
            if last.line + 1 < self.lines.len() {
                height
            } else {
                (last.y + row - height).max(0.0)
            }
        });
        (above, below)
    }

    pub(crate) fn scroll_x(&self) -> f32 {
        self.scroll_x
    }

    pub(crate) fn colour_at(&self, line: usize, byte: usize) -> Option<Role> {
        self.colours
            .get(line)?
            .iter()
            .find(|(r, _)| r.contains(&byte))
            .map(|&(_, role)| role)
    }

    fn row_y(&self, line: usize, row: usize) -> Option<f32> {
        self.rows
            .iter()
            .find(|r| r.line == line && r.row == row)
            .map(|r| r.y)
    }

    fn moved(&mut self) {
        self.reveal = true;
        self.blink_epoch = Instant::now();
    }

    /// Removes the composition from the lines, the cursor back where it
    /// started.
    fn end_preedit(&mut self) {
        if let Some(p) = self.preedit.take() {
            self.lines.delete(p.at, p.end);
            self.cursor = p.at;
        }
    }

    /// Replaces `from..to` with `text` (`\n` between lines); reports it when
    /// `record`; returns where `text` ends.
    fn replace(&mut self, from: Pos, to: Pos, text: &str, record: bool) -> Pos {
        let (from, to) = ordered(self.lines.clamp(from), self.lines.clamp(to));
        if from != to {
            self.lines.delete(from, to);
            if record {
                self.changes.push(EditChange::Delete { from, to });
            }
            let removed = to.0 - from.0;
            if removed > 0 {
                let end = (from.0 + 1 + removed).min(self.colours.len());
                self.colours.drain((from.0 + 1).min(end)..end);
            }
        }
        if text.is_empty() {
            return from;
        }
        let end = self.lines.insert(from, text);
        if record {
            self.changes.push(EditChange::Insert {
                at: from,
                text: text.to_owned(),
            });
        }
        let added = end.0 - from.0;
        if added > 0 {
            let at = (from.0 + 1).min(self.colours.len());
            self.colours
                .splice(at..at, std::iter::repeat_n(Vec::new(), added));
        }
        end
    }

    /// Replaces the selection (or nothing) at the cursor with `text`.
    fn type_text(&mut self, text: &str) -> bool {
        let (a, b) = self.selection().unwrap_or((self.cursor, self.cursor));
        if a == b && text.is_empty() {
            return false;
        }
        self.cursor = self.replace(a, b, text, true);
        self.anchor = None;
        self.goal_x = None;
        self.moved();
        true
    }

    fn delete_to(&mut self, to: Pos) -> bool {
        if let Some((a, b)) = self.selection() {
            self.cursor = self.replace(a, b, "", true);
        } else if to != self.cursor {
            self.cursor = self.replace(self.cursor, to, "", true);
        } else {
            return false;
        }
        self.anchor = None;
        self.goal_x = None;
        self.moved();
        true
    }

    fn grapheme_left(&self, (l, c): Pos) -> Pos {
        if c == 0 {
            return if l == 0 {
                (0, 0)
            } else {
                (l - 1, self.line(l - 1).len())
            };
        }
        let prev = self.line(l)[..c]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i);
        (l, prev)
    }

    fn grapheme_right(&self, (l, c): Pos) -> Pos {
        let text = self.line(l);
        if c >= text.len() {
            return if l + 1 < self.lines.len() {
                (l + 1, 0)
            } else {
                (l, text.len())
            };
        }
        let next = text[c..]
            .graphemes(true)
            .next()
            .map_or(text.len(), |g| c + g.len());
        (l, next)
    }

    /// The start of the previous word, or of the line, or the end of the
    /// line above.
    fn word_left(&self, (l, c): Pos) -> Pos {
        if c == 0 {
            return self.grapheme_left((l, c));
        }
        let start = self
            .line(l)
            .split_word_bound_indices()
            .rfind(|&(i, s)| i < c && is_word(s))
            .map_or(0, |(i, _)| i);
        (l, start)
    }

    /// The start of the next word, or the end of the line, or the start of
    /// the line below.
    fn word_right(&self, (l, c): Pos) -> Pos {
        let text = self.line(l);
        if c >= text.len() {
            return self.grapheme_right((l, c));
        }
        let start = text
            .split_word_bound_indices()
            .find(|&(i, s)| i > c && is_word(s))
            .map_or(text.len(), |(i, _)| i);
        (l, start)
    }

    fn move_to(&mut self, to: Pos, select: bool) -> bool {
        if select {
            self.anchor.get_or_insert(self.cursor);
        } else {
            self.anchor = None;
        }
        let changed = to != self.cursor || !select;
        self.cursor = to;
        self.moved();
        changed
    }

    /// The caret's x on its row, from the cached layout.
    fn caret_x(&self) -> Option<(f32, usize)> {
        self.lines.caret(self.cursor.0, self.cursor.1)
    }

    /// One row down (`step` 1) or up (-1), keeping the x the motion began
    /// at.
    fn vertical(&self, from: Pos, x: Option<f32>, down: bool) -> Pos {
        let (l, c) = from;
        let row = self.lines.caret(l, c).map_or(0, |(_, r)| r);
        let target = if down {
            if row + 1 < self.lines.rows(l) {
                Some((l, row + 1))
            } else if l + 1 < self.lines.len() {
                Some((l + 1, 0))
            } else {
                None
            }
        } else if row > 0 {
            Some((l, row - 1))
        } else if l > 0 {
            Some((l - 1, self.lines.rows(l - 1).saturating_sub(1)))
        } else {
            None
        };
        let Some((tl, trow)) = target else {
            return if down { self.lines.end() } else { (0, 0) };
        };
        match x.and_then(|x| self.lines.hit(tl, trow, x)) {
            Some(col) => self.lines.clamp((tl, col)),
            None => self.lines.clamp((tl, c)),
        }
    }

    fn page_rows(&self) -> usize {
        let h = self.lines.row_height();
        if h > 0.0 {
            ((self.size.1 / h) as usize).saturating_sub(1).max(1)
        } else {
            1
        }
    }

    /// The text position at node-local (`x`, `y`).
    fn hit(&self, x: f32, y: f32) -> Pos {
        let h = self.lines.row_height();
        let row = self
            .rows
            .iter()
            .find(|r| y < r.y + h)
            .or(self.rows.last())
            .copied();
        let Some(row) = row else {
            return self.cursor;
        };
        if y >= row.y + h && row.line + 1 >= self.lines.len() {
            return self.lines.end();
        }
        let tx = x - self.gutter_w + self.scroll_x;
        let col = self.lines.hit(row.line, row.row, tx.max(0.0)).unwrap_or(0);
        self.lines.clamp((row.line, col))
    }

    fn word_at(&self, (l, c): Pos) -> (Pos, Pos) {
        let text = self.line(l);
        for (i, s) in text.split_word_bound_indices() {
            if c < i + s.len() || i + s.len() == text.len() {
                return ((l, i), (l, i + s.len()));
            }
        }
        ((l, c), (l, c))
    }

    /// Applies `op`; whether the text, cursor, selection or composition
    /// changed.
    pub(crate) fn edit(&mut self, op: EditorOp) -> bool {
        if !matches!(
            op,
            EditorOp::Preedit { .. } | EditorOp::Wheel { .. } | EditorOp::Drag { .. }
        ) {
            self.end_preedit();
        }
        match op {
            EditorOp::Insert(text) => self.type_text(&clean(&text)),
            EditorOp::Commit(text) => self.type_text(&clean(&text).replace('\n', " ")),
            EditorOp::Backspace => {
                let to = self.grapheme_left(self.cursor);
                self.delete_to(to)
            }
            EditorOp::Delete => {
                let to = self.grapheme_right(self.cursor);
                self.delete_to(to)
            }
            EditorOp::DeleteWordBack => {
                let to = self.word_left(self.cursor);
                self.delete_to(to)
            }
            EditorOp::DeleteWordForward => {
                let to = self.word_right(self.cursor);
                self.delete_to(to)
            }
            EditorOp::Left { select, word } => {
                self.goal_x = None;
                let to = match self.selection() {
                    Some((a, _)) if !select && !word => a,
                    _ if word => self.word_left(self.cursor),
                    _ => self.grapheme_left(self.cursor),
                };
                self.move_to(to, select)
            }
            EditorOp::Right { select, word } => {
                self.goal_x = None;
                let to = match self.selection() {
                    Some((_, b)) if !select && !word => b,
                    _ if word => self.word_right(self.cursor),
                    _ => self.grapheme_right(self.cursor),
                };
                self.move_to(to, select)
            }
            EditorOp::Up { select } | EditorOp::Down { select } => {
                let down = matches!(op, EditorOp::Down { .. });
                let x = self.goal_x.or_else(|| self.caret_x().map(|(x, _)| x));
                self.goal_x = x;
                let to = self.vertical(self.cursor, x, down);
                self.move_to(to, select)
            }
            EditorOp::PageUp { select } | EditorOp::PageDown { select } => {
                let down = matches!(op, EditorOp::PageDown { .. });
                let x = self.goal_x.or_else(|| self.caret_x().map(|(x, _)| x));
                self.goal_x = x;
                let mut to = self.cursor;
                for _ in 0..self.page_rows() {
                    to = self.vertical(to, x, down);
                }
                self.move_to(to, select)
            }
            EditorOp::Home { select, doc } => {
                self.goal_x = None;
                let to = if doc { (0, 0) } else { (self.cursor.0, 0) };
                self.move_to(to, select)
            }
            EditorOp::End { select, doc } => {
                self.goal_x = None;
                let to = if doc {
                    self.lines.end()
                } else {
                    (self.cursor.0, self.line(self.cursor.0).len())
                };
                self.move_to(to, select)
            }
            EditorOp::SelectAll => {
                self.anchor = Some((0, 0));
                self.cursor = self.lines.end();
                self.moved();
                true
            }
            EditorOp::Preedit { text, cursor } => self.set_preedit(&text, cursor),
            EditorOp::Press { x, y, now } => self.press(x, y, now),
            EditorOp::Drag { x, y } => {
                let to = self.hit(x, y);
                self.end_preedit();
                self.anchor.get_or_insert(self.cursor);
                let changed = to != self.cursor;
                self.cursor = to;
                self.moved();
                changed
            }
            EditorOp::Wheel { dx, dy } => {
                self.wheel.0 += dx;
                self.wheel.1 += dy;
                dx != 0.0 || dy != 0.0
            }
        }
    }

    fn set_preedit(&mut self, text: &str, caret: usize) -> bool {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        if self.preedit.is_none() && !text.is_empty() {
            if let Some((a, b)) = self.selection() {
                self.cursor = self.replace(a, b, "", true);
            }
        }
        let had = self.preedit.is_some();
        self.end_preedit();
        self.anchor = None;
        if text.is_empty() {
            return had;
        }
        let at = self.cursor;
        let end = self.lines.insert(at, &text);
        self.preedit = Some(Preedit { at, end });
        let mut caret = caret.min(text.len());
        while !text.is_char_boundary(caret) {
            caret -= 1;
        }
        self.cursor = (at.0, at.1 + caret);
        self.moved();
        true
    }

    fn press(&mut self, x: f32, y: f32, now: Instant) -> bool {
        let count = match self.press {
            Some(p)
                if now.duration_since(p.at) <= MULTI_CLICK
                    && (p.x - x).abs() <= MULTI_CLICK_SLOP
                    && (p.y - y).abs() <= MULTI_CLICK_SLOP =>
            {
                if p.count >= 3 {
                    1
                } else {
                    p.count + 1
                }
            }
            _ => 1,
        };
        self.press = Some(Press {
            at: now,
            x,
            y,
            count,
        });
        let at = self.hit(x, y);
        match count {
            1 => {
                self.cursor = at;
                self.anchor = None;
            }
            2 => {
                let (a, b) = self.word_at(at);
                self.anchor = Some(a);
                self.cursor = b;
            }
            _ => {
                let l = at.0;
                self.anchor = Some((l, 0));
                self.cursor = if l + 1 < self.lines.len() {
                    (l + 1, 0)
                } else {
                    (l, self.line(l).len())
                };
            }
        }
        self.goal_x = None;
        self.moved();
        true
    }

    /// Lays out the lines on screen for a node of `size` (logical px) and
    /// applies the scrolling asked since the last call: wheel, jump, caret
    /// reveal.
    pub fn prepare(
        &mut self,
        text: &mut TextSystem,
        size: (f32, f32),
        style: &EditorStyle,
        dpr: f32,
    ) {
        self.size = size;
        self.wrap = style.wrap;
        self.gutter_w = if style.gutter {
            let digit = text
                .measure(
                    "0",
                    &number_style(style.font_px, Role::TextFaint),
                    None,
                    dpr,
                )
                .0;
            digits(self.lines.len()) as f32 * digit + GUTTER_PAD
        } else {
            TEXT_INSET
        };
        let text_w = (size.0 - self.gutter_w - TEXT_INSET).max(1.0);
        self.lines.configure(
            style.font_px,
            style.line_height,
            style.wrap.then_some(text_w),
            dpr,
        );
        TextLines::trim(text);
        let row_h = self.lines.row_height();
        self.top = self.top.min(self.lines.len() - 1);
        if let Some(line) = self.jump.take() {
            let third = (size.1 / row_h / 3.0) as usize;
            self.top = line.min(self.lines.len() - 1).saturating_sub(third);
            self.top_px = 0.0;
        }
        let (dx, dy) = std::mem::take(&mut self.wheel);
        self.scroll_by(text, dy);
        if !style.wrap {
            self.scroll_x = (self.scroll_x + dx).max(0.0);
        } else {
            self.scroll_x = 0.0;
        }
        if std::mem::take(&mut self.reveal) {
            self.reveal_caret(text, text_w);
        }
        self.rows.clear();
        let mut y = -self.top_px;
        let mut line = self.top;
        while line < self.lines.len() && y < size.1 {
            let n = self.lines.layout(text, line);
            for row in 0..n {
                let ry = y + row as f32 * row_h;
                if ry + row_h > 0.0 && ry < size.1 {
                    self.rows.push(VisibleRow { line, row, y: ry });
                }
            }
            y += n as f32 * row_h;
            line += 1;
        }
    }

    fn scroll_by(&mut self, text: &mut TextSystem, mut dy: f32) {
        let row_h = self.lines.row_height();
        while dy > 0.0 {
            let height = self.lines.layout(text, self.top) as f32 * row_h;
            let left = height - self.top_px;
            if dy < left {
                self.top_px += dy;
                break;
            }
            if self.top + 1 >= self.lines.len() {
                self.top_px = height - row_h;
                break;
            }
            dy -= left;
            self.top += 1;
            self.top_px = 0.0;
        }
        while dy < 0.0 {
            if self.top_px >= -dy {
                self.top_px += dy;
                break;
            }
            if self.top == 0 {
                self.top_px = 0.0;
                break;
            }
            dy += self.top_px;
            self.top -= 1;
            self.top_px = self.lines.layout(text, self.top) as f32 * row_h;
        }
    }

    fn rows_below(&mut self, text: &mut TextSystem, line: usize, row: usize, max: f32) -> f32 {
        let row_h = self.lines.row_height();
        let mut rows = self.lines.layout(text, line).saturating_sub(row + 1);
        let mut next = line + 1;
        while (rows as f32) * row_h < max && next < self.lines.len() {
            rows += self.lines.layout(text, next);
            next += 1;
        }
        (rows as f32 * row_h).min(max)
    }

    /// The person's scroll edge, which the caret stays clear of.
    pub(crate) fn set_reach(&mut self, reach: f32) {
        self.reach = reach;
    }

    fn reveal_caret(&mut self, text: &mut TextSystem, text_w: f32) {
        let row_h = self.lines.row_height();
        let (cl, cc) = self.cursor;
        self.lines.layout(text, cl);
        let (cx, crow) = self.lines.caret(cl, cc).unwrap_or((0.0, 0));
        let caret_top = crow as f32 * row_h;
        // The caret stays clear of the scroll edge, as far as there is text
        // past it on that side.
        let margin = self.reach.min(((self.size.1 - row_h) / 2.0).max(0.0));
        let below = self.rows_below(text, cl, crow, margin);
        if cl < self.top || (cl == self.top && caret_top < self.top_px + margin) {
            self.top = cl;
            self.top_px = caret_top;
            self.scroll_by(text, -margin);
        } else {
            let mut y = -self.top_px;
            let mut line = self.top;
            while line < cl && y <= self.size.1 {
                y += self.lines.layout(text, line) as f32 * row_h;
                line += 1;
            }
            if line < cl {
                // Far below: start from the caret's line and walk up.
                self.top = cl;
                self.top_px = caret_top;
                self.scroll_by(text, -(self.size.1 - row_h - below).max(0.0));
            } else {
                let at = y + caret_top;
                let bottom = at + row_h + below;
                if at < margin {
                    self.top = cl;
                    self.top_px = caret_top;
                    self.scroll_by(text, -margin);
                } else if bottom > self.size.1 {
                    self.scroll_by(text, bottom - self.size.1);
                }
            }
        }
        if !self.wrap {
            let margin = TEXT_INSET * 2.0;
            if cx < self.scroll_x {
                self.scroll_x = (cx - margin).max(0.0);
            } else if cx > self.scroll_x + text_w - 2.0 {
                self.scroll_x = cx - text_w + margin;
            }
        }
    }

    /// Whether the caret shows at `now`: always under reduced motion, else
    /// half of every blink.
    pub(crate) fn caret_on(&self, now: Instant, reduced: bool) -> bool {
        reduced
            || (now.saturating_duration_since(self.blink_epoch).as_millis()
                / BLINK_HALF.as_millis())
            .is_multiple_of(2)
    }

    /// The time from `now` to the caret's next blink.
    pub(crate) fn blink_wait(&self, now: Instant) -> Duration {
        let half = BLINK_HALF.as_millis().max(1);
        let gone = now.saturating_duration_since(self.blink_epoch).as_millis();
        let left = half - gone % half;
        Duration::from_millis(u64::try_from(left).unwrap_or(u64::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn editor(text: &str) -> TextEditor {
        let mut e = TextEditor::new();
        e.set_text(text);
        e
    }

    #[test]
    fn the_caret_stays_clear_of_the_scroll_edge() {
        let style = EditorStyle {
            font_px: 13.0,
            line_height: 1.5,
            wrap: false,
            gutter: false,
        };
        let mut e = editor(&"a\n".repeat(60));
        e.set_reach(28.0);
        let mut text = crate::testing::system();
        e.prepare(&mut text, (300.0, 200.0), &style, 1.0);
        let h = e.lines.row_height();
        let top_of = |e: &TextEditor, line: f32| (line - e.top as f32) * h - e.top_px;
        for (line, edge) in [(30, "bottom"), (12, "top")] {
            e.set_cursor((line, 0));
            e.prepare(&mut text, (300.0, 200.0), &style, 1.0);
            let y = top_of(&e, line as f32);
            assert!((27.5..=200.5 - 28.0 - h).contains(&y), "{edge}: {y}");
        }
        e.set_cursor((0, 0));
        e.prepare(&mut text, (300.0, 200.0), &style, 1.0);
        assert_eq!(top_of(&e, 0.0), 0.0, "the start is a real end");
        e.set_cursor((60, 0));
        e.prepare(&mut text, (300.0, 200.0), &style, 1.0);
        assert_eq!(
            top_of(&e, 60.0),
            200.0 - h,
            "so is the end: no blank past it"
        );
    }

    #[test]
    fn an_insert_and_a_delete_are_reported_in_order() {
        let mut e = editor("ab\ncd");
        e.select((0, 1), (1, 1));
        assert!(e.edit(EditorOp::Insert("X\r\nY".into())));
        assert_eq!(
            e.take_changes(),
            vec![
                EditChange::Delete {
                    from: (0, 1),
                    to: (1, 1)
                },
                EditChange::Insert {
                    at: (0, 1),
                    text: "X\nY".into()
                },
            ]
        );
        assert_eq!(e.text_lines().collect::<Vec<_>>(), ["aX", "Yd"]);
        assert_eq!(e.cursor(), (1, 1));
    }

    #[test]
    fn apply_is_not_reported() {
        let mut e = editor("abc");
        e.apply((0, 1), (0, 2), "\nZ");
        assert!(e.take_changes().is_empty());
        assert_eq!(e.text_lines().collect::<Vec<_>>(), ["a", "Zc"]);
        assert_eq!(e.cursor(), (1, 1));
    }

    #[test]
    fn colours_follow_inserted_and_deleted_lines() {
        let mut e = editor("a\nb\nc");
        e.set_colours(2, &[(0..1, Role::CodeKeyword)]);
        e.set_cursor((0, 1));
        e.edit(EditorOp::Insert("\n\n".into()));
        assert_eq!(e.colour_at(4, 0), Some(Role::CodeKeyword));
        e.select((0, 1), (2, 0));
        e.edit(EditorOp::Backspace);
        assert_eq!(e.colour_at(2, 0), Some(Role::CodeKeyword));
    }

    #[test]
    fn a_wheel_or_a_jump_waits_for_the_next_prepare() {
        let mut e = editor("a\nb\nc");
        e.reveal = false;
        assert!(!e.scroll_pending());
        e.edit(EditorOp::Wheel { dx: 0.0, dy: 40.0 });
        assert!(
            e.scroll_pending(),
            "a wheel moves the rows at the next layout"
        );
        e.wheel = (0.0, 0.0);
        e.scroll_to(2);
        assert!(e.scroll_pending(), "so does a jump");
    }

    #[test]
    fn blink_waits_for_the_next_half() {
        let e = TextEditor::new();
        let now = e.blink_epoch + Duration::from_millis(100);
        assert_eq!(e.blink_wait(now), Duration::from_millis(430));
        assert!(e.caret_on(now, false));
        assert!(!e.caret_on(e.blink_epoch + BLINK_HALF, false));
        assert!(e.caret_on(e.blink_epoch + BLINK_HALF, true));
    }
}
