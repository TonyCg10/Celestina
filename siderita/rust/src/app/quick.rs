//! The quick look, the embedded editor and the phone's media dialog in the
//! app: opening them over the window, stepping and closing, the usage scan
//! they and the folder properties share (stopped when its surface leaves),
//! and the answers of the workers behind them.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use celestina_app::{AppCx, Key, NoticeKind, TickCx, UiEvent, View, ViewCx};
use celestina_core::CancellationToken;
use celestina_ui::ListKey;
use grafita_core::Completion;
use hematita_core::usage::{tree::Tree, walk::ScanError};

use super::{Message, Siderita};
use crate::{
    actions::Launch,
    apps::Target,
    dialogs::{properties::LARGEST, Dialog},
    editor::{self, Editors, Embedded, Post, Reaction},
    navigation::Go,
    phone,
    quicklook::{
        self, media, text,
        usage::{self, Act, Mode},
        Preview, QuickKey, QuickLook, Step,
    },
    suite,
    window::{views, Location},
};

/// The xkb keysym of Space.
const KEYSYM_SPACE: u32 = 0x20;
const KEYSYM_ENTER: u32 = 0xff0d;
const KEYSYM_KP_ENTER: u32 = 0xff8d;

impl Siderita {
    pub fn quick_look(&self) -> Option<&QuickLook> {
        self.quick.as_ref()
    }

    pub fn usage(&self) -> &usage::Usage {
        &self.usage
    }

    /// The token of the scan in flight, to see it stopped (tests).
    pub fn usage_token(&self) -> Option<CancellationToken> {
        self.usage.session.cancel.clone()
    }

    pub fn embedded(&self) -> Option<&Embedded> {
        self.embedded.as_ref()
    }

    pub fn phone_open(&self) -> Option<&str> {
        self.phone.as_deref()
    }

    /// `Space`: the quick look on the entry the list's cursor stands on (the
    /// first selected one, else the first), stepping through the listed ones.
    pub fn open_quick_look(&mut self) -> bool {
        if self.quick.is_some() || self.embedded.is_some() || self.dialog.is_some() {
            return false;
        }
        let listed = self.window.listed();
        let paths: Vec<PathBuf> = listed.iter().map(|e| e.path.clone()).collect();
        let folders: Vec<bool> = listed.iter().map(|e| e.is_folder()).collect();
        let start = self
            .window
            .cursor_path()
            .or_else(|| {
                paths
                    .iter()
                    .find(|p| self.window.selected.contains(*p))
                    .cloned()
            })
            .and_then(|path| paths.iter().position(|p| *p == path))
            .unwrap_or(0);
        self.quick = QuickLook::new(paths, folders, start);
        if self.quick.is_none() {
            return false;
        }
        self.preview_started();
        true
    }

    /// Shows the entry the sheet is on: reads its sample, or scans the
    /// folder; what the previous one had running stops.
    fn preview_started(&mut self) {
        let Some(quick) = self.quick.as_ref() else {
            return;
        };
        let path = quick.current().to_path_buf();
        self.effects.focus = Some(quicklook::body_key());
        self.quick_video = None;
        self.video_size = None;
        let playing = quick.media().filter(|m| m.timed()).map(media::Media::kind);
        match playing {
            Some(kind) => {
                if let Some(message) = self.player.open(&path, kind) {
                    if let Some(media) = self.quick.as_mut().and_then(QuickLook::media_mut) {
                        media.failed(message);
                    }
                }
            }
            None => self.player.close(),
        }
        let Some(quick) = self.quick.as_ref() else {
            return;
        };
        if quick.is_folder() {
            self.start_usage(path, usage::QUICKLOOK);
        } else {
            self.usage.leave(usage::QUICKLOOK);
            if quick.wants_sample() {
                let generation = quick.generation();
                let work: crate::ops::Work = Box::new(move |emit| {
                    emit(crate::ops::OpEvent::Sample {
                        generation,
                        sample: text::read_sample(&path),
                    });
                });
                if let Err(error) = self.ops.runner.run(work, None) {
                    self.start_failed(&error);
                }
            }
        }
        self.effects.redraw = true;
    }

    /// Scans `root` for `owner` on a worker.
    pub(super) fn start_usage(&mut self, root: PathBuf, owner: &str) {
        let Some((work, token)) = self.usage.begin(root, owner) else {
            return;
        };
        if let Err(error) = self.ops.runner.run(work, Some(token)) {
            eprintln!("siderita-rust: no worker for the usage scan: {error}");
            self.usage.start_failed();
        }
    }

    /// Closes the scan when the surface that asked for it is gone.
    pub(super) fn usage_follow(&mut self) {
        let quick_on_folder = self.quick.as_ref().is_some_and(QuickLook::is_folder);
        let props_open = matches!(self.dialog, Some(Dialog::Properties(_)));
        if self.usage.owned_by(usage::QUICKLOOK) && !quick_on_folder {
            self.usage.leave(usage::QUICKLOOK);
        }
        if self.usage.owned_by(usage::PROPERTIES) && !props_open {
            self.usage.leave(usage::PROPERTIES);
        }
    }

    pub fn close_quick_look(&mut self) {
        self.quick = None;
        self.player.close();
        self.quick_video = None;
        self.usage_follow();
        self.effects.focus = Some(views::list_key());
        self.effects.redraw = true;
    }

    /// A key the quick look's body takes; the toolkit hands Enter and Space
    /// over as one `Activate`, so the caller that can tell them apart says
    /// which it was.
    pub fn quick_key(&mut self, key: QuickKey, now: Instant) -> Step {
        let folder_entry = match (&self.quick, key) {
            (Some(quick), QuickKey::CtrlEnter) if quick.is_folder() => self
                .usage
                .current_entry()
                .filter(|_| self.usage.mode == Mode::Analysed),
            _ => None,
        };
        let Some(quick) = self.quick.as_mut() else {
            return Step::None;
        };
        let step = match folder_entry {
            Some(path) => Step::Go(path),
            None => quick.key(key),
        };
        self.apply_step(step, now)
    }

    fn apply_step(&mut self, step: Step, now: Instant) -> Step {
        match &step {
            Step::None => {}
            Step::Moved => {
                let current = self.quick.as_ref().map(|q| q.current().to_path_buf());
                if let Some(path) = current {
                    self.window.select_only(&path);
                }
                self.preview_started();
            }
            Step::Close => self.close_quick_look(),
            Step::Open(path) => {
                let path = path.clone();
                let folder = self.quick.as_ref().is_some_and(QuickLook::is_folder);
                self.close_quick_look();
                if folder {
                    self.reveal(path, now);
                } else {
                    self.launch(Launch::File(path));
                }
            }
            Step::Go(path) => {
                let path = path.clone();
                self.close_quick_look();
                self.reveal(path, now);
            }
        }
        step
    }

    /// Shows `path` in the active tab: a folder opens itself, a file's folder
    /// opens with the file selected.
    fn reveal(&mut self, path: PathBuf, now: Instant) {
        let tab = self.window.active_tab_id();
        if path.is_dir() {
            self.go(tab, Go::To(path), now);
        } else if let Some(parent) = path.parent().map(std::path::Path::to_path_buf) {
            self.select_after.push((tab, vec![path]));
            self.go(tab, Go::To(parent), now);
        }
    }

    /// An event of the sheets and dialogs of this module; `false` when none
    /// is open or the event is not theirs.
    pub(super) fn quick_event(
        &mut self,
        ev: &UiEvent,
        editors: &mut dyn Editors,
        key: Option<(u32, bool)>,
        now: Instant,
    ) -> bool {
        if self.embedded.is_some() {
            return self.editor_event(ev, editors);
        }
        if self.quick.is_some() {
            return self.look_event(ev, editors, key, now);
        }
        if let Some(id) = self.phone.clone() {
            return self.phone_event(ev, &id);
        }
        false
    }

    fn look_event(
        &mut self,
        ev: &UiEvent,
        editors: &mut dyn Editors,
        key: Option<(u32, bool)>,
        now: Instant,
    ) -> bool {
        let folder = self.quick.as_ref().is_some_and(QuickLook::is_folder);
        if matches!(ev, UiEvent::Click(key) | UiEvent::Activate(key) if *key == quicklook::edit_key())
        {
            self.edit_current(editors);
            return true;
        }
        if folder {
            let act = self.usage.event(ev, self.usage.viewport.get());
            if self.apply_usage(act, now) {
                return true;
            }
        }
        if self.media_event(ev) {
            return true;
        }
        let Some(quick) = self.quick.as_mut() else {
            return true;
        };
        let on_body = |key: &Key| *key == quicklook::body_key() || *key == text::list_key();
        let step = match ev {
            UiEvent::Activate(at) if on_body(at) => quick.key(activate_key(key)),
            UiEvent::Key(key, ListKey::Up | ListKey::Left, _) if on_body(key) => {
                quick.key(QuickKey::Previous)
            }
            UiEvent::Key(key, ListKey::Down | ListKey::Right, _) if on_body(key) => {
                quick.key(QuickKey::Next)
            }
            UiEvent::Key(key, k, mods) if on_body(key) => {
                if let Preview::Text(sample) = &mut quick.preview {
                    if sample.key(*k, *mods) {
                        self.effects.redraw = true;
                    }
                }
                Step::None
            }
            UiEvent::Scroll(key, _, dy) if *key == text::list_key() => {
                if let Preview::Text(sample) = &mut quick.preview {
                    sample.list.scroll_mut().wheel(*dy);
                    self.effects.redraw = true;
                }
                Step::None
            }
            _ => Step::None,
        };
        self.apply_step(step, now);
        true
    }

    /// The stage's pointer and the transport's controls; `true` when `ev` was
    /// one of them.
    fn media_event(&mut self, ev: &UiEvent) -> bool {
        let picture = self.quick.as_ref().map(|quick| {
            self.shown(quick)
                .picture
                .map_or((0.0, 0.0), |p| (p.size.0 as f32, p.size.1 as f32))
        });
        let Some(quick) = self.quick.as_mut() else {
            return false;
        };
        let body = quick.body();
        let Some(media) = quick.media_mut() else {
            return false;
        };
        let mut redraw = false;
        if media.timed() {
            let hovering = matches!(ev, UiEvent::Pointer(..));
            let before = media.transport();
            match media.transport_ask(ev, body.0) {
                Some(media::Ask::Request(request)) => {
                    self.player.send(request);
                    redraw = true;
                }
                Some(media::Ask::Streams) => {
                    let items = media.streams_menu();
                    if !items.is_empty() {
                        let anchor =
                            celestina_media::transport::streams_key(media::transport_key());
                        self.effects.menu = Some((anchor, items));
                    }
                }
                None => {}
            }
            redraw |= hovering && before != media.transport();
        } else if let (UiEvent::Pointer(..), Some(picture)) = (ev, picture) {
            redraw = media.pointer(ev, body, picture);
        }
        self.effects.redraw |= redraw;
        redraw
    }

    /// `Space` on the file list opens the quick look; a text field that has
    /// the focus keeps it. `keysym` is the key press behind an `Activate`.
    pub fn space_quick(&mut self, ev: &UiEvent, keysym: Option<u32>, field_focused: bool) -> bool {
        let on_list = matches!(ev, UiEvent::Activate(key) if *key == views::list_key());
        on_list && keysym == Some(KEYSYM_SPACE) && !field_focused && self.open_quick_look()
    }

    /// The player session reported: a film's client waits for the next video
    /// step, a report reaches the transport.
    pub(super) fn player_event(&mut self, event: media::LiveEvent) {
        let Some(accepted) = self.player.on_event(event) else {
            return;
        };
        let media = self.quick.as_mut().and_then(QuickLook::media_mut);
        if let media::Accepted::Size(size) = accepted {
            self.video_size = Some(size);
            self.effects.redraw = true;
            return;
        }
        match (accepted, media) {
            (media::Accepted::Snapshot(snapshot), Some(media)) => media.apply(&snapshot),
            (media::Accepted::Failed(message), Some(media)) => media.failed(message),
            _ => {}
        }
        self.effects.redraw = true;
    }

    /// A row of the streams menu was picked.
    pub(super) fn stream_picked(&mut self, index: usize) {
        let request = self
            .quick
            .as_ref()
            .and_then(QuickLook::media)
            .and_then(|media| media.stream_pick(index));
        if let Some(request) = request {
            self.player.send(request);
        }
        self.effects.redraw = true;
    }

    /// The sheet's still or cover: asked for, and uploaded once decoded.
    pub(super) fn quick_images(&mut self, cx: &mut celestina_app::ImageCx<'_>) {
        let wants: Vec<_> = self
            .quick
            .as_ref()
            .and_then(QuickLook::want)
            .into_iter()
            .collect();
        for handle in self.quick_pictures.sync(&wants) {
            cx.release(handle);
        }
        self.quick_pictures.poll(cx);
    }

    /// The window's video step: the player's stops, opens and attach, and
    /// the film's frame at the stage's size.
    pub(super) fn quick_video_step(&mut self, cx: &mut celestina_app::VideoCx<'_>) {
        if let Some(message) = self.player.video_step(|client| media::attach(client, cx)) {
            if let Some(media) = self.quick.as_mut().and_then(QuickLook::media_mut) {
                media.failed(message);
            }
            cx.waker().wake();
        }
        let Some(quick) = self.quick.as_ref() else {
            return;
        };
        let (body, window) = (quick.body(), quick.window());
        let buffer = cx.buffer();
        let scale = if window.0 > 0.0 {
            buffer.0 as f32 / window.0
        } else {
            1.0
        };
        let target = media::frame_target(body, scale, self.video_size, buffer);
        self.quick_video = self
            .player
            .surface_mut()
            .and_then(|player| player.frame(cx, target));
    }

    /// What the usage asked of the window; `true` when it took the event.
    fn apply_usage(&mut self, act: Act, now: Instant) -> bool {
        match act {
            Act::None => return false,
            Act::Redraw => {}
            Act::Focus(key) => self.effects.focus = Some(key),
            Act::Go(path) => {
                self.close_quick_look();
                self.reveal(path, now);
            }
            Act::Hematita(path) => self.open_in_hematita(path),
        }
        self.effects.redraw = true;
        true
    }

    /// Hands a folder to Hematita's storage section.
    pub(super) fn open_in_hematita(&mut self, path: PathBuf) {
        let delivery = self.posts.delivery();
        suite::open(Target::Hematita, vec![path], move |_| {
            if let Some(post) = delivery {
                post(Message::HematitaFailed);
            }
        });
    }

    /// The sample read for the entry shown arrived.
    pub(super) fn sample_read(&mut self, generation: u64, sample: Option<String>) {
        if let Some(quick) = self.quick.as_mut() {
            if quick.sampled(generation, sample.as_deref()) {
                self.effects.redraw = true;
            }
        }
    }

    pub(super) fn usage_progress(&mut self, generation: u64, entries: u64, bytes: u64) {
        if self.usage.progress(generation, entries, bytes) {
            self.effects.redraw = true;
        }
    }

    /// A usage scan ended: the quick look shows it, the properties of the
    /// folder list its content and its largest entries.
    pub(super) fn usage_done(&mut self, generation: u64, result: Result<Box<Tree>, ScanError>) {
        if !self.usage.finished(generation, result) {
            return;
        }
        self.effects.redraw = true;
        if self.usage.owned_by(usage::QUICKLOOK) && self.usage.mode == Mode::Analysed {
            self.effects.focus = Some(usage::list_key());
        }
        if !self.usage.owned_by(usage::PROPERTIES) {
            return;
        }
        let rows = self.usage.rows();
        let content = self.usage.content();
        if let Some(Dialog::Properties(dialog)) = self.dialog.as_mut() {
            match (self.usage.mode, content) {
                (Mode::Analysed, Some(content)) => {
                    dialog.usage(content, rows.into_iter().take(LARGEST).collect());
                }
                _ => dialog.usage_failed(),
            }
        }
    }

    /// The quick look, the editor or the phone's dialog, as the modal.
    pub(super) fn sheet_view(&self, cx: &ViewCx<'_>) -> Option<View> {
        if let Some(embedded) = &self.embedded {
            return Some(embedded.view(cx));
        }
        if let Some(quick) = &self.quick {
            return Some(quick.view(&self.usage, &self.shown(quick), cx));
        }
        let id = self.phone.as_ref()?;
        Some(phone::view(phone::find(&self.devices.phones, id), cx))
    }

    /// The pictures the sheet draws for the entry it shows.
    fn shown(&self, quick: &QuickLook) -> media::Shown {
        let picture = match self.quick_pictures.state(quick.generation()) {
            celestina_app::controls::ThumbState::Ready(handle) => Some(handle),
            _ => None,
        };
        media::Shown {
            picture,
            video: self.quick_video,
        }
    }

    /// Escape or a click on the scrim over a sheet; `false` when none is open.
    pub(super) fn sheet_dismissed(&mut self, editors: &mut dyn Editors) -> bool {
        if self.embedded.is_some() {
            let reactions = self
                .embedded
                .as_mut()
                .map(|doc| doc.request_close(editors))
                .unwrap_or_default();
            self.editor_reacted(reactions);
            return true;
        }
        if self.quick.is_some() {
            self.close_quick_look();
            return true;
        }
        if self.phone.take().is_some() {
            self.effects.redraw = true;
            return true;
        }
        false
    }

    // The embedded editor.

    /// `Editar` in the quick look of text: the file opens in the editor.
    pub fn edit_current(&mut self, editors: &mut dyn Editors) {
        let Some(path) = self.quick.as_ref().map(|q| q.current().to_path_buf()) else {
            return;
        };
        let mut doc = Embedded::new(self.editor_post());
        let reactions = doc.open(&path, editors);
        self.embedded = Some(doc);
        self.quick = None;
        self.usage_follow();
        self.effects.focus = Some(editor::editor_key());
        self.effects.redraw = true;
        self.editor_reacted(reactions);
    }

    /// Where the editor's worker answers: the loop, or the test inbox.
    fn editor_post(&self) -> Post {
        match self.posts.delivery() {
            Some(delivery) => {
                let delivery = Mutex::new(delivery);
                Arc::new(move |completion| {
                    if let Ok(post) = delivery.lock() {
                        post(Message::Editor(completion));
                    }
                })
            }
            None => self.editor_inbox.post(),
        }
    }

    fn editor_reacted(&mut self, reactions: Vec<Reaction>) {
        self.effects.redraw = true;
        for reaction in reactions {
            match reaction {
                Reaction::Closed => {
                    self.embedded = None;
                    self.effects.focus = Some(views::list_key());
                }
                Reaction::Declined(message) => {
                    self.embedded = None;
                    self.effects.focus = Some(views::list_key());
                    self.notice(message, NoticeKind::Error, "circle-alert");
                }
            }
        }
    }

    fn editor_event(&mut self, ev: &UiEvent, editors: &mut dyn Editors) -> bool {
        let Some(doc) = self.embedded.as_mut() else {
            return false;
        };
        let reactions = match ev {
            UiEvent::EditorChanged(id) if *id == editor::EDITOR_ID => doc.editor_changed(editors),
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                doc.press(*key, editors).unwrap_or_default()
            }
            _ => return true,
        };
        self.editor_reacted(reactions);
        true
    }

    /// A job of the editor's worker finished (the loop).
    pub(super) fn editor_completed(&mut self, completion: Completion, cx: &mut AppCx<'_>) {
        self.receive_completion(completion, cx);
    }

    fn receive_completion(&mut self, completion: Completion, editors: &mut dyn Editors) {
        let Some(doc) = self.embedded.as_mut() else {
            return;
        };
        let reactions = doc.receive(completion, editors);
        self.editor_reacted(reactions);
    }

    /// Takes what the editor's worker answers into the editor until it is
    /// idle again, waiting up to `wait` in all (tests).
    pub fn pump_editor(&mut self, editors: &mut dyn Editors, wait: Duration) {
        let deadline = Instant::now() + wait;
        loop {
            for completion in self.editor_inbox.take() {
                self.receive_completion(completion, editors);
            }
            let busy = self.embedded.as_ref().is_some_and(|doc| doc.state().busy);
            if !busy || Instant::now() >= deadline {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    /// Hands the staged text to the editor the tree made (every tick).
    pub(super) fn editor_tick(&mut self, cx: &mut TickCx<'_>) {
        if let Some(doc) = self.embedded.as_mut() {
            if doc.adopt(cx) {
                cx.redraw();
            }
        }
        let now = cx.now();
        let reduced = cx.reduced_motion();
        if let Some(quick) = self.quick.as_mut() {
            let moving = match &mut quick.preview {
                Preview::Text(sample) => sample.list.scroll_mut().tick(now, reduced),
                _ => false,
            };
            if moving | self.usage.list.scroll_mut().tick(now, reduced) {
                cx.redraw();
            }
        }
    }

    // The phone's media dialog.

    /// `Alt+M`: the media dialog of the phone whose mount the window is in.
    pub fn open_phone_media(&mut self) -> bool {
        if self.dialog.is_some() || self.quick.is_some() || self.embedded.is_some() {
            return false;
        }
        let Some(folder) = self.window.folder_on_screen() else {
            return false;
        };
        let id = self
            .devices
            .phones
            .iter()
            .find(|d| !d.mount_path.is_empty() && folder.starts_with(&d.mount_path))
            .map(|d| d.id.clone());
        let Some(id) = id else {
            return false;
        };
        self.phone = Some(id);
        self.effects.redraw = true;
        true
    }

    fn phone_event(&mut self, ev: &UiEvent, id: &str) -> bool {
        let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
            return true;
        };
        match phone::press(*key, phone::find(&self.devices.phones, id)) {
            phone::Act::None => {}
            phone::Act::Close => self.phone = None,
            phone::Act::Ring => {
                if let Some(model) = &self.devices.model {
                    model.ring(id);
                }
            }
            phone::Act::Media(action) => {
                if let Some(model) = &self.devices.model {
                    model.media(id, action);
                }
            }
        }
        self.effects.redraw = true;
        true
    }

    /// The location a phone dialog or quick look belongs to is gone.
    pub(super) fn sheets_follow_location(&mut self) {
        if !matches!(
            self.window.location,
            Location::Folder(_) | Location::Home | Location::Trash | Location::Recent
        ) && self.phone.is_some()
        {
            self.phone = None;
        }
    }
}

#[cfg(test)]
mod tests;

/// The key behind an `Activate` of the sheet's body: Enter and Ctrl+Enter
/// are not Space.
pub fn activate_key(key: Option<(u32, bool)>) -> QuickKey {
    match key {
        Some((KEYSYM_ENTER | KEYSYM_KP_ENTER, true)) => QuickKey::CtrlEnter,
        Some((KEYSYM_ENTER | KEYSYM_KP_ENTER, false)) => QuickKey::Enter,
        _ => QuickKey::Space,
    }
}
