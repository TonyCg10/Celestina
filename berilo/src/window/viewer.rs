//! The window's side of the house image viewer (BER-22): the keys Berilo takes while one is open (`+`, `−`, `F`, `C`, `G`, Esc and Ctrl+wheel), the size it answers with, copying and saving what it shows, and the sharper pictures it looks for (BER-29). The page only says what its viewer shows; it cannot write a setting.

use std::{
    os::unix::fs::DirBuilderExt as _,
    time::{Duration, Instant},
};

use berilo_core::ProfileId;
use berilo_data::zoom_memory;
use berilo_engine::{
    bridge::{FrameRef, ViewerAct, ViewerSource, ViewerState, ZoomFind, ZoomKind},
    DownloadId, DownloadState, EngineEvent, Look, Request, RequestId, ViewId,
};
use berilo_settings::DownloadFolder;
use berilo_zoom::{Comparison, Plan};
use celestina_app::{AppCx, AreaInput, Modifiers};

use super::{library_dir, now_secs, page_key, Browser, Host, Message};
use crate::clipboard;
use crate::copy;
use crate::prefs::{IMAGE_ZOOM_MAX, IMAGE_ZOOM_MIN, IMAGE_ZOOM_STEP};
use crate::web::glance;

/// How long a viewer counts as up without saying so again. The package says it
/// every half second: a frame removed from the page says nothing at its end.
pub(super) const LEASE: Duration = Duration::from_secs(2);
/// How long a search waits for the resolver before it is answered without it.
pub(super) const RESOLVE_WAIT: Duration = Duration::from_secs(1);

/// How long the guesses of a search are then looked at: an answer comes 6 s
/// after the search at the latest. One that holds what the page itself named
/// waits less, as that needs no look and the page waits for it: 3 s in all.
pub(super) const COMPARE_WAIT: Duration = Duration::from_secs(5);
pub(super) const COMPARE_WAIT_NAMED: Duration = Duration::from_secs(2);
/// The longest sleep of the thread that says time passed: a search that
/// comes meanwhile may be due sooner.
const TICK: Duration = Duration::from_millis(250);

/// A frame whose image viewer is up.
pub(super) struct Viewer {
    view: ViewId,
    frame: FrameRef,
    /// When it last said so.
    pub(super) heard: Instant,
    /// What it shows, by the page's word.
    source: Option<ViewerSource>,
}

/// A copy or a save the viewer asked and has not heard the end of.
pub(super) struct Job {
    view: ViewId,
    frame: String,
    waits: Waits,
}

enum Waits {
    Picture(u32),
    /// The download of `url`, by its number once the engine held it.
    Download {
        url: String,
        id: Option<DownloadId>,
        /// The engine's request, which a denial names.
        request: Option<RequestId>,
    },
}

/// A search waiting for the resolver, at most one a view.
pub(super) struct Asked {
    view: ViewId,
    frame: String,
    token: u32,
    /// The engine's number of the question.
    id: u32,
    /// The asking frame's site, by the address Berilo holds for it.
    site: Option<String>,
    search: berilo_zoom::Search,
    pub(super) due: Instant,
}

/// A search whose guesses are being looked at, at most one a view.
pub(super) struct Compared {
    view: ViewId,
    frame: String,
    token: u32,
    comparison: Comparison,
    pub(super) due: Instant,
}

/// How long a picture asked for the clipboard may take to arrive.
pub(super) const COPY_WAIT: Duration = Duration::from_secs(5);

/// The one picture on its way to the clipboard: a later request replaces it.
pub(super) struct CopyWait {
    pub(super) id: u32,
    view: ViewId,
    until: Instant,
}

impl CopyWait {
    pub(super) fn new(id: u32, view: ViewId, now: Instant) -> Self {
        Self {
            id,
            view,
            until: now + COPY_WAIT,
        }
    }

    /// Whether the answer `id` of `view` may still be published: the one asked
    /// last, in time, its view in front.
    pub(super) fn takes(&self, view: ViewId, id: u32, front: Option<ViewId>, now: Instant) -> bool {
        self.id == id && self.view == view && front == Some(view) && now <= self.until
    }
}

const ESCAPE: u32 = 0xff1b;

/// The keys of an open viewer besides the size's.
#[derive(Clone, Copy)]
enum Key {
    Larger = 0,
    Smaller,
    Pin,
    Copy,
    Save,
    Close,
}

fn viewer_code(keysym: u32) -> Option<Key> {
    Some(match keysym {
        // Upper case too: Caps Lock is no modifier.
        0x66 | 0x46 => Key::Pin,
        0x63 | 0x43 => Key::Copy,
        0x67 | 0x47 => Key::Save,
        ESCAPE => Key::Close,
        _ if direction(keysym)? => Key::Larger,
        _ => Key::Smaller,
    })
}

/// Which way the key steps the size: `+` or `=` up, `−` down, and the
/// keypad's. The keys a release may name once Shift changed count too.
fn direction(keysym: u32) -> Option<bool> {
    match keysym {
        0x2b | 0x3d | 0xffab => Some(true),
        0x2d | 0x5f | 0xffad => Some(false),
        _ => None,
    }
}

impl<E: Host> Browser<E> {
    /// A frame's viewer spoke; the guard let it through, the setting being on
    /// and an open one being of the page's own site.
    pub(super) fn viewer_heard(&mut self, view: ViewId, frame: FrameRef, state: ViewerState) {
        if state == ViewerState::Closed {
            if self
                .viewer
                .as_ref()
                .is_some_and(|v| v.view == view && v.frame.id == frame.id)
            {
                self.viewer = None;
            }
            // Nobody waits for what that frame asked.
            self.zoom_forget(view, Some(&frame.id));
        } else if self.front_view() == Some(view) {
            if state == ViewerState::Open {
                self.ui.web.hover.tooltip(view, None, Instant::now());
                // The same viewer saying so again keeps what it shows.
                let source = self
                    .viewer
                    .take_if(|v| v.view == view && v.frame.id == frame.id)
                    .and_then(|v| v.source);
                self.viewer = Some(Viewer {
                    view,
                    frame,
                    heard: Instant::now(),
                    source,
                });
            } else {
                self.send_viewer_size(view, &frame.id);
                // A frame whose searches are dropped is told there are none,
                // so it does not wait for an answer.
                let (originals, linked_page) = self.zoom_originals();
                let own = self.guard.own_frame(view, &frame);
                let payload = crate::bridge::zoom_settings(originals && own, linked_page && own);
                self.engine
                    .bridge_send(view, Some(&frame.id), "zoom-settings", &payload);
                self.send_viewer_words(view, &frame.id);
                // Said after the settings, which start it again.
                if self.zoom_paused {
                    let off = crate::bridge::viewer_word("off");
                    self.engine
                        .bridge_send(view, Some(&frame.id), "viewer-do", &off);
                }
            }
        }
    }

    /// The shortcut's pause of the zoom, and its end.
    pub(super) fn pause_zoom(&mut self) {
        let words = if !self.settings.image_zoom {
            copy::ZOOM_OFF
        } else {
            self.zoom_paused = !self.zoom_paused;
            if self.zoom_paused {
                if let Some((view, frame)) = self.viewer_tell("off") {
                    self.viewer = None;
                    self.zoom_forget(view, Some(&frame));
                }
                copy::ZOOM_PAUSED
            } else {
                copy::ZOOM_RESUMED
            }
        };
        if let Some(view) = self.active_view() {
            self.ui
                .web
                .video
                .say(view, "zoom-in", words, Instant::now());
            self.redraw_due = true;
        }
    }

    /// Whether the zoom looks for originals, and whether the page may read
    /// the linked page for them.
    fn zoom_originals(&self) -> (bool, bool) {
        let originals = self.settings.image_zoom_originals;
        (originals, originals && self.settings.image_zoom_linked_page)
    }

    /// The zoom looks for a sharper picture; the guard checked the pointer,
    /// the frame and the rate. The view's older search is dropped with its
    /// fetches, and one of a source that is not `https` finds nothing.
    pub(super) fn zoom_find(&mut self, view: ViewId, frame: &FrameRef, search: &ZoomFind) {
        // First: the bridge already holds this search as the view's last.
        self.zoom_forget(view, None);
        if !self.zoom_originals().0 || self.front_view() != Some(view) {
            return;
        }
        if !search.shown.starts_with("https://") {
            self.send_zoom_found(view, &frame.id, search.token, &[]);
            return;
        }
        let id = self.engine.resolve(&search.shown);
        let asked = Asked {
            view,
            frame: frame.id.clone(),
            token: search.token,
            id,
            site: zoom_memory::site(&frame.url),
            search: berilo_zoom::Search {
                shown: search.shown.clone(),
                width: search.width,
                height: search.height,
                link: search.link.clone(),
                named: search.named.clone(),
                page: search.page.clone(),
            },
            due: Instant::now() + RESOLVE_WAIT,
        };
        // No question, so no answer will come.
        if id == 0 {
            self.zoom_ready(asked, Vec::new());
            return;
        }
        self.zoom_asked.push(asked);
        self.zoom_tick();
    }

    /// Drops the search of `view`, if `frame` or anyone asked it, and stops
    /// the fetches made for it.
    fn zoom_forget(&mut self, view: ViewId, frame: Option<&str>) {
        let of = |v: ViewId, f: &str| v == view && frame.is_none_or(|frame| frame == f);
        self.zoom_asked
            .retain(|asked| !of(asked.view, &asked.frame));
        while let Some(at) = self.zoom_compared.iter().position(|c| of(c.view, &c.frame)) {
            let compared = self.zoom_compared.swap_remove(at);
            self.zoom_stop(&compared.comparison);
        }
    }

    fn zoom_stop(&mut self, comparison: &Comparison) {
        for id in comparison.pending() {
            self.engine.forget_sample(id);
        }
    }

    /// Has one thread, however many the searches, say when the next is due.
    fn zoom_tick(&mut self) {
        let asked = self.zoom_asked.iter().map(|a| a.due);
        let next = asked.chain(self.zoom_compared.iter().map(|c| c.due)).min();
        let (Some(next), Some(sender), false) = (next, &self.sender, self.zoom_ticking) else {
            return;
        };
        let wait = next.saturating_duration_since(Instant::now()).min(TICK);
        // Without the thread the engine's own deadlines still answer.
        self.zoom_ticking = celestina_app::worker::spawn_worker(
            "berilo-zoom-timer",
            sender,
            move || std::thread::sleep(wait),
            |()| Message::ZoomDue,
        )
        .is_ok();
    }

    /// The resolver answered; one nobody waits for any more is dropped.
    pub(super) fn zoom_resolved(&mut self, id: u32, urls: Vec<String>) {
        if let Some(at) = self.zoom_asked.iter().position(|asked| asked.id == id) {
            let asked = self.zoom_asked.swap_remove(at);
            self.zoom_ready(asked, urls);
        }
    }

    /// A sample came; the last one a search waits for answers it.
    pub(super) fn zoom_sampled(&mut self, id: u32, look: &Look) {
        let mut all = self.zoom_compared.iter_mut();
        let Some(at) = all.position(|c| c.comparison.heard(id, look)) else {
            return;
        };
        if self.zoom_compared[at].comparison.settled() {
            let compared = self.zoom_compared.swap_remove(at);
            self.zoom_answer(&compared);
        }
    }

    /// Goes on without the resolver, or without the samples, in the searches
    /// they left waiting too long.
    pub(super) fn zoom_due(&mut self, now: Instant) {
        while let Some(at) = self.zoom_asked.iter().position(|asked| asked.due <= now) {
            let asked = self.zoom_asked.swap_remove(at);
            self.zoom_ready(asked, Vec::new());
        }
        while let Some(at) = self.zoom_compared.iter().position(|c| c.due <= now) {
            let compared = self.zoom_compared.swap_remove(at);
            self.zoom_stop(&compared.comparison);
            self.zoom_answer(&compared);
        }
        self.zoom_ticking = false;
        self.zoom_tick();
    }

    /// Ranks the candidates of a search and has its guesses looked at, if it
    /// is still the one of a page in front.
    fn zoom_ready(&mut self, asked: Asked, resolved: Vec<String>) {
        let back = self.live_window();
        if !self.owner_of(asked.view).is_some_and(|w| self.enter(w)) {
            return;
        }
        let Asked {
            view,
            frame,
            token,
            search,
            site,
            ..
        } = asked;
        let current =
            self.front_view() == Some(view) && self.guard.zoom_searching(view, &frame, token);
        let memory = self.zoom_memory.get(&self.profile.id);
        let remembered = memory.zip(site).and_then(|(m, site)| m.kind(&site));
        self.enter(back);
        if !current {
            return;
        }
        let mut rewritten = berilo_zoom::rewrites(&search.shown);
        rewritten.extend(resolved);
        let candidates = berilo_zoom::order(&search, rewritten, remembered);
        let named = candidates.iter().any(|c| !c.kind.needs_comparison());
        let wait = if named {
            COMPARE_WAIT_NAMED
        } else {
            COMPARE_WAIT
        };
        let compared = Compared {
            view,
            frame,
            token,
            comparison: Comparison::start(search, candidates, |url| self.engine.sample(url, wait)),
            due: Instant::now() + wait,
        };
        if compared.comparison.settled() {
            self.zoom_answer(&compared);
        } else {
            self.zoom_compared.push(compared);
            self.zoom_tick();
        }
    }

    /// Answers a search with the candidates that passed, in the window that
    /// holds its view.
    fn zoom_answer(&mut self, compared: &Compared) {
        let back = self.live_window();
        if !self.owner_of(compared.view).is_some_and(|w| self.enter(w)) {
            return;
        }
        let found = compared.comparison.answer();
        self.send_zoom_found(compared.view, &compared.frame, compared.token, &found);
        self.enter(back);
    }

    /// Answers a search, unless its document or its turn is over.
    fn send_zoom_found(
        &mut self,
        view: ViewId,
        frame: &str,
        token: u32,
        urls: &[(String, ZoomKind)],
    ) {
        if self.front_view() == Some(view) && self.guard.zoom_searching(view, frame, token) {
            let payload = crate::bridge::zoom_found(token, urls);
            self.engine
                .bridge_send(view, Some(frame), "zoom-found", &payload);
        }
    }

    /// The zoom shows a picture of `kind`, by the page's word: the site's
    /// memory keeps it, to try that kind first. A glance leaves nothing.
    pub(super) fn zoom_used(&mut self, view: ViewId, frame: &FrameRef, kind: ZoomKind) {
        if self.tabs.tab_of(view).is_none() {
            return;
        }
        let profile = self.profile.id.clone();
        let (Some(site), Some(memory)) = (
            zoom_memory::site(&frame.url),
            self.zoom_memory.get_mut(&profile),
        ) else {
            return;
        };
        let kept = self.settings.history;
        if memory.note(kept, now_secs(), &site, kind) {
            self.save_zoom_memory(&profile);
        }
    }

    /// Writes the profile's memory of sites on a worker.
    pub(super) fn save_zoom_memory(&self, profile: &ProfileId) {
        let (Some(memory), Some(dir)) = (
            self.zoom_memory.get(profile),
            library_dir(&self.data, &profile.0),
        ) else {
            return;
        };
        let memory = memory.clone();
        self.write_file(move || {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            memory.save(&dir)
        });
    }

    /// Whether `view` has an image viewer open and still saying so.
    pub(super) fn viewer_up(&self, view: ViewId) -> bool {
        self.viewer
            .as_ref()
            .is_some_and(|v| v.view == view && v.heard.elapsed() <= LEASE)
    }

    fn send_viewer_size(&mut self, view: ViewId, frame: &str) {
        let size = self.settings.image_zoom_percent.to_string();
        self.engine
            .bridge_send(view, Some(frame), "viewer-size", &size);
    }

    fn send_viewer_words(&mut self, view: ViewId, frame: &str) {
        let saved = match self.settings.download_folder {
            DownloadFolder::Standard => copy::ZOOM_SAVED,
            DownloadFolder::Other => copy::ZOOM_SAVED_ELSEWHERE,
        };
        let payload = crate::bridge::viewer_words(&[
            ("natural", copy::ZOOM_NATURAL),
            ("searching", copy::ZOOM_SEARCHING),
            ("original", copy::ZOOM_ORIGINAL),
            ("key_copy", copy::ZOOM_KEY_COPY),
            ("key_save", copy::ZOOM_KEY_SAVE),
            ("copy", copy::ZOOM_COPY),
            ("save_original", copy::ZOOM_SAVE_ORIGINAL),
            ("unpin", copy::ZOOM_UNPIN),
            ("pinned", copy::ZOOM_PINNED),
            ("copied", copy::ZOOM_COPIED),
            ("saved", saved),
            ("failed", copy::ZOOM_FAILED),
            ("retry", copy::ZOOM_RETRY),
            ("parts", copy::ZOOM_PARTS),
            ("key_copy_address", copy::ZOOM_KEY_COPY_ADDRESS),
            ("copy_address", copy::ZOOM_COPY_ADDRESS),
            ("save", copy::ZOOM_SAVE),
            ("muted", copy::ZOOM_MUTED),
            ("pause", copy::ZOOM_PAUSE),
            ("play", copy::ZOOM_PLAY),
        ]);
        self.engine
            .bridge_send(view, Some(frame), "viewer-words", &payload);
    }

    /// The open viewer says what it shows.
    pub(super) fn viewer_shows(&mut self, view: ViewId, frame: &FrameRef, source: ViewerSource) {
        if let Some(viewer) = self
            .viewer
            .as_mut()
            .filter(|v| v.view == view && v.frame.id == frame.id)
        {
            viewer.source = Some(source);
        }
    }

    /// A key before the page sees it; `true`: the open viewer took it.
    pub(super) fn viewer_key(&mut self, keysym: u32, held: Modifiers, cx: &mut AppCx<'_>) -> bool {
        let focused = cx.focused();
        if focused != Some(page_key()) && focused != Some(glance::k_area()) {
            self.viewer_taken = Default::default();
            return false;
        }
        let Some(key) = viewer_code(keysym) else {
            return false;
        };
        self.viewer_taken.release(key as u32);
        // `+` may need Shift; Shift with the others is the page's.
        let shifted = held.shift && !matches!(key, Key::Larger | Key::Smaller);
        if held.ctrl || held.alt || held.logo || shifted {
            return false;
        }
        let took = match key {
            Key::Larger => self.viewer_resize(true),
            Key::Smaller => self.viewer_resize(false),
            Key::Pin => self.viewer_tell("pin").is_some(),
            Key::Close => {
                let closed = self.viewer_tell("close");
                if let Some((view, frame)) = &closed {
                    self.viewer = None;
                    self.zoom_forget(*view, Some(frame));
                }
                closed.is_some()
            }
            Key::Copy => self.viewer_keyed(ViewerAct::Copy, cx),
            Key::Save => self.viewer_keyed(ViewerAct::Save, cx),
        };
        if took {
            self.viewer_taken.press(key as u32);
        }
        took
    }

    /// The view and frame of the viewer that is up in front.
    fn viewer_live(&mut self) -> Option<(ViewId, FrameRef)> {
        let front = self.front_view().filter(|_| !self.stopped);
        self.viewer
            .take_if(|v| front != Some(v.view) || v.heard.elapsed() > LEASE);
        self.viewer.as_ref().map(|v| (v.view, v.frame.clone()))
    }

    /// Tells the live viewer to do `word`.
    fn viewer_tell(&mut self, word: &'static str) -> Option<(ViewId, String)> {
        let (view, frame) = self.viewer_live()?;
        let payload = crate::bridge::viewer_word(word);
        self.engine
            .bridge_send(view, Some(&frame.id), "viewer-do", &payload);
        Some((view, frame.id))
    }

    fn viewer_done(&mut self, view: ViewId, frame: &str, word: &'static str) {
        let payload = crate::bridge::viewer_word(word);
        self.engine
            .bridge_send(view, Some(frame), "viewer-done", &payload);
    }

    /// `C` or `G`: the key is the person's press, which the page never gets.
    fn viewer_keyed(&mut self, act: ViewerAct, cx: &mut AppCx<'_>) -> bool {
        let Some((view, frame)) = self.viewer_live() else {
            return false;
        };
        // For the downloads' own rule alone: the page got no input.
        self.guard.downloads.input(view);
        if let Some(address) = self.viewer_act(view, &frame, act) {
            cx.copy_typed(clipboard::copy_offers(address, String::new(), Vec::new()));
        }
        true
    }

    /// A button of the viewer; the address to publish, if that is what it does.
    pub(super) fn viewer_pressed(
        &mut self,
        view: ViewId,
        frame: &FrameRef,
        act: ViewerAct,
    ) -> Option<String> {
        let (live, shown) = self.viewer_live()?;
        if live != view || shown.id != frame.id {
            return None;
        }
        self.viewer_act(view, &shown, act)
    }

    fn viewer_act(&mut self, view: ViewId, frame: &FrameRef, act: ViewerAct) -> Option<String> {
        let source = self.viewer.as_ref().and_then(|v| v.source.as_ref());
        let plan = source.map_or(Plan::Refused, |s| berilo_zoom::plan(act, s, &frame.url));
        let waits = match plan {
            Plan::Save(url) => {
                self.engine.save(view, &url);
                Waits::Download {
                    url,
                    id: None,
                    request: None,
                }
            }
            Plan::CopyPicture(url) => {
                let id = self.ask_copy(view);
                self.engine.copy_picture(view, &url, id);
                Waits::Picture(id)
            }
            Plan::CopyAddress(url) => {
                self.viewer_done(view, &frame.id, "copied");
                return Some(url);
            }
            Plan::Blob => {
                self.viewer_done(view, &frame.id, "blob");
                return None;
            }
            Plan::Refused => {
                self.viewer_done(view, &frame.id, "failed");
                return None;
            }
        };
        self.viewer_job = Some(Job {
            view,
            frame: frame.id.clone(),
            waits,
        });
        None
    }

    /// The number of a new picture request for the clipboard from `view`.
    pub(super) fn ask_copy(&mut self, view: ViewId) -> u32 {
        self.copy_serial = self.copy_serial.wrapping_add(1);
        self.copy_wait = Some(CopyWait::new(self.copy_serial, view, Instant::now()));
        self.copy_serial
    }

    /// Whether the picture `id` of `view` is still the one to publish.
    pub(super) fn copy_due(&self, view: ViewId, id: u32) -> bool {
        let front = self.front_view();
        self.copy_wait
            .as_ref()
            .is_some_and(|w| w.takes(view, id, front, Instant::now()))
    }

    /// Follows the viewer's copy or save to its end, and tells the viewer.
    pub(super) fn viewer_saw(&mut self, event: &EngineEvent) {
        let due =
            matches!(event, EngineEvent::ImagePng { view, id, .. } if self.copy_due(*view, *id));
        let Some(job) = &mut self.viewer_job else {
            return;
        };
        let word = match (&mut job.waits, event) {
            (Waits::Picture(asked), EngineEvent::ImagePng { view, id, png })
                if *view == job.view && id == asked =>
            {
                if png.is_empty() || !due {
                    "failed"
                } else {
                    "copied"
                }
            }
            (Waits::Download { url, .. }, EngineEvent::DownloadRefused { view, url: of })
                if *view == job.view && of == url =>
            {
                "failed"
            }
            (
                Waits::Download { url, id, request },
                EngineEvent::Request {
                    view,
                    id: asked,
                    request:
                        Request::Download {
                            id: held,
                            url: to,
                            original_url,
                            ..
                        },
                    ..
                },
            ) if *view == job.view && (to == url || original_url == url) => {
                *id = Some(*held);
                *request = Some(*asked);
                return;
            }
            (Waits::Download { id, .. }, EngineEvent::Download { id: of, state, .. })
                if *id == Some(*of) =>
            {
                match state {
                    DownloadState::Done(_) => "saved",
                    DownloadState::Running => return,
                    DownloadState::Cancelled | DownloadState::Failed => "failed",
                }
            }
            _ => return,
        };
        if let Some(job) = self.viewer_job.take() {
            self.viewer_done(job.view, &job.frame, word);
        }
    }

    /// The download of the request `denied` was refused: by the rules, the
    /// person's answer, or no file to write it in.
    pub(super) fn viewer_refused(&mut self, denied: RequestId) {
        let refused = self.viewer_job.take_if(
            |job| matches!(job.waits, Waits::Download { request, .. } if request == Some(denied)),
        );
        if let Some(job) = refused {
            self.viewer_done(job.view, &job.frame, "failed");
        }
    }

    /// One step of the open viewer's size, remembered. `false`: none is open.
    pub(super) fn viewer_resize(&mut self, up: bool) -> bool {
        let Some((view, frame)) = self.viewer_live() else {
            return false;
        };
        let frame = frame.id;
        let mut values = self.settings.clone();
        let now = values.image_zoom_percent;
        let next = if up {
            now + IMAGE_ZOOM_STEP
        } else {
            now.saturating_sub(IMAGE_ZOOM_STEP)
        };
        values.image_zoom_percent = next.clamp(IMAGE_ZOOM_MIN, IMAGE_ZOOM_MAX);
        if values != self.settings {
            self.apply_settings(values, true);
        }
        self.send_viewer_size(view, &frame);
        true
    }

    /// The repeats and the release of a key the viewer took are not the
    /// page's either: one step a press, however long it is held.
    pub(super) fn viewer_holds(&mut self, ev: &AreaInput) -> bool {
        let AreaInput::Key {
            keysym,
            pressed,
            repeat,
            ..
        } = ev
        else {
            return false;
        };
        let Some(key) = viewer_code(*keysym).map(|k| k as u32) else {
            return false;
        };
        if *pressed {
            *repeat && self.viewer_taken.holds(key)
        } else {
            self.viewer_taken.release(key)
        }
    }

    /// The viewer's page goes somewhere else, or is gone.
    pub(super) fn viewer_page_left(&mut self, event: &EngineEvent) {
        if let EngineEvent::Closed { view } | EngineEvent::Crashed { view, .. } = event {
            self.zoom_forget(*view, None);
        }
        let gone = match (&self.viewer, event) {
            (
                Some(Viewer { view: at, .. }),
                EngineEvent::Url { view, .. }
                | EngineEvent::CertState { view, .. }
                | EngineEvent::Closed { view, .. }
                | EngineEvent::Crashed { view, .. },
            ) => at == view,
            // A subframe's new document: its viewer went with the old one.
            (
                Some(Viewer {
                    view: at,
                    frame: shown,
                    ..
                }),
                EngineEvent::FrameReady { view, frame },
            ) => at == view && shown.id == frame.id,
            _ => false,
        };
        if gone {
            self.viewer = None;
        }
    }

    /// Another tab or a glance came in front of the viewer's page.
    pub(super) fn forget_viewer_behind(&mut self) {
        if let Some(view) = self.viewer.as_ref().map(|v| v.view) {
            if self.tabs.owns(view) && self.front_view() != Some(view) {
                self.viewer = None;
            }
        }
    }
}
