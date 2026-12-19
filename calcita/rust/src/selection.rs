//! Text selection on the pages: a left drag selects in reading order across
//! pages, a double click a word, a triple a line; the text Ctrl+C copies.

use std::{collections::HashSet, ops::Range};

use calcita_core::annot::{Point, Rect};
use celestina_ui::PointerEvent;

use crate::doc::{DocEffect, DocState};

/// The selection of one document window: two ends of a drag, or the word or
/// line a double or triple click picked.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    anchor: Option<(usize, Point)>,
    head: Option<(usize, Point)>,
    picked: Option<(usize, Range<usize>)>,
}

/// Starts a selection at the press (a plain click clears the old one), or
/// picks the word (two clicks) or the line (three). Whether it changed.
pub fn press(doc: &mut DocState, ev: &PointerEvent) -> bool {
    let before = doc.selection.clone();
    doc.selection = Selection::default();
    if let Some((page, at)) = doc.page_point(ev.pos) {
        let picked = doc.text_of(page).and_then(|text| match ev.clicks {
            2 => text.word_at(at),
            3.. => text.line_at(at),
            _ => None,
        });
        doc.selection = match picked {
            Some(range) => Selection {
                picked: Some((page, range)),
                ..Selection::default()
            },
            None => Selection {
                anchor: Some((page, at)),
                head: Some((page, at)),
                picked: None,
            },
        };
    }
    doc.selection != before
}

/// Moves the selection's free end to view px `pos`; past the top or the
/// bottom of the view the pages scroll by the overshoot.
pub fn drag(doc: &mut DocState, pos: (f32, f32)) -> bool {
    if doc.selection.anchor.is_none() {
        return false;
    }
    let (_, vh) = doc.viewport();
    let over = if pos.1 < 0.0 {
        pos.1
    } else {
        (pos.1 - vh).max(0.0)
    };
    if over != 0.0 {
        doc.scroll_by(0.0, over, false);
    }
    doc.selection.head = doc.page_point(pos);
    true
}

/// Drops the selection; whether there was one.
pub fn clear(doc: &mut DocState) -> bool {
    let had = !ranges(doc).is_empty();
    doc.selection = Selection::default();
    had
}

/// The selected characters of each page, in page order; pages whose text is
/// not read yet give none.
pub fn ranges(doc: &DocState) -> Vec<(usize, Range<usize>)> {
    let sel = &doc.selection;
    if let Some(picked) = &sel.picked {
        return vec![picked.clone()];
    }
    let (Some(a), Some(b)) = (sel.anchor, sel.head) else {
        return Vec::new();
    };
    let (a, b) = if a.0 <= b.0 { (a, b) } else { (b, a) };
    let mut out = Vec::new();
    for page in a.0..=b.0 {
        let Some(text) = doc.text_of(page) else {
            continue;
        };
        let range = if a.0 == b.0 {
            text.select(a.1, b.1)
        } else if page == a.0 {
            text.select(a.1, a.1).start..text.chars.len()
        } else if page == b.0 {
            0..text.select(b.1, b.1).end
        } else {
            0..text.chars.len()
        };
        if !range.is_empty() {
            out.push((page, range));
        }
    }
    out
}

/// The pages the selection spans, whose text must stay.
pub fn pages(doc: &DocState) -> HashSet<usize> {
    let sel = &doc.selection;
    if let Some((page, _)) = &sel.picked {
        return HashSet::from([*page]);
    }
    match (sel.anchor, sel.head) {
        (Some(a), Some(b)) => (a.0.min(b.0)..=a.0.max(b.0)).collect(),
        _ => HashSet::new(),
    }
}

/// One box per selected line, in each page's displayed points.
pub fn rects(doc: &DocState) -> Vec<(usize, Rect)> {
    ranges(doc)
        .into_iter()
        .filter_map(|(page, range)| Some((page, doc.text_of(page)?.rects(range))))
        .flat_map(|(page, rects)| rects.into_iter().map(move |r| (page, r)))
        .collect()
}

/// The selected text: each page's lines as `PageText::text` joins them,
/// pages joined by `"\n"`; `None` when nothing is selected.
pub fn text(doc: &DocState) -> Option<String> {
    let parts: Vec<String> = ranges(doc)
        .into_iter()
        .filter_map(|(page, range)| Some(doc.text_of(page)?.text(range)))
        .collect();
    let joined = parts.join("\n");
    (!joined.is_empty()).then_some(joined)
}

/// Ctrl+C: the selection goes to the clipboard. Whether there was one.
pub fn copy(doc: &mut DocState) -> bool {
    match text(doc) {
        Some(text) => {
            doc.effect(DocEffect::Copy(text));
            true
        }
        None => false,
    }
}
