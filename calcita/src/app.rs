//! The main window (the empty page and the recents) and the `App` that hangs
//! every document in a window of its own ([`Windows`]).

use std::{path::PathBuf, sync::Arc, time::Duration};

use calcita_core::recent::RecentStore;
use celestina_app::{
    worker::Posts, App, AppCx, ImageCx, MenuItem, MenuItemKind, Notice, NoticeKind, ScrollState,
    SecondWindowSpec, SecretInput, Shortcut, TickCx, UiEvent, View, ViewCx, WindowId,
    WindowOptions, DROP_URI_LIST,
};
use celestina_paint::IconThemes;
use celestina_ui::{view, EditorId, FieldId, Key, PointerButton, PointerPhase};

use crate::{
    canvas, copy, edit, empty,
    errors::Failure,
    open::{self, OpenRequest, OPEN_TAG},
    recents::Recents,
    windows::{Desk, Windows},
    worker::Reply,
};

pub const SHORTCUT_OPEN: u16 = 1;
pub const SHORTCUT_MENU: u16 = 2;
pub const SHORTCUT_SHIFT_F10: u16 = 3;
const KEY_O: u32 = 'o' as u32;
const KEY_MENU: u32 = 0xff67;
const KEY_F10: u32 = 0xffc7;

/// Ctrl+O, the two keys that open a row's menu, and the document windows'
/// keys but Delete, which reaches the focused pages as a `UiEvent`. The keys
/// a control also uses (Tab, Space, Home, End, paging, Ctrl+C) are claimed
/// only when none does ([`Calcita::claims_shortcut`]).
pub fn shortcuts() -> Vec<Shortcut> {
    let key = |id, keysym, ctrl, shift| Shortcut {
        id,
        keysym,
        ctrl,
        shift,
        alt: false,
    };
    let held_back = [canvas::SHORTCUT_DELETE];
    let mut all = vec![
        key(SHORTCUT_OPEN, KEY_O, true, false),
        key(SHORTCUT_MENU, KEY_MENU, false, false),
        key(SHORTCUT_SHIFT_F10, KEY_F10, false, true),
    ];
    all.extend(
        canvas::shortcuts()
            .into_iter()
            .filter(|s| !held_back.contains(&s.id)),
    );
    all
}

/// The empty page's window. Token candidates.
const OPEN_SIZE: (u32, u32) = (480, 420);
const MIN_SIZE: (u32, u32) = (480, 320);

/// What another launch, a file read and a document's worker tell the loop.
pub enum Message {
    /// The loop runs: open what the command line asked for.
    Start,
    /// A second launch with no paths: raise the window.
    Activate,
    /// A launch with paths: open them.
    Open(Vec<PathBuf>),
    /// The file of a document window was read, or not.
    Read {
        window: WindowId,
        bytes: Result<Arc<[u8]>, Failure>,
    },
    /// A document window's worker answered.
    Reply(WindowId, Reply),
}

/// How the window opens: the options of its first frame.
pub fn window_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: crate::activation::NAME.0,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: shortcuts(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: Some(DROP_URI_LIST),
    }
}

/// What a reaction asks of the loop, in order.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Redraw,
    Raise,
    ChooseOpen,
    Notice(String),
    OpenMenu { anchor: Key, items: Vec<MenuItem> },
}

/// The reader.
#[derive(Debug, Default)]
pub struct Calcita {
    /// Documents asked for and not yet opened, in order, each once: the
    /// next handler with a window at hand opens them ([`Calcita::open_pending`]).
    requests: Vec<OpenRequest>,
    windows: Windows,
    recents: Recents,
    scroll: ScrollState,
    /// Files hover over the window.
    hovering: bool,
    /// The recent whose row menu is open.
    menu_for: Option<PathBuf>,
}

fn root_key() -> Key {
    Key::named("calcita-root")
}

impl Calcita {
    /// A reader asked to open `paths`, with no recents remembered.
    pub fn new(paths: Vec<PathBuf>) -> Calcita {
        Calcita::with_recents(paths, RecentStore::default())
    }

    /// A reader asked to open `paths`, listing the recents of `store`.
    pub fn with_recents(paths: Vec<PathBuf>, store: RecentStore) -> Calcita {
        let mut app = Calcita {
            recents: Recents::new(store),
            ..Calcita::default()
        };
        app.open(paths);
        app
    }

    /// The documents asked for, in order.
    pub fn requested(&self) -> Vec<PathBuf> {
        self.requests.iter().map(|r| r.path.clone()).collect()
    }

    /// The requests, with the page each recent asked for.
    pub fn requests(&self) -> &[OpenRequest] {
        &self.requests
    }

    pub fn recents(&self) -> &Recents {
        &self.recents
    }

    pub fn windows(&self) -> &Windows {
        &self.windows
    }

    pub fn windows_mut(&mut self) -> &mut Windows {
        &mut self.windows
    }

    /// The way file reads and workers reach the loop: `run`'s setup connects
    /// it.
    pub fn posts(&self) -> Posts<Message> {
        self.windows.posts()
    }

    /// Opens a window for each document asked for, or raises its window.
    pub fn open_pending(&mut self, desk: &mut dyn Desk) {
        for request in std::mem::take(&mut self.requests) {
            self.windows.open(request, desk);
        }
    }

    /// A message of the loop (the tests' way in).
    pub fn react_message(&mut self, msg: Message, desk: &mut dyn Desk) {
        match msg {
            Message::Start | Message::Activate => {}
            Message::Open(paths) => {
                self.open(paths);
            }
            Message::Read { window, bytes } => {
                self.windows.read_done(window, bytes, &self.recents, desk);
            }
            Message::Reply(window, reply) => {
                self.windows.reply(window, reply, &mut self.recents, desk);
            }
        }
        self.open_pending(desk);
    }

    /// An event of the document window `id` (the tests' way in).
    pub fn react_window_event(&mut self, id: WindowId, ev: UiEvent, desk: &mut dyn Desk) {
        if let UiEvent::Dropped { bytes, .. } = &ev {
            let dropped = open::read_drop(bytes);
            let refused = self.take_sorted(dropped.pdfs) || dropped.refused > 0;
            if refused {
                desk.notice(copy::ONLY_PDF.to_owned(), false);
            }
            self.open_pending(desk);
            return;
        }
        self.windows.event(id, &ev, &mut self.recents, desk);
        self.open_pending(desk);
    }

    /// The shortcut `id` in the document window `window`; `focused` is the
    /// node holding the focus (the tests' way in).
    pub fn react_window_shortcut(
        &mut self,
        window: WindowId,
        id: u16,
        focused: Option<Key>,
        desk: &mut dyn Desk,
    ) {
        if id == SHORTCUT_OPEN {
            desk.choose_open();
            return;
        }
        self.windows
            .shortcut(window, id, focused, &mut self.recents, desk);
    }

    /// The document window `id` got the keyboard focus (the tests' way in).
    pub fn react_window_activated(&mut self, id: WindowId, desk: &mut dyn Desk) {
        self.windows.activated(id, &mut self.recents, desk);
    }

    /// The compositor asks to close the document window `id` (the tests'
    /// way in).
    pub fn react_close_requested(&mut self, id: WindowId, desk: &mut dyn Desk) -> bool {
        self.windows.close_requested(id, &mut self.recents, desk)
    }

    /// The document window `id` is gone (the tests' way in).
    pub fn react_closed(&mut self, id: WindowId) {
        self.windows.closed(id, &mut self.recents);
    }

    /// Requests the PDFs of `paths`; whether any was refused.
    fn take_sorted(&mut self, paths: Vec<PathBuf>) -> bool {
        let sorted = open::pdfs(paths);
        self.open(sorted.pdfs);
        sorted.refused > 0
    }

    /// Records `paths` not asked for before; true when there was any to open.
    pub fn open(&mut self, paths: Vec<PathBuf>) -> bool {
        let any = !paths.is_empty();
        for path in paths {
            self.request(OpenRequest::at(path));
        }
        any
    }

    fn request(&mut self, request: OpenRequest) {
        if !self.requests.iter().any(|known| known.path == request.path) {
            self.requests.push(request);
        }
    }

    /// PDFs among `paths` are requested; anything else earns the notice.
    fn take(&mut self, paths: Vec<PathBuf>) -> Vec<Effect> {
        let sorted = open::pdfs(paths);
        let mut effects = Vec::new();
        if !sorted.pdfs.is_empty() {
            self.open(sorted.pdfs);
            effects.push(Effect::Redraw);
        }
        if sorted.refused > 0 {
            effects.push(Effect::Notice(copy::ONLY_PDF.to_owned()));
        }
        effects
    }

    /// What `ev` asks of the window (the tests' way in).
    pub fn react_event(&mut self, ev: &UiEvent) -> Vec<Effect> {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if *key == empty::open_key() || *key == empty::page_open_key() {
                    return vec![Effect::ChooseOpen];
                }
                match self.recents.of(*key).map(Recents::request) {
                    Some(request) => {
                        self.request(request);
                        vec![Effect::Redraw]
                    }
                    None => Vec::new(),
                }
            }
            UiEvent::Pointer(key, pointer)
                if pointer.phase == PointerPhase::Release
                    && pointer.button == Some(PointerButton::Right) =>
            {
                match self.recents.row_of_menu(*key) {
                    Some(row) => self.row_menu(row),
                    None => Vec::new(),
                }
            }
            UiEvent::Scroll(key, _, dy) if *key != empty::open_key() => {
                if self.scroll.wheel(*dy) {
                    vec![Effect::Redraw]
                } else {
                    Vec::new()
                }
            }
            UiEvent::DropHover { key } => {
                let hovering = key.is_some();
                if hovering == self.hovering {
                    return Vec::new();
                }
                self.hovering = hovering;
                vec![Effect::Redraw]
            }
            UiEvent::Dropped { bytes, .. } => {
                self.hovering = false;
                let dropped = open::read_drop(bytes);
                let mut effects = self.take(dropped.pdfs);
                if dropped.refused > 0 {
                    effects.push(Effect::Notice(copy::ONLY_PDF.to_owned()));
                }
                effects.push(Effect::Redraw);
                effects
            }
            _ => Vec::new(),
        }
    }

    /// A shortcut; `focused` is the node holding the focus.
    pub fn react_shortcut(&mut self, id: u16, focused: Option<Key>) -> Vec<Effect> {
        match id {
            SHORTCUT_OPEN => vec![Effect::ChooseOpen],
            SHORTCUT_MENU | SHORTCUT_SHIFT_F10 => match focused {
                Some(anchor) => self.row_menu(anchor),
                None => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// The menu of the recent row keyed `anchor`; nothing for another key.
    fn row_menu(&mut self, anchor: Key) -> Vec<Effect> {
        let Some(recent) = self.recents.of(anchor) else {
            return Vec::new();
        };
        self.menu_for = Some(recent.path.clone());
        vec![Effect::OpenMenu {
            anchor,
            items: vec![MenuItem {
                label: copy::FORGET_RECENT.to_owned(),
                kind: MenuItemKind::Action,
                enabled: true,
                ..MenuItem::default()
            }],
        }]
    }

    /// The chooser asked under `tag` is over; `paths` is empty when it was
    /// dismissed.
    pub fn react_chosen(&mut self, tag: u32, paths: Vec<PathBuf>) -> Vec<Effect> {
        if tag != OPEN_TAG || paths.is_empty() {
            return Vec::new();
        }
        self.take(paths)
    }

    /// An item of the open row menu was picked.
    pub fn react_menu_picked(&mut self, index: usize) -> Vec<Effect> {
        let Some(path) = self.menu_for.take() else {
            return Vec::new();
        };
        if index == 0 && self.recents.forget(&path) {
            self.scroll = ScrollState::new();
            return vec![Effect::Redraw];
        }
        Vec::new()
    }

    fn apply(&mut self, effects: Vec<Effect>, cx: &mut AppCx<'_>) {
        self.apply_effects(effects, cx);
        self.open_pending(&mut CxDesk(cx));
    }

    fn apply_effects(&mut self, effects: Vec<Effect>, cx: &mut AppCx<'_>) {
        for effect in effects {
            match effect {
                Effect::Redraw => cx.redraw(),
                Effect::Raise => cx.activate(),
                Effect::ChooseOpen => {
                    cx.choose_open_filtered(false, open::pdf_file_filter(), OPEN_TAG);
                }
                Effect::Notice(text) => cx.show_notice(Notice {
                    icon: "circle-alert",
                    text,
                    kind: NoticeKind::Info,
                }),
                Effect::OpenMenu { anchor, items } => cx.open_menu(anchor, items),
            }
        }
    }
}

impl App for Calcita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        let mut root = view::col(root_key())
            .size(cx.size.0, cx.size.1)
            .child(empty::bar(cx))
            .child(empty::page(cx, self.recents.shown(), &self.scroll));
        if self.hovering {
            root = root.child(open::hover_view(cx));
        }
        root
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        // Enter on a password field reaches the app here.
        if let UiEvent::Activate(key) = ev {
            if let Some(id) = self.windows.of_secret(key) {
                self.windows
                    .event(id, &ev, &mut self.recents, &mut CxDesk(cx));
                return;
            }
        }
        let effects = self.react_event(&ev);
        self.apply(effects, cx);
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        if let Message::Activate = msg {
            cx.activate();
        }
        self.react_message(msg, &mut CxDesk(cx));
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        match cx.window() {
            Some(id) => self.windows.tick(id, cx),
            None => self.scroll.follow(empty::list_key(), cx),
        }
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        self.windows.images(cx);
    }

    fn claims_shortcut(
        &self,
        id: u16,
        window: Option<WindowId>,
        focused: Option<Key>,
        text_focused: bool,
    ) -> bool {
        self.windows.claims(window, id, focused, text_focused)
    }

    fn window_activated(&mut self, window: Option<WindowId>, activated: bool, cx: &mut AppCx<'_>) {
        if let (Some(id), true) = (window, activated) {
            self.react_window_activated(id, &mut CxDesk(cx));
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if let Some(window) = cx.window() {
            let focused = cx.focused();
            self.react_window_shortcut(window, id, focused, &mut CxDesk(cx));
            return;
        }
        let effects = self.react_shortcut(id, cx.focused());
        self.apply(effects, cx);
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        let effects = self.react_chosen(tag, paths);
        self.apply(effects, cx);
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        if let Some(window) = cx.window() {
            self.windows
                .menu_picked(window, index, &mut self.recents, &mut CxDesk(cx));
            return;
        }
        let effects = self.react_menu_picked(index);
        self.apply(effects, cx);
    }

    fn accepts_drop(&self, key: Key) -> bool {
        [
            root_key(),
            empty::bar_key(),
            empty::page_key(),
            canvas::document_key(),
            canvas::stage_key(),
            canvas::canvas_key(),
        ]
        .contains(&key)
    }

    fn secret(&mut self, key: Key) -> Option<&mut SecretInput> {
        self.windows.secret(key)
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.windows.modal(cx.window()?, cx)
    }

    fn modal_focus(&self) -> Option<Key> {
        self.windows.asking_unsaved().then(edit::keep_key)
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        if let Some(window) = cx.window() {
            self.windows
                .dismissed(window, &mut self.recents, &mut CxDesk(cx));
        }
    }

    fn window_view(&self, id: WindowId, cx: &ViewCx<'_>) -> Option<View> {
        self.windows.view(id, cx)
    }

    fn window_event(&mut self, id: WindowId, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.react_window_event(id, ev, &mut CxDesk(cx));
    }

    fn window_close_requested(&mut self, id: WindowId, cx: &mut AppCx<'_>) -> bool {
        self.react_close_requested(id, &mut CxDesk(cx))
    }

    fn window_closed(&mut self, id: WindowId, cx: &mut AppCx<'_>) {
        self.react_closed(id);
        cx.redraw();
    }
}

/// The document windows' view of the handler's window.
struct CxDesk<'a, 'b>(&'a mut AppCx<'b>);

impl Desk for CxDesk<'_, '_> {
    fn window(&self) -> Option<WindowId> {
        self.0.window()
    }

    fn open(&mut self, spec: SecondWindowSpec) -> WindowId {
        self.0.open_window(spec)
    }

    fn raise(&mut self, id: WindowId) {
        self.0.raise_window(id);
    }

    fn close(&mut self, id: WindowId) {
        self.0.close_window(id);
    }

    fn title(&mut self, id: WindowId, title: &str) {
        self.0.set_window_title(id, title);
    }

    fn focus(&mut self, key: Key) {
        self.0.focus(key);
    }

    fn notice(&mut self, text: String, error: bool) {
        self.0.show_notice(Notice {
            icon: if error { "circle-alert" } else { "info" },
            text,
            kind: if error {
                NoticeKind::Error
            } else {
                NoticeKind::Info
            },
        });
    }

    fn copy(&mut self, text: String) {
        // A refused offer leaves the clipboard as it was.
        let _ = self.0.copy(text);
    }

    fn field_text(&self, id: FieldId) -> Option<String> {
        self.0.field_text(id).map(str::to_owned)
    }

    fn set_field(&mut self, id: FieldId, text: &str) -> bool {
        self.0.set_field_text(id, text)
    }

    fn editor_text(&mut self, id: EditorId) -> Option<String> {
        let editor = self.0.editor_mut(id)?;
        editor.take_changes();
        Some(editor.text_lines().collect::<Vec<_>>().join("\n"))
    }

    fn set_editor(&mut self, id: EditorId, text: &str) -> bool {
        match self.0.editor_mut(id) {
            Some(editor) => {
                editor.set_text(text);
                true
            }
            None => false,
        }
    }

    fn open_menu(&mut self, anchor: Key, items: Vec<MenuItem>) {
        self.0.open_menu(anchor, items);
    }

    fn choose_open(&mut self) {
        self.0
            .choose_open_filtered(false, open::pdf_file_filter(), OPEN_TAG);
    }

    fn key_pressed(&self) -> Option<(u32, bool)> {
        self.0.key_pressed().map(|(key, mods)| (key, mods.shift))
    }

    fn redraw(&mut self) {
        self.0.redraw();
    }
}
