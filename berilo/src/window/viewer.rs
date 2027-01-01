//! The window's side of the house image viewer (BER-22): the `+`, `−` and Ctrl+wheel Berilo takes while one is open, the size it answers with, and the sharper pictures it looks for (BER-29). The page only says that a viewer is up; it cannot write the setting.

use std::{
    os::unix::fs::DirBuilderExt as _,
    time::{Duration, Instant},
};

use berilo_core::ProfileId;
use berilo_data::zoom_memory;
use berilo_engine::{
    bridge::{FrameRef, ViewerState, ZoomFind, ZoomKind},
    EngineEvent, Look, ViewId,
};
use berilo_zoom::Comparison;
use celestina_app::{AppCx, AreaInput, Modifiers};

use super::{library_dir, now_secs, page_key, Browser, Host, Message};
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
                self.viewer = Some(Viewer {
                    view,
                    frame,
                    heard: Instant::now(),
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
            }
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

    /// A key before the page sees it; `true`: it changed the viewer's size.
    pub(super) fn viewer_key(&mut self, keysym: u32, held: Modifiers, cx: &mut AppCx<'_>) -> bool {
        let focused = cx.focused();
        if focused != Some(page_key()) && focused != Some(glance::k_area()) {
            self.viewer_taken = Default::default();
            return false;
        }
        let Some(up) = direction(keysym) else {
            return false;
        };
        self.viewer_taken.release(u32::from(up));
        if held.ctrl || held.alt || held.logo {
            return false;
        }
        if !self.viewer_resize(up) {
            return false;
        }
        self.viewer_taken.press(u32::from(up));
        true
    }

    /// One step of the open viewer's size, remembered. `false`: none is open.
    pub(super) fn viewer_resize(&mut self, up: bool) -> bool {
        let front = self.front_view().filter(|_| !self.stopped);
        self.viewer
            .take_if(|v| front != Some(v.view) || v.heard.elapsed() > LEASE);
        let Some(Viewer { view, frame, .. }) = &self.viewer else {
            return false;
        };
        let (view, frame) = (*view, frame.id.clone());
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
        let Some(key) = direction(*keysym).map(u32::from) else {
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
