//! Edit mode of a document window: the edit session and its undo, the text box
//! card, saving, and the question `"Cambios sin guardar"` before leaving.

use std::{collections::HashSet, sync::Arc};

use calcita_core::annot::{
    coords::to_view_rect,
    edit::{Base, Edit, EditSet},
    form::FieldId,
    AnnotId, Annotation, Kind, Rect,
};
use celestina_app::{
    controls::{button, ButtonKind},
    MenuItem, MenuItemKind, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{spacing, type_scale};
use celestina_ui::{view, EditorId, Key, UiEvent, View};
use taffy::{AlignItems, JustifyContent};

use crate::{
    canvas, copy,
    doc::{DocEffect, DocState, Status},
    forms,
    save::{Bin, DesktopTrash, SaveChoice, SaveError, Saved, Stamp},
    selection,
    tools::{self, Gesture, Tool},
    worker::EditWork,
};

/// The editor of the text box card.
pub const CARD_EDITOR: EditorId = EditorId(0xca1c_17a0);
/// The question card's width. Token candidate.
const QUESTION_WIDTH: f32 = 420.0;

/// What an edit session works on: the file's version when it began, its
/// annotations, page boxes and form as read, and the edits made since.
#[derive(Debug)]
pub struct Session {
    pub stamp: Stamp,
    pub base: Base,
    pub edits: EditSet,
}

#[derive(Debug, Default)]
pub enum Mode {
    #[default]
    Off,
    /// The worker reads the file.
    Beginning,
    On(Box<Session>),
}

/// Why the window leaves edit mode: `"Listo"` (or `Ctrl+E`), or its close.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Done,
    Close,
}

/// The text box whose text the card edits.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: AnnotId,
    pub page: usize,
    /// What the editor holds now ([`card_typed`]).
    pub draft: String,
    /// Made by the click that opened the card: left empty, it goes away.
    fresh: bool,
}

/// A document window's edit mode.
pub struct Editing {
    pub mode: Mode,
    session: u64,
    pub tool: Tool,
    pub swatch: usize,
    pub size: usize,
    pub selected: Option<AnnotId>,
    pub gesture: Option<Gesture>,
    pub card: Option<Card>,
    /// The form widget being filled ([`crate::forms`]).
    pub field: Option<forms::Active>,
    /// The last widget Tab stopped at, where the next Tab goes on from.
    pub last_field: Option<(FieldId, usize)>,
    /// The question `"Cambios sin guardar"` is open, for this reason.
    pub asking: Option<Leave>,
    pub saving: bool,
    /// The window closes once the save asked from the close question lands.
    pub(crate) closing: bool,
    /// The change on disk was told once.
    disk_told: bool,
    revision: u64,
    /// The revision the worker draws.
    drawn: u64,
    /// Pages whose tiles show an older revision until the asked one is drawn.
    stale: HashSet<usize>,
    dark_before: bool,
    /// The edit row's sideways offset, px.
    pub row_offset: f32,
    bin: Arc<dyn Bin>,
}

impl Default for Editing {
    fn default() -> Self {
        Editing {
            mode: Mode::Off,
            session: 0,
            tool: Tool::Select,
            swatch: 0,
            size: 1,
            selected: None,
            gesture: None,
            card: None,
            field: None,
            last_field: None,
            asking: None,
            saving: false,
            closing: false,
            disk_told: false,
            revision: 0,
            drawn: 0,
            stale: HashSet::new(),
            dark_before: false,
            row_offset: 0.0,
            bin: Arc::new(DesktopTrash),
        }
    }
}

impl Editing {
    /// Where a replaced original goes (the tests' own bin).
    pub fn set_bin(&mut self, bin: Arc<dyn Bin>) {
        self.bin = bin;
    }

    /// The revision last asked of the worker.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// The revision the worker draws now.
    pub fn drawn(&self) -> u64 {
        self.drawn
    }
}

pub fn editing(doc: &DocState) -> bool {
    matches!(doc.edit.mode, Mode::On(_))
}

pub fn session(doc: &DocState) -> Option<&Session> {
    match &doc.edit.mode {
        Mode::On(session) => Some(session),
        _ => None,
    }
}

/// Edits are in effect: leaving asks.
pub fn has_changes(doc: &DocState) -> bool {
    session(doc).is_some_and(|s| !s.edits.is_empty())
}

/// The reading mode as the person left it (it waits while editing).
pub fn reading_dark(doc: &DocState) -> bool {
    if editing(doc) {
        doc.edit.dark_before
    } else {
        doc.dark
    }
}

/// The annotations as the person sees them now.
pub fn shown(doc: &DocState) -> Vec<Annotation> {
    session(doc).map_or_else(Vec::new, |s| s.edits.apply(&s.base))
}

/// `annotation`'s rect in its page's displayed points.
pub fn view_rect(doc: &DocState, annotation: &Annotation) -> Option<Rect> {
    let page_box = session(doc)?.base.page_box(annotation.page)?;
    Some(to_view_rect(page_box, annotation.rect))
}

fn notice(doc: &mut DocState, text: String, error: bool) {
    doc.effect(DocEffect::Notice { text, error });
}

/// `Ctrl+E` and the bar's pencil: begins, or leaves as `"Listo"` does.
pub fn toggle(doc: &mut DocState) -> bool {
    match doc.edit.mode {
        Mode::Off => begin(doc),
        Mode::Beginning => false,
        Mode::On(_) => leave(doc, Leave::Done),
    }
}

/// Asks the worker to read the file for a session.
pub fn begin(doc: &mut DocState) -> bool {
    if doc.status != Status::Ready || !matches!(doc.edit.mode, Mode::Off) {
        return false;
    }
    doc.edit.session += 1;
    doc.edit.mode = Mode::Beginning;
    let work = EditWork::Begin {
        session: doc.edit.session,
        path: doc.path.clone(),
    };
    doc.ask_edit(work);
    true
}

/// The worker's read: the session begins (the reading mode waits), or the
/// core's words refuse it.
pub fn began(doc: &mut DocState, id: u64, result: Result<(Base, Stamp), String>) -> bool {
    if !matches!(doc.edit.mode, Mode::Beginning) || id != doc.edit.session {
        return false;
    }
    match result {
        Ok((base, stamp)) => {
            doc.edit.dark_before = doc.dark;
            if doc.dark {
                doc.toggle_dark();
            }
            selection::clear(doc);
            doc.edit.mode = Mode::On(Box::new(Session {
                stamp,
                base,
                edits: EditSet::new(),
            }));
            doc.edit.tool = Tool::Select;
            doc.edit.disk_told = false;
        }
        Err(text) => {
            doc.edit.mode = Mode::Off;
            notice(doc, text, true);
        }
    }
    true
}

/// `"Listo"` or the window's close: asks when there are changes, else ends.
pub fn leave(doc: &mut DocState, why: Leave) -> bool {
    if !editing(doc) {
        return false;
    }
    commit_card(doc);
    forms::commit(doc);
    if has_changes(doc) {
        doc.edit.asking = Some(why);
    } else {
        finish(doc);
        if why == Leave::Close {
            doc.effect(DocEffect::Close);
        }
    }
    true
}

/// The window asks to close: whether it may now; else the question is up
/// and the answer closes it ([`DocEffect::Close`]).
pub fn close_requested(doc: &mut DocState) -> bool {
    if !editing(doc) {
        return true;
    }
    commit_card(doc);
    forms::commit(doc);
    if has_changes(doc) {
        doc.edit.asking = Some(Leave::Close);
        false
    } else {
        finish(doc);
        true
    }
}

fn end_session(doc: &mut DocState) -> Option<Box<Session>> {
    let ended = match std::mem::take(&mut doc.edit.mode) {
        Mode::On(session) => Some(session),
        _ => None,
    };
    let edit = &mut doc.edit;
    edit.selected = None;
    edit.gesture = None;
    edit.card = None;
    edit.field = None;
    edit.last_field = None;
    edit.asking = None;
    if ended.is_some() && edit.dark_before {
        doc.toggle_dark();
    }
    ended
}

/// Ends the session and forgets its edits (`"Descartar"`); the pages they
/// touched are drawn again without them.
pub fn finish(doc: &mut DocState) {
    let Some(session) = end_session(doc) else {
        return;
    };
    let touched = touched(
        &session.base.annotations,
        &session.edits.apply(&session.base),
    );
    if !touched.is_empty() {
        doc.edit.stale.extend(touched);
        rerender(doc, None);
    }
}

fn rerender(doc: &mut DocState, edits: Option<EditSet>) {
    doc.edit.revision += 1;
    let work = EditWork::Render {
        revision: doc.edit.revision,
        path: doc.path.clone(),
        edits,
    };
    doc.ask_edit(work);
}

/// The worker draws revision `revision`: the pages edited since show it.
pub fn revised(doc: &mut DocState, revision: u64, result: Result<Arc<[u8]>, String>) -> bool {
    if revision != doc.edit.revision {
        return false;
    }
    match result {
        Ok(bytes) => {
            doc.edit.drawn = revision;
            doc.set_bytes(bytes);
            let stale = std::mem::take(&mut doc.edit.stale);
            doc.purge_pages(Some(&stale));
        }
        Err(text) => notice(doc, text, true),
    }
    true
}

/// After the worker restarted: what it was asked again.
pub fn resume(doc: &mut DocState) {
    match &doc.edit.mode {
        Mode::Beginning => {
            let work = EditWork::Begin {
                session: doc.edit.session,
                path: doc.path.clone(),
            };
            doc.ask_edit(work);
        }
        Mode::On(session) if !session.edits.is_empty() => {
            let edits = session.edits.clone();
            rerender(doc, Some(edits));
        }
        _ => {}
    }
    if doc.edit.saving && std::mem::take(&mut doc.edit.closing) {
        notice(doc, copy::SAVE_INTERRUPTED.to_owned(), true);
    }
    doc.edit.saving = false;
}

/// The pages of annotations in one list and not the other.
fn touched(before: &[Annotation], after: &[Annotation]) -> HashSet<usize> {
    let gone = before.iter().filter(|a| !after.contains(a));
    let came = after.iter().filter(|a| !before.contains(a));
    gone.chain(came).map(|a| a.page as usize).collect()
}

/// After the edit set changed from `before`: the touched pages are drawn
/// again from the view copy with the edits.
fn changed(doc: &mut DocState, before: &[Annotation]) {
    let Some(session) = session(doc) else {
        return;
    };
    let after = session.edits.apply(&session.base);
    let edits = session.edits.clone();
    let pages = touched(before, &after);
    if let Some(id) = &doc.edit.selected {
        if !after.iter().any(|a| &a.id == id) {
            doc.edit.selected = None;
        }
    }
    doc.edit.stale.extend(pages);
    rerender(doc, Some(edits));
}

/// Adds `edit`; the core's words when it refuses. Whether it was taken.
pub fn push(doc: &mut DocState, edit: Edit) -> bool {
    let Mode::On(session) = &mut doc.edit.mode else {
        return false;
    };
    let before = session.edits.apply(&session.base);
    if let Err(error) = session.edits.push(&session.base, edit) {
        notice(doc, error.message_es(), true);
        return false;
    }
    changed(doc, &before);
    true
}

/// Takes back the last edit (`"Deshacer"`, `Ctrl+Z`).
pub fn undo(doc: &mut DocState) -> bool {
    let Mode::On(session) = &mut doc.edit.mode else {
        return false;
    };
    let before = session.edits.apply(&session.base);
    if !session.edits.undo() {
        return false;
    }
    changed(doc, &before);
    true
}

/// Makes the last undone edit again (`"Rehacer"`, `Ctrl+Shift+Z`).
pub fn redo(doc: &mut DocState) -> bool {
    let Mode::On(session) = &mut doc.edit.mode else {
        return false;
    };
    let before = session.edits.apply(&session.base);
    if !session.edits.redo() {
        return false;
    }
    changed(doc, &before);
    true
}

/// `"Eliminar"`, `Supr`: the selected annotation goes.
pub fn delete_selected(doc: &mut DocState) -> bool {
    let Some(id) = doc.edit.selected.clone() else {
        return false;
    };
    push(doc, Edit::Delete(id))
}

pub fn card_key() -> Key {
    Key::named("calcita-edit-card")
}

pub fn card_editor_key() -> Key {
    Key::named("calcita-edit-card-editor")
}

/// Opens the card over text box `id`, its text in the editor.
pub fn open_card(doc: &mut DocState, id: &AnnotId, fresh: bool) -> bool {
    let found = shown(doc).into_iter().find(|a| &a.id == id);
    let Some(Annotation {
        page,
        kind: Kind::Text {
            contents,
            rich: false,
            ..
        },
        ..
    }) = found
    else {
        return false;
    };
    doc.edit.card = Some(Card {
        id: id.clone(),
        page: page as usize,
        draft: contents.clone(),
        fresh,
    });
    doc.effect(DocEffect::SetEditor(CARD_EDITOR, contents));
    doc.effect(DocEffect::Focus(card_editor_key()));
    true
}

/// The card's editor now holds `text` (its `EditorChanged`).
pub fn card_typed(doc: &mut DocState, text: &str) {
    if let Some(card) = &mut doc.edit.card {
        text.clone_into(&mut card.draft);
    }
}

/// Closes the card, its text set (`SetText`); a box made by its click and
/// left empty goes away. A refused text keeps the card open with the core's
/// words. Whether a card was open.
pub fn commit_card(doc: &mut DocState) -> bool {
    let Some(card) = doc.edit.card.take() else {
        return false;
    };
    let current = shown(doc).into_iter().find_map(|a| match a.kind {
        Kind::Text { contents, .. } if a.id == card.id => Some(contents),
        _ => None,
    });
    let committed = match current {
        None => true,
        Some(text) if text == card.draft => true,
        Some(_) if card.draft.is_empty() && card.fresh => undo(doc),
        Some(_) if card.draft.is_empty() => push(doc, Edit::Delete(card.id.clone())),
        Some(_) => push(doc, Edit::SetText(card.id.clone(), card.draft.clone())),
    };
    if committed {
        doc.effect(DocEffect::Focus(canvas::canvas_key()));
    } else {
        doc.edit.card = Some(card);
    }
    true
}

/// Escape in edit mode: the card or the form field commits, the question or a gesture goes,
/// the selection drops. Whether it did anything.
pub fn escape(doc: &mut DocState) -> bool {
    if commit_card(doc) || forms::escape(doc) {
        return true;
    }
    if doc.edit.asking.take().is_some() {
        doc.edit.closing = false;
        return true;
    }
    if doc.edit.gesture.is_some() {
        return tools::cancel(doc);
    }
    editing(doc) && doc.edit.selected.take().is_some()
}

/// The file's stamp moved since the session began: says so once (window
/// activation and before a save). Whether it moved.
pub fn check_disk(doc: &mut DocState) -> bool {
    let Some(session) = session(doc) else {
        return false;
    };
    if Stamp::of(&doc.path).ok() == Some(session.stamp) {
        return false;
    }
    if !doc.edit.disk_told {
        doc.edit.disk_told = true;
        notice(doc, copy::CHANGED_ON_DISK.to_owned(), true);
    }
    true
}

/// The items of the `"Guardar"` menu, in [`SaveChoice`] order.
pub fn save_menu() -> Vec<MenuItem> {
    [copy::SAVE_BOTH, copy::SAVE_EDITED_ONLY]
        .into_iter()
        .map(|label| MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Action,
            enabled: true,
            ..MenuItem::default()
        })
        .collect()
}

/// An item of [`save_menu`] was picked.
pub fn menu_picked(doc: &mut DocState, index: usize) -> bool {
    match index {
        0 => save(doc, SaveChoice::Both),
        1 => save(doc, SaveChoice::EditedOnly),
        _ => false,
    }
}

/// Saves on the worker as `choice` says; refused when nothing changed or
/// the file changed on disk.
pub fn save(doc: &mut DocState, choice: SaveChoice) -> bool {
    if doc.edit.saving {
        return false;
    }
    commit_card(doc);
    forms::commit(doc);
    let Some(session) = session(doc) else {
        return false;
    };
    if session.edits.is_empty() {
        notice(doc, copy::NOTHING_TO_SAVE.to_owned(), false);
        return false;
    }
    let (stamp, edits) = (session.stamp, session.edits.clone());
    if Stamp::of(&doc.path).ok() != Some(stamp) {
        doc.edit.closing = false;
        notice(doc, copy::CHANGED_ON_DISK.to_owned(), true);
        return false;
    }
    doc.edit.saving = true;
    let work = EditWork::Save {
        path: doc.path.clone(),
        stamp,
        edits,
        choice,
        bin: doc.edit.bin.clone(),
    };
    doc.ask_edit(work);
    true
}

/// A save's outcome: landed, the session ends on the saved file (a copy
/// beside moves the window to it); refused, the session stays.
pub fn saved(
    doc: &mut DocState,
    result: Result<Saved, SaveError>,
    bytes: Option<Arc<[u8]>>,
) -> bool {
    doc.edit.saving = false;
    let closing = std::mem::take(&mut doc.edit.closing);
    match result {
        Ok(saved) => {
            let moved = saved.written != doc.path;
            doc.path = saved.written.clone();
            if let Some(bytes) = bytes {
                doc.set_bytes(bytes);
            }
            end_session(doc);
            doc.edit.stale.clear();
            doc.purge_pages(None);
            notice(doc, saved.message_es(), false);
            if moved {
                doc.effect(DocEffect::Moved(saved.written));
            }
            if closing {
                doc.effect(DocEffect::Close);
            }
        }
        Err(error) => notice(doc, error.message_es(), true),
    }
    true
}

/// The question's answer: `None` discards, else saves as chosen.
pub fn answer(doc: &mut DocState, choice: Option<SaveChoice>) -> bool {
    let Some(why) = doc.edit.asking.take() else {
        return false;
    };
    match choice {
        None => {
            finish(doc);
            if why == Leave::Close {
                doc.effect(DocEffect::Close);
            }
            true
        }
        Some(choice) => {
            doc.edit.closing = why == Leave::Close;
            save(doc, choice)
        }
    }
}

pub fn question_key() -> Key {
    Key::named("calcita-edit-question")
}

pub fn discard_key() -> Key {
    Key::named("calcita-edit-discard")
}

pub fn save_only_key() -> Key {
    Key::named("calcita-edit-save-only")
}

pub fn save_both_key() -> Key {
    Key::named("calcita-edit-save-both")
}

/// The question's and the card's clicks. `None` when `ev` is not theirs.
pub fn react(doc: &mut DocState, ev: &UiEvent) -> Option<bool> {
    match ev {
        UiEvent::Click(key) | UiEvent::Activate(key) => {
            if *key == discard_key() {
                Some(answer(doc, None))
            } else if *key == save_only_key() {
                Some(answer(doc, Some(SaveChoice::EditedOnly)))
            } else if *key == save_both_key() {
                Some(answer(doc, Some(SaveChoice::Both)))
            } else {
                tools::react_row(doc, *key)
            }
        }
        UiEvent::Scroll(key, dx, dy) if tools::is_row_key(*key) => {
            Some(tools::row_scroll(doc, dx + dy))
        }
        _ => None,
    }
}

fn style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// `"Cambios sin guardar"` over the window: `"Descartar"`, `"Guardar solo
/// la editada"`, `"Guardar ambas"`. `stage` is the size under the bars.
pub fn question_view(doc: &DocState, stage: (f32, f32), cx: &ViewCx<'_>) -> Option<View> {
    doc.edit.asking?;
    let mut buttons = view::row(Key::named("calcita-edit-question-buttons"))
        .gap(spacing::SM)
        .child(button(
            discard_key(),
            copy::DISCARD,
            ButtonKind::Cancel,
            true,
            cx,
        ))
        .child(button(
            save_only_key(),
            copy::SAVE_EDITED_ONLY,
            ButtonKind::Normal,
            !doc.edit.saving,
            cx,
        ))
        .child(button(
            save_both_key(),
            copy::SAVE_BOTH,
            ButtonKind::Main,
            !doc.edit.saving,
            cx,
        ));
    buttons.style.justify_content = JustifyContent::FLEX_END;
    let card = view::col(question_key())
        .fill(Role::Card)
        .radius(cx.theme.radius_lg)
        .padding(spacing::LG)
        .gap(spacing::MD)
        .width(QUESTION_WIDTH.min(stage.0))
        .child(view::text(
            Key::named("calcita-edit-question-title"),
            copy::UNSAVED_TITLE,
            style(type_scale::TITLE, Weight::Semibold, Role::TextHi),
        ))
        .child(view::text(
            Key::named("calcita-edit-question-lead"),
            copy::UNSAVED_LEAD,
            style(type_scale::BODY, Weight::Regular, Role::TextLo),
        ))
        .child(buttons);
    let mut layer = view::col(Key::named("calcita-edit-question-layer"))
        .size(stage.0, stage.1)
        .absolute(0.0, 0.0)
        .child(
            view::col(Key::named("calcita-edit-question-scrim"))
                .fill(Role::Scrim)
                .size(stage.0, stage.1)
                .absolute(0.0, 0.0),
        )
        .child(card);
    layer.style.align_items = AlignItems::CENTER;
    layer.style.justify_content = JustifyContent::CENTER;
    Some(layer)
}
