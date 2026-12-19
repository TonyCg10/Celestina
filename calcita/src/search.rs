//! Search in a document: the hits the worker streams in page order, the walk
//! of Enter, Shift+Enter, F3 and Shift+F3 (`calcita_core::search`), and card S2.

use calcita_core::{
    annot::Rect,
    search::{next_hit, Direction, SearchRequest},
};
use celestina_app::{
    controls::{card, icon_button, text_field, Label},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{spacing, type_scale};
use celestina_ui::{view, FieldId, Key, View};
use taffy::AlignItems;

use crate::{
    canvas, copy,
    doc::{DocEffect, DocState},
};

/// The search card's width. Token candidate.
pub const SEARCH_CARD: f32 = 360.0;

/// The search field's text in the tree.
pub const SEARCH_FIELD: FieldId = FieldId(0xca1c_5ea4);

/// One occurrence: its page and one box per line it covers, in the page's
/// displayed points.
#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub page: usize,
    pub rects: Vec<Rect>,
}

/// The search of one document window.
#[derive(Clone, Debug, Default)]
pub struct Search {
    pub open: bool,
    /// What is searched (trimmed); empty when nothing is.
    pub query: String,
    /// The run whose hits are taken; a new query starts another.
    id: u64,
    pub hits: Vec<Hit>,
    pub current: Option<usize>,
    /// Every page was searched.
    pub done: bool,
}

impl Search {
    /// "N de M", "Sin resultados" once every page gave none, or nothing.
    pub fn tally(&self) -> Option<String> {
        if self.query.is_empty() {
            return None;
        }
        match (self.hits.len(), self.current) {
            (0, _) if self.done => Some(copy::NO_RESULTS.to_owned()),
            (0, _) => None,
            (total, current) => Some(copy::tally(current.map_or(0, |c| c + 1), total)),
        }
    }

    /// The run whose hits are taken (the worker's `Answer::Hits` id).
    pub fn run_id(&self) -> u64 {
        self.id
    }

    /// The query found nothing anywhere.
    pub fn missed(&self) -> bool {
        !self.query.is_empty() && self.done && self.hits.is_empty()
    }
}

pub fn card_key() -> Key {
    Key::named("calcita-search")
}

pub fn field_key() -> Key {
    Key::named("calcita-search-field")
}

pub fn previous_key() -> Key {
    Key::named("calcita-search-previous")
}

pub fn next_key() -> Key {
    Key::named("calcita-search-next")
}

pub fn close_key() -> Key {
    Key::named("calcita-search-close")
}

pub fn tally_key() -> Key {
    Key::named("calcita-search-tally")
}

/// Opens the card (or keeps it open) and gives its field the focus; the
/// pages stay where they are.
pub fn open(doc: &mut DocState) -> bool {
    let was = doc.search.open;
    doc.search.open = true;
    doc.effect(DocEffect::Focus(field_key()));
    !was
}

/// Closes the card: the hits go, the field empties, the pages get the focus.
pub fn close(doc: &mut DocState) -> bool {
    if !doc.search.open {
        return false;
    }
    search_for(doc, "");
    doc.search.open = false;
    doc.effect(DocEffect::SetField(SEARCH_FIELD, String::new()));
    doc.effect(DocEffect::Focus(canvas::canvas_key()));
    true
}

/// Searches for what the field holds now; the same query again keeps its
/// hits. Whether anything changed.
pub fn search_for(doc: &mut DocState, text: &str) -> bool {
    let query = SearchRequest::new(text)
        .map(|r| r.query)
        .unwrap_or_default();
    if query == doc.search.query {
        return false;
    }
    let search = &mut doc.search;
    search.id += 1;
    search.hits.clear();
    search.current = None;
    search.done = query.is_empty();
    search.query = query;
    let run = (!search.query.is_empty()).then(|| (search.id, search.query.clone()));
    doc.ask_search(run);
    true
}

/// After a worker restart: the query is searched again from the first page.
pub fn resume(doc: &mut DocState) {
    if doc.search.query.is_empty() || doc.search.done {
        return;
    }
    let query = std::mem::take(&mut doc.search.query);
    search_for(doc, &query);
}

/// A slice of hits from the worker: the first hit becomes the current one,
/// shown. Whether the window should be drawn again.
pub fn take(doc: &mut DocState, id: u64, hits: Vec<Hit>, done: bool) -> bool {
    if id != doc.search.id {
        return false;
    }
    let first = doc.search.hits.is_empty() && !hits.is_empty();
    doc.search.hits.extend(hits);
    doc.search.done |= done;
    if first {
        doc.search.current = next_hit(None, doc.search.hits.len(), Direction::Forward, true);
        show_current(doc);
    }
    true
}

/// One step through the hits, round the ends.
pub fn step(doc: &mut DocState, direction: Direction) -> bool {
    let next = next_hit(doc.search.current, doc.search.hits.len(), direction, true);
    if next.is_none() {
        return false;
    }
    doc.search.current = next;
    show_current(doc);
    true
}

fn show_current(doc: &mut DocState) {
    let Some(hit) = doc.search.current.and_then(|i| doc.search.hits.get(i)) else {
        return;
    };
    let (page, first) = (hit.page, hit.rects.first().copied());
    if let Some(rect) = first {
        doc.show_rect(page, &rect);
    }
}

/// Card S2: the field, the tally, previous, next and close.
pub fn card_view(doc: &DocState, cx: &ViewCx<'_>) -> View {
    let search = &doc.search;
    let error = search.missed().then_some(copy::NO_RESULTS);
    let field = text_field(
        field_key(),
        SEARCH_FIELD,
        copy::SEARCH_PLACEHOLDER,
        error,
        true,
        cx,
    )
    .grow();
    let tally = match (search.missed(), search.tally()) {
        (false, Some(tally)) => tally,
        _ => String::new(),
    };
    let tally = view::text(
        tally_key(),
        &tally,
        TextStyle {
            size: type_scale::ROW_SECONDARY,
            weight: Weight::Regular,
            tabular: true,
            role: Role::TextLo,
        },
    );
    let any = !search.hits.is_empty();
    let mut line = view::row(Key::named("calcita-search-row"))
        .gap(spacing::XS)
        .child(field)
        .child(tally)
        .child(icon_button(
            previous_key(),
            "chevron-up",
            Label::new(copy::RESULT_PREVIOUS).key(copy::KEY_RESULT_PREVIOUS),
            any,
            cx,
        ))
        .child(icon_button(
            next_key(),
            "chevron-down",
            Label::new(copy::RESULT_NEXT).key(copy::KEY_RESULT_NEXT),
            any,
            cx,
        ))
        .child(icon_button(
            close_key(),
            "x",
            Label::new(copy::CLOSE_SEARCH).key(copy::KEY_CLOSE),
            true,
            cx,
        ));
    line.style.align_items = AlignItems::CENTER;
    let x = (cx.size.0 - SEARCH_CARD - spacing::LG).max(0.0);
    card(card_key(), vec![line], cx)
        .width(SEARCH_CARD)
        .absolute(x, spacing::SM)
}
