//! The lines of a multi-line editor: cosmic-text lines holding the whole
//! text, each shaped and laid out on its own when it comes on screen.
//!
//! Editing (insert, delete) needs no font system; a line's layout is dropped
//! when its text changes and rebuilt by [`TextLines::layout`]. Geometry
//! answers (caret, hit, spans) read the cached layout only.
#![forbid(unsafe_code)]

use std::ops::Range;

use cosmic_text::{
    Attrs, AttrsList, BufferLine, Ellipsize, Family, Hinting, LayoutLine, LineEnding, Shaping, Wrap,
};

use crate::{atlas::size_px, text::TextSystem};

/// Lines longer than this (in chars) are laid out on one row: wrapping and
/// colouring them costs more than reading them gains (Kate's rule).
pub const GIANT_LINE: usize = 10_000;

/// Columns a tab advances to.
const TAB_WIDTH: u16 = 4;

/// Shape-run cache entries unused for this many frames are dropped.
#[cfg(feature = "run-cache")]
const RUN_CACHE_AGE: u64 = 2;

/// How lines are laid out, in device px.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Setup {
    font_px: f32,
    line_px: f32,
    wrap_px: Option<f32>,
    dpr: f32,
}

/// The text of an editor as lines (no terminators), at least one.
pub struct TextLines {
    lines: Vec<BufferLine>,
    setup: Setup,
    /// Lines laid out since creation: what a keystroke costs, counted.
    laid_out: u64,
}

impl std::fmt::Debug for TextLines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TextLines")
            .field("lines", &self.lines.len())
            .field("setup", &self.setup)
            .finish_non_exhaustive()
    }
}

impl Default for TextLines {
    fn default() -> TextLines {
        TextLines::new()
    }
}

fn new_line(text: &str) -> BufferLine {
    BufferLine::new(
        text,
        LineEnding::None,
        AttrsList::new(&Attrs::new().family(Family::Monospace)),
        Shaping::Advanced,
    )
}

fn is_giant(text: &str) -> bool {
    text.len() > GIANT_LINE && text.chars().nth(GIANT_LINE).is_some()
}

impl TextLines {
    /// One empty line, laid out at 14 px until [`TextLines::configure`].
    pub fn new() -> TextLines {
        TextLines {
            lines: vec![new_line("")],
            setup: Setup {
                font_px: 14.0,
                line_px: 21.0,
                wrap_px: None,
                dpr: 1.0,
            },
            laid_out: 0,
        }
    }

    /// Replaces the text; `\n` separates lines.
    pub fn set_text(&mut self, text: &str) {
        self.lines = text.split('\n').map(new_line).collect();
    }

    pub fn len(&self) -> usize {
        self.lines.len()
    }

    /// Never: there is always a line, empty or not.
    pub fn is_empty(&self) -> bool {
        false
    }

    /// Line `i`'s text; empty past the end.
    pub fn line(&self, i: usize) -> &str {
        self.lines.get(i).map_or("", BufferLine::text)
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.lines.iter().map(BufferLine::text)
    }

    /// `at` clamped to the text and moved down to a char boundary.
    pub fn clamp(&self, at: (usize, usize)) -> (usize, usize) {
        let line = at.0.min(self.lines.len() - 1);
        let text = self.line(line);
        let mut col = at.1.min(text.len());
        while !text.is_char_boundary(col) {
            col -= 1;
        }
        (line, col)
    }

    /// The position after the last char.
    pub fn end(&self) -> (usize, usize) {
        let last = self.lines.len() - 1;
        (last, self.line(last).len())
    }

    /// Inserts `text` (lines split on `\n`) at `at` (clamped); returns
    /// where it ends.
    pub fn insert(&mut self, at: (usize, usize), text: &str) -> (usize, usize) {
        let (line, col) = self.clamp(at);
        let Some(target) = self.lines.get_mut(line) else {
            return (line, col);
        };
        let current = target.text();
        let (head, tail) = current.split_at(col);
        let (head, tail) = (head.to_owned(), tail.to_owned());
        let mut parts = text.split('\n');
        let first = parts.next().unwrap_or("");
        let rest: Vec<&str> = parts.collect();
        let Some(last) = rest.last() else {
            target.set_text(format!("{head}{first}{tail}"), LineEnding::None, plain());
            return (line, col + first.len());
        };
        let end = (line + rest.len(), last.len());
        target.set_text(format!("{head}{first}"), LineEnding::None, plain());
        let mut new: Vec<BufferLine> = rest[..rest.len() - 1].iter().map(|s| new_line(s)).collect();
        new.push(new_line(&format!("{last}{tail}")));
        self.lines.splice(line + 1..line + 1, new);
        end
    }

    /// Deletes `from..to` (clamped, ordered); returns the text removed,
    /// lines joined with `\n`.
    pub fn delete(&mut self, from: (usize, usize), to: (usize, usize)) -> String {
        let (a, b) = (self.clamp(from), self.clamp(to));
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        if a == b {
            return String::new();
        }
        let removed = self.slice(a, b);
        let head = self.line(a.0)[..a.1].to_owned();
        let tail = self.line(b.0)[b.1..].to_owned();
        if let Some(first) = self.lines.get_mut(a.0) {
            first.set_text(format!("{head}{tail}"), LineEnding::None, plain());
        }
        self.lines.drain(a.0 + 1..=b.0);
        removed
    }

    /// The text of `from..to` (clamped, ordered), lines joined with `\n`.
    pub fn slice(&self, from: (usize, usize), to: (usize, usize)) -> String {
        let (a, b) = (self.clamp(from), self.clamp(to));
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        if a.0 == b.0 {
            return self.line(a.0)[a.1..b.1].to_owned();
        }
        let mut out = self.line(a.0)[a.1..].to_owned();
        for i in a.0 + 1..b.0 {
            out.push('\n');
            out.push_str(self.line(i));
        }
        out.push('\n');
        out.push_str(&self.line(b.0)[..b.1]);
        out
    }

    /// Sets the size (logical px), the line height (a multiple of it), the
    /// wrap width (logical px, `None` for no wrap) and the device ratio;
    /// layouts are dropped only when one of them changed.
    pub fn configure(&mut self, size: f32, line_height: f32, wrap: Option<f32>, dpr: f32) {
        let dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr
        } else {
            1.0
        };
        let font_px = size_px(size, dpr) as f32;
        let setup = Setup {
            font_px,
            line_px: (font_px * line_height).round().max(1.0),
            wrap_px: wrap.filter(|w| w.is_finite()).map(|w| (w * dpr).max(1.0)),
            dpr,
        };
        if setup != self.setup {
            self.setup = setup;
            for line in &mut self.lines {
                line.reset_layout();
            }
        }
    }

    /// The height of one row, in logical px.
    pub fn row_height(&self) -> f32 {
        self.setup.line_px / self.setup.dpr
    }

    /// Lays out line `i` when it is not yet; returns its rows (at least 1).
    pub fn layout(&mut self, text: &mut TextSystem, i: usize) -> usize {
        let setup = self.setup;
        let Some(line) = self.lines.get_mut(i) else {
            return 1;
        };
        if line.layout_opt().is_none() {
            self.laid_out += 1;
        }
        let wrap = if setup.wrap_px.is_some() && !is_giant(line.text()) {
            Wrap::WordOrGlyph
        } else {
            Wrap::None
        };
        let width = if wrap == Wrap::None {
            None
        } else {
            setup.wrap_px
        };
        line.layout(
            text.fonts(),
            setup.font_px,
            width,
            wrap,
            Ellipsize::None,
            None,
            TAB_WIDTH,
            Hinting::default(),
        )
        .len()
        .max(1)
    }

    /// Drops what the shape-run cache has not used for a few frames; call
    /// once a frame.
    pub fn trim(text: &mut TextSystem) {
        #[cfg(feature = "run-cache")]
        text.fonts().shape_run_cache.trim(RUN_CACHE_AGE);
        #[cfg(not(feature = "run-cache"))]
        let _ = text;
    }

    /// How many line layouts were built so far.
    pub fn laid_out(&self) -> u64 {
        self.laid_out
    }

    fn rows_of(&self, i: usize) -> Option<&[LayoutLine]> {
        self.lines
            .get(i)?
            .layout_opt()
            .map(Vec::as_slice)
            .filter(|rows| !rows.is_empty())
    }

    /// Line `i`'s rows from its cached layout (1 when it has none).
    pub fn rows(&self, i: usize) -> usize {
        self.rows_of(i).map_or(1, <[LayoutLine]>::len)
    }

    /// The widest row of line `i`, in logical px (0 without a layout).
    pub fn width(&self, i: usize) -> f32 {
        self.rows_of(i).map_or(0.0, |rows| {
            rows.iter().map(|r| r.w).fold(0.0, f32::max) / self.setup.dpr
        })
    }

    /// The caret before byte `col` of line `i`: x in logical px from the
    /// line's left edge and the row; `None` without a layout.
    pub fn caret(&self, i: usize, col: usize) -> Option<(f32, usize)> {
        let rows = self.rows_of(i)?;
        let dpr = self.setup.dpr;
        for (row, layout) in rows.iter().enumerate() {
            for g in &layout.glyphs {
                if g.end > col {
                    let x = if g.start >= col { g.x } else { g.x + g.w };
                    return Some((x / dpr, row));
                }
            }
        }
        let last = rows.len() - 1;
        let x = rows[last].glyphs.last().map_or(0.0, |g| g.x + g.w);
        Some((x / dpr, last))
    }

    /// The byte of line `i` nearest to `x` logical px on `row`; `None`
    /// without a layout.
    pub fn hit(&self, i: usize, row: usize, x: f32) -> Option<usize> {
        let rows = self.rows_of(i)?;
        let layout = rows.get(row.min(rows.len() - 1))?;
        let x = x * self.setup.dpr;
        let last_row = row + 1 >= rows.len();
        for g in &layout.glyphs {
            if x < g.x + g.w / 2.0 {
                return Some(g.start);
            }
        }
        Some(match layout.glyphs.last() {
            Some(g) if last_row => self.line(i).len().max(g.end),
            Some(g) => g.start,
            None => 0,
        })
    }

    /// The pieces of bytes `range` of line `i`, per row: (row, x0, x1) in
    /// logical px; empty without a layout.
    pub fn spans(&self, i: usize, range: Range<usize>) -> Vec<(usize, f32, f32)> {
        let Some(rows) = self.rows_of(i) else {
            return Vec::new();
        };
        let dpr = self.setup.dpr;
        let mut out = Vec::new();
        for (row, layout) in rows.iter().enumerate() {
            let mut span: Option<(f32, f32)> = None;
            for g in layout
                .glyphs
                .iter()
                .filter(|g| g.start < range.end && g.end > range.start)
            {
                span = Some(span.map_or((g.x, g.x + g.w), |(a, b)| (a.min(g.x), b.max(g.x + g.w))));
            }
            if let Some((a, b)) = span {
                out.push((row, a / dpr, b / dpr));
            }
        }
        out
    }

    /// Line `i`'s glyphs with their byte, in device px from the line's top
    /// left corner (y is the baseline), for the painter; only those whose x
    /// lies in `xs` (device px).
    pub(crate) fn glyphs(
        &self,
        i: usize,
        xs: (f32, f32),
    ) -> impl Iterator<Item = (usize, crate::text::RunGlyph)> + '_ {
        let line_px = self.setup.line_px;
        self.rows_of(i)
            .into_iter()
            .flatten()
            .enumerate()
            .flat_map(move |(row, layout)| {
                let ink = layout.max_ascent + layout.max_descent;
                let baseline =
                    row as f32 * line_px + ((line_px - ink) / 2.0).round() + layout.max_ascent;
                layout
                    .glyphs
                    .iter()
                    .filter(move |g| g.x + g.w >= xs.0 && g.x <= xs.1)
                    .map(move |g| {
                        let p = g.physical((0.0, baseline), 1.0);
                        (
                            g.start,
                            crate::text::RunGlyph {
                                cache_key: p.cache_key,
                                x: p.x,
                                y: p.y,
                            },
                        )
                    })
            })
    }

    pub(crate) fn dpr(&self) -> f32 {
        self.setup.dpr
    }
}

fn plain() -> AttrsList {
    AttrsList::new(&Attrs::new().family(Family::Monospace))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> TextLines {
        let mut l = TextLines::new();
        l.set_text(text);
        l
    }

    #[test]
    fn insert_splits_and_returns_the_end() {
        let mut l = lines("hello world");
        assert_eq!(l.insert((0, 5), "a\nbc\nd"), (2, 1));
        assert_eq!(l.iter().collect::<Vec<_>>(), ["helloa", "bc", "d world"]);
        assert_eq!(l.insert((1, 1), "X"), (1, 2));
        assert_eq!(l.line(1), "bXc");
    }

    #[test]
    fn delete_joins_and_returns_the_text() {
        let mut l = lines("ab\ncd\nef");
        assert_eq!(l.delete((2, 1), (0, 1)), "b\ncd\ne");
        assert_eq!(l.iter().collect::<Vec<_>>(), ["af"]);
    }

    #[test]
    fn clamp_moves_into_a_char() {
        let l = lines("a\u{f1}b");
        assert_eq!(l.clamp((0, 2)), (0, 1));
        assert_eq!(l.clamp((5, 9)), (0, 4));
    }

    #[test]
    fn giant_lines_are_counted_in_chars() {
        assert!(!is_giant(&"\u{f1}".repeat(GIANT_LINE)));
        assert!(is_giant(&"a".repeat(GIANT_LINE + 1)));
    }
}
