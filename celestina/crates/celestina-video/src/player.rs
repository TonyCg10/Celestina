//! A libmpv player drawing into a `VideoTarget` the painter adopts; it renders
//! only when libmpv says a new frame is ready, and frees its render context
//! before `Mpv`, with the GL context current.

use std::{
    ffi::c_void,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};

use celestina_app::{controls::ImageHandle, Graveyard, Lingering, VideoCx};
use celestina_wayland::egl::{GlHandle, VideoTarget, VideoTargetError};
use libmpv2::{
    events::{Event, PropertyData},
    render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType},
    Format, Mpv,
};

/// `mpv_end_file_reason`'s `MPV_END_FILE_REASON_ERROR`.
const END_FILE_ERROR: u32 = 4;

/// Why a player could not start.
#[derive(Debug, thiserror::Error)]
pub enum VideoError {
    #[error("libmpv: {0}")]
    Mpv(String),
    #[error(transparent)]
    Target(#[from] VideoTargetError),
}

impl From<libmpv2::Error> for VideoError {
    fn from(err: libmpv2::Error) -> Self {
        VideoError::Mpv(err.to_string())
    }
}

/// What happened to the file a player plays.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VideoEvent {
    /// It is loaded; pictures follow.
    Started,
    /// It ended or was stopped.
    Ended,
    /// It could not be played.
    Failed(String),
}

type Render<'a> = RenderContext<'a>;

self_cell::self_cell!(
    /// libmpv (a core of its own, or a client handle of an engine's core)
    /// and the render context that borrows it; the render context is
    /// dropped first.
    struct Session {
        owner: Mpv,
        #[covariant]
        dependent: Render,
    }
);

/// The session a player holds. Before it goes, the update callback is
/// swapped for one that captures nothing: libmpv2 =6.0.0 frees the boxed
/// callback before `mpv_render_context_free`, and libmpv's threads may call
/// it until that returns (seen as a crash on closing a live mirror). The
/// swap runs under libmpv's update lock, so the old callback is not running
/// once it returns, and a callback with no captures reads no freed memory.
pub(crate) struct Quiet(Session);

impl Drop for Quiet {
    fn drop(&mut self) {
        self.0
            .with_dependent_mut(|_, render| render.set_update_callback(|| {}));
    }
}

/// libmpv's "a new frame is ready", set from its thread: the first set
/// since the last take wakes the window, later ones fold into it.
#[derive(Default)]
pub(crate) struct UpdateFlag(AtomicBool);

impl UpdateFlag {
    /// Marks a frame ready; whether the window must be woken.
    pub(crate) fn set(&self) -> bool {
        !self.0.swap(true, Ordering::AcqRel)
    }

    /// Whether a frame is ready, clearing it.
    pub(crate) fn take(&self) -> bool {
        self.0.swap(false, Ordering::AcqRel)
    }
}

/// What a player frees with the GL context current, in this order: the
/// render context and libmpv (`session`), then the GL objects (`target`).
pub(crate) struct Parts<S, T: Destroy> {
    pub(crate) session: Option<S>,
    pub(crate) target: T,
}

/// GL objects deleted with the context current.
pub(crate) trait Destroy {
    fn destroy(&mut self);
}

impl Destroy for VideoTarget {
    fn destroy(&mut self) {
        VideoTarget::destroy(self);
    }
}

impl<S, T: Destroy> Drop for Parts<S, T> {
    fn drop(&mut self) {
        drop(self.session.take());
        self.target.destroy();
    }
}

fn proc_address(gl: &GlHandle, name: &str) -> *mut c_void {
    gl.proc_address(name).cast_mut()
}

/// A libmpv player whose picture is a toolkit image. Make it, and call
/// [`Player::frame`], from `App::video` (the GL context is current there).
/// Dropped anywhere: it is told to stop, and what it holds is freed at the
/// start of the first frame that finds it stopped.
pub struct Player {
    parts: Option<Parts<Quiet, VideoTarget>>,
    image: Option<ImageHandle>,
    updated: Arc<UpdateFlag>,
    size: ShownSize,
    state: Playing,
    happened: Vec<VideoEvent>,
    graveyard: Graveyard,
}

impl Player {
    /// Starts libmpv with `vo=libmpv`, `video-timing-offset=0` (a render
    /// never waits on the loop) and then `options`, and its render context
    /// on the shared GL context with the connection's `wl_display`.
    pub fn new(options: &[(&str, String)], cx: &VideoCx<'_>) -> Result<Player, VideoError> {
        let mpv = Mpv::with_initializer(|init| {
            init.set_property("vo", "libmpv".to_owned())?;
            init.set_property("video-timing-offset", "0".to_owned())?;
            for (name, value) in options {
                init.set_property(name, value.clone())?;
            }
            Ok(())
        })?;
        Self::render(mpv, cx)
    }

    /// Renders the core `client` is a handle of (`Mpv::create_client` on an
    /// engine's core, which must run with `vo=libmpv`) with a render context
    /// on the shared GL context. The player holds `client` and frees the
    /// render context before it; the core stays its owner's and ends with its
    /// last handle. A core takes one render context: a second attach fails.
    pub fn attach(client: Mpv, cx: &VideoCx<'_>) -> Result<Player, VideoError> {
        Self::render(client, cx)
    }

    fn render(mpv: Mpv, cx: &VideoCx<'_>) -> Result<Player, VideoError> {
        for name in ShownSize::OBSERVED {
            mpv.observe_property(name, Format::Int64, 0)?;
        }
        for name in Playing::OBSERVED {
            mpv.observe_property(name, Format::Flag, 0)?;
        }
        let gl = cx.gl().clone();
        let display = gl.wayland_display();
        let mut session = Session::try_new(mpv, |mpv| {
            mpv.create_render_context([
                RenderParam::ApiType(RenderParamApiType::OpenGl),
                RenderParam::InitParams(OpenGLInitParams {
                    get_proc_address: proc_address,
                    ctx: gl.clone(),
                }),
                RenderParam::WaylandDisplay(display),
            ])
        })?;
        let updated = Arc::new(UpdateFlag::default());
        let flag = Arc::clone(&updated);
        let waker = cx.waker();
        session.with_dependent_mut(|_, render| {
            render.set_update_callback(move || {
                if flag.set() {
                    waker.wake();
                }
            });
        });
        Ok(Player {
            parts: Some(Parts {
                session: Some(Quiet(session)),
                target: VideoTarget::new(&gl),
            }),
            image: None,
            updated,
            size: ShownSize::default(),
            state: Playing::default(),
            happened: Vec::new(),
            graveyard: cx.graveyard(),
        })
    }

    fn mpv(&self) -> Option<&Mpv> {
        self.parts
            .as_ref()
            .and_then(|parts| parts.session.as_ref())
            .map(|quiet| quiet.0.borrow_owner())
    }

    /// Plays `path` (a file or a FIFO); a path that is not UTF-8 is
    /// reported as a failure.
    pub fn load(&self, path: &Path) -> Result<(), VideoError> {
        let mpv = self
            .mpv()
            .ok_or(VideoError::Mpv("the player is gone".into()))?;
        let path = path
            .to_str()
            .ok_or(VideoError::Mpv("the path is not UTF-8".into()))?;
        mpv.command("loadfile", &[path])?;
        Ok(())
    }

    /// Pauses or resumes playback.
    pub fn set_paused(&self, paused: bool) -> Result<(), VideoError> {
        let mpv = self
            .mpv()
            .ok_or(VideoError::Mpv("the player is gone".into()))?;
        mpv.set_property("pause", paused)?;
        Ok(())
    }

    /// The picture at `size` px (the buffer size it is shown at): rendered
    /// anew when libmpv has a new frame or the size changed, else the last
    /// one. `None` before the target can be made.
    pub fn frame(&mut self, cx: &mut VideoCx<'_>, size: (u32, u32)) -> Option<ImageHandle> {
        let parts = self.parts.as_mut()?;
        match parts.target.ensure(size) {
            Ok(true) => {
                if let Some(old) = self.image.take() {
                    cx.release(old);
                }
                self.image = parts
                    .target
                    .texture()
                    .and_then(|texture| cx.adopt(texture, parts.target.size()));
                self.updated.set();
            }
            Ok(false) => {}
            Err(error) => {
                tracing::warn!(%error, "video: no target");
                return self.image;
            }
        }
        if self.updated.take() {
            let (w, h) = parts.target.size();
            let side = |px: u32| i32::try_from(px).unwrap_or(i32::MAX);
            if let Some(session) = &parts.session {
                if let Err(error) = session.0.borrow_dependent().render::<GlHandle>(
                    parts.target.fbo(),
                    side(w),
                    side(h),
                    false,
                ) {
                    tracing::warn!(%error, "video: render failed");
                }
            }
            parts.target.restore(cx.buffer());
        }
        self.image
    }

    /// [`Player::frame`] with the picture in the video's own shape, as large
    /// as fits in `room`: libmpv draws no bars into it, so a caller may draw
    /// it into a rectangle of that shape. `None` until the video's size is
    /// known.
    pub fn frame_fitted(&mut self, cx: &mut VideoCx<'_>, room: (u32, u32)) -> Option<ImageHandle> {
        self.drain();
        match self.size.shown() {
            Some(video) => self.frame(cx, fitted(video, room)),
            None => {
                // libmpv still gets its renders while it opens the file.
                self.frame(cx, room);
                None
            }
        }
    }

    /// What happened since the last call, without waiting.
    pub fn events(&mut self) -> impl Iterator<Item = VideoEvent> {
        self.drain();
        std::mem::take(&mut self.happened).into_iter()
    }

    /// Takes what libmpv queued: the observed size and the file's fate. It
    /// never waits on the core, which a property read does while a file
    /// loads.
    fn drain(&mut self) {
        let Some(quiet) = self.parts.as_ref().and_then(|p| p.session.as_ref()) else {
            return;
        };
        let mpv = quiet.0.borrow_owner();
        for event in std::iter::from_fn(queued(mpv)).flatten() {
            match event {
                Ok(Event::FileLoaded) => self.happened.push(VideoEvent::Started),
                Ok(Event::EndFile(reason)) if reason == END_FILE_ERROR => {
                    self.happened
                        .push(VideoEvent::Failed("the file could not be played".into()));
                }
                Ok(Event::EndFile(_)) => self.happened.push(VideoEvent::Ended),
                Ok(Event::PropertyChange {
                    name,
                    change: PropertyData::Int64(value),
                    ..
                }) => self.size.set(name, value),
                Ok(Event::PropertyChange {
                    name,
                    change: PropertyData::Flag(value),
                    ..
                }) => self.state.set(name, value),
                Ok(_) => {}
                Err(error) => self.happened.push(VideoEvent::Failed(error.to_string())),
            }
        }
    }
}

/// The queue of `mpv`, one call per event, without waiting. libmpv2 6.0.0
/// answers `None` both for an empty queue and for an observed property that
/// became unavailable, so only as many in a row as there are observed
/// properties, and one more, mean empty. The inner `None` is such a miss.
fn queued<'a>(mpv: &'a Mpv) -> impl FnMut() -> Option<Option<libmpv2::Result<Event<'a>>>> + 'a {
    const ENOUGH: usize = ShownSize::OBSERVED.len() + Playing::OBSERVED.len() + 1;
    let mut misses = 0;
    move || {
        let event = mpv.wait_event(0.0);
        misses = if event.is_some() { 0 } else { misses + 1 };
        (misses < ENOUGH).then_some(event)
    }
}

/// The video's size as libmpv last reported it.
#[derive(Default)]
struct ShownSize {
    width: i64,
    height: i64,
    turn: i64,
}

impl ShownSize {
    /// The properties it is made of.
    const OBSERVED: [&'static str; 3] = ["dwidth", "dheight", "video-out-params/rotate"];

    fn set(&mut self, name: &str, value: i64) {
        match name {
            "dwidth" => self.width = value,
            "dheight" => self.height = value,
            "video-out-params/rotate" => self.turn = value,
            _ => {}
        }
    }

    /// The size as it is shown, turned if the file says so.
    fn shown(&self) -> Option<(u32, u32)> {
        let side = |px: i64| u32::try_from(px).ok().filter(|px| *px > 0);
        let (w, h) = (side(self.width)?, side(self.height)?);
        match self.turn {
            90 | 270 => Some((h, w)),
            _ => Some((w, h)),
        }
    }
}

/// The largest size of `video`'s shape inside `room`.
fn fitted(video: (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let scale = (f64::from(room.0) / f64::from(video.0.max(1)))
        .min(f64::from(room.1) / f64::from(video.1.max(1)));
    let side = |px: u32| (f64::from(px) * scale).round().max(1.0) as u32;
    (side(video.0), side(video.1))
}

/// How long a stopped player is waited for before it is freed anyway.
const STOP_WAIT: Duration = Duration::from_secs(2);

/// A dropped player closing its video. Freeing the render context while the
/// video is up makes libmpv tear it down inside the call, about 190 ms of
/// the loop; once libmpv has done it by itself the call takes none.
struct Closing {
    parts: Parts<Quiet, VideoTarget>,
    state: Playing,
    since: Instant,
}

impl Lingering for Closing {
    fn gone(&mut self) -> bool {
        if let Some(quiet) = self.parts.session.as_ref() {
            let mpv = quiet.0.borrow_owner();
            for event in std::iter::from_fn(queued(mpv)).flatten() {
                if let Ok(Event::PropertyChange {
                    name,
                    change: PropertyData::Flag(value),
                    ..
                }) = event
                {
                    self.state.set(name, value);
                }
            }
        }
        self.state.over() || self.since.elapsed() >= STOP_WAIT
    }
}

/// Whether libmpv still holds a video.
#[derive(Clone, Copy, Default)]
struct Playing {
    idle: bool,
    output: bool,
}

impl Playing {
    /// The properties it is made of.
    const OBSERVED: [&'static str; 2] = ["idle-active", "vo-configured"];

    fn set(&mut self, name: &str, value: bool) {
        match name {
            "idle-active" => self.idle = value,
            "vo-configured" => self.output = value,
            _ => {}
        }
    }

    /// Nothing plays and no video output is up.
    fn over(self) -> bool {
        self.idle && !self.output
    }
}

/// libmpv and the GL objects wait in the graveyard for a frame.
impl Drop for Player {
    fn drop(&mut self) {
        self.drain();
        let Some(parts) = self.parts.take() else {
            return;
        };
        if let Some(quiet) = parts.session.as_ref() {
            // The call waits only for the core to take the command (about 2 ms
            // while a file loads); the teardown runs on its own thread.
            if let Err(error) = quiet.0.borrow_owner().command("stop", &[]) {
                tracing::warn!(%error, "video: stop failed");
            }
        }
        let closing = Closing {
            parts,
            state: self.state,
            since: Instant::now(),
        };
        self.graveyard.linger(self.image.take(), Box::new(closing));
    }
}

#[cfg(test)]
mod tests;
