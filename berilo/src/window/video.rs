//! The window's side of the house video keys: it says which keys they are and shows what one did. No message from a page changes a setting.

use std::time::Instant;

use berilo_engine::{
    bridge::{FrameRef, VideoMessage},
    ViewId,
};
use berilo_settings::VideoKey;
use celestina_app::AppCx;

use super::{Browser, Host};

impl<E: Host> Browser<E> {
    /// The guard let it through: a question, or a cue of a visible view after
    /// real input.
    pub(super) fn video_heard(&mut self, view: ViewId, frame: &FrameRef, message: VideoMessage) {
        match message {
            VideoMessage::Ask => {
                let s = &self.settings;
                let payload = crate::bridge::video_settings(
                    s.video_keys,
                    VideoKey::ALL.map(|k| s.video_binds[k as usize]),
                    s.video_back_seconds.number(),
                    s.video_forward_seconds.number(),
                );
                self.engine
                    .bridge_send(view, Some(&frame.id), "video-settings", &payload);
            }
            VideoMessage::Cue { cue, rect } => {
                // A glance has no page area to place the capsule by.
                if self.active_view() == Some(view) && self.front_view() == Some(view) {
                    self.ui.web.video.show(view, cue, rect, Instant::now());
                    self.redraw_due = true;
                }
            }
        }
    }

    /// Draws the capsule go once its time is over, and starts its timer.
    pub(super) fn reconcile_video(&mut self, cx: &mut AppCx<'_>) {
        let now = Instant::now();
        if self.ui.web.video.ripen(now) {
            self.redraw_here(cx);
        }
        if let Some(wait) = self.ui.web.video.arm(now) {
            self.wake_after(wait);
        }
    }
}
