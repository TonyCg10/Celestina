//! Painting the editor node: current line, marks, selection, coloured text,
//! the composition's underline, the caret, the gutter and a scroll thumb.
#![forbid(unsafe_code)]

use celestina_paint::{Painter, Rect, Role};

use crate::{
    editor::{number_style, MarkKind, TextEditor, GUTTER_GAP},
    tree::Slot,
    view::ViewKind,
};

const CARET_WIDTH: f32 = 2.0;
const UNDERLINE_WIDTH: f32 = 1.0;
/// How far past the window's edge glyphs are still drawn, logical px.
const GLYPH_MARGIN: f32 = 48.0;
const THUMB_WIDTH: f32 = 4.0;
const THUMB_MIN: f32 = 24.0;
const THUMB_ALPHA: f32 = 0.4;

/// Whether byte `byte` of line `line` lies in `sel`.
fn selected(sel: Option<((usize, usize), (usize, usize))>, line: usize, byte: usize) -> bool {
    sel.is_some_and(|(a, b)| (line, byte) >= a && (line, byte) < b)
}

/// The top of `row` of `line` on screen, node-local.
fn row_top(ed: &TextEditor, line: usize, row: usize) -> Option<f32> {
    ed.visible_rows()
        .iter()
        .find(|r| r.line == line && r.row == row)
        .map(|r| r.y)
}

/// The editor of `slot` inside `rect`; `caret` while focused and in the
/// shown half of a blink.
pub(crate) fn paint_editor(slot: &Slot, painter: &mut Painter, rect: Rect, caret: bool, dpr: f32) {
    let (ViewKind::Editor { style, .. }, Some(ed)) = (&slot.kind, slot.editor.as_deref()) else {
        return;
    };
    let theme = painter.theme().clone();
    let lines = ed.lines();
    let row_h = lines.row_height();
    let gutter = ed.gutter_width();
    let text_x = rect.x + gutter - ed.scroll_x();
    let sel = ed.selection();
    let cursor = ed.cursor();
    let fill = |painter: &mut Painter, x: f32, y: f32, w: f32, h: f32, role: Role| {
        painter.fill_rounded(Rect { x, y, w, h }, 0.0, theme.color(role));
    };
    painter.push_clip(rect, 0.0);
    for r in ed.visible_rows().iter().filter(|r| r.line == cursor.0) {
        fill(
            painter,
            rect.x,
            rect.y + r.y,
            rect.w,
            row_h,
            Role::SurfaceHover,
        );
    }
    let text_rect = Rect {
        x: rect.x + gutter,
        w: (rect.w - gutter).max(0.0),
        ..rect
    };
    painter.push_clip(text_rect, 0.0);
    for mark in ed.marks() {
        let role = match mark.kind {
            MarkKind::CurrentMatch => Role::Accent,
            MarkKind::Match | MarkKind::Bracket => Role::AccentSoft,
        };
        for (row, a, b) in lines.spans(mark.line, mark.range.clone()) {
            if let Some(y) = row_top(ed, mark.line, row) {
                fill(painter, text_x + a, rect.y + y, b - a, row_h, role);
            }
        }
    }
    let visible = ed.visible_lines();
    if let Some((a, b)) = sel {
        let newline_w = row_h * 0.4;
        for line in visible.clone().filter(|l| (a.0..=b.0).contains(l)) {
            let start = if line == a.0 { a.1 } else { 0 };
            let end = if line == b.0 {
                b.1
            } else {
                ed.line(line).len()
            };
            for (row, x0, x1) in lines.spans(line, start..end) {
                if let Some(y) = row_top(ed, line, row) {
                    fill(
                        painter,
                        text_x + x0,
                        rect.y + y,
                        x1 - x0,
                        row_h,
                        Role::Accent,
                    );
                }
            }
            if line < b.0 {
                let len = ed.line(line).len();
                if let Some((x, row)) = lines.caret(line, len) {
                    if let Some(y) = row_top(ed, line, row) {
                        fill(
                            painter,
                            text_x + x,
                            rect.y + y,
                            newline_w,
                            row_h,
                            Role::Accent,
                        );
                    }
                }
            }
        }
    }
    let current = ed
        .marks()
        .iter()
        .find(|m| m.kind == MarkKind::CurrentMatch)
        .cloned();
    let xs = (
        ed.scroll_x() - GLYPH_MARGIN,
        ed.scroll_x() + rect.w + GLYPH_MARGIN,
    );
    for line in visible {
        let Some(first) = ed.visible_rows().iter().find(|r| r.line == line) else {
            continue;
        };
        let y0 = rect.y + first.y - first.row as f32 * row_h;
        painter.text_line(lines, line, (text_x, y0), xs, &mut |byte| {
            let on_accent = selected(sel, line, byte)
                || current
                    .as_ref()
                    .is_some_and(|m| m.line == line && m.range.contains(&byte));
            let role = if on_accent {
                Role::AccentInk
            } else {
                ed.colour_at(line, byte).unwrap_or(Role::TextHi)
            };
            theme.color(role)
        });
    }
    if let Some((line, range)) = ed.preedit_range() {
        for (row, a, b) in lines.spans(line, range) {
            if let Some(y) = row_top(ed, line, row) {
                let y = rect.y + y + row_h - UNDERLINE_WIDTH;
                fill(painter, text_x + a, y, b - a, UNDERLINE_WIDTH, Role::TextHi);
            }
        }
    }
    if caret {
        if let Some((x, row)) = lines.caret(cursor.0, cursor.1) {
            if let Some(y) = row_top(ed, cursor.0, row) {
                let x = text_x + x - CARET_WIDTH / 2.0;
                fill(painter, x, rect.y + y, CARET_WIDTH, row_h, Role::TextHi);
            }
        }
    }
    painter.pop_clip();
    if style.gutter {
        for r in ed.visible_rows().iter().filter(|r| r.row == 0) {
            let role = if r.line == cursor.0 {
                Role::TextHi
            } else {
                Role::TextFaint
            };
            let number = (r.line + 1).to_string();
            let run = painter
                .text()
                .layout(&number, &number_style(style.font_px, role), None, dpr);
            let (w, h) = run.size();
            let x = rect.x + gutter - GUTTER_GAP - w;
            let y = rect.y + r.y + (row_h - h) / 2.0;
            painter.glyphs(&run, x, y, theme.color(role));
        }
    }
    let count = ed.line_count() as f32;
    let shown = ed.visible_lines();
    let span = (shown.end - shown.start) as f32;
    if span < count && count > 0.0 {
        let h = (rect.h * span / count).max(THUMB_MIN).min(rect.h);
        let y = rect.y + (rect.h - h) * (shown.start as f32 / (count - span).max(1.0)).min(1.0);
        let thumb = Rect {
            x: rect.x + rect.w - THUMB_WIDTH - 2.0,
            y,
            w: THUMB_WIDTH,
            h,
        };
        let color = theme.color(Role::TextFaint).with_alpha(THUMB_ALPHA);
        painter.fill_rounded(thumb, THUMB_WIDTH / 2.0, color);
    }
    painter.pop_clip();
}
