//! The embedded editor: a `grafita-core` session and its worker mirrored into
//! the base editor control, the sheet it sits in, and the guarded close.
//! Everything about what text is lives in the core; this is the window half
//! (the Qt build's `editor.rs`, over the toolkit's editor instead of QML).

use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex},
};

use celestina_app::{
    controls::{button, text_editor, ButtonKind},
    modal::{self, DialogSize},
    AppCx, Key, TickCx, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, EditChange, EditorId, Pos, TextEditor, View};
use grafita_core::{
    open::Limits,
    save::Durability,
    session::{Event, InPlace},
    Changed, Completion, DocumentSession, DocumentWorker, Edit, Job, Outcome, Position,
    SessionState, Span,
};
use taffy::{AlignItems, JustifyContent};

use crate::copy;

/// The editor's id in the window's tree: one editor is open at a time.
pub const EDITOR_ID: EditorId = EditorId(0x5344_0e01);

/// A document past this size belongs in the standalone application.
const MAX_BYTES: u64 = 8 * 1024 * 1024;

/// The sheet's inset from the window: 16 px at the sides, 12 above and below
/// (token candidate).
const SHEET_INSET: (f32, f32) = (32.0, 24.0);
/// The sheet is as large as the window leaves it.
const SHEET_MAX: (f32, f32) = (100_000.0, 100_000.0);

pub fn editor_key() -> Key {
    Key::named("sid-ed-page")
}
pub fn undo_key() -> Key {
    Key::named("sid-ed-undo")
}
pub fn redo_key() -> Key {
    Key::named("sid-ed-redo")
}
pub fn close_key() -> Key {
    Key::named("sid-ed-close")
}
pub fn save_key() -> Key {
    Key::named("sid-ed-save")
}
pub fn prompt_cancel_key() -> Key {
    Key::named("sid-ed-prompt-cancel")
}
pub fn prompt_discard_key() -> Key {
    Key::named("sid-ed-prompt-discard")
}
pub fn prompt_save_key() -> Key {
    Key::named("sid-ed-prompt-save")
}

/// Where the window's editors live: the tree, or a test's map.
pub trait Editors {
    fn editor(&mut self, id: EditorId) -> Option<&mut TextEditor>;
}

impl Editors for AppCx<'_> {
    fn editor(&mut self, id: EditorId) -> Option<&mut TextEditor> {
        self.editor_mut(id)
    }
}

impl Editors for TickCx<'_> {
    fn editor(&mut self, id: EditorId) -> Option<&mut TextEditor> {
        self.editor_mut(id)
    }
}

impl Editors for HashMap<EditorId, TextEditor> {
    fn editor(&mut self, id: EditorId) -> Option<&mut TextEditor> {
        Some(self.entry(id).or_default())
    }
}

/// Where the worker hands a finished job back: the window's loop, or the
/// inbox a test drains.
pub type Post = Arc<dyn Fn(Completion) + Send + Sync>;

/// A test's stand-in for the loop: the completions wait here.
#[derive(Clone, Debug, Default)]
pub struct Inbox(Arc<Mutex<Vec<Completion>>>);

impl Inbox {
    pub fn post(&self) -> Post {
        let queue = Arc::clone(&self.0);
        Arc::new(move |completion| {
            if let Ok(mut queue) = queue.lock() {
                queue.push(completion);
            }
        })
    }

    /// What arrived since the last take.
    pub fn take(&self) -> Vec<Completion> {
        self.0
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default()
    }
}

/// What the window must do after the session answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reaction {
    /// The file is not editable text: this sentence says why.
    Declined(String),
    /// The guarded close finished.
    Closed,
}

/// The open document: its session, the worker its jobs run on, and the
/// editor the tree has not made yet.
pub struct Embedded {
    session: DocumentSession,
    worker: Option<DocumentWorker>,
    post: Post,
    /// The editor until the tree has made its own.
    staged: Option<TextEditor>,
    /// A refusal naming the file, over the session's general wording.
    declined: Option<String>,
    /// Where the caret is, 1-based line and character column.
    caret: (usize, usize),
}

impl std::fmt::Debug for Embedded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Embedded")
            .field("state", self.session.state())
            .finish()
    }
}

impl Embedded {
    pub fn new(post: Post) -> Embedded {
        Embedded {
            session: DocumentSession::new(Limits {
                max_bytes: MAX_BYTES,
                ..Limits::default()
            }),
            worker: None,
            post,
            staged: None,
            declined: None,
            caret: (1, 1),
        }
    }

    pub fn state(&self) -> &SessionState {
        self.session.state()
    }

    /// Where the caret is: 1-based line and character column.
    pub fn caret(&self) -> (usize, usize) {
        self.caret
    }

    /// Whether a text still waits for the tree's editor.
    pub fn staged(&self) -> bool {
        self.staged.is_some()
    }

    /// The line over the page: a refusal, or the session's failure.
    pub fn error_text(&self) -> Option<String> {
        self.declined.clone().or_else(|| {
            self.state()
                .failure
                .as_ref()
                .map(copy::ed_failure)
                .filter(|text| !text.is_empty())
        })
    }

    pub fn conflict_text(&self) -> Option<&'static str> {
        self.state().conflict.as_ref().map(copy::ed_conflict)
    }

    /// The status after the caret: busy, saved, or unsaved.
    pub fn status_text(&self) -> &'static str {
        let state = self.state();
        if state.busy {
            copy::ED_BUSY
        } else {
            match state.saved {
                Some(Durability::Durable) => copy::ED_SAVED,
                Some(Durability::Reduced { .. }) => copy::ED_SAVED_UNSYNCED,
                None if state.dirty => copy::ED_UNSAVED,
                None => "",
            }
        }
    }

    pub fn open(&mut self, path: &Path, editors: &mut dyn Editors) -> Vec<Reaction> {
        let outcome = self.session.open(path);
        self.on_editor(editors, |doc, editor| doc.dispatch(outcome, editor))
    }

    /// The editor changed: its edits go to the core, the caret to the status.
    pub fn editor_changed(&mut self, editors: &mut dyn Editors) -> Vec<Reaction> {
        self.on_editor(editors, |doc, editor| {
            let changes = editor.take_changes();
            let reactions = doc.edited(&changes, editor);
            let (line, byte) = editor.cursor();
            doc.caret = (line + 1, column_of(editor.line(line), byte));
            reactions
        })
    }

    pub fn undo(&mut self, editors: &mut dyn Editors) -> Vec<Reaction> {
        let done = self.session.undo_in_place();
        self.on_editor(editors, |doc, editor| doc.in_place(done, editor))
    }

    pub fn redo(&mut self, editors: &mut dyn Editors) -> Vec<Reaction> {
        let done = self.session.redo_in_place();
        self.on_editor(editors, |doc, editor| doc.in_place(done, editor))
    }

    pub fn save(&mut self, editors: &mut dyn Editors) -> Vec<Reaction> {
        let outcome = self.session.save();
        self.on_editor(editors, |doc, editor| doc.dispatch(outcome, editor))
    }

    /// Esc, the scrim, `Cerrar`: closes at once, or asks when dirty.
    pub fn request_close(&mut self, editors: &mut dyn Editors) -> Vec<Reaction> {
        let outcome = self.session.request_close();
        self.on_editor(editors, |doc, editor| doc.dispatch(outcome, editor))
    }

    pub fn save_and_close(&mut self, editors: &mut dyn Editors) -> Vec<Reaction> {
        let outcome = self.session.save_and_close();
        self.on_editor(editors, |doc, editor| doc.dispatch(outcome, editor))
    }

    pub fn discard_and_close(&mut self, editors: &mut dyn Editors) -> Vec<Reaction> {
        let outcome = self.session.discard_and_close();
        self.on_editor(editors, |doc, editor| doc.dispatch(outcome, editor))
    }

    pub fn cancel_close(&mut self, editors: &mut dyn Editors) -> Vec<Reaction> {
        let outcome = self.session.cancel_close();
        self.on_editor(editors, |doc, editor| doc.dispatch(outcome, editor))
    }

    /// A worker's answer; a stale one is dropped by the session.
    pub fn receive(&mut self, completion: Completion, editors: &mut dyn Editors) -> Vec<Reaction> {
        let outcome = self.session.receive(completion);
        self.on_editor(editors, |doc, editor| doc.dispatch(outcome, editor))
    }

    /// A press on one of the sheet's buttons.
    pub fn press(&mut self, key: Key, editors: &mut dyn Editors) -> Option<Vec<Reaction>> {
        let reactions = if key == undo_key() {
            self.undo(editors)
        } else if key == redo_key() {
            self.redo(editors)
        } else if key == save_key() {
            self.save(editors)
        } else if key == close_key() {
            self.request_close(editors)
        } else if key == prompt_cancel_key() {
            self.cancel_close(editors)
        } else if key == prompt_discard_key() {
            self.discard_and_close(editors)
        } else if key == prompt_save_key() {
            self.save_and_close(editors)
        } else {
            return None;
        };
        Some(reactions)
    }

    /// Runs `call` with the tree's editor (taking over a staged one), or,
    /// before the tree has made it, the staged one.
    fn on_editor<R>(
        &mut self,
        editors: &mut dyn Editors,
        call: impl FnOnce(&mut Embedded, &mut TextEditor) -> R,
    ) -> R {
        match editors.editor(EDITOR_ID) {
            Some(editor) => {
                if let Some(staged) = self.staged.take() {
                    *editor = staged;
                }
                call(self, editor)
            }
            None => {
                let mut staged = self.staged.take().unwrap_or_default();
                let answer = call(self, &mut staged);
                self.staged = Some(staged);
                answer
            }
        }
    }

    /// Hands a staged text to the tree's editor once there is one.
    pub fn adopt(&mut self, editors: &mut dyn Editors) -> bool {
        if self.staged.is_none() || editors.editor(EDITOR_ID).is_none() {
            return false;
        }
        self.on_editor(editors, |_, _| ());
        true
    }

    fn edited(&mut self, changes: &[EditChange], editor: &mut TextEditor) -> Vec<Reaction> {
        if changes.is_empty() {
            return Vec::new();
        }
        let edits: Vec<Edit> = changes.iter().map(edit_of).collect();
        let before = self.session.revision();
        let outcome = self.session.edit(&edits);
        let reactions = self.dispatch(outcome, editor);
        // A batch the core refused leaves its revision: the editor takes the
        // document's text again.
        if self.session.revision() == before {
            let text = self.session.display_text().to_owned();
            let cursor = editor.cursor();
            editor.set_text(&text);
            editor.set_cursor(cursor);
        }
        reactions
    }

    fn in_place(&mut self, done: Option<InPlace>, editor: &mut TextEditor) -> Vec<Reaction> {
        self.declined = None;
        let Some(InPlace { changed, caret }) = done else {
            return Vec::new();
        };
        self.mirror(&changed, editor);
        let offset = self
            .session
            .document()
            .map_or(0, |document| document.caret_utf16(caret));
        editor.set_cursor(utf16_to_pos(&self.session, editor, offset));
        Vec::new()
    }

    fn dispatch(&mut self, outcome: Outcome, editor: &mut TextEditor) -> Vec<Reaction> {
        let Outcome {
            job,
            event,
            changed,
        } = outcome;
        if let Some(job) = job {
            self.submit(job);
        }
        let mirrored = changed.is_some();
        if let Some(changed) = changed {
            self.mirror(&changed, editor);
        }
        self.declined = None;
        let mut reactions = Vec::new();
        match event {
            Some(Event::PushText { caret, .. }) if mirrored => {
                editor.set_cursor(utf16_to_pos(&self.session, editor, caret));
            }
            Some(Event::PushText { text, caret }) => {
                editor.set_text(&text);
                editor.set_cursor(utf16_to_pos(&self.session, editor, caret));
            }
            Some(Event::Select { start, end }) => {
                let start = utf16_to_pos(&self.session, editor, start);
                let end = utf16_to_pos(&self.session, editor, end);
                editor.select(start, end);
                editor.scroll_to(start.0);
            }
            Some(Event::Declined { path, reason }) => {
                let name = path
                    .file_name()
                    .unwrap_or(path.as_os_str())
                    .to_string_lossy()
                    .into_owned();
                let message = format!("{name}: {}", copy::ed_declined(reason));
                self.declined = Some(message.clone());
                reactions.push(Reaction::Declined(message));
            }
            Some(Event::Closed) => reactions.push(Reaction::Closed),
            // A file that exists is never the thing that needs a place to go,
            // and nothing here asks a classify-only question.
            Some(Event::DestinationNeeded | Event::Classified { .. }) | None => {}
        }
        let (line, byte) = editor.cursor();
        self.caret = (line + 1, column_of(editor.line(line), byte));
        reactions
    }

    /// Applies an undo's or a redo's span to the editor; the editor takes its
    /// whole text when it no longer matched the document.
    fn mirror(&mut self, changed: &Changed, editor: &mut TextEditor) {
        let from = pos_of(changed.span.start());
        match self.old_end(changed, editor) {
            Some(to) => {
                editor.apply(from, to, &changed.text);
                editor.set_cursor(end_of(from, &changed.text));
            }
            None => {
                let text = self.session.display_text().to_owned();
                editor.set_text(&text);
                editor.set_cursor(end_of(from, &changed.text));
            }
        }
    }

    /// Where `changed` ended before it happened, in the editor that still
    /// holds that text: as many lines after it, as many bytes after it on its
    /// line, as the document has now.
    fn old_end(&self, changed: &Changed, editor: &TextEditor) -> Option<Pos> {
        let buffer = self.session.document()?.buffer();
        let end = pos_of(changed.span.end());
        let tail = buffer.line(end.0)?.text().len().checked_sub(end.1)?;
        let lines_after = buffer.line_count() - end.0;
        let line = editor.line_count().checked_sub(lines_after)?;
        let column = editor.line(line).len().checked_sub(tail)?;
        ((line, column) >= pos_of(changed.span.start())).then_some((line, column))
    }

    fn submit(&mut self, job: Job) {
        if self.worker.is_none() {
            let post = Arc::clone(&self.post);
            match DocumentWorker::new(move |completion| post(completion)) {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => {
                    self.declined = Some(format!("{}: {error}", copy::ED_WORKER_FAILED));
                    return;
                }
            }
        }
        if let Some(worker) = &self.worker {
            // A stopped worker only happens while the window closes.
            let _ = worker.submit(job);
        }
    }

    /// The sheet: the name with a dot while dirty, the line over the page,
    /// the page, and the footer; the guarded close over it all.
    pub fn view(&self, cx: &ViewCx<'_>) -> View {
        let size = DialogSize::Sheet {
            max: SHEET_MAX,
            inset: SHEET_INSET,
        };
        let inset = 2.0 * cx.theme.spacing.lg;
        let width = size.width(cx.size.0, cx.theme);
        let height = size.height(cx.size.1).unwrap_or(cx.size.1);
        let room = ((width - inset).max(0.0), (height - inset).max(0.0));
        let state = self.state();
        let scale = &cx.theme.type_scale;
        let text = |size: f32, weight: Weight, role: Role| TextStyle {
            size,
            weight,
            tabular: false,
            role,
        };
        let name = if state.dirty {
            format!("{} •", state.name)
        } else {
            state.name.clone()
        };
        let mut body = view::col(Key::named("sid-ed"))
            .size(room.0, room.1)
            .gap(cx.theme.spacing.sm)
            .child(view::text(
                Key::named("sid-ed-name"),
                &name,
                text(scale.row_title, Weight::Semibold, Role::TextHi),
            ));
        if let Some(error) = self.error_text() {
            body = body.child(view::text(
                Key::named("sid-ed-error"),
                &error,
                text(scale.caption, Weight::Regular, Role::Danger),
            ));
        } else if let Some(conflict) = self.conflict_text() {
            body = body.child(view::text(
                Key::named("sid-ed-conflict"),
                conflict,
                text(scale.caption, Weight::Regular, Role::Warning),
            ));
        }
        let page = view::col(Key::named("sid-ed-card"))
            .fill(Role::ControlFill)
            .radius(cx.theme.radius_md)
            .padding(cx.theme.spacing.md)
            .grow()
            .child(text_editor(editor_key(), EDITOR_ID, scale.body, true));
        let (line, column) = self.caret;
        let mut footer = view::row(Key::named("sid-ed-footer")).gap(cx.theme.spacing.sm);
        footer.style.align_items = AlignItems::CENTER;
        let status = view::text(
            Key::named("sid-ed-status"),
            &format!("{}   {}", copy::ed_caret(line, column), self.status_text()),
            TextStyle {
                tabular: true,
                ..text(scale.caption, Weight::Regular, Role::TextLo)
            },
        )
        .grow();
        let dirty_or_idle = !state.busy;
        let footer = footer.children([
            status,
            button(
                undo_key(),
                copy::ED_UNDO,
                ButtonKind::Cancel,
                state.can_undo,
                cx,
            ),
            button(
                redo_key(),
                copy::ED_REDO,
                ButtonKind::Cancel,
                state.can_redo,
                cx,
            ),
            button(close_key(), copy::ED_CLOSE, ButtonKind::Cancel, true, cx),
            button(
                save_key(),
                copy::ED_SAVE,
                ButtonKind::Main,
                state.dirty && dirty_or_idle,
                cx,
            ),
        ]);
        body = body.child(page).child(footer);
        if state.close_prompt {
            body = body.child(prompt(&state.name, room, cx));
        }
        modal::sized(size, body)
    }
}

/// The guarded close: a scrim over the sheet and a card asking.
fn prompt(name: &str, room: (f32, f32), cx: &ViewCx<'_>) -> View {
    let mut card = view::col(Key::named("sid-ed-prompt-card"))
        .fill(Role::GlassTint)
        .radius(cx.theme.radius_lg)
        .padding(cx.theme.spacing.lg)
        .gap(cx.theme.spacing.lg)
        .width((room.0 - 24.0).clamp(0.0, 420.0)); // style: allow fixed geometry
    card.style.align_items = AlignItems::CENTER;
    let mut buttons = view::row(Key::named("sid-ed-prompt-buttons")).gap(cx.theme.spacing.sm);
    buttons.style.justify_content = JustifyContent::CENTER;
    let card = card.children([
        view::text(
            Key::named("sid-ed-prompt-text"),
            &copy::ed_unsaved(name),
            TextStyle {
                size: cx.theme.type_scale.body,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextHi,
            },
        ),
        buttons.children([
            button(
                prompt_cancel_key(),
                copy::ED_CANCEL,
                ButtonKind::Cancel,
                true,
                cx,
            ),
            button(
                prompt_discard_key(),
                copy::ED_DISCARD,
                ButtonKind::Cancel,
                true,
                cx,
            ),
            button(prompt_save_key(), copy::ED_SAVE, ButtonKind::Main, true, cx),
        ]),
    ]);
    let mut layer = view::col(Key::named("sid-ed-prompt"))
        .fill(Role::Scrim)
        .radius(cx.theme.radius_md)
        .size(room.0, room.1)
        .absolute(0.0, 0.0)
        .child(card);
    layer.style.align_items = AlignItems::CENTER;
    layer.style.justify_content = JustifyContent::CENTER;
    layer
}

fn pos_of(position: Position) -> Pos {
    (position.line, position.column)
}

fn edit_of(change: &EditChange) -> Edit {
    match change {
        EditChange::Insert { at, text } => Edit::Insert {
            at: Position::new(at.0, at.1),
            text: text.clone(),
        },
        EditChange::Delete { from, to } => Edit::Delete {
            span: Span::ordered(Position::new(from.0, from.1), Position::new(to.0, to.1)),
        },
    }
}

/// Where the caret ends after `text` goes in at `at`.
fn end_of(at: Pos, text: &str) -> Pos {
    match text.rsplit_once('\n') {
        Some((head, tail)) => (at.0 + head.matches('\n').count() + 1, tail.len()),
        None => (at.0, at.1 + text.len()),
    }
}

/// The 1-based character column of byte `byte` of `line`.
fn column_of(line: &str, byte: usize) -> usize {
    let end = byte.min(line.len());
    line.get(..end).map_or(1, |head| head.chars().count() + 1)
}

/// The editor position of a UTF-16 offset into the document's text, the
/// unit the session's events count in. Past the end clamps.
fn utf16_to_pos(session: &DocumentSession, editor: &TextEditor, offset: usize) -> Pos {
    let count = editor.line_count();
    let (mut low, mut high) = (0, count);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        if session.line_start_utf16(mid) <= offset {
            low = mid;
        } else {
            high = mid;
        }
    }
    let mut left = offset.saturating_sub(session.line_start_utf16(low));
    let mut column = 0;
    for ch in editor.line(low).chars() {
        if left < ch.len_utf16() {
            break;
        }
        left -= ch.len_utf16();
        column += ch.len_utf8();
    }
    (low, column)
}
