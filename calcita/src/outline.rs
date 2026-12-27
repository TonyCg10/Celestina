//! The outline card: the document's bookmarks on the base list, indented by
//! level, the row of the current page marked; a click or Enter goes there.

use calcita_render::OutlineItem;
use celestina_app::controls::RowState;
use celestina_app::{
    controls::{card, row},
    list::{list, ListOutcome, ListState, Rows},
    TickCx, ViewCx,
};
use celestina_app_kit::selection::mark;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, Key, KeyMods, ListKey, View};

use crate::{
    canvas, copy,
    doc::{DocEffect, DocState},
    worker::Job,
};

/// The outline card's width. Token candidate.
pub const OUTLINE_CARD: f32 = 260.0;
/// Each level of nesting indents its row this much. Token candidate.
pub const INDENT: f32 = 16.0;

/// The outline of one document window.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    pub open: bool,
    /// `None` until the worker read them.
    pub items: Option<Vec<OutlineItem>>,
    list: ListState,
    /// The marked row the list last scrolled to.
    shown_row: Option<usize>,
}

impl Outline {
    /// Open, and its items not read yet.
    pub fn waiting(&self) -> bool {
        self.open && self.items.is_none()
    }

    pub fn list_state(&self) -> &ListState {
        &self.list
    }
}

pub fn card_key() -> Key {
    Key::named("calcita-outline")
}

pub fn list_key() -> Key {
    Key::named("calcita-outline-list")
}

pub fn row_key(index: usize) -> Key {
    Key::indexed("calcita-outline-row", index as u64)
}

/// The wash's leading bar on the current page's row.
pub fn current_mark_key() -> Key {
    Key::named("calcita-outline-current")
}

pub fn empty_key() -> Key {
    Key::named("calcita-outline-empty")
}

/// F9 and the bar's button: opens the card (its items asked of the worker
/// the first time) with the focus on its list, or closes it.
pub fn toggle(doc: &mut DocState) -> bool {
    if doc.outline.open {
        return close(doc);
    }
    doc.outline.open = true;
    doc.outline.shown_row = None;
    if doc.outline.items.is_none() {
        doc.ask(Job::Outline);
    }
    let row = current_row(doc);
    doc.outline.list.set_cursor(row);
    doc.effect(DocEffect::Focus(list_key()));
    true
}

pub fn close(doc: &mut DocState) -> bool {
    if !doc.outline.open {
        return false;
    }
    doc.outline.open = false;
    doc.effect(DocEffect::Focus(canvas::canvas_key()));
    true
}

/// The worker's items.
pub fn take(doc: &mut DocState, items: Vec<OutlineItem>) {
    doc.outline.items = Some(items);
    let row = current_row(doc);
    doc.outline.list.set_cursor(row);
}

/// The row of the current page: the last bookmark at or before it.
pub fn current_row(doc: &DocState) -> Option<usize> {
    let items = doc.outline.items.as_ref()?;
    items
        .iter()
        .rposition(|item| item.page.is_some_and(|page| page <= doc.page))
}

/// Goes to row `index`'s page; whether it has one.
pub fn go(doc: &mut DocState, index: usize) -> bool {
    let page = doc
        .outline
        .items
        .as_ref()
        .and_then(|items| items.get(index))
        .and_then(|item| item.page);
    let Some(page) = page else {
        return false;
    };
    doc.outline.list.set_cursor(Some(index));
    doc.go_to(page);
    true
}

/// Enter on the list: the cursor's row.
pub fn activate(doc: &mut DocState) -> bool {
    match doc.outline.list.cursor() {
        Some(index) => go(doc, index),
        None => false,
    }
}

fn count(doc: &DocState) -> usize {
    doc.outline.items.as_ref().map_or(0, Vec::len)
}

fn viewport(doc: &DocState) -> f32 {
    let metrics = doc.metrics.get();
    (doc.viewport().1 - 2.0 * metrics.spacing.sm - 2.0 * metrics.plate_padding).max(0.0)
}

/// A list key on the focused list: the cursor moves.
pub fn key(doc: &mut DocState, key: ListKey, mods: KeyMods) -> bool {
    let rows = Rows::Uniform {
        count: count(doc),
        height: doc.metrics.get().window_row,
    };
    let height = viewport(doc);
    doc.outline.list.key(key, mods, rows, height) == ListOutcome::Moved
}

pub fn wheel(doc: &mut DocState, dy: f32) -> bool {
    doc.outline.list.scroll_mut().wheel(dy)
}

/// Per frame: the list's scroll, and the marked row brought into view when
/// the page moves it.
pub fn follow(doc: &mut DocState, cx: &mut TickCx<'_>) {
    if !doc.outline.open {
        return;
    }
    doc.outline.list.scroll_mut().follow(list_key(), cx);
    let row = current_row(doc);
    if row != doc.outline.shown_row {
        doc.outline.shown_row = row;
        if let Some(row) = row {
            let height = doc.metrics.get().window_row;
            let top = row as f32 * height;
            doc.outline
                .list
                .scroll_mut()
                .scroll_to_show(top, top + height);
        }
        cx.redraw();
    }
}

fn title_style(size: f32, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight: Weight::Regular,
        tabular: false,
        role,
    }
}

/// The card on the left of the pages: the list, or the empty text.
pub fn card_view(doc: &DocState, cx: &ViewCx<'_>) -> View {
    let height = viewport(doc);
    let metrics = cx.theme.metrics;
    let row_height = metrics.window_row;
    let body = cx.theme.type_scale.body;
    let current = current_row(doc);
    let items = doc.outline.items.as_deref().unwrap_or_default();
    let content = if items.is_empty() {
        let text = if doc.outline.items.is_some() {
            copy::OUTLINE_EMPTY
        } else {
            ""
        };
        view::text(empty_key(), text, title_style(body, Role::TextLo))
    } else {
        let rows = Rows::Uniform {
            count: items.len(),
            height: row_height,
        };
        list(list_key(), &doc.outline.list, rows, height, |i| {
            let item = &items[i];
            let indent = view::col(Key::indexed("calcita-outline-indent", i as u64))
                .width(f32::from(item.depth) * INDENT);
            let title = view::text(
                Key::indexed("calcita-outline-title", i as u64),
                &item.title,
                title_style(
                    body,
                    if item.page.is_some() {
                        Role::TextHi
                    } else {
                        Role::TextLo
                    },
                ),
            )
            .elide()
            .min_width(0.0)
            .grow();
            let mut line = row(
                row_key(i),
                vec![indent, title],
                if item.page.is_some() {
                    RowState::Control
                } else {
                    RowState::Disabled
                },
                cx,
            )
            .height(row_height);
            if current == Some(i) {
                let mut mark = mark(current_mark_key(), metrics.radius.md)
                    .absolute(0.0, 0.0)
                    .height(row_height);
                mark.style.size.width = taffy::Dimension::percent(1.0);
                line.style.position = taffy::Position::Relative;
                line = line.fill(Role::SelectedWash).child(mark);
            }
            line
        })
    };
    canvas::opaque(card(card_key(), vec![content], cx))
        .width(OUTLINE_CARD)
        .height(height + 2.0 * metrics.plate_padding)
        .absolute(metrics.spacing.lg, metrics.spacing.sm)
}
