//! The pages canvas (one pointer area: papers, tile images at whole px, the
//! reading cross-fade, the hit, selection and link overlays, the text and link
//! cursors, the edit overlays) and `document_view`, the bar and the edit row
//! over it wired to `DocState`.

use calcita_core::{search::Direction, zoom::ZoomMode};
use celestina_app::{
    controls::{segment_key, ButtonMask, CursorShape, PointerSpec},
    Glide, Rect, Shortcut, ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{view, Key, ListKey, PointerPhase, UiEvent, View};

use crate::{
    bar::{self, Control},
    doc::{DocState, Press},
    edit, forms, links, note, outline, paging, search, selection,
    tiles::{self, TileKey},
    tools::{self, EDIT_ROW},
};

/// The selection's wash over the text.
const SELECTION_ALPHA: f32 = 0.35;
/// The current hit's outline. Token candidate.
const CURRENT_HIT_LINE: f32 = 1.5;
/// Hit boxes drawn at most (a short query can match every letter).
const MAX_HIT_RECTS: usize = 2_000;

pub const SHORTCUT_FIND: u16 = 20;
pub const SHORTCUT_NEXT: u16 = 21;
pub const SHORTCUT_PREVIOUS: u16 = 22;
pub const SHORTCUT_PREVIOUS_ENTER: u16 = 23;
pub const SHORTCUT_COPY: u16 = 24;
pub const SHORTCUT_OUTLINE: u16 = 25;
pub const SHORTCUT_EDIT: u16 = 26;
pub const SHORTCUT_UNDO: u16 = 27;
pub const SHORTCUT_REDO: u16 = 28;
pub const SHORTCUT_DELETE: u16 = 29;
pub const SHORTCUT_TAB: u16 = 30;
pub const SHORTCUT_BACKTAB: u16 = 31;
pub const SHORTCUT_SPACE: u16 = 32;
pub const SHORTCUT_GO_TO: u16 = 33;
pub const SHORTCUT_READING: u16 = 34;
pub const SHORTCUT_ZOOM_IN: u16 = 35;
pub const SHORTCUT_ZOOM_OUT: u16 = 36;
pub const SHORTCUT_ACTUAL_SIZE: u16 = 37;
pub const SHORTCUT_FIT_WIDTH: u16 = 38;
pub const SHORTCUT_FIT_PAGE: u16 = 39;
pub const SHORTCUT_SHIFT_SPACE: u16 = 40;
pub const SHORTCUT_HOME: u16 = 41;
pub const SHORTCUT_END: u16 = 42;
pub const SHORTCUT_PAGE_UP: u16 = 43;
pub const SHORTCUT_PAGE_DOWN: u16 = 44;
const KEY_F: u32 = 'f' as u32;
const KEY_E: u32 = 'e' as u32;
const KEY_Z: u32 = 'z' as u32;
const KEY_SHIFT_Z: u32 = 'Z' as u32;
const KEY_DELETE: u32 = 0xffff;
const KEY_C: u32 = 'c' as u32;
const KEY_RETURN: u32 = 0xff0d;
const KEY_TAB: u32 = 0xff09;
const KEY_BACKTAB: u32 = 0xfe20;
const KEY_SPACE: u32 = 0x20;
const KEY_HOME: u32 = 0xff50;
const KEY_END: u32 = 0xff57;
const KEY_PAGE_UP: u32 = 0xff55;
const KEY_PAGE_DOWN: u32 = 0xff56;
const KEY_F3: u32 = 0xffc0;
const KEY_F9: u32 = 0xffc6;
const KEY_G: u32 = 'g' as u32;
const KEY_I: u32 = 'i' as u32;
const KEY_PLUS: u32 = '+' as u32;
const KEY_EQUAL: u32 = '=' as u32;
const KEY_MINUS: u32 = '-' as u32;
const KEY_0: u32 = '0' as u32;
const KEY_1: u32 = '1' as u32;
const KEY_2: u32 = '2' as u32;

/// The document window's keys for search, copy, the outline, editing, the
/// page field, the reading mode and the zoom. `Ctrl++` is `plus` with Shift
/// on a US layout and without it where `+` has a key of its own.
pub fn shortcuts() -> Vec<Shortcut> {
    let key = |id, keysym, ctrl, shift| Shortcut {
        id,
        keysym,
        ctrl,
        shift,
        alt: false,
    };
    vec![
        key(SHORTCUT_FIND, KEY_F, true, false),
        key(SHORTCUT_NEXT, KEY_F3, false, false),
        key(SHORTCUT_PREVIOUS, KEY_F3, false, true),
        key(SHORTCUT_PREVIOUS_ENTER, KEY_RETURN, false, true),
        key(SHORTCUT_COPY, KEY_C, true, false),
        key(SHORTCUT_OUTLINE, KEY_F9, false, false),
        key(SHORTCUT_EDIT, KEY_E, true, false),
        key(SHORTCUT_UNDO, KEY_Z, true, false),
        key(SHORTCUT_REDO, KEY_Z, true, true),
        key(SHORTCUT_REDO, KEY_SHIFT_Z, true, true),
        key(SHORTCUT_DELETE, KEY_DELETE, false, false),
        key(SHORTCUT_TAB, KEY_TAB, false, false),
        key(SHORTCUT_BACKTAB, KEY_TAB, false, true),
        key(SHORTCUT_BACKTAB, KEY_BACKTAB, false, true),
        key(SHORTCUT_SPACE, KEY_SPACE, false, false),
        key(SHORTCUT_SHIFT_SPACE, KEY_SPACE, false, true),
        key(SHORTCUT_HOME, KEY_HOME, false, false),
        key(SHORTCUT_END, KEY_END, false, false),
        key(SHORTCUT_PAGE_UP, KEY_PAGE_UP, false, false),
        key(SHORTCUT_PAGE_DOWN, KEY_PAGE_DOWN, false, false),
        key(SHORTCUT_GO_TO, KEY_G, true, false),
        key(SHORTCUT_READING, KEY_I, true, false),
        key(SHORTCUT_ZOOM_IN, KEY_PLUS, true, false),
        key(SHORTCUT_ZOOM_IN, KEY_PLUS, true, true),
        key(SHORTCUT_ZOOM_IN, KEY_EQUAL, true, false),
        key(SHORTCUT_ZOOM_OUT, KEY_MINUS, true, false),
        key(SHORTCUT_ACTUAL_SIZE, KEY_0, true, false),
        key(SHORTCUT_FIT_WIDTH, KEY_1, true, false),
        key(SHORTCUT_FIT_PAGE, KEY_2, true, false),
    ]
}

/// A shortcut of [`shortcuts`]; `focused` is the node holding the focus.
/// Whether the view changed.
pub fn shortcut(doc: &mut DocState, id: u16, focused: Option<Key>) -> bool {
    match id {
        SHORTCUT_FIND => {
            search::open(doc);
            true
        }
        SHORTCUT_NEXT => search::step(doc, Direction::Forward),
        SHORTCUT_PREVIOUS => search::step(doc, Direction::Backward),
        SHORTCUT_PREVIOUS_ENTER if focused == Some(search::field_key()) => {
            search::step(doc, Direction::Backward)
        }
        SHORTCUT_COPY => {
            selection::copy(doc);
            false
        }
        SHORTCUT_OUTLINE => outline::toggle(doc),
        SHORTCUT_EDIT => edit::toggle(doc),
        SHORTCUT_TAB => forms::step(doc, true),
        SHORTCUT_BACKTAB => forms::step(doc, false),
        SHORTCUT_SPACE => paging::activate(doc),
        SHORTCUT_SHIFT_SPACE => paging::activate_by(doc, Some((KEY_SPACE, true))),
        SHORTCUT_HOME => paging::go(doc, ListKey::Home),
        SHORTCUT_END => paging::go(doc, ListKey::End),
        SHORTCUT_PAGE_UP => paging::go(doc, ListKey::PageUp),
        SHORTCUT_PAGE_DOWN => paging::go(doc, ListKey::PageDown),
        SHORTCUT_GO_TO => paging::start(doc),
        SHORTCUT_READING => {
            let was = doc.dark;
            doc.toggle_dark();
            doc.dark != was
        }
        SHORTCUT_ZOOM_IN => {
            doc.zoom_step(true);
            true
        }
        SHORTCUT_ZOOM_OUT => {
            doc.zoom_step(false);
            true
        }
        SHORTCUT_ACTUAL_SIZE => {
            doc.set_mode(ZoomMode::Free(1.0));
            true
        }
        SHORTCUT_FIT_WIDTH => {
            doc.set_mode(ZoomMode::FitWidth);
            true
        }
        SHORTCUT_FIT_PAGE => {
            doc.set_mode(ZoomMode::FitPage);
            true
        }
        // The card's editor keeps its own undo and delete.
        _ if focused == Some(edit::card_editor_key()) => false,
        SHORTCUT_UNDO => edit::undo(doc),
        SHORTCUT_REDO => edit::redo(doc),
        SHORTCUT_DELETE => edit::delete_selected(doc),
        _ => false,
    }
}

/// Whether the registered shortcut `id` takes its key; when not, the focused
/// control gets it. `doc` is `None` in the empty window and while a password
/// or a failure shows. The keys a control also uses are the pages' only while
/// the pages (or nothing) hold the focus; Tab only while a form can take it;
/// Ctrl+C is left to a focused text control, which copies its selection.
pub fn claims(doc: Option<&DocState>, id: u16, focused: Option<Key>, text_focused: bool) -> bool {
    let on_pages = focused.is_none() || focused == Some(canvas_key());
    match id {
        SHORTCUT_TAB | SHORTCUT_BACKTAB => doc.is_some_and(|d| forms::takes_tab(d, focused)),
        SHORTCUT_SPACE | SHORTCUT_SHIFT_SPACE | SHORTCUT_HOME | SHORTCUT_END | SHORTCUT_PAGE_UP
        | SHORTCUT_PAGE_DOWN => doc.is_some() && !text_focused && on_pages,
        SHORTCUT_COPY | SHORTCUT_UNDO | SHORTCUT_REDO => !text_focused,
        SHORTCUT_PREVIOUS_ENTER => focused == Some(search::field_key()),
        _ => true,
    }
}

pub fn stage_key() -> Key {
    Key::named("calcita-stage")
}

pub fn canvas_key() -> Key {
    Key::named("calcita-canvas")
}

pub fn document_key() -> Key {
    Key::named("calcita-document")
}

pub fn paper_key(page: usize, dark: bool) -> Key {
    Key::indexed(
        if dark {
            "calcita-paper-dark"
        } else {
            "calcita-paper"
        },
        page as u64,
    )
}

pub fn tile_key(tile: TileKey, dark: bool) -> Key {
    Key::indexed(
        if dark {
            "calcita-tile-dark"
        } else {
            "calcita-tile"
        },
        tile.index(),
    )
}

fn stand_in_key(tile: TileKey) -> Key {
    Key::indexed("calcita-tile-before", tile.index())
}

fn placed(node: View, (x, y): (f32, f32), (w, h): (f32, f32)) -> View {
    node.absolute(x.round(), y.round())
        .size(w.round(), h.round())
}

fn paint_rect((x, y, w, h): (f32, f32, f32, f32)) -> Rect {
    Rect { x, y, w, h }
}

/// The cursor's regions in view px: links (pointer) first, then the text
/// lines (text) of the pages in view.
pub fn cursor_regions(doc: &DocState) -> Vec<(Rect, CursorShape)> {
    let pages = doc.visible_pages();
    let mut out = Vec::new();
    if edit::editing(doc) {
        return match tools::cursor(doc) {
            Some(shape) => vec![(
                paint_rect((0.0, 0.0, doc.viewport().0, doc.viewport().1)),
                shape,
            )],
            None => out,
        };
    }
    for page in pages.clone() {
        for link in doc.links.of(page) {
            if links::offered(link) {
                if let Some(r) = doc.to_view_rect(page, &link.rect) {
                    out.push((paint_rect(r), CursorShape::Pointer));
                }
            }
        }
    }
    for page in pages {
        let Some(text) = doc.text_of(page) else {
            continue;
        };
        for line in &text.lines {
            for rect in text.rects(line.clone()) {
                if let Some(r) = doc.to_view_rect(page, &rect) {
                    out.push((paint_rect(r), CursorShape::Text));
                }
            }
        }
    }
    out
}

/// Above the images: the search hits (`accentSoft`, the current one ringed
/// in `accent`), the selection (`accent` at 35 %), the hovered link.
pub fn overlays(doc: &DocState, tip_size: f32) -> Vec<View> {
    let pages = doc.visible_pages();
    let mut out = Vec::new();
    let current = doc.search.current;
    let hits = doc.search.hits.iter().enumerate();
    'hits: for (index, hit) in hits.filter(|(_, hit)| pages.contains(&hit.page)) {
        for (part, rect) in hit.rects.iter().enumerate() {
            if out.len() >= MAX_HIT_RECTS {
                break 'hits;
            }
            let Some((x, y, w, h)) = doc.to_view_rect(hit.page, rect) else {
                continue;
            };
            let key = Key::indexed("calcita-hit", ((index as u64) << 8) | (part as u64 & 0xff));
            let mut mark = view::col(key)
                .fill(Role::AccentSoft)
                .radius(doc.metrics.get().radius.xs)
                .absolute(x, y)
                .size(w, h);
            if current == Some(index) {
                mark = mark.stroke(Role::Accent).stroke_width(CURRENT_HIT_LINE);
            }
            out.push(mark);
        }
    }
    for (part, (page, rect)) in selection::rects(doc).into_iter().enumerate() {
        if !pages.contains(&page) {
            continue;
        }
        let Some((x, y, w, h)) = doc.to_view_rect(page, &rect) else {
            continue;
        };
        out.push(
            view::col(Key::indexed("calcita-selection", part as u64))
                .fill(Role::Accent)
                .opacity(SELECTION_ALPHA)
                .absolute(x, y)
                .size(w, h),
        );
    }
    out.extend(links::hover_views(doc, tip_size));
    out.extend(tools::overlays(doc));
    out
}

/// The canvas of `doc` at its shown offset: papers, then for each shown
/// tile its plain image under its filtered one at the fade's alpha.
pub fn canvas(doc: &DocState, cx: &ViewCx<'_>) -> View {
    let target = if doc.dark { 1.0 } else { 0.0 };
    let amount = cx.glide(
        canvas_key(),
        0,
        target,
        Glide::standard(cx.theme.motion.normal_time()),
    );
    let drag_cursor = match doc.press() {
        Some(Press::Pan { .. }) => Some(CursorShape::Grabbing),
        Some(Press::Select) => Some(CursorShape::Text),
        Some(Press::Edit) => tools::cursor(doc),
        _ => None,
    };
    let spec = PointerSpec {
        cursor: CursorShape::Default,
        cursor_regions: cursor_regions(doc),
        drag_cursor,
        buttons: ButtonMask::LEFT | ButtonMask::MIDDLE,
        wheel: true,
        focusable: true,
    };
    let mut area = view::pointer_area(canvas_key(), spec).grow().clip();
    let (sx, sy) = doc.shown();
    let (_, vh) = doc.viewport();
    let d = doc.dpr();
    let scale = doc.scale() * d;
    // While a zoom step runs the pages are laid out at the new scale and
    // drawn shrunk about its anchor, back to the old size, growing to 1.
    let pose = doc.zoom_pose();
    let put = |node: View, at: (f32, f32), size: (f32, f32)| match pose {
        Some((s, (ax, ay))) => placed(
            node,
            (ax + (at.0 - ax) * s, ay + (at.1 - ay) * s),
            (size.0 * s, size.1 * s),
        ),
        None => placed(node, at, size),
    };
    for (index, (page, (x, y, w, h))) in doc.pages.iter().zip(doc.page_rects()).enumerate() {
        if y + h <= sy {
            continue;
        }
        if y >= sy + vh {
            break;
        }
        let origin = ((x - sx).round(), (y - sy).round());
        let paper = match doc.paper_of(false) {
            Some(handle) => view::image(paper_key(index, false), handle.id, 1.0),
            None => view::col(paper_key(index, false)).fill(Role::Card),
        };
        area = area.child(put(paper, origin, (w, h)));
        if let (true, Some(handle)) = (amount > 0.0, doc.paper_of(true)) {
            let paper = view::image(paper_key(index, true), handle.id, amount);
            area = area.child(put(paper, origin, (w, h)));
        }
        let px = tiles::page_px(page.size, scale);
        let area_px = (
            (sx - x) * d,
            (sy - y) * d,
            (sx - x + doc.viewport().0) * d,
            (sy - y + vh) * d,
        );
        let shown = tiles::tiles_in(index, scale, px, area_px);
        let complete = shown
            .iter()
            .all(|t| doc.upload_of(*t, doc.dark).is_some() && doc.tile_alpha(*t, doc.dark) >= 1.0);
        if let (false, Some(before)) = (complete, doc.previous_scale().map(|b| b * d)) {
            let ratio = scale / before;
            let old_px = tiles::page_px(page.size, before);
            let old_area = (
                area_px.0 / ratio,
                area_px.1 / ratio,
                area_px.2 / ratio,
                area_px.3 / ratio,
            );
            for tile in tiles::tiles_in(index, before, old_px, old_area) {
                let Some(handle) = doc
                    .upload_of(tile, doc.dark)
                    .or_else(|| doc.upload_of(tile, false))
                else {
                    continue;
                };
                let r = tile.region(old_px);
                let k = ratio / d;
                let at = (origin.0 + r.x as f32 * k, origin.1 + r.y as f32 * k);
                area = area.child(put(
                    view::image(stand_in_key(tile), handle.id, 1.0),
                    at,
                    (r.w as f32 * k, r.h as f32 * k),
                ));
            }
        }
        for tile in shown {
            let r = tile.region(px);
            let at = (origin.0 + r.x as f32 / d, origin.1 + r.y as f32 / d);
            let size = (r.w as f32 / d, r.h as f32 / d);
            let plain = doc.upload_of(tile, false);
            let dark = doc.upload_of(tile, true);
            if amount < 1.0 || dark.is_none() {
                if let Some(handle) = plain {
                    area = area.child(put(
                        view::image(
                            tile_key(tile, false),
                            handle.id,
                            doc.tile_alpha(tile, false),
                        ),
                        at,
                        size,
                    ));
                }
            }
            if let (true, Some(handle)) = (amount > 0.0, dark) {
                area = area.child(put(
                    view::image(
                        tile_key(tile, true),
                        handle.id,
                        amount * doc.tile_alpha(tile, true),
                    ),
                    at,
                    size,
                ));
            }
        }
    }
    let area = area.scroll_edges(sy, doc.content_size().1 - sy - vh);
    if pose.is_some() {
        return area;
    }
    area.children(overlays(doc, cx.theme.type_scale.row_secondary))
}

/// The document window's content: the bar (and the edit row while editing)
/// over the stage, which holds the canvas and, floating over it, the text
/// box card, the outline card, the search card and the link question.
pub fn document_view(doc: &DocState, cx: &ViewCx<'_>) -> View {
    let editing = edit::editing(doc);
    doc.metrics.set(cx.theme.metrics);
    let bars = cx.theme.metrics.title_band + if editing { EDIT_ROW } else { 0.0 };
    let stage_size = (cx.size.0, (cx.size.1 - bars).max(0.0));
    let mut stage = view::col(stage_key()).grow().child(canvas(doc, cx));
    if let Some(card) = note::card_view(doc) {
        stage = stage.child(card.fades_in());
    }
    if let Some(control) = forms::control_view(doc) {
        stage = stage.child(control.fades_in());
    }
    if doc.outline.open {
        stage = stage.child(outline::card_view(doc, cx).fades_in());
    }
    if doc.search.open {
        stage = stage.child(search::card_view(doc, cx).fades_in());
    }
    if let Some(question) = links::question_view(doc, stage_size, cx) {
        stage = stage.child(question.fades_in());
    }
    let mut window = view::col(document_key())
        .size(cx.size.0, cx.size.1)
        .child(bar::bar(&doc.bar_state(), cx));
    if editing {
        window = window.child(tools::row_view(doc, cx.size.0, cx).fades_in());
    }
    window.child(stage)
}

/// What `ev` does to the document: the canvas's pointer, the keys of the
/// focused pages, the bar's page field, zoom, fit, reading, search and
/// outline buttons, the search card, the outline list and the link question.
/// Whether the view changed. The search field's text comes in through
/// [`search::search_for`], the page field's through [`paging::typed`].
pub fn react(doc: &mut DocState, ev: &UiEvent) -> bool {
    let left = leaves_page_field(ev) && paging::leave(doc);
    if let Some(changed) = edit::react(doc, ev).or_else(|| forms::react(doc, ev)) {
        return changed | left;
    }
    left | react_rest(doc, ev)
}

/// A press anywhere but on the page field.
fn leaves_page_field(ev: &UiEvent) -> bool {
    match ev {
        UiEvent::Click(key) => *key != bar::key(Control::Page) && *key != bar::page_input_key(),
        UiEvent::Pointer(_, pointer) => matches!(pointer.phase, PointerPhase::Press),
        _ => false,
    }
}

fn react_rest(doc: &mut DocState, ev: &UiEvent) -> bool {
    let fit = bar::key(Control::Fit);
    match ev {
        UiEvent::Pointer(key, pointer) if *key == canvas_key() => doc.pointer(pointer),
        UiEvent::Escape => {
            paging::cancel(doc)
                || edit::escape(doc)
                || links::dismiss(doc)
                || search::close(doc)
                || outline::close(doc)
                || selection::clear(doc)
        }
        UiEvent::Key(key, list_key, mods) if *key == outline::list_key() => {
            outline::key(doc, *list_key, *mods)
        }
        UiEvent::Key(_, ListKey::Delete, _) => edit::delete_selected(doc),
        UiEvent::Key(_, list_key, mods) => paging::key(doc, *list_key, *mods),
        UiEvent::Scroll(key, _, dy) if *key == outline::list_key() => outline::wheel(doc, *dy),
        UiEvent::Activate(key) if *key == canvas_key() => paging::activate(doc),
        UiEvent::Activate(key) if *key == bar::page_input_key() => paging::submit(doc),
        UiEvent::Click(key) | UiEvent::Activate(key) if *key == bar::key(Control::Page) => {
            paging::start(doc)
        }
        UiEvent::Activate(key) if *key == search::field_key() => {
            search::step(doc, Direction::Forward)
        }
        UiEvent::Activate(key) if *key == outline::list_key() => outline::activate(doc),
        UiEvent::Click(key) | UiEvent::Activate(key) => {
            if let Some(index) = outline_row(doc, *key) {
                return outline::go(doc, index);
            }
            if *key == bar::key(Control::Search) {
                if doc.search.open {
                    search::close(doc);
                } else {
                    search::open(doc);
                }
            } else if *key == bar::key(Control::Outline) {
                outline::toggle(doc);
            } else if *key == search::next_key() {
                search::step(doc, Direction::Forward);
            } else if *key == search::previous_key() {
                search::step(doc, Direction::Backward);
            } else if *key == search::close_key() {
                search::close(doc);
            } else if *key == links::open_key() {
                links::confirm(doc);
            } else if *key == links::cancel_key() {
                links::dismiss(doc);
            } else if *key == bar::key(Control::ZoomIn) {
                doc.zoom_step(true);
            } else if *key == bar::key(Control::ZoomOut) {
                doc.zoom_step(false);
            } else if *key == segment_key(&fit, 0) {
                doc.set_mode(ZoomMode::FitWidth);
            } else if *key == segment_key(&fit, 1) {
                doc.set_mode(ZoomMode::FitPage);
            } else if *key == bar::key(Control::Dark) {
                doc.toggle_dark();
            } else if *key == bar::key(Control::Edit) {
                edit::toggle(doc);
            } else {
                return false;
            }
            true
        }
        _ => false,
    }
}

fn outline_row(doc: &DocState, key: Key) -> Option<usize> {
    let count = doc.outline.items.as_ref()?.len();
    (0..count).find(|&i| outline::row_key(i) == key)
}

/// `card` over the document: an opaque fill and its hairline, so the page
/// under it never shows through the words.
pub fn opaque(mut card: View) -> View {
    card.glass_plate = false;
    card.fill(Role::Canvas).stroke(Role::HairlineFloating)
}
