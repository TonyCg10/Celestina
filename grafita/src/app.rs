//! The window: the top bar, the page of the active tab and the status line;
//! what a click, a key, a drag or the file dialog asks of the tabs.

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Duration};

use celestina_app::{
    controls::{card, text_editor},
    App, AppCx, Key, Notice, NoticeKind, ScrollState, TickCx, UiEvent, View, ViewCx, WindowOptions,
    DROP_URI_LIST,
};
use celestina_paint::IconThemes;
use celestina_syntax::Grammars;
use celestina_ui::view;
use grafita_core::Completion;

pub use crate::tabs::Tab;
use crate::{
    banner,
    close::{self, Answer, Closing, Step},
    copy,
    document::Document,
    drop,
    find::{self, Card, Find, Search},
    keys,
    preferences::Settings,
    start,
    status::{self, Status},
    tabs::{self, Tabs},
    topbar::{self, Action, Bar},
};

/// How the window opens, and the smallest it may become.
const OPEN_SIZE: (u32, u32) = (900, 640);
const MIN_SIZE: (u32, u32) = (480, 320);

/// The bit that marks an open dialog's tag, whose other bits are the id of
/// the tab that asked; a save dialog's tag is its tab's id alone.
pub(crate) const OPEN_TAG: u32 = 1 << 31;

mod documents;
#[cfg(test)]
mod documents_tests;
mod finding;
#[cfg(test)]
mod finding_tests;

pub use documents::Editors;

/// What a worker or another launch tells the loop.
pub enum Message {
    /// A second launch with no paths: raise the window.
    Activate,
    /// A second launch (or the first) with paths: open them.
    Open(Vec<PathBuf>),
    /// The document worker of the tab `.0` answered.
    Completion(u32, Completion),
    /// The compiled-in grammars are ready (loaded off the loop).
    Grammars(Arc<Grammars>),
    /// The recent documents that still exist, newest first.
    Recents(Vec<PathBuf>),
}

/// Hands a message to the loop from any thread.
pub type Poster = Arc<dyn Fn(Message) + Send + Sync>;

/// How the window opens: the options of its first frame.
pub fn window_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: crate::activation::NAME.0,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: keys::shortcuts(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: Some(DROP_URI_LIST),
    }
}

/// What the loop is asked to do after a reaction, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    Redraw,
    Raise,
    Quit,
    Focus(Key),
    /// The open dialog, several files.
    ChooseOpen,
    /// The save dialog for the tab: its name and the folder to start in.
    ChooseSave {
        tab: u32,
        name: String,
        folder: Option<PathBuf>,
    },
    /// Save the tab to its file ([`Grafita::save`]).
    Save(u32),
    /// Save the tab to the file the dialog chose.
    SaveAs(u32, PathBuf),
    /// The save dialog of the tab was dismissed outside a close.
    SaveCancelled(u32),
    /// A short message over the window's lower edge.
    Notice(String),
    Undo,
    Redo,
    /// A find, replace or go-to-line request for the active document.
    Search(Search),
    /// Drag the tab keyed so; its bytes name it for the drop.
    StartDrag {
        key: Key,
        bytes: Vec<u8>,
    },
}

/// The editor window.
pub struct Grafita {
    tabs: Tabs,
    closing: Closing,
    status: Status,
    recents: Vec<PathBuf>,
    /// The core's words for the file that did not open, under the new-tab
    /// page's verbs.
    refusal: Option<String>,
    find: Find,
    /// The tab being dragged to a new place.
    dragging: Option<u32>,
    /// Files from elsewhere hover over the window.
    files_hovering: bool,
    /// One per tab that shows a document, keyed by tab id.
    docs: HashMap<u32, Document>,
    post: Poster,
    /// Where opened files are remembered; `None` remembers nothing.
    recent_store: Option<PathBuf>,
    grammars: Option<Arc<Grammars>>,
    settings: Settings,
    /// The new-tab page's list of recent documents.
    recents_scroll: ScrollState,
}

impl Grafita {
    /// A window with one tab per path of `paths`, or one new-tab page when
    /// there are none. The last tab is the active one.
    pub fn new(paths: Vec<PathBuf>) -> Grafita {
        Grafita::with(paths, Arc::new(|_| {}), Settings::at(None), None)
    }

    /// A window whose workers answer through `post`, with `settings`, that
    /// remembers opened files in `recent_store`.
    pub fn with(
        paths: Vec<PathBuf>,
        post: Poster,
        settings: Settings,
        recent_store: Option<PathBuf>,
    ) -> Grafita {
        Grafita {
            tabs: Tabs::new(paths),
            closing: Closing::default(),
            status: Status::default(),
            recents: Vec::new(),
            refusal: None,
            find: Find::default(),
            dragging: None,
            files_hovering: false,
            docs: HashMap::new(),
            post,
            recent_store,
            grammars: None,
            settings,
            recents_scroll: ScrollState::new(),
        }
    }

    /// The tabs, left to right.
    pub fn tabs(&self) -> &[Tab] {
        self.tabs.list()
    }

    /// The index of the active tab.
    pub fn active(&self) -> usize {
        self.tabs.active()
    }

    /// The tab the dialog asks about.
    pub fn asking(&self) -> Option<u32> {
        self.closing.asking()
    }

    pub fn status(&self) -> &Status {
        &self.status
    }

    pub fn recents(&self) -> &[PathBuf] {
        &self.recents
    }

    /// Opens a tab for each path not already open and makes the last of
    /// `paths` the active one; a path already open is only focused. True when
    /// `paths` was not empty.
    pub fn open(&mut self, paths: Vec<PathBuf>) -> bool {
        self.tabs.open(paths)
    }

    /// The recent documents the new-tab page lists: what `grafita-core`
    /// answered, newest first, existing files only.
    pub fn set_recents(&mut self, recents: Vec<PathBuf>) {
        self.recents = recents;
        // A shorter list would show the old offset for one frame.
        self.recents_scroll = ScrollState::new();
    }

    /// Words under the new-tab page's verbs for a file that did not open.
    pub fn set_refusal(&mut self, refusal: Option<String>) {
        self.refusal = refusal;
    }

    /// The tab `id` is dirty or clean; the session's word.
    pub fn set_dirty(&mut self, id: u32, dirty: bool) {
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.dirty = dirty;
        }
    }

    /// A save of the tab `id` began or ended.
    pub fn set_saving(&mut self, id: u32, saving: bool) {
        if let Some(tab) = self.tabs.get_mut(id) {
            tab.saving = saving;
        }
    }

    /// The save of the tab `id` that [`Grafita::save`] began ended; a close
    /// waiting for it goes on, or stops when it failed.
    pub fn finish_save(&mut self, id: u32, saved: bool) -> Vec<Effect> {
        self.set_saving(id, false);
        if saved {
            self.set_dirty(id, false);
        }
        let steps = self.closing.saved(id, saved);
        let mut effects = self.run(steps);
        effects.push(Effect::Redraw);
        effects
    }

    fn run(&mut self, steps: Vec<Step>) -> Vec<Effect> {
        let mut effects = Vec::new();
        for step in steps {
            match step {
                Step::Asked(_) => {}
                Step::Close(id) => self.tabs.close(id),
                Step::Save(id) => effects.push(Effect::Save(id)),
                Step::Choose(id) => effects.push(Effect::ChooseSave {
                    tab: id,
                    name: self.tabs.get(id).map(Tab::title).unwrap_or_default(),
                    folder: None,
                }),
                Step::Path(id, path) => effects.push(Effect::SaveAs(id, path)),
                Step::Quit => effects.push(Effect::Quit),
            }
        }
        effects.push(Effect::Redraw);
        effects
    }

    /// The window is asked to close: ask about each dirty tab, then quit.
    pub fn react_close_requested(&mut self) -> Vec<Effect> {
        let steps = self.closing.quit(&self.tabs);
        self.run(steps)
    }

    /// The file dialog asked under `tag` is over with `paths` (none when it
    /// was dismissed).
    pub fn react_chosen(&mut self, tag: u32, paths: Vec<PathBuf>) -> Vec<Effect> {
        if tag & OPEN_TAG != 0 {
            // The page that asked takes the file, even if another tab came
            // forward while the dialog was up.
            let asker = tag & !OPEN_TAG;
            if let Some(at) = self
                .tabs
                .list()
                .iter()
                .position(|tab| tab.id == asker && !tab.document)
            {
                self.tabs.activate(at);
            }
            self.refusal = None;
            self.tabs.open_here(paths);
            return vec![Effect::Redraw];
        }
        if self.closing.saving() != Some(tag) {
            return match paths.into_iter().next() {
                Some(path) => vec![Effect::SaveAs(tag, path)],
                None => vec![Effect::SaveCancelled(tag)],
            };
        }
        let steps = self.closing.chosen(tag, paths);
        self.run(steps)
    }

    /// The dialog's Escape or a click on the scrim.
    pub fn react_dismissed(&mut self) -> Vec<Effect> {
        self.closing.cancel();
        vec![Effect::Redraw]
    }

    /// A shortcut of [`keys`].
    pub fn react_shortcut(&mut self, id: u16) -> Vec<Effect> {
        match id {
            keys::NEW_TAB => self.pressed_action(Action::NewTab),
            keys::SAVE => self.pressed_action(Action::Save),
            keys::UNDO => self.pressed_action(Action::Undo),
            keys::REDO => self.pressed_action(Action::Redo),
            keys::FIND => self.pressed_action(Action::Find),
            keys::REPLACE => self.show_replace(),
            keys::GO_TO_LINE => self.toggle_line(),
            keys::FIND_NEXT => self.step(Search::Next),
            keys::FIND_PREVIOUS | keys::FIND_PREVIOUS_ENTER => self.step(Search::Previous),
            keys::CLOSE_TAB => match self.tabs.current().map(|tab| tab.id) {
                Some(id) => self.close_tab(id),
                None => Vec::new(),
            },
            keys::NEXT_TAB | keys::PREVIOUS_TAB => {
                self.tabs.cycle(id == keys::NEXT_TAB);
                vec![Effect::Redraw]
            }
            keys::QUIT => self.react_close_requested(),
            keys::TEXT_LARGER => self.text_size(1),
            keys::TEXT_SMALLER => self.text_size(-1),
            keys::WRAP => {
                if self.settings.toggle_wrap() {
                    vec![Effect::Redraw]
                } else {
                    Vec::new()
                }
            }
            _ => Vec::new(),
        }
    }

    fn close_tab(&mut self, id: u32) -> Vec<Effect> {
        let steps = self.closing.close_tab(&self.tabs, id);
        self.run(steps)
    }

    fn pressed_action(&mut self, action: Action) -> Vec<Effect> {
        let current = self.tabs.current();
        let editing = current.is_some_and(|tab| tab.document);
        match action {
            Action::NewTab => {
                self.tabs.add_page();
                vec![Effect::Redraw]
            }
            Action::Undo if editing => vec![Effect::Undo],
            Action::Redo if editing => vec![Effect::Redo],
            Action::Find if editing => self.toggle_find(),
            Action::Save => match current {
                Some(tab) if tab.dirty && !tab.saving => vec![Effect::Save(tab.id)],
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn pressed(&mut self, key: Key) -> Vec<Effect> {
        if let Some(answer) = Answer::of(key) {
            let steps = self.closing.answer(&self.tabs, answer);
            let mut effects = self.run(steps);
            // The dialog stays up for the next tab, so its opening focus does
            // not run again.
            if answer == Answer::Discard && self.closing.asking().is_some() {
                effects.push(Effect::Focus(close::save_key()));
            }
            return effects;
        }
        if let Some(action) = Action::of(key) {
            return self.pressed_action(action);
        }
        if key == start::open_key() {
            return vec![Effect::ChooseOpen];
        }
        if key == start::new_key() {
            return match self.tabs.current_mut() {
                Some(tab) => {
                    tab.document = true;
                    vec![Effect::Redraw, Effect::Focus(tabs::editor_key(tab.id))]
                }
                None => Vec::new(),
            };
        }
        if let Some(path) = start::recent_of(key, &self.recents) {
            self.refusal = None;
            self.tabs.open_here(vec![path.to_path_buf()]);
            return vec![Effect::Redraw];
        }
        let Some(id) = self.tabs.owner_of(key) else {
            return Vec::new();
        };
        if key == tabs::close_key(id) {
            return self.close_tab(id);
        }
        if let Some(at) = self.tabs.index_of(id) {
            self.tabs.activate(at);
        }
        vec![Effect::Redraw]
    }

    /// What `ev` asks of the window, as effects (the tests' way in).
    pub fn react_event(&mut self, ev: &UiEvent) -> Vec<Effect> {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key),
            UiEvent::MiddleClick(key) => match self.tabs.owner_of(*key) {
                Some(id) => self.close_tab(id),
                None => Vec::new(),
            },
            UiEvent::Scroll(key, dx, dy) if self.tabs.owner_of(*key).is_some() => {
                self.tabs.scroll(dx + dy);
                vec![Effect::Redraw]
            }
            // The editor hands on only a Ctrl wheel: the text size.
            UiEvent::Scroll(key, _, dy) if self.is_editor_key(*key) => {
                self.text_size(if *dy < 0.0 { 1 } else { -1 })
            }
            // The new-tab page scrolls only its list of recent documents: a
            // wheel over the bar's buttons or the verbs moves nothing.
            UiEvent::Scroll(key, _, dy)
                if self.start_shown()
                    && Action::of(*key).is_none()
                    && ![start::open_key(), start::new_key()].contains(key) =>
            {
                if self.recents_scroll.wheel(*dy) {
                    vec![Effect::Redraw]
                } else {
                    Vec::new()
                }
            }
            UiEvent::DragStart(key) => match self.tabs.owner_of(*key) {
                Some(id) => {
                    self.dragging = Some(id);
                    vec![Effect::StartDrag {
                        key: *key,
                        bytes: format!("grafita-tab:{id}\r\n").into_bytes(),
                    }]
                }
                None => Vec::new(),
            },
            UiEvent::DragEnded { .. } => {
                self.dragging = None;
                Vec::new()
            }
            UiEvent::DropHover { key } => {
                let hovering = key.is_some() && self.dragging.is_none();
                if hovering == self.files_hovering {
                    return Vec::new();
                }
                self.files_hovering = hovering;
                vec![Effect::Redraw]
            }
            UiEvent::Dropped { key, bytes } => {
                self.files_hovering = false;
                let moved = self.dragging.take();
                match (moved, self.tabs.owner_of(*key)) {
                    (Some(id), Some(target)) => {
                        self.tabs.move_to(id, target);
                        vec![Effect::Redraw]
                    }
                    (Some(_), None) => Vec::new(),
                    (None, _) => self.dropped_files(bytes),
                }
            }
            _ => Vec::new(),
        }
    }

    fn apply(&mut self, effects: Vec<Effect>, cx: &mut AppCx<'_>) {
        for effect in self.settle(effects, cx) {
            match effect {
                Effect::Redraw => cx.redraw(),
                Effect::Raise => cx.activate(),
                Effect::Quit => cx.quit(),
                Effect::Focus(key) => cx.focus(key),
                Effect::ChooseOpen => {
                    let asker = self.tabs.current().map_or(0, |tab| tab.id);
                    cx.choose_open(true, OPEN_TAG | asker);
                }
                Effect::ChooseSave { tab, name, folder } => {
                    cx.choose_save(&name, folder.as_deref(), tab);
                }
                Effect::StartDrag { key, bytes } => {
                    cx.start_drag(key, DROP_URI_LIST, bytes);
                }
                Effect::Notice(text) => cx.show_notice(Notice {
                    icon: "circle-alert",
                    text,
                    kind: NoticeKind::Info,
                }),
                // `settle` has run these.
                Effect::Save(_)
                | Effect::SaveAs(..)
                | Effect::SaveCancelled(_)
                | Effect::Undo
                | Effect::Redo
                | Effect::Search(_) => {}
            }
        }
    }

    fn text_size(&mut self, steps: i32) -> Vec<Effect> {
        if self.settings.nudge(steps) {
            vec![Effect::Redraw]
        } else {
            Vec::new()
        }
    }

    /// The active tab shows the new-tab page.
    fn start_shown(&self) -> bool {
        self.tabs.current().is_some_and(|tab| !tab.document)
    }

    fn is_editor_key(&self, key: Key) -> bool {
        self.tabs
            .list()
            .iter()
            .any(|tab| tab.document && key == tabs::editor_key(tab.id))
    }

    /// Files dropped from elsewhere: local ones open, the rest are counted.
    fn dropped_files(&mut self, bytes: &[u8]) -> Vec<Effect> {
        let dropped = drop::read(bytes);
        let mut effects = Vec::new();
        if self.tabs.open_here(dropped.paths) {
            effects.push(Effect::Redraw);
        }
        if dropped.refused > 0 {
            effects.push(Effect::Notice(copy::drop_ignored(dropped.refused)));
        }
        effects
    }

    /// The page of the active tab: its text on the plate, or the new-tab
    /// page. Every document tab's editor stays in the tree, hidden behind the
    /// others, so its text, caret and scroll outlive a switch. Anything that
    /// floats over the text (the find card, the conflict banner) is added to
    /// the page, which is a positioning box.
    fn page(&self, cx: &ViewCx<'_>) -> View {
        let current = self.tabs.current().map(|tab| tab.id);
        let font_px = self.settings.font_size() as f32;
        let wrap = self.settings.wrap();
        let mut page = view::col(Key::named("grafita-page")).grow();
        page.style.position = taffy::Position::Relative;
        let editors = self
            .tabs
            .list()
            .iter()
            .filter(|tab| tab.document)
            .map(|tab| {
                let shown = Some(tab.id) == current;
                text_editor(tabs::editor_key(tab.id), tab.editor, font_px, wrap).hidden(!shown)
            })
            .collect();
        self.over_plate(cx, page.child(self.plate(cx, editors)))
    }

    /// The plate every tab's editor sits on: one card, hidden with its
    /// editors while the start page shows, so a switch rebuilds nothing.
    fn plate(&self, cx: &ViewCx<'_>, editors: Vec<View>) -> View {
        let margin = taffy::LengthPercentageAuto::length(cx.theme.metrics.window_margin);
        let mut plate = card(plate_key(), editors, cx)
            .grow()
            .hidden(!self.tabs.current().is_some_and(|tab| tab.document));
        plate.style.margin.left = margin;
        plate.style.margin.right =
            taffy::LengthPercentageAuto::length(celestina_app::page::content_end(cx.theme));
        plate.style.margin.bottom = margin;
        plate
    }

    /// The cards that float over the plate, or the start page, added to
    /// `page` (a positioning box).
    fn over_plate(&self, cx: &ViewCx<'_>, mut page: View) -> View {
        match self.tabs.current() {
            Some(tab) if tab.document => {
                let conflict = self.docs.get(&tab.id).and_then(Document::conflict_text);
                if let Some(text) = conflict {
                    page = page.child(banner::view(cx, text));
                }
                match self.find.card {
                    Card::Find => page.child(find::view(cx, &self.find, self.tally(tab.id))),
                    Card::Line => page.child(find::line_view(cx, &self.find)),
                    Card::Closed => page,
                }
            }
            _ => page.child(start::view(
                cx,
                &self.recents,
                self.refusal.as_deref(),
                &self.recents_scroll,
            )),
        }
    }
}

/// The plate the editors sit on.
pub fn plate_key() -> Key {
    Key::named("grafita-plate")
}

impl App for Grafita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let current = self.tabs.current();
        let state = current
            .filter(|tab| tab.document)
            .and_then(|tab| self.docs.get(&tab.id))
            .map(|doc| doc.state());
        let bar = Bar {
            editing: current.is_some_and(|tab| tab.document),
            can_undo: state.is_some_and(|state| state.can_undo),
            can_redo: state.is_some_and(|state| state.can_redo),
            find_open: self.find.card == Card::Find,
            dirty: current.is_some_and(|tab| tab.dirty),
            saving: current.is_some_and(|tab| tab.saving),
        };
        let mut root = view::col(Key::named("grafita-root"))
            .size(cx.size.0, cx.size.1)
            .child(topbar::view(cx, &self.tabs, bar))
            .child(self.page(cx));
        if bar.editing {
            root = root.child(status::view(
                cx.theme,
                &self.status,
                self.settings.font_size(),
            ));
        }
        if self.files_hovering {
            root = root.child(drop::hover_view(cx));
        }
        root
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if let UiEvent::EditorChanged(id) = ev {
            let effects = self.editor_changed(id, cx);
            self.apply(effects, cx);
            return;
        }
        let texts = |id| cx.field_text(id).map(str::to_owned);
        let effects = match self.react_find_event(&ev, &texts) {
            Some(effects) => effects,
            None => self.react_event(&ev),
        };
        self.apply(effects, cx);
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        let effects = self.react_message(msg, cx);
        self.apply(effects, cx);
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        if self.start_shown() {
            self.recents_scroll.follow(start::list_key(), cx);
        }
        if self.colour_tick(cx) {
            cx.redraw();
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if id == keys::FIND_PREVIOUS_ENTER && !cx.focused().is_some_and(find::in_card) {
            // Outside the card the key is the editor's: a new line.
            let effects = self.new_line(cx);
            self.apply(effects, cx);
            return;
        }
        let effects = self.react_shortcut(id);
        self.apply(effects, cx);
    }

    fn close_requested(&mut self, cx: &mut AppCx<'_>) {
        let effects = self.react_close_requested();
        self.apply(effects, cx);
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let id = self.closing.asking()?;
        let name = self.tabs.get(id)?.title();
        Some(close::dialog(cx, &name))
    }

    fn modal_focus(&self) -> Option<Key> {
        self.closing.asking().map(|_| close::save_key())
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        let effects = self.react_dismissed();
        self.apply(effects, cx);
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        let effects = self.react_chosen(tag, paths);
        self.apply(effects, cx);
    }

    fn accepts_drop(&self, key: Key) -> bool {
        match self.dragging {
            Some(_) => self.tabs.owner_of(key).is_some(),
            // Files from elsewhere land anywhere on the page.
            None => {
                key == Key::named("grafita-page") || key == plate_key() || self.is_editor_key(key)
            }
        }
    }

    /// Copied text carries the document's own line breaks.
    fn editor_newline(&self, id: celestina_ui::EditorId) -> &'static str {
        self.tabs
            .list()
            .iter()
            .find(|tab| tab.editor == id)
            .and_then(|tab| self.docs.get(&tab.id))
            .and_then(|doc| doc.session().document())
            .map_or("\n", |document| {
                document.buffer().dominant_newline().as_str()
            })
    }
}
