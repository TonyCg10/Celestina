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
};

use celestina_app::{controls::ImageHandle, Graveyard, VideoCx};
use celestina_wayland::egl::{GlHandle, VideoTarget, VideoTargetError};
use libmpv2::{
    events::Event,
    render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType},
    Mpv,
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
/// Dropped anywhere: what it holds is freed at the start of the window's
/// next frame.
pub struct Player {
    parts: Option<Parts<Quiet, VideoTarget>>,
    image: Option<ImageHandle>,
    updated: Arc<UpdateFlag>,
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
        match self.display_size() {
            Some(video) => self.frame(cx, fitted(video, room)),
            None => {
                // libmpv still gets its renders while it opens the file.
                self.frame(cx, room);
                None
            }
        }
    }

    /// The video's size as it is shown, turned if the file says so.
    fn display_size(&self) -> Option<(u32, u32)> {
        let mpv = self.mpv()?;
        let read = |name| mpv.get_property::<i64>(name).ok();
        let side = |name| {
            read(name)
                .and_then(|px| u32::try_from(px).ok())
                .filter(|px| *px > 0)
        };
        let (w, h) = (side("dwidth")?, side("dheight")?);
        match read("video-out-params/rotate") {
            Some(90 | 270) => Some((h, w)),
            _ => Some((w, h)),
        }
    }

    /// What happened since the last call, without waiting.
    pub fn events(&mut self) -> impl Iterator<Item = VideoEvent> {
        let mut out = Vec::new();
        if let Some(mpv) = self.mpv() {
            while let Some(event) = mpv.wait_event(0.0) {
                match event {
                    Ok(Event::FileLoaded) => out.push(VideoEvent::Started),
                    Ok(Event::EndFile(reason)) if reason == END_FILE_ERROR => {
                        out.push(VideoEvent::Failed("the file could not be played".into()));
                    }
                    Ok(Event::EndFile(_)) => out.push(VideoEvent::Ended),
                    Ok(_) => {}
                    Err(error) => out.push(VideoEvent::Failed(error.to_string())),
                }
            }
        }
        out.into_iter()
    }
}

/// The largest size of `video`'s shape inside `room`.
fn fitted(video: (u32, u32), room: (u32, u32)) -> (u32, u32) {
    let scale = (f64::from(room.0) / f64::from(video.0.max(1)))
        .min(f64::from(room.1) / f64::from(video.1.max(1)));
    let side = |px: u32| (f64::from(px) * scale).round().max(1.0) as u32;
    (side(video.0), side(video.1))
}

/// libmpv and the GL objects wait in the graveyard for a frame.
impl Drop for Player {
    fn drop(&mut self) {
        if let Some(parts) = self.parts.take() {
            self.graveyard.bury(self.image.take(), Box::new(parts));
        }
    }
}

#[cfg(test)]
mod tests;
