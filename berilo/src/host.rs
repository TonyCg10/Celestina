//! The engine as the window drives it (pictures, GL context, pump) and the
//! pump clock thread that wakes the UI loop when CEF's work is due.

use std::{
    num::NonZeroU32,
    sync::mpsc::{self, RecvTimeoutError},
    time::Instant,
};

use berilo_engine::{
    cef::CefEngine,
    world::{Feature, FrameId},
    Engine, ViewId,
};
use berilo_translate::message::{text, Command};
use celestina_wayland::egl::GlHandle;

/// The page's end of a translation: what its script in Berilo's isolated
/// world is sent, in the document that spoke last. A document that is gone
/// takes nothing. The answers are `EngineEvent::World`'s.
pub trait PageText {
    /// Whether pages can be read and changed. Until they can, nothing of
    /// translation is on screen.
    fn reads_pages(&self) -> bool;
    /// The page gives its blocks as `run`, what is on screen first; never
    /// the value of a field nor editable text. `false`: it was not asked.
    fn page_blocks(&mut self, view: ViewId, frame: FrameId, run: u32) -> bool;
    /// `text` takes the place of the text of `block`. It is as hostile as the
    /// page: only its text goes in, into the nodes that are there. `false`:
    /// it never will.
    fn page_put(&mut self, view: ViewId, frame: FrameId, run: u32, block: u32, text: &str) -> bool;
    /// The page shows its own text again and gives no more blocks of `run`.
    fn page_restore(&mut self, view: ViewId, frame: FrameId, run: u32);
}

impl PageText for CefEngine {
    fn reads_pages(&self) -> bool {
        true
    }

    fn page_blocks(&mut self, view: ViewId, frame: FrameId, run: u32) -> bool {
        let take = text(Command::Take { run });
        self.world_send_anew(view, frame, Feature::Translate, &take)
    }

    fn page_put(&mut self, view: ViewId, frame: FrameId, run: u32, block: u32, said: &str) -> bool {
        let text = text(Command::Put {
            run,
            block,
            text: said,
        });
        self.world_send(view, frame, Feature::Translate, &text)
    }

    fn page_restore(&mut self, view: ViewId, frame: FrameId, run: u32) {
        let restore = text(Command::Restore { run });
        self.world_send_anew(view, frame, Feature::Translate, &restore);
    }
}

/// What the window needs beyond [`Engine`]: the frames as GL textures and
/// the external message pump. Tests implement it on a fake engine.
pub trait Host: Engine + PageText {
    /// The shared context frames are imported on; called once, from the
    /// first frame.
    fn attach_gl(&mut self, gl: &GlHandle);
    /// A view's page picture, or its open list's (`popup`): texture, size px
    /// and a generation that changes when the texture is a new one.
    fn picture(&self, view: ViewId, popup: bool) -> Option<(NonZeroU32, (u32, u32), u64)>;
    /// CEF asked for work in `delay_ms`.
    fn schedule(&mut self, now: Instant, delay_ms: i64);
    /// Runs CEF's work if due.
    fn pump(&mut self, now: Instant) -> bool;
    fn pump_deadline(&self) -> Option<Instant>;
    /// The engine's memory of certificate exceptions must go (the guard's
    /// own ended).
    fn clear_cert_exceptions(&mut self);
    /// Berilo's message to a frame's bridge script.
    fn bridge_send(&mut self, view: ViewId, frame: Option<&str>, kind: &str, payload: &str);
    /// Starts a data fetch outside any page (filter lists).
    fn fetch(
        &mut self,
        url: &str,
        max: usize,
        timeout: std::time::Duration,
    ) -> berilo_engine::FetchId;
    /// [`Host::fetch`] that no other origin may answer.
    fn fetch_pinned(
        &mut self,
        url: &str,
        max: usize,
        timeout: std::time::Duration,
    ) -> berilo_engine::FetchId;
    /// Starts the fetch of a file of the translation catalogue.
    fn fetch_model(&mut self, file: &berilo_translate::File) -> berilo_engine::FetchId;
    /// Stops a fetch, which then answers nothing.
    fn stop_fetch(&mut self, id: berilo_engine::FetchId);
    /// Starts a vault site icon's fetch.
    fn fetch_icon(&mut self, url: &str) -> berilo_engine::FetchId;
    /// One screen-share frame (RGBA) to a frame; false when dropped.
    fn share_frame(
        &mut self,
        view: ViewId,
        frame: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> bool;
    fn share_ended(&mut self, view: ViewId);
    /// A package's script in a frame.
    fn run_script(&mut self, view: ViewId, frame: &str, source: &str, code: &str);
}

impl Host for CefEngine {
    fn attach_gl(&mut self, gl: &GlHandle) {
        self.set_gl(gl);
    }

    fn picture(&self, view: ViewId, popup: bool) -> Option<(NonZeroU32, (u32, u32), u64)> {
        CefEngine::picture(self, view, popup)
    }

    fn schedule(&mut self, now: Instant, delay_ms: i64) {
        CefEngine::schedule(self, now, delay_ms);
    }

    fn pump(&mut self, now: Instant) -> bool {
        CefEngine::pump(self, now)
    }

    fn pump_deadline(&self) -> Option<Instant> {
        CefEngine::pump_deadline(self)
    }

    fn fetch(
        &mut self,
        url: &str,
        max: usize,
        timeout: std::time::Duration,
    ) -> berilo_engine::FetchId {
        CefEngine::fetch(self, url, max, timeout)
    }

    fn fetch_pinned(
        &mut self,
        url: &str,
        max: usize,
        timeout: std::time::Duration,
    ) -> berilo_engine::FetchId {
        CefEngine::fetch_pinned(self, url, max, timeout)
    }

    fn fetch_model(&mut self, file: &berilo_translate::File) -> berilo_engine::FetchId {
        CefEngine::fetch_model(self, file)
    }

    fn stop_fetch(&mut self, id: berilo_engine::FetchId) {
        CefEngine::stop_fetch(self, id);
    }

    fn fetch_icon(&mut self, url: &str) -> berilo_engine::FetchId {
        CefEngine::fetch_icon(self, url)
    }

    fn clear_cert_exceptions(&mut self) {
        CefEngine::clear_cert_exceptions(self);
    }

    fn bridge_send(&mut self, view: ViewId, frame: Option<&str>, kind: &str, payload: &str) {
        CefEngine::bridge_send(self, view, frame, kind, payload);
    }
    fn share_frame(
        &mut self,
        view: ViewId,
        frame: &str,
        width: u32,
        height: u32,
        rgba: &[u8],
    ) -> bool {
        CefEngine::share_frame(self, view, frame, width, height, rgba)
    }
    fn share_ended(&mut self, view: ViewId) {
        CefEngine::share_ended(self, view);
    }
    fn run_script(&mut self, view: ViewId, frame: &str, source: &str, code: &str) {
        CefEngine::run_script(self, view, frame, source, code);
    }
}

/// A thread that calls `fire` at the earliest instant armed since the last
/// firing. Ends when `fire` returns false (the loop is gone) or the clock is
/// dropped.
#[derive(Debug)]
pub struct PumpClock {
    arm: mpsc::Sender<Instant>,
}

impl PumpClock {
    pub fn start(fire: impl Fn() -> bool + Send + 'static) -> std::io::Result<Self> {
        let (arm, armed) = mpsc::channel::<Instant>();
        std::thread::Builder::new()
            .name("berilo-pump-clock".to_owned())
            .spawn(move || {
                let mut next: Option<Instant> = None;
                loop {
                    let got = match next {
                        Some(at) => {
                            armed.recv_timeout(at.saturating_duration_since(Instant::now()))
                        }
                        None => armed.recv().map_err(|_| RecvTimeoutError::Disconnected),
                    };
                    match got {
                        Ok(at) => next = Some(next.map_or(at, |n| n.min(at))),
                        Err(RecvTimeoutError::Timeout) => {
                            next = None;
                            if !fire() {
                                return;
                            }
                        }
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
            })?;
        Ok(Self { arm })
    }

    /// Fires at `at` unless an earlier instant is armed already.
    pub fn arm(&self, at: Instant) {
        let _ = self.arm.send(at);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            atomic::{AtomicU32, Ordering},
            Arc,
        },
        time::Duration,
    };

    use super::*;

    #[test]
    fn clock_fires_once_at_the_earliest_armed_instant() -> Result<(), Box<dyn std::error::Error>> {
        let fired = Arc::new(AtomicU32::new(0));
        let count = Arc::clone(&fired);
        let clock = PumpClock::start(move || {
            count.fetch_add(1, Ordering::SeqCst);
            true
        })?;
        let now = Instant::now();
        clock.arm(now + Duration::from_secs(60));
        clock.arm(now + Duration::from_millis(20));
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(fired.load(Ordering::SeqCst), 1);
        Ok(())
    }
}
