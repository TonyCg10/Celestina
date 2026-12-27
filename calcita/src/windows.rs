//! Document windows: one second window per open PDF (`HashMap<WindowId, _>`),
//! the file read off the loop, the worker's replies, the password and failure
//! faces, the effects a document asks for, and closing with its reading kept.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use calcita_core::reading::Reading;
use calcita_render::OpenError;
use celestina_app::{
    controls::ImageHandle,
    worker::{Delivery, Posts},
    MenuItem, SecondWindowSpec, SecretInput, TickCx, ViewCx, WindowId, WindowInput,
};
use celestina_ui::{view, EditorId, FieldId, Key, UiEvent, View};

use crate::{
    app::Message,
    bar, canvas,
    doc::{DocEffect, DocState, Status},
    edit,
    errors::{self, Failure},
    forms,
    links::{Opener, XdgOpen},
    open::OpenRequest,
    paging,
    password::{self, PasswordAsk},
    recents::Recents,
    search::{self, SEARCH_FIELD},
    tiles::Gpu,
    worker::{Post, Reply},
};

/// A document window's size, and the least it takes. Token candidates.
pub const WINDOW_SIZE: (u32, u32) = (900, 760);
pub const WINDOW_MIN: (u32, u32) = (480, 320);

/// What the document windows ask of the loop (the app's `AppCx`, a recorder
/// under test).
pub trait Desk {
    /// The second window whose input this handler answers; `None` for the
    /// main window's and a worker's.
    fn window(&self) -> Option<WindowId>;
    fn open(&mut self, spec: SecondWindowSpec) -> WindowId;
    fn raise(&mut self, id: WindowId);
    /// Closes `id` without `App::window_closed`.
    fn close(&mut self, id: WindowId);
    fn title(&mut self, id: WindowId, title: &str);
    /// Focus on a node of [`Desk::window`].
    fn focus(&mut self, key: Key);
    fn notice(&mut self, text: String, error: bool);
    fn copy(&mut self, text: String);
    fn field_text(&self, id: FieldId) -> Option<String>;
    /// False while no frame has shown the field.
    fn set_field(&mut self, id: FieldId, text: &str) -> bool;
    /// The editor's text, its changes drained.
    fn editor_text(&mut self, id: EditorId) -> Option<String>;
    /// False while no frame has shown the editor.
    fn set_editor(&mut self, id: EditorId, text: &str) -> bool;
    fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>);
    fn choose_open(&mut self);
    fn redraw(&mut self);
    /// The key (keysym, Shift held) this handler runs for; `None` for a
    /// pointer's.
    fn key_pressed(&self) -> Option<(u32, bool)> {
        None
    }
}

/// One document window.
#[derive(Debug)]
pub struct DocWindow {
    pub path: PathBuf,
    /// The 1-based page asked for, over the stored reading.
    page: Option<usize>,
    /// The file's bytes, kept while a password is asked for.
    bytes: Option<Arc<[u8]>>,
    doc: Option<DocState>,
    password: Option<PasswordAsk>,
    failure: Option<Failure>,
    /// The document reached `Ready` once (recents were touched).
    ready: bool,
    /// What only this window's own handler can do (focus, notice, menu,
    /// a field's text), held from a worker's message or a field not yet shown.
    pub(crate) deferred: Vec<DocEffect>,
}

impl DocWindow {
    pub fn doc(&self) -> Option<&DocState> {
        self.doc.as_ref()
    }

    pub fn doc_mut(&mut self) -> Option<&mut DocState> {
        self.doc.as_mut()
    }

    pub fn password(&self) -> Option<&PasswordAsk> {
        self.password.as_ref()
    }

    /// The card's reason, when the document did not open.
    pub fn failure(&self) -> Option<Failure> {
        self.failure.or_else(|| match self.doc.as_ref()?.status {
            Status::Failed(OpenError::Damaged(_)) => Some(Failure::Damaged),
            Status::Dead => Some(Failure::Stopped),
            _ => None,
        })
    }

    fn name(&self) -> String {
        file_name(&self.path)
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// The spec of the window of `path`.
pub fn spec_for(path: &Path) -> SecondWindowSpec {
    SecondWindowSpec {
        title: file_name(path),
        size: WINDOW_SIZE,
        min_size: Some(WINDOW_MIN),
        input: WindowInput::Controls,
    }
}

/// Collects the uploads a closing document gives back, released on the next
/// frame's `App::images`, where the painter is.
struct Released<'a>(&'a mut Vec<ImageHandle>);

impl Gpu for Released<'_> {
    fn upload(&mut self, _rgba: &[u8], _size: (u32, u32)) -> Option<ImageHandle> {
        None
    }

    fn release(&mut self, image: ImageHandle) {
        self.0.push(image);
    }
}

/// Every document window.
pub struct Windows {
    open: HashMap<WindowId, DocWindow>,
    posts: Posts<Message>,
    opener: Box<dyn Opener>,
    released: Vec<ImageHandle>,
}

impl Default for Windows {
    fn default() -> Self {
        Windows {
            open: HashMap::new(),
            posts: Posts::new(),
            opener: Box::new(XdgOpen),
            released: Vec::new(),
        }
    }
}

impl std::fmt::Debug for Windows {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Windows")
            .field("open", &self.open)
            .field("posts", &self.posts)
            .finish_non_exhaustive()
    }
}

impl Windows {
    /// The way file reads and workers reach the loop; `run`'s setup connects
    /// it.
    pub fn posts(&self) -> Posts<Message> {
        self.posts.clone()
    }

    /// Opens external links with `opener` (tests put their own).
    pub fn set_opener(&mut self, opener: Box<dyn Opener>) {
        self.opener = opener;
    }

    pub fn len(&self) -> usize {
        self.open.len()
    }

    pub fn is_empty(&self) -> bool {
        self.open.is_empty()
    }

    pub fn get(&self, id: WindowId) -> Option<&DocWindow> {
        self.open.get(&id)
    }

    pub fn get_mut(&mut self, id: WindowId) -> Option<&mut DocWindow> {
        self.open.get_mut(&id)
    }

    /// The window showing `path`.
    pub fn of_path(&self, path: &Path) -> Option<WindowId> {
        self.open
            .iter()
            .find(|(_, window)| window.path == path)
            .map(|(id, _)| *id)
    }

    /// Opens `request` in a window of its own, or raises the window that
    /// already shows its file.
    pub fn open(&mut self, request: OpenRequest, desk: &mut dyn Desk) -> WindowId {
        if let Some(id) = self.of_path(&request.path) {
            desk.raise(id);
            return id;
        }
        let id = desk.open(spec_for(&request.path));
        let mut window = DocWindow {
            path: request.path,
            page: request.page,
            bytes: None,
            doc: None,
            password: None,
            failure: None,
            ready: false,
            deferred: Vec::new(),
        };
        if let Err(failure) = self.read(id, window.path.clone()) {
            window.failure = Some(failure);
        }
        self.open.insert(id, window);
        id
    }

    /// Reads `path` on a thread; the bytes come back as [`Message::Read`].
    fn read(&self, id: WindowId, path: PathBuf) -> Result<(), Failure> {
        let deliver = self.posts.delivery().ok_or(Failure::Unreadable)?;
        std::thread::Builder::new()
            .name("calcita-read".to_owned())
            .spawn(move || {
                let bytes = std::fs::read(&path)
                    .map(Arc::from)
                    .map_err(|error| Failure::of_read(&error));
                deliver(Message::Read { window: id, bytes });
            })
            .map(|_| ())
            .map_err(|_| Failure::Unreadable)
    }

    /// How the worker of window `id` answers.
    fn post_for(&self, id: WindowId) -> Option<Post> {
        let deliver: Mutex<Delivery<Message>> = Mutex::new(self.posts.delivery()?);
        Some(Arc::new(move |reply: Reply| {
            let deliver = deliver.lock().unwrap_or_else(PoisonError::into_inner);
            deliver(Message::Reply(id, reply));
        }))
    }

    /// Starts the document of window `id` from its bytes, with `password`.
    fn start(&mut self, id: WindowId, password: String, recents: &Recents) {
        let post = self.post_for(id);
        let Some(window) = self.open.get_mut(&id) else {
            crate::worker::wipe(password);
            return;
        };
        let (Some(bytes), Some(post)) = (window.bytes.clone(), post) else {
            crate::worker::wipe(password);
            window.failure = Some(Failure::Unreadable);
            return;
        };
        let mut doc = DocState::open(window.path.clone(), bytes, password, post);
        let mut reading = recents.reading_for(&window.path).unwrap_or_default();
        if let Some(page) = window.page {
            reading.page = u32::try_from(page).unwrap_or(u32::MAX);
        }
        doc.restore(reading);
        window.doc = Some(doc);
    }

    /// The bytes of window `id`'s file were read, or not.
    pub fn read_done(
        &mut self,
        id: WindowId,
        bytes: Result<Arc<[u8]>, Failure>,
        recents: &Recents,
        desk: &mut dyn Desk,
    ) {
        let Some(window) = self.open.get_mut(&id) else {
            return;
        };
        match bytes {
            Ok(bytes) => {
                window.bytes = Some(bytes);
                self.start(id, String::new(), recents);
            }
            Err(failure) => window.failure = Some(failure),
        }
        desk.redraw();
    }

    /// A reply of window `id`'s worker.
    pub fn reply(
        &mut self,
        id: WindowId,
        reply: Reply,
        recents: &mut Recents,
        desk: &mut dyn Desk,
    ) {
        let Some(window) = self.open.get_mut(&id) else {
            return;
        };
        let Some(doc) = window.doc.as_mut() else {
            return;
        };
        if doc.take(reply) {
            desk.redraw();
        }
        let (status, reading) = (doc.status.clone(), doc.reading());
        match status {
            Status::Ready if !window.ready => {
                window.ready = true;
                window.password = None;
                window.bytes = None;
                recents.record(&window.path, reading);
            }
            Status::Failed(OpenError::PasswordRequired) => {
                window.doc = None;
                window.password.get_or_insert_with(|| PasswordAsk::new(id));
            }
            Status::Failed(OpenError::WrongPassword) => {
                window.doc = None;
                window
                    .password
                    .get_or_insert_with(|| PasswordAsk::new(id))
                    .wrong = true;
            }
            _ => {}
        }
        self.drain(id, recents, desk);
    }

    /// Tries `password` on window `id`'s document; the dialog stays until the
    /// worker answers.
    pub fn try_password(&mut self, id: WindowId, password: String, recents: &Recents) {
        let asked = self.open.get(&id).is_some_and(|w| w.password.is_some());
        if !asked || password.is_empty() {
            crate::worker::wipe(password);
            return;
        }
        self.start(id, password, recents);
    }

    /// The field of a password dialog keyed `key`.
    pub fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        self.open
            .values_mut()
            .filter_map(|window| window.password.as_mut())
            .find(|ask| ask.key() == key)
            .map(PasswordAsk::input)
    }

    /// The window whose password field is keyed `key`.
    pub fn of_secret(&self, key: Key) -> Option<WindowId> {
        self.open
            .iter()
            .find(|(_, window)| window.password.as_ref().is_some_and(|a| a.key() == key))
            .map(|(id, _)| *id)
    }

    /// The window `id`'s face: the document, the failure card, or a blank
    /// page while the file is read or a password is asked for.
    pub fn view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        let window = self.open.get(&id)?;
        if let Some(failure) = window.failure() {
            return Some(errors::window_view(failure, cx));
        }
        Some(match &window.doc {
            Some(doc) => canvas::document_view(doc, cx),
            None => view::col(canvas::document_key()).size(cx.size.0, cx.size.1),
        })
    }

    /// The password or unsaved dialog over window `id`.
    pub fn modal(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        let window = self.open.get(&id)?;
        if let Some(ask) = window.password.as_ref() {
            return Some(ask.view(&window.name(), cx));
        }
        edit::question_view(window.doc.as_ref()?, &window.name(), cx)
    }

    /// Whether some window asks about unsaved changes.
    pub fn asking_unsaved(&self) -> bool {
        self.open
            .values()
            .filter_map(|window| window.doc.as_ref())
            .any(|doc| doc.edit.asking.is_some())
    }

    /// Escape or the scrim over window `id`'s dialog: the password window
    /// goes; the unsaved question is taken back.
    pub fn dismissed(&mut self, id: WindowId, recents: &mut Recents, desk: &mut dyn Desk) {
        let Some(window) = self.open.get_mut(&id) else {
            return;
        };
        if window.password.is_some() {
            self.close(id, recents, desk);
        } else if window.doc.as_mut().is_some_and(edit::dismiss) {
            desk.redraw();
        }
    }

    /// An event of window `id`.
    pub fn event(
        &mut self,
        id: WindowId,
        ev: &UiEvent,
        recents: &mut Recents,
        desk: &mut dyn Desk,
    ) {
        let Some(window) = self.open.get_mut(&id) else {
            return;
        };
        // A field that changed already holds what the person typed.
        window.deferred.retain(|effect| !matches!((effect, ev), (DocEffect::SetField(f, _), UiEvent::FieldChanged(g)) if f == g));
        if window.failure().is_some() {
            match ev {
                UiEvent::Click(key) | UiEvent::Activate(key) if *key == errors::close_key() => {
                    self.close(id, recents, desk);
                }
                UiEvent::Click(key) | UiEvent::Activate(key) if *key == errors::other_key() => {
                    desk.choose_open();
                }
                _ => {}
            }
            return;
        }
        if let Some(ask) = window.password.as_mut() {
            match ev {
                UiEvent::Click(key) if *key == password::cancel_key() => {
                    self.close(id, recents, desk);
                }
                UiEvent::Click(key) | UiEvent::Activate(key)
                    if *key == password::open_key() || *key == ask.key() =>
                {
                    if let Some(password) = ask.take() {
                        self.try_password(id, password, recents);
                    }
                    desk.redraw();
                }
                _ => {}
            }
            return;
        }
        let Some(doc) = window.doc.as_mut() else {
            return;
        };
        let changed = match ev {
            UiEvent::FieldChanged(field) if *field == SEARCH_FIELD => {
                let text = desk.field_text(SEARCH_FIELD).unwrap_or_default();
                search::search_for(doc, &text)
            }
            UiEvent::FieldChanged(field) if *field == bar::PAGE_FIELD => {
                let text = desk.field_text(bar::PAGE_FIELD).unwrap_or_default();
                paging::typed(doc, &text);
                false
            }
            UiEvent::FieldChanged(field) if *field == forms::FORM_FIELD => {
                let text = desk.field_text(forms::FORM_FIELD).unwrap_or_default();
                forms::typed(doc, &text);
                true
            }
            UiEvent::EditorChanged(editor) if *editor == edit::CARD_EDITOR => {
                let text = desk.editor_text(edit::CARD_EDITOR).unwrap_or_default();
                edit::card_typed(doc, &text);
                false
            }
            UiEvent::EditorChanged(editor) if *editor == forms::FORM_EDITOR => {
                let text = desk.editor_text(forms::FORM_EDITOR).unwrap_or_default();
                forms::typed(doc, &text);
                true
            }
            UiEvent::Activate(key) if *key == canvas::canvas_key() => {
                paging::activate_by(doc, desk.key_pressed())
            }
            _ => canvas::react(doc, ev),
        };
        if changed {
            desk.redraw();
        }
        let deferred = self
            .open
            .get_mut(&id)
            .map(|window| std::mem::take(&mut window.deferred))
            .unwrap_or_default();
        self.apply(id, deferred, recents, desk);
        self.drain(id, recents, desk);
    }

    /// A shortcut fired in window `id`.
    pub fn shortcut(
        &mut self,
        id: WindowId,
        shortcut: u16,
        focused: Option<Key>,
        recents: &mut Recents,
        desk: &mut dyn Desk,
    ) {
        let Some(doc) = self.open.get_mut(&id).and_then(|w| w.doc.as_mut()) else {
            return;
        };
        if canvas::shortcut(doc, shortcut, focused) {
            desk.redraw();
        }
        self.drain(id, recents, desk);
    }

    /// Whether the registered shortcut `shortcut` takes its key in window
    /// `id` (`None`: the main one); see `App::claims_shortcut`.
    pub fn claims(
        &self,
        id: Option<WindowId>,
        shortcut: u16,
        focused: Option<Key>,
        text_focused: bool,
    ) -> bool {
        let doc = id
            .and_then(|id| self.open.get(&id))
            .and_then(|w| w.doc.as_ref());
        canvas::claims(doc, shortcut, focused, text_focused)
    }

    /// Window `id` got the keyboard focus: a file changed meanwhile is told.
    pub fn activated(&mut self, id: WindowId, recents: &mut Recents, desk: &mut dyn Desk) {
        let Some(doc) = self.open.get_mut(&id).and_then(|w| w.doc.as_mut()) else {
            return;
        };
        if edit::check_disk(doc) {
            desk.redraw();
        }
        self.drain(id, recents, desk);
    }

    /// Item `index` of the save menu of window `id` was picked.
    pub fn menu_picked(
        &mut self,
        id: WindowId,
        index: usize,
        recents: &mut Recents,
        desk: &mut dyn Desk,
    ) {
        let Some(doc) = self.open.get_mut(&id).and_then(|w| w.doc.as_mut()) else {
            return;
        };
        if edit::menu_picked(doc, index) {
            desk.redraw();
        }
        self.drain(id, recents, desk);
    }

    /// The compositor asks to close window `id`: whether it may close now
    /// (else the unsaved question is up and its answer closes it).
    pub fn close_requested(
        &mut self,
        id: WindowId,
        recents: &mut Recents,
        desk: &mut dyn Desk,
    ) -> bool {
        let Some(doc) = self.open.get_mut(&id).and_then(|w| w.doc.as_mut()) else {
            return true;
        };
        if edit::close_requested(doc) {
            return true;
        }
        desk.redraw();
        self.drain(id, recents, desk);
        false
    }

    /// Window `id` is gone: its reading is recorded and its worker freed.
    pub fn closed(&mut self, id: WindowId, recents: &mut Recents) {
        let Some(window) = self.open.remove(&id) else {
            return;
        };
        let Some(mut doc) = window.doc else {
            return;
        };
        if window.ready {
            recents.record(&doc.path, doc.reading());
        }
        doc.release_all(&mut Released(&mut self.released));
        // Dropping the document stops its worker and wipes its password.
        drop(doc);
    }

    /// Closes window `id` from here (no `App::window_closed` follows).
    fn close(&mut self, id: WindowId, recents: &mut Recents, desk: &mut dyn Desk) {
        self.closed(id, recents);
        desk.close(id);
    }

    /// Carries out what window `id`'s document asked for.
    fn drain(&mut self, id: WindowId, recents: &mut Recents, desk: &mut dyn Desk) {
        let Some(doc) = self.open.get_mut(&id).and_then(|w| w.doc.as_mut()) else {
            return;
        };
        let effects = doc.take_effects();
        self.apply(id, effects, recents, desk);
    }

    fn apply(
        &mut self,
        id: WindowId,
        effects: Vec<DocEffect>,
        recents: &mut Recents,
        desk: &mut dyn Desk,
    ) {
        if effects.is_empty() {
            return;
        }
        let here = desk.window() == Some(id);
        let mut close = false;
        for effect in effects {
            let Some(window) = self.open.get_mut(&id) else {
                return;
            };
            match effect {
                DocEffect::Copy(text) => desk.copy(text),
                DocEffect::OpenExternal(url) => {
                    // A link whose opener did not start opens nothing; the
                    // person can follow it again.
                    let _ = self.opener.open(&url);
                }
                DocEffect::Moved(path) => {
                    desk.title(id, &file_name(&path));
                    if let Some(doc) = &window.doc {
                        recents.record(&path, doc.reading());
                    }
                    window.path = path;
                }
                DocEffect::Close => close = true,
                other if !here => window.deferred.push(other),
                DocEffect::Focus(key) => desk.focus(key),
                DocEffect::Notice { text, error } => desk.notice(text, error),
                DocEffect::SaveMenu(anchor) => desk.open_menu(anchor, edit::save_menu()),
                DocEffect::SetField(field, text) => {
                    if !desk.set_field(field, &text) {
                        window.deferred.push(DocEffect::SetField(field, text));
                    }
                }
                DocEffect::SetEditor(editor, text) => {
                    if !desk.set_editor(editor, &text) {
                        window.deferred.push(DocEffect::SetEditor(editor, text));
                    }
                }
            }
        }
        if close {
            self.close(id, recents, desk);
        }
        desk.redraw();
    }

    /// Before a frame of window `id`: its canvas follows the layout, the
    /// glide and the watchdog, and an editor shown since gets its text.
    pub fn tick(&mut self, id: WindowId, cx: &mut TickCx<'_>) {
        let Some(window) = self.open.get_mut(&id) else {
            return;
        };
        if let Some(doc) = window.doc.as_mut() {
            doc.follow(cx);
        }
        window.deferred.retain(|effect| match effect {
            DocEffect::SetEditor(editor, text) => match cx.editor_mut(*editor) {
                Some(shown) => {
                    shown.set_text(text);
                    cx.redraw();
                    false
                }
                None => true,
            },
            _ => true,
        });
    }

    /// Before each frame: the uploads of closed documents go, and every
    /// document's tiles go up.
    pub fn images(&mut self, gpu: &mut impl Gpu) {
        for handle in self.released.drain(..) {
            gpu.release(handle);
        }
        for doc in self.open.values_mut().filter_map(|w| w.doc.as_mut()) {
            doc.images(gpu);
        }
    }

    /// The readings of the open documents (the tests').
    pub fn reading(&self, id: WindowId) -> Option<Reading> {
        self.open.get(&id)?.doc.as_ref().map(DocState::reading)
    }
}
