//! The edit row (E2) and the tools of edit mode on the pages: pick, move and
//! resize, text boxes, highlights and ink, with their overlays.

use std::collections::BTreeMap;

use calcita_core::annot::{
    coords::to_pdf_rect,
    edit::{self as core_edit, Edit, MAX_STROKE_POINTS},
    AnnotId, Kind, Point, Rect, Rgb,
};
use celestina_app::{
    controls::{button, icon_button, segment_key, segmented, ButtonKind, CursorShape, Label},
    ViewCx,
};
use celestina_paint::{Role, ShapePath};
use celestina_tokens::generated::{radius, spacing, type_scale, DARK};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, PointerEvent, View};
use taffy::AlignItems;

use crate::{
    copy,
    doc::{DocEffect, DocState},
    edit, forms, selection,
};

/// The edit row's height. Token candidate.
pub const EDIT_ROW: f32 = 44.0;
/// A text box's size and a stroke's width at each of the three steps, pt.
pub const TEXT_SIZES_PT: [f64; 3] = [10.0, 14.0, 20.0];
pub const STROKE_WIDTHS_PT: [f64; 3] = [1.5, 3.0, 6.0];
/// The swatches' roles, in [`copy::SWATCHES`] order.
const SWATCH_ROLES: [Role; 6] = [
    Role::GlyphAccentBlue,
    Role::GlyphAccentCyan,
    Role::GlyphAccentGreen,
    Role::GlyphAccentViolet,
    Role::GlyphAccentCoral,
    Role::GlyphAccentAmber,
];
/// A resize handle's side, and how far past it a press still takes it.
/// Token candidates.
const HANDLE: f32 = 8.0;
const HANDLE_REACH: f32 = 6.0;
/// A swatch's and a size dot's target. Token candidate.
const PICK: f32 = 28.0;
const SWATCH_DOT: f32 = 16.0;
/// The ghost and selection frames. Token candidate.
const FRAME_LINE: f32 = 1.5;
/// The smallest side a resize leaves, pt.
const MIN_SIDE_PT: f64 = 4.0;
/// A glyph of a label estimated this wide, in ems (a view has no measure).
const GLYPH_EM: f32 = 0.6;
/// A capsule's or a segment's sides around its label, estimated.
const LABEL_SIDES: f32 = 2.0 * spacing::LG;
/// An icon button's width (`control::ICON_BUTTON_SIZE`), estimated.
const ICON_BUTTON: f32 = 32.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Text,
    Highlight,
    Ink,
}

pub const TOOLS: [Tool; 4] = [Tool::Select, Tool::Text, Tool::Highlight, Tool::Ink];

const TOOL_LABELS: [&str; 4] = [
    copy::TOOL_SELECT,
    copy::TOOL_TEXT,
    copy::TOOL_HIGHLIGHT,
    copy::TOOL_INK,
];

/// What the held button does in edit mode. Rects are in the page's
/// displayed points.
#[derive(Clone, Debug, PartialEq)]
pub enum Gesture {
    /// Moves annotation `id`, grabbed at view px `grab`, from `from`; the
    /// ghost frame shows `now`.
    Move {
        id: AnnotId,
        page: usize,
        grab: (f32, f32),
        from: Rect,
        now: Rect,
    },
    /// Resizes `id` by `corner` (top left, top right, bottom left, bottom
    /// right).
    Resize {
        id: AnnotId,
        page: usize,
        corner: usize,
        from: Rect,
        now: Rect,
    },
    /// The stroke drawn so far.
    Ink { page: usize, points: Vec<Point> },
    /// A text selection the release highlights.
    Highlight,
    /// A text box goes where the release is.
    Place { page: usize },
}

/// The colour of swatch `index`, as written into the file.
pub fn swatch_rgb(index: usize) -> Rgb {
    let c = match index {
        1 => DARK.glyph_accent_cyan,
        2 => DARK.glyph_accent_green,
        3 => DARK.glyph_accent_violet,
        4 => DARK.glyph_accent_coral,
        5 => DARK.glyph_accent_amber,
        _ => DARK.glyph_accent_blue,
    };
    Rgb {
        r: c.r,
        g: c.g,
        b: c.b,
    }
}

fn color(doc: &DocState) -> Rgb {
    swatch_rgb(doc.edit.swatch)
}

fn step(doc: &DocState, sizes: [f64; 3]) -> f64 {
    sizes[doc.edit.size.min(2)]
}

/// Point `pos` (view px) in `page`'s displayed points, past its edges too.
fn point_on(doc: &DocState, page: usize, pos: (f32, f32)) -> Option<Point> {
    let (x, y) = doc.to_view(page, (0.0, 0.0))?;
    let s = doc.scale();
    Some(Point {
        x: f64::from((pos.0 - x) / s),
        y: f64::from((pos.1 - y) / s),
    })
}

fn contains(rect: &Rect, at: Point) -> bool {
    at.x >= rect.x0 && at.x <= rect.x1 && at.y >= rect.y0 && at.y <= rect.y1
}

/// The topmost editable annotation of `page` under `at` (displayed pt).
fn annotation_at(doc: &DocState, page: usize, at: Point) -> Option<(AnnotId, Rect)> {
    edit::shown(doc)
        .iter()
        .rev()
        .filter(|a| a.page as usize == page && core_edit::is_editable(a))
        .find_map(|a| {
            let rect = edit::view_rect(doc, a)?;
            contains(&rect, at).then(|| (a.id.clone(), rect))
        })
}

/// The selected annotation: its id, page and displayed rect.
fn selected(doc: &DocState) -> Option<(AnnotId, usize, Rect)> {
    let id = doc.edit.selected.as_ref()?;
    let a = edit::shown(doc).into_iter().find(|a| &a.id == id)?;
    let rect = edit::view_rect(doc, &a)?;
    Some((a.id, a.page as usize, rect))
}

fn corners(rect: &Rect) -> [(f64, f64); 4] {
    [
        (rect.x0, rect.y0),
        (rect.x1, rect.y0),
        (rect.x0, rect.y1),
        (rect.x1, rect.y1),
    ]
}

/// The handle of the selected annotation under view px `pos`.
fn handle_at(doc: &DocState, pos: (f32, f32)) -> Option<(AnnotId, usize, usize, Rect)> {
    let (id, page, rect) = selected(doc)?;
    let reach = HANDLE / 2.0 + HANDLE_REACH;
    corners(&rect).iter().enumerate().find_map(|(i, &(x, y))| {
        let (vx, vy) = doc.to_view(page, (x as f32, y as f32))?;
        ((vx - pos.0).abs() <= reach && (vy - pos.1).abs() <= reach)
            .then(|| (id.clone(), page, i, rect))
    })
}

/// A left press in edit mode: an open card commits first, then the armed
/// tool starts its gesture.
pub fn press(doc: &mut DocState, ev: &PointerEvent) -> bool {
    let committed = edit::commit_card(doc);
    if forms::commit(doc) && doc.edit.field.is_some() {
        return true;
    }
    let Some((page, at)) = doc.page_point(ev.pos) else {
        return committed;
    };
    let page = page.min(doc.pages.len().saturating_sub(1));
    match doc.edit.tool {
        Tool::Select => {
            if let Some((id, page, corner, from)) = handle_at(doc, ev.pos) {
                doc.edit.gesture = Some(Gesture::Resize {
                    id,
                    page,
                    corner,
                    from,
                    now: from,
                });
                return true;
            }
            match annotation_at(doc, page, at) {
                Some((id, rect)) => {
                    doc.edit.selected = Some(id.clone());
                    if ev.clicks >= 2 && edit::open_card(doc, &id, false) {
                        return true;
                    }
                    doc.edit.gesture = Some(Gesture::Move {
                        id,
                        page,
                        grab: ev.pos,
                        from: rect,
                        now: rect,
                    });
                }
                None => {
                    doc.edit.selected = None;
                    forms::press(doc, page, at);
                }
            }
        }
        Tool::Text => doc.edit.gesture = Some(Gesture::Place { page }),
        Tool::Highlight => {
            doc.edit.gesture = Some(Gesture::Highlight);
            selection::press(doc, ev);
        }
        Tool::Ink => {
            let start = point_on(doc, page, ev.pos).unwrap_or(at);
            doc.edit.gesture = Some(Gesture::Ink {
                page,
                points: vec![start],
            });
        }
    }
    true
}

/// The held pointer moved to view px `pos`.
pub fn drag(doc: &mut DocState, pos: (f32, f32)) -> bool {
    let scale = f64::from(doc.scale());
    let at = match &doc.edit.gesture {
        Some(
            Gesture::Resize { page, .. } | Gesture::Ink { page, .. } | Gesture::Place { page },
        ) => point_on(doc, *page, pos),
        _ => None,
    };
    match &mut doc.edit.gesture {
        Some(Gesture::Move {
            grab, from, now, ..
        }) => {
            let dx = f64::from(pos.0 - grab.0) / scale;
            let dy = f64::from(pos.1 - grab.1) / scale;
            *now = Rect {
                x0: from.x0 + dx,
                y0: from.y0 + dy,
                x1: from.x1 + dx,
                y1: from.y1 + dy,
            };
            true
        }
        Some(Gesture::Resize {
            corner, from, now, ..
        }) => {
            let Some(at) = at else {
                return false;
            };
            let (mut x0, mut y0, mut x1, mut y1) = (from.x0, from.y0, from.x1, from.y1);
            match corner {
                0 => (x0, y0) = (at.x.min(x1 - MIN_SIDE_PT), at.y.min(y1 - MIN_SIDE_PT)),
                1 => (x1, y0) = (at.x.max(x0 + MIN_SIDE_PT), at.y.min(y1 - MIN_SIDE_PT)),
                2 => (x0, y1) = (at.x.min(x1 - MIN_SIDE_PT), at.y.max(y0 + MIN_SIDE_PT)),
                _ => (x1, y1) = (at.x.max(x0 + MIN_SIDE_PT), at.y.max(y0 + MIN_SIDE_PT)),
            }
            *now = Rect { x0, y0, x1, y1 };
            true
        }
        Some(Gesture::Ink { points, .. }) => match at {
            Some(at) if points.len() < MAX_STROKE_POINTS => {
                points.push(at);
                true
            }
            _ => false,
        },
        Some(Gesture::Highlight) => selection::drag(doc, pos),
        _ => false,
    }
}

fn moved(a: &Rect, b: &Rect) -> bool {
    [a.x0 - b.x0, a.y0 - b.y0, a.x1 - b.x1, a.y1 - b.y1]
        .iter()
        .any(|d| d.abs() > 0.01)
}

/// The release commits the gesture as one edit (one per page for a
/// highlight over several).
pub fn release(doc: &mut DocState, pos: (f32, f32)) -> bool {
    let Some(gesture) = doc.edit.gesture.take() else {
        return false;
    };
    let page_box = |doc: &DocState, page: usize| {
        edit::session(doc).and_then(|s| s.base.page_box(u32::try_from(page).ok()?))
    };
    match gesture {
        Gesture::Move {
            id,
            page,
            from,
            now,
            ..
        }
        | Gesture::Resize {
            id,
            page,
            from,
            now,
            ..
        } => {
            if !moved(&from, &now) {
                return true;
            }
            let Some(pb) = page_box(doc, page) else {
                return true;
            };
            edit::push(doc, Edit::Move(id, to_pdf_rect(pb, now)));
            true
        }
        Gesture::Ink { page, points } => {
            let Some(pb) = page_box(doc, page) else {
                return true;
            };
            let width = step(doc, STROKE_WIDTHS_PT);
            let page_no = u32::try_from(page).unwrap_or(u32::MAX);
            if let Some(ink) = core_edit::ink(pb, page_no, &points, width, color(doc)) {
                edit::push(doc, Edit::Add(ink));
            }
            true
        }
        Gesture::Highlight => {
            let mut by_page: BTreeMap<usize, Vec<Rect>> = BTreeMap::new();
            for (page, rect) in selection::rects(doc) {
                by_page.entry(page).or_default().push(rect);
            }
            for (page, boxes) in by_page {
                let Some(pb) = page_box(doc, page) else {
                    continue;
                };
                let page_no = u32::try_from(page).unwrap_or(u32::MAX);
                if let Some(mark) = core_edit::highlight(pb, page_no, &boxes, color(doc)) {
                    edit::push(doc, Edit::Add(mark));
                }
            }
            selection::clear(doc);
            true
        }
        Gesture::Place { page } => {
            let (Some(pb), Some(at)) = (page_box(doc, page), point_on(doc, page, pos)) else {
                return true;
            };
            let size = step(doc, TEXT_SIZES_PT);
            let page_w = doc.pages.get(page).map_or(0.0, |p| f64::from(p.size.0));
            let width = (size * 16.0).min(page_w - at.x).max(size * 2.0);
            let rect = Rect::new(at.x, at.y, at.x + width, at.y + size);
            let page_no = u32::try_from(page).unwrap_or(u32::MAX);
            let text_box = core_edit::text_box(pb, page_no, rect, "", size, color(doc));
            let id = text_box.id.clone();
            if edit::push(doc, Edit::Add(text_box)) {
                doc.edit.selected = Some(id.clone());
                edit::open_card(doc, &id, true);
            }
            true
        }
    }
}

/// The gesture is dropped (Escape, a lost grab).
pub fn cancel(doc: &mut DocState) -> bool {
    match doc.edit.gesture.take() {
        Some(Gesture::Highlight) => {
            selection::clear(doc);
            true
        }
        Some(_) => true,
        None => false,
    }
}

/// The canvas cursor while editing: a crosshair for the drawing tools.
pub fn cursor(doc: &DocState) -> Option<CursorShape> {
    match doc.edit.tool {
        Tool::Ink | Tool::Text => Some(CursorShape::Crosshair),
        Tool::Highlight => Some(CursorShape::Text),
        Tool::Select => match doc.edit.gesture {
            Some(Gesture::Move { .. } | Gesture::Resize { .. }) => Some(CursorShape::Move),
            _ => None,
        },
    }
}

pub fn ghost_key() -> Key {
    Key::named("calcita-edit-ghost")
}

pub fn frame_key() -> Key {
    Key::named("calcita-edit-frame")
}

pub fn handle_key(corner: usize) -> Key {
    Key::indexed("calcita-edit-handle", corner as u64)
}

pub fn stroke_key() -> Key {
    Key::named("calcita-edit-stroke")
}

fn frame(key: Key, (x, y, w, h): (f32, f32, f32, f32), role: Role) -> View {
    view::col(key)
        .stroke(role)
        .stroke_width(FRAME_LINE)
        .radius(radius::XS)
        .absolute(x, y)
        .size(w, h)
}

/// Above the pages while editing: the selected annotation's frame and its
/// four handles, the ghost frame of a move or resize, the live ink stroke.
pub fn overlays(doc: &DocState) -> Vec<View> {
    let mut out = Vec::new();
    if !edit::editing(doc) {
        return out;
    }
    if let Some((_, page, rect)) = selected(doc) {
        if let Some(r) = doc.to_view_rect(page, &rect) {
            out.push(frame(frame_key(), r, Role::Accent));
            if doc.edit.tool == Tool::Select && doc.edit.gesture.is_none() {
                for (i, (x, y)) in corners(&rect).into_iter().enumerate() {
                    if let Some((vx, vy)) = doc.to_view(page, (x as f32, y as f32)) {
                        out.push(
                            view::col(handle_key(i))
                                .fill(Role::Card)
                                .stroke(Role::Accent)
                                .stroke_width(FRAME_LINE)
                                .absolute(vx - HANDLE / 2.0, vy - HANDLE / 2.0)
                                .size(HANDLE, HANDLE),
                        );
                    }
                }
            }
        }
    }
    match &doc.edit.gesture {
        Some(Gesture::Move { page, now, .. } | Gesture::Resize { page, now, .. }) => {
            if let Some(r) = doc.to_view_rect(*page, now) {
                out.push(frame(ghost_key(), r, Role::AccentLink));
            }
        }
        Some(Gesture::Ink { page, points }) => {
            let mut path = ShapePath::new();
            for (i, p) in points.iter().enumerate() {
                let Some((x, y)) = doc.to_view(*page, (p.x as f32, p.y as f32)) else {
                    continue;
                };
                if i == 0 {
                    path.move_to(x, y);
                } else {
                    path.line_to(x, y);
                }
            }
            let (vw, vh) = doc.viewport();
            let width = step(doc, STROKE_WIDTHS_PT) as f32 * doc.scale();
            out.push(
                view::draw(
                    stroke_key(),
                    vec![DrawPart {
                        shape: DrawShape::Line { path, width },
                        ink: Ink::of(SWATCH_ROLES[doc.edit.swatch.min(5)]),
                    }],
                )
                .absolute(0.0, 0.0)
                .size(vw, vh),
            );
        }
        _ => {}
    }
    out.extend(forms::overlays(doc));
    out
}

pub fn row_key() -> Key {
    Key::named("calcita-edit-row")
}

pub fn row_inner_key() -> Key {
    Key::named("calcita-edit-row-inner")
}

pub fn tools_key() -> Key {
    Key::named("calcita-edit-tools")
}

pub fn swatch_key(index: usize) -> Key {
    Key::indexed("calcita-edit-swatch", index as u64)
}

pub fn size_key(index: usize) -> Key {
    Key::indexed("calcita-edit-size", index as u64)
}

pub fn undo_key() -> Key {
    Key::named("calcita-edit-undo")
}

pub fn redo_key() -> Key {
    Key::named("calcita-edit-redo")
}

pub fn delete_key() -> Key {
    Key::named("calcita-edit-delete")
}

pub fn save_key() -> Key {
    Key::named("calcita-edit-save")
}

pub fn done_key() -> Key {
    Key::named("calcita-edit-done")
}

fn label_width(label: &str) -> f32 {
    label.chars().count() as f32 * GLYPH_EM * type_scale::BODY + LABEL_SIDES
}

/// The row's content width, estimated: the tools, the swatches, the sizes,
/// three icon buttons, the two capsules, their gaps and sides.
pub fn row_content_width() -> f32 {
    let tools: f32 = TOOL_LABELS.iter().map(|l| label_width(l)).sum();
    let picks = 9.0 * PICK;
    let icons = 3.0 * ICON_BUTTON;
    let capsules = label_width(copy::SAVE) + label_width(copy::DONE);
    let gaps = 16.0 * spacing::SM + 2.0 * spacing::LG;
    tools + picks + icons + capsules + gaps
}

fn row_room(doc: &DocState) -> f32 {
    (row_content_width() - doc.viewport().0).max(0.0)
}

/// The row is wider than the window: it scrolls sideways.
pub fn row_cut(width: f32) -> bool {
    row_content_width() > width
}

/// A scroll over the row moves it sideways within its overflow.
pub fn row_scroll(doc: &mut DocState, by: f32) -> bool {
    let before = doc.edit.row_offset;
    doc.edit.row_offset = (before + by).clamp(0.0, row_room(doc));
    doc.edit.row_offset != before
}

/// Whether `key` is the row or one of its controls (a scroll over any of
/// them scrolls the row).
pub fn is_row_key(key: Key) -> bool {
    let fixed = [
        row_key(),
        row_inner_key(),
        tools_key(),
        undo_key(),
        redo_key(),
        delete_key(),
        save_key(),
        done_key(),
    ];
    fixed.contains(&key)
        || (0..TOOLS.len()).any(|i| segment_key(&tools_key(), i) == key)
        || (0..SWATCH_ROLES.len()).any(|i| swatch_key(i) == key)
        || (0..3).any(|i| size_key(i) == key)
}

fn pick(key: Key, label: &str, on: bool, dot: View) -> View {
    let mut pick = view::col(key)
        .size(PICK, PICK)
        .radius(radius::PILL)
        .interactive()
        .focusable()
        .label(label.to_owned())
        .child(dot);
    if on {
        pick = pick.fill(Role::SurfaceSelected);
    }
    pick.style.align_items = AlignItems::CENTER;
    pick.style.justify_content = taffy::JustifyContent::CENTER;
    pick
}

/// The edit row of a window `width` px wide: tools, swatches, sizes, undo,
/// redo, delete, `"Guardar"` and `"Listo"`; centred, or scrolled sideways
/// when it does not fit.
pub fn row_view(doc: &DocState, width: f32, cx: &ViewCx<'_>) -> View {
    let e = &doc.edit;
    let session = edit::session(doc);
    let tool = TOOLS.iter().position(|t| *t == e.tool).unwrap_or(0);
    let mut inner = view::row(row_inner_key())
        .height(EDIT_ROW)
        .padding_xy(spacing::LG, 0.0)
        .gap(spacing::SM)
        .child(segmented(tools_key(), &TOOL_LABELS, tool, cx));
    for (i, role) in SWATCH_ROLES.iter().enumerate() {
        let dot = view::col(Key::indexed("calcita-edit-swatch-dot", i as u64))
            .size(SWATCH_DOT, SWATCH_DOT)
            .radius(radius::PILL)
            .fill(*role)
            .stroke(Role::DividerStrong);
        inner = inner.child(pick(swatch_key(i), copy::SWATCHES[i], e.swatch == i, dot));
    }
    let names = if e.tool == Tool::Ink {
        copy::STROKE_SIZES
    } else {
        copy::TEXT_SIZES
    };
    for (i, name) in names.iter().enumerate() {
        let side = spacing::XS * (i as f32 + 1.0) + 2.0;
        let dot = view::col(Key::indexed("calcita-edit-size-dot", i as u64))
            .size(side, side)
            .radius(radius::PILL)
            .fill(Role::TextHi);
        inner = inner.child(pick(size_key(i), name, e.size == i, dot));
    }
    let can =
        |f: fn(&calcita_core::annot::edit::EditSet) -> bool| session.is_some_and(|s| f(&s.edits));
    inner = inner
        .child(icon_button(
            undo_key(),
            "undo",
            Label::new(copy::UNDO).key(copy::KEY_UNDO),
            can(|s| s.can_undo()),
            cx,
        ))
        .child(icon_button(
            redo_key(),
            "redo",
            Label::new(copy::REDO).key(copy::KEY_REDO),
            can(|s| s.can_redo()),
            cx,
        ))
        .child(icon_button(
            delete_key(),
            "user-trash",
            Label::new(copy::DELETE).key(copy::KEY_DELETE),
            e.selected.is_some(),
            cx,
        ))
        .child(button(
            save_key(),
            copy::SAVE,
            ButtonKind::Main,
            edit::has_changes(doc) && !e.saving,
            cx,
        ))
        .child(button(
            done_key(),
            copy::DONE,
            ButtonKind::Cancel,
            !e.saving,
            cx,
        ));
    inner.style.align_items = AlignItems::CENTER;
    let content = row_content_width();
    let x = if content > width {
        0.0 - e.row_offset.clamp(0.0, content - width)
    } else {
        ((width - content) / 2.0).round()
    };
    view::row(row_key())
        .height(EDIT_ROW)
        .width(width)
        .interactive()
        .label(copy::EDIT_TOOLS)
        .clip()
        .child(inner.absolute(x, 0.0))
}

/// A click on the row. `None` when `key` is not one of its controls.
pub fn react_row(doc: &mut DocState, key: Key) -> Option<bool> {
    if let Some(i) = (0..TOOLS.len()).find(|&i| segment_key(&tools_key(), i) == key) {
        edit::commit_card(doc);
        tools_cancel_selection(doc);
        doc.edit.tool = TOOLS[i];
        return Some(true);
    }
    if let Some(i) = (0..SWATCH_ROLES.len()).find(|&i| swatch_key(i) == key) {
        doc.edit.swatch = i;
        if let (Tool::Select, Some(id)) = (doc.edit.tool, doc.edit.selected.clone()) {
            let rgb = swatch_rgb(i);
            let differs = edit::shown(doc)
                .iter()
                .any(|a| a.id == id && a.color != rgb && !matches!(a.kind, Kind::Other { .. }));
            if differs {
                edit::push(doc, Edit::Recolor(id, rgb));
            }
        }
        return Some(true);
    }
    if let Some(i) = (0..3).find(|&i| size_key(i) == key) {
        doc.edit.size = i;
        return Some(true);
    }
    let done = if key == undo_key() {
        edit::undo(doc)
    } else if key == redo_key() {
        edit::redo(doc)
    } else if key == delete_key() {
        edit::delete_selected(doc)
    } else if key == save_key() {
        doc.effect(DocEffect::SaveMenu(save_key()));
        true
    } else if key == done_key() {
        edit::leave(doc, edit::Leave::Done)
    } else {
        return None;
    };
    Some(done)
}

/// A tool change drops the text selection a highlight was being made of.
fn tools_cancel_selection(doc: &mut DocState) {
    doc.edit.gesture = None;
    if doc.edit.tool == Tool::Highlight {
        selection::clear(doc);
    }
}
