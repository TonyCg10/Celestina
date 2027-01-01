//! The window's side of the house image viewer (BER-22): the `+`, `−` and Ctrl+wheel Berilo takes while one is open, and the size it answers with. The page only says that a viewer is up; it cannot write the setting.

use std::time::{Duration, Instant};

use berilo_engine::{
    bridge::{FrameRef, ViewerState},
    EngineEvent, ViewId,
};
use celestina_app::{AppCx, AreaInput, Modifiers};

use super::{page_key, Browser, Host};
use crate::prefs::{IMAGE_ZOOM_MAX, IMAGE_ZOOM_MIN, IMAGE_ZOOM_STEP};
use crate::web::glance;

/// How long a viewer counts as up without saying so again. The package says it
/// every half second: a frame removed from the page says nothing at its end.
pub(super) const LEASE: Duration = Duration::from_secs(2);

/// A frame whose image viewer is up.
pub(super) struct Viewer {
    view: ViewId,
    frame: FrameRef,
    /// When it last said so.
    pub(super) heard: Instant,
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
            }
        }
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
