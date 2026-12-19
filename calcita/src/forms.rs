//! Form filling in edit mode: a click or Tab puts a control over a text
//! field or marks a checkbox; the fill goes through `edit::push` so it joins
//! the undo stack.

use calcita_core::annot::{
    coords::to_view_rect,
    edit::Edit,
    form::{FieldId as CoreId, FieldValue, Fill, FormField},
    Point, Rect,
};
use celestina_app::controls::text_editor;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::radius;
use celestina_ui::{view, EditorId, FieldId, Key, UiEvent, View};

use crate::{
    canvas,
    doc::{DocEffect, DocState},
    edit,
};

/// The single-line control's text and the multi-line one's editor.
pub const FORM_FIELD: FieldId = FieldId(0xca1c_f0f1);
pub const FORM_EDITOR: EditorId = EditorId(0xca1c_f0e1);
/// Most boxes drawn at once (a form can hold thousands of widgets).
const MAX_BOXES: usize = 500;
const BOX_LINE: f32 = 1.0;
const ACTIVE_LINE: f32 = 1.5;
/// The text a field without a size takes: this share of the widget's height.
const FIT_SHARE: f32 = 0.6;
const FIT_MIN_PT: f32 = 4.0;
const FIT_MAX_PT: f32 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// A one-line text control.
    Line,
    /// The editor of a multi-line field.
    Lines,
    /// A checkbox: Space toggles it.
    Check,
}

/// The widget the person is on: of field `id`, its `widget`-th, on `page`.
#[derive(Clone, Debug, PartialEq)]
pub struct Active {
    pub id: CoreId,
    pub widget: usize,
    pub page: usize,
    pub control: Control,
    /// What the control holds now ([`typed`]).
    pub draft: String,
}

/// One place Tab stops at.
#[derive(Clone, Debug, PartialEq)]
struct Stop {
    id: CoreId,
    widget: usize,
    page: usize,
}

pub fn field_key() -> Key {
    Key::named("calcita-form-field")
}

pub fn editor_key() -> Key {
    Key::named("calcita-form-editor")
}

pub fn control_key() -> Key {
    Key::named("calcita-form-control")
}

pub fn box_key(index: usize) -> Key {
    Key::indexed("calcita-form-box", index as u64)
}

pub fn active_key() -> Key {
    Key::named("calcita-form-active")
}

/// The form's fields as the person sees them now, in the form's order.
pub fn fields(doc: &DocState) -> Vec<FormField> {
    edit::session(doc).map_or_else(Vec::new, |s| s.edits.fields(&s.base))
}

fn fillable(field: &FormField) -> bool {
    !matches!(field.fill, Fill::No(_))
}

fn stops(doc: &DocState) -> Vec<Stop> {
    let mut out = Vec::new();
    for field in fields(doc).iter().filter(|f| fillable(f)) {
        for (widget, w) in field.widgets.iter().enumerate() {
            if let (true, Some(page)) = (w.shown, w.page) {
                out.push(Stop {
                    id: field.id.clone(),
                    widget,
                    page: page as usize,
                });
            }
        }
    }
    out
}

/// The widget's rect in its page's displayed points.
fn widget_rect(doc: &DocState, page: usize, rect: Rect) -> Option<Rect> {
    let page_box = edit::session(doc)?
        .base
        .page_box(u32::try_from(page).ok()?)?;
    Some(to_view_rect(page_box, rect))
}

fn contains(rect: &Rect, at: Point) -> bool {
    at.x >= rect.x0 && at.x <= rect.x1 && at.y >= rect.y0 && at.y <= rect.y1
}

fn text_of(field: &FormField) -> String {
    match field.current() {
        Some(FieldValue::Text(text)) => text,
        _ => String::new(),
    }
}

fn find(doc: &DocState, id: &CoreId) -> Option<FormField> {
    fields(doc).into_iter().find(|f| &f.id == id)
}

/// The topmost widget of `page` under `at` (displayed points), read-only
/// fields included.
fn hit(doc: &DocState, page: usize, at: Point) -> Option<(FormField, usize)> {
    let all = fields(doc);
    all.into_iter().rev().find_map(|field| {
        let widget = field.widgets.iter().rposition(|w| {
            w.shown
                && w.page.map(|p| p as usize) == Some(page)
                && widget_rect(doc, page, w.rect).is_some_and(|r| contains(&r, at))
        })?;
        Some((field, widget))
    })
}

fn notice(doc: &mut DocState, text: String) {
    doc.effect(DocEffect::Notice { text, error: true });
}

/// A press on the pages in edit mode, no annotation under it: a form widget
/// there is edited, toggled or explained. Whether one was there.
pub fn press(doc: &mut DocState, page: usize, at: Point) -> bool {
    let Some((field, widget)) = hit(doc, page, at) else {
        return false;
    };
    match &field.fill {
        Fill::No(why) => notice(doc, why.message_es().to_owned()),
        Fill::Text(_) => activate(doc, &field, widget, page),
        Fill::Checkbox { .. } => {
            activate(doc, &field, widget, page);
            toggle(doc);
        }
    }
    true
}

fn activate(doc: &mut DocState, field: &FormField, widget: usize, page: usize) {
    let (control, draft) = match &field.fill {
        Fill::Text(format) if format.multiline => (Control::Lines, text_of(field)),
        Fill::Text(_) => (Control::Line, text_of(field)),
        Fill::Checkbox { .. } => (Control::Check, String::new()),
        Fill::No(_) => return,
    };
    match control {
        Control::Line => {
            doc.effect(DocEffect::SetField(FORM_FIELD, draft.clone()));
            doc.effect(DocEffect::Focus(field_key()));
        }
        Control::Lines => {
            doc.effect(DocEffect::SetEditor(FORM_EDITOR, draft.clone()));
            doc.effect(DocEffect::Focus(editor_key()));
        }
        Control::Check => doc.effect(DocEffect::Focus(canvas::canvas_key())),
    }
    if let Some(rect) = field
        .widgets
        .get(widget)
        .and_then(|w| widget_rect(doc, page, w.rect))
    {
        doc.show_rect(page, &rect);
    }
    doc.edit.last_field = Some((field.id.clone(), widget));
    doc.edit.field = Some(Active {
        id: field.id.clone(),
        widget,
        page,
        control,
        draft,
    });
}

/// The control now holds `text` (`FieldChanged` or `EditorChanged`).
pub fn typed(doc: &mut DocState, text: &str) {
    if let Some(active) = &mut doc.edit.field {
        text.clone_into(&mut active.draft);
    }
}

/// Space on a marked checkbox: its state flips. Whether it did.
pub fn toggle(doc: &mut DocState) -> bool {
    let Some(active) = doc.edit.field.clone() else {
        return false;
    };
    if active.control != Control::Check {
        return false;
    }
    let Some(FieldValue::Checked(on)) = find(doc, &active.id).and_then(|f| f.current()) else {
        return false;
    };
    edit::push(doc, Edit::Fill(active.id, FieldValue::Checked(!on)))
}

/// Ends the field being edited with its text set; a refused text keeps the
/// control open with the core's words. Whether a field was active.
pub fn commit(doc: &mut DocState) -> bool {
    let Some(active) = doc.edit.field.take() else {
        return false;
    };
    let changed = active.control != Control::Check
        && find(doc, &active.id).is_some_and(|f| text_of(&f) != active.draft);
    let done = !changed
        || edit::push(
            doc,
            Edit::Fill(active.id.clone(), FieldValue::Text(active.draft.clone())),
        );
    if done {
        doc.effect(DocEffect::Focus(canvas::canvas_key()));
    } else {
        doc.edit.field = Some(active);
    }
    true
}

/// Escape: the field commits and the focus returns to the pages.
pub fn escape(doc: &mut DocState) -> bool {
    commit(doc)
}

/// Tab (`forward`) or Shift+Tab: the field in form order, across pages,
/// scrolled into view. Whether the view changed.
/// Whether Tab and Shift+Tab are the form's now: editing with no text card
/// open and the focus on the pages or the control being filled.
pub fn takes_tab(doc: &DocState, focused: Option<Key>) -> bool {
    edit::editing(doc)
        && doc.edit.card.is_none()
        && match focused {
            None => true,
            Some(key) => {
                key == canvas::canvas_key()
                    || key == field_key()
                    || key == editor_key()
                    || key == control_key()
            }
        }
}

pub fn step(doc: &mut DocState, forward: bool) -> bool {
    if !edit::editing(doc) || doc.edit.card.is_some() {
        return false;
    }
    commit(doc);
    if doc.edit.field.is_some() {
        return true;
    }
    let all = stops(doc);
    let count = all.len();
    if count == 0 {
        return false;
    }
    let from = doc
        .edit
        .last_field
        .as_ref()
        .and_then(|(id, widget)| all.iter().position(|s| &s.id == id && s.widget == *widget));
    let next = match (from, forward) {
        (None, true) => 0,
        (None, false) => count - 1,
        (Some(i), true) => (i + 1) % count,
        (Some(i), false) => (i + count - 1) % count,
    };
    let stop = all[next].clone();
    match find(doc, &stop.id) {
        Some(field) => {
            activate(doc, &field, stop.widget, stop.page);
            true
        }
        None => false,
    }
}

/// Clicks and Enter of the control. `None` when `ev` is not its.
pub fn react(doc: &mut DocState, ev: &UiEvent) -> Option<bool> {
    match ev {
        UiEvent::Activate(key) if *key == field_key() => Some(commit(doc)),
        _ => None,
    }
}

fn style(size: f32) -> TextStyle {
    TextStyle {
        size,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    }
}

type ActiveRect = (FormField, usize, (f32, f32, f32, f32));

fn active_rect(doc: &DocState) -> Option<ActiveRect> {
    let active = doc.edit.field.as_ref()?;
    let field = find(doc, &active.id)?;
    let rect = widget_rect(doc, active.page, field.widgets.get(active.widget)?.rect)?;
    let view = doc.to_view_rect(active.page, &rect)?;
    Some((field, active.page, view))
}

/// The control over the active text field: a line, or the editor of a
/// multi-line field, at the widget's rect scaled with the page.
pub fn control_view(doc: &DocState) -> Option<View> {
    let active = doc.edit.field.as_ref()?;
    if active.control == Control::Check {
        return None;
    }
    let (field, _, (x, y, w, h)) = active_rect(doc)?;
    let Fill::Text(format) = &field.fill else {
        return None;
    };
    let widget = field.widgets.get(active.widget)?;
    let size = format.of(widget).size.map_or_else(
        || (h * FIT_SHARE).clamp(FIT_MIN_PT * doc.scale(), FIT_MAX_PT * doc.scale()),
        |pt| pt as f32 * doc.scale(),
    );
    let name = field.label.clone().unwrap_or_else(|| field.name.0.clone());
    let inner = match active.control {
        Control::Lines => text_editor(editor_key(), FORM_EDITOR, size, true),
        _ => view::field(field_key(), FORM_FIELD, "", style(size)).grow(),
    };
    Some(
        view::col(control_key())
            .fill(Role::Card)
            .stroke(Role::Accent)
            .stroke_width(ACTIVE_LINE)
            .radius(radius::XS)
            .absolute(x, y)
            .size(w, h)
            .label(name)
            .child(inner),
    )
}

/// Above the pages in edit mode: a faint box on each fillable widget in
/// view, the active one ringed.
pub fn overlays(doc: &DocState) -> Vec<View> {
    let mut out = Vec::new();
    if !edit::editing(doc) {
        return out;
    }
    let pages = doc.visible_pages();
    for (index, stop) in stops(doc)
        .iter()
        .filter(|s| pages.contains(&s.page))
        .take(MAX_BOXES)
        .enumerate()
    {
        let Some(rect) = find(doc, &stop.id)
            .and_then(|f| f.widgets.get(stop.widget).map(|w| w.rect))
            .and_then(|r| widget_rect(doc, stop.page, r))
        else {
            continue;
        };
        let Some((x, y, w, h)) = doc.to_view_rect(stop.page, &rect) else {
            continue;
        };
        out.push(
            view::col(box_key(index))
                .stroke(Role::DividerStrong)
                .stroke_width(BOX_LINE)
                .radius(radius::XS)
                .absolute(x, y)
                .size(w, h),
        );
    }
    if let Some((_, _, (x, y, w, h))) = active_rect(doc) {
        out.push(
            view::col(active_key())
                .stroke(Role::Accent)
                .stroke_width(ACTIVE_LINE)
                .radius(radius::XS)
                .absolute(x, y)
                .size(w, h),
        );
    }
    out
}
