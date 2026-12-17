//! EGL display, config and the single shared GLES 3 context, plus one EGL
//! window per surface. This is the only module of the shell allowed to use
//! `unsafe` (the design's §5.2 records the author's approval); every block
//! states the invariant it relies on.
#![allow(unsafe_code)]

use std::{ffi::c_void, num::NonZeroU32, rc::Rc};

use glow::HasContext;
use khronos_egl as egl;
use wayland_client::{protocol::wl_surface::WlSurface, Connection, Proxy};
use wayland_egl::WlEglSurface;

/// `EGL_PLATFORM_WAYLAND_KHR` (same value as the EXT alias); not exported by
/// the `khronos-egl` crate.
const EGL_PLATFORM_WAYLAND_KHR: egl::Enum = 0x31D8;

type Api = egl::DynamicInstance<egl::EGL1_5>;

/// What can go wrong between loading libEGL and swapping a buffer.
#[derive(Debug, thiserror::Error)]
pub enum EglError {
    #[error("cannot load libEGL")]
    Load(#[source] Box<dyn std::error::Error + Send + Sync + 'static>),
    #[error("{call} failed")]
    Call {
        call: &'static str,
        #[source]
        source: egl::Error,
    },
    #[error("no RGBA8 GLES3 window EGL config with an 8-bit stencil")]
    NoConfig,
    #[error("wl_egl_window_create failed")]
    Window(#[source] wayland_egl::Error),
    #[error("cannot create femtovg's OpenGL renderer")]
    Renderer(#[source] femtovg::ErrorKind),
}

fn call(call: &'static str) -> impl FnOnce(egl::Error) -> EglError {
    move |source| EglError::Call { call, source }
}

/// The process-wide EGL state: one display, one config, one GLES 3 context
/// and the `glow` loader bound to it.
pub struct Egl {
    api: Rc<Api>,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
    gl: Rc<glow::Context>,
    /// The loader and table a video picture renders with.
    handle: GlHandle,
}

/// A `wl_egl_window` plus its `EGLSurface`, sized to the buffer.
pub struct EglWindow {
    wl_egl: WlEglSurface,
    surface: egl::Surface,
}

impl Egl {
    /// Loads libEGL dynamically, opens the Wayland platform display and
    /// creates the shared GLES 3.0 context (RGBA 8/8/8/8, 8-bit stencil,
    /// window surfaces).
    pub fn new(conn: &Connection) -> Result<Self, EglError> {
        // SAFETY: loading libEGL.so.1 from the system; the EGL ABI is what the
        // crate expects.
        let api =
            Rc::new(unsafe { Api::load_required() }.map_err(|e| EglError::Load(Box::new(e)))?);

        let native = conn.backend().display_ptr().cast::<c_void>();
        // SAFETY: `native` is the live `wl_display*` of `conn`, which outlives
        // this struct (the runtime keeps the connection until shutdown).
        let display = unsafe {
            api.get_platform_display(EGL_PLATFORM_WAYLAND_KHR, native, &[egl::ATTRIB_NONE])
        }
        .map_err(call("eglGetPlatformDisplay(EGL_PLATFORM_WAYLAND_KHR)"))?;
        let (major, minor) = api.initialize(display).map_err(call("eglInitialize"))?;
        api.bind_api(egl::OPENGL_ES_API)
            .map_err(call("eglBindAPI(OPENGL_ES)"))?;

        let config_attribs = [
            egl::SURFACE_TYPE,
            egl::WINDOW_BIT,
            egl::RENDERABLE_TYPE,
            egl::OPENGL_ES3_BIT,
            egl::RED_SIZE,
            8,
            egl::GREEN_SIZE,
            8,
            egl::BLUE_SIZE,
            8,
            egl::ALPHA_SIZE,
            8,
            // femtovg fills concave paths through the stencil buffer; without
            // one every such fill degrades to its bounding box.
            egl::STENCIL_SIZE,
            8,
            egl::NONE,
        ];
        let config = api
            .choose_first_config(display, &config_attribs)
            .map_err(call("eglChooseConfig"))?
            .ok_or(EglError::NoConfig)?;

        let context_attribs = [
            egl::CONTEXT_MAJOR_VERSION,
            3,
            egl::CONTEXT_MINOR_VERSION,
            0,
            egl::NONE,
        ];
        let context = api
            .create_context(display, config, None, &context_attribs)
            .map_err(call("eglCreateContext(GLES 3.0)"))?;

        // `glow` reads GL_VERSION while loading, so the context must be current;
        // there is no surface yet, hence EGL_KHR_surfaceless_context.
        api.make_current(display, None, None, Some(context))
            .map_err(call(
                "eglMakeCurrent without a surface (EGL_KHR_surfaceless_context)",
            ))?;
        // SAFETY: eglGetProcAddress resolves GL entry points through libglvnd;
        // the returned pointers are only used while this context is current.
        let gl = Rc::new(unsafe {
            glow::Context::from_loader_function(|name| proc_address(&api, name))
        });

        let vendor = api
            .query_string(Some(display), egl::VENDOR)
            .map(|s| s.to_string_lossy().into_owned());
        tracing::info!(egl = format!("{major}.{minor}"), vendor = ?vendor.ok(), "EGL initialised, GLES 3.0 context created");

        let handle = GlHandle {
            api: Rc::clone(&api),
            gl: Rc::clone(&gl),
            display: native,
        };
        Ok(Self {
            api,
            display,
            config,
            context,
            gl,
            handle,
        })
    }

    /// The shared context's loader and table, for a video picture.
    pub fn handle(&self) -> &GlHandle {
        &self.handle
    }

    /// `eglGetProcAddress`, for loaders (femtovg) that build their own table.
    pub fn proc_address(&self, name: &str) -> *const c_void {
        proc_address(&self.api, name)
    }

    /// Creates the `wl_egl_window` and `EGLSurface` for `surface`, makes the
    /// shared context current on it and sets swap interval 0.
    pub fn create_window(
        &self,
        surface: &WlSurface,
        buffer: (u32, u32),
    ) -> Result<EglWindow, EglError> {
        let (w, h) = (buffer.0 as i32, buffer.1 as i32);
        let wl_egl = WlEglSurface::new(surface.id(), w, h).map_err(EglError::Window)?;
        // SAFETY: `wl_egl.ptr()` is a valid `wl_egl_window*` for the Wayland
        // platform of `self.display`, alive as long as `wl_egl` (owned below).
        let egl_surface = unsafe {
            self.api
                .create_window_surface(self.display, self.config, wl_egl.ptr().cast_mut(), None)
        }
        .map_err(call("eglCreateWindowSurface"))?;
        let window = EglWindow {
            wl_egl,
            surface: egl_surface,
        };
        self.make_current(&window, buffer)?;
        self.api
            .swap_interval(self.display, 0)
            .map_err(call("eglSwapInterval(0)"))?;
        Ok(window)
    }

    /// Binds the shared context to `window` for drawing and sets the GL
    /// viewport to the buffer size.
    pub fn make_current(&self, window: &EglWindow, buffer: (u32, u32)) -> Result<(), EglError> {
        self.api
            .make_current(
                self.display,
                Some(window.surface),
                Some(window.surface),
                Some(self.context),
            )
            .map_err(call("eglMakeCurrent"))?;
        // SAFETY: the context is current on `window`; plain state call.
        unsafe { self.gl.viewport(0, 0, buffer.0 as i32, buffer.1 as i32) };
        Ok(())
    }

    /// Presents the back buffer; this is the `wl_surface.commit`.
    pub fn swap_buffers(&self, window: &EglWindow) -> Result<(), EglError> {
        self.api
            .swap_buffers(self.display, window.surface)
            .map_err(call("eglSwapBuffers"))
    }

    /// Destroys the EGL surface and the `wl_egl_window`.
    pub fn destroy_window(&self, window: EglWindow) {
        if self.api.get_current_surface(egl::DRAW) == Some(window.surface) {
            if let Err(err) = self
                .api
                .make_current(self.display, None, None, Some(self.context))
            {
                tracing::warn!(?err, "eglMakeCurrent without a surface failed");
            }
        }
        if let Err(err) = self.api.destroy_surface(self.display, window.surface) {
            tracing::warn!(?err, "eglDestroySurface failed");
        }
        drop(window.wl_egl);
    }

    /// Releases the context and terminates the display. Call after every
    /// window has been destroyed.
    pub fn shutdown(self) {
        if let Err(err) = self.api.make_current(self.display, None, None, None) {
            tracing::warn!(?err, "eglMakeCurrent(none) failed");
        }
        if let Err(err) = self.api.destroy_context(self.display, self.context) {
            tracing::warn!(?err, "eglDestroyContext failed");
        }
        if let Err(err) = self.api.terminate(self.display) {
            tracing::warn!(?err, "eglTerminate failed");
        }
        tracing::debug!("EGL terminated");
    }
}

impl EglWindow {
    /// Resizes the `wl_egl_window` to the new buffer size; the next swap
    /// allocates buffers of that size.
    pub fn resize(&self, buffer: (u32, u32)) {
        self.wl_egl.resize(buffer.0 as i32, buffer.1 as i32, 0, 0);
    }
}

/// Builds femtovg's OpenGL renderer on the current GLES 3 context, resolving
/// entry points through `proc_address` (`eglGetProcAddress`). The painter
/// crate calls it from `Shell::frame` and forbids `unsafe` itself.
pub fn femtovg_renderer(
    proc_address: &dyn Fn(&str) -> *const c_void,
) -> Result<femtovg::renderer::OpenGl, EglError> {
    // SAFETY: the runtime calls this from `Shell::frame`, where the shared
    // GLES 3 context is current on this thread, and `proc_address` resolves
    // entry points of that same context. femtovg keeps its own `glow` table
    // and the renderer is only used while that context is current.
    unsafe { femtovg::renderer::OpenGl::new_from_function(|name| proc_address(name)) }
        .map_err(EglError::Renderer)
}

/// `GL_MAX_TEXTURE_SIZE` of the current GLES 3 context, the longest texture
/// side it accepts; `None` when the driver answers a non-positive value.
/// Called once, beside [`femtovg_renderer`], so the painter can refuse an
/// oversize texture with a typed error before the driver does.
pub fn max_texture_side(proc_address: &dyn Fn(&str) -> *const c_void) -> Option<u32> {
    // SAFETY: same invariant as `femtovg_renderer`: called from
    // `Shell::frame` with the shared GLES 3 context current on this thread,
    // and `proc_address` resolves entry points of that context. The loader
    // table is dropped before returning, so no pointer outlives the call.
    let gl = unsafe { glow::Context::from_loader_function(|name| proc_address(name)) };
    // SAFETY: `glGetIntegerv(GL_MAX_TEXTURE_SIZE)` only reads a context
    // limit; the context is current (above).
    let side = unsafe { gl.get_parameter_i32(glow::MAX_TEXTURE_SIZE) };
    u32::try_from(side).ok().filter(|&side| side > 0)
}

fn proc_address(api: &Api, name: &str) -> *const c_void {
    match api.get_proc_address(name) {
        Some(f) => f as *const c_void,
        None => std::ptr::null(),
    }
}

/// The shared GLES 3 context as a video renderer (libmpv) and its target
/// need it: `eglGetProcAddress`, the context's GL table and the
/// connection's `wl_display*`. Pointers it hands out are only data until
/// something calls them, with the context current.
#[derive(Clone)]
pub struct GlHandle {
    api: Rc<Api>,
    gl: Rc<glow::Context>,
    display: *mut c_void,
}

impl GlHandle {
    /// The address of GL entry point `name`; null when there is none.
    pub fn proc_address(&self, name: &str) -> *const c_void {
        proc_address(&self.api, name)
    }

    /// The connection's `wl_display*`, for libmpv's
    /// `MPV_RENDER_PARAM_WL_DISPLAY` (VA-API without a copy). Valid while
    /// the runtime runs.
    pub fn wayland_display(&self) -> *const c_void {
        self.display
    }
}

/// Why a video target could not be made.
#[derive(Debug, thiserror::Error)]
pub enum VideoTargetError {
    #[error("cannot create a GL object: {0}")]
    Create(String),
    #[error("the video framebuffer is incomplete ({0:#x})")]
    Incomplete(u32),
}

/// The GL side of a video picture: an RGBA8 texture behind a framebuffer
/// object that a video renderer draws into and the painter adopts
/// (`Painter::adopt_texture`). Every method needs the shared context
/// current: call them from a frame. [`VideoTarget::destroy`] deletes the
/// GL objects; a target dropped without it leaks them until the context
/// goes.
pub struct VideoTarget {
    gl: Rc<glow::Context>,
    objects: Option<(glow::Framebuffer, glow::Texture)>,
    size: (u32, u32),
}

/// Whether a target of `current` size (none yet) must be made anew for
/// `wanted` px.
pub fn needs_new_target(current: Option<(u32, u32)>, wanted: (u32, u32)) -> bool {
    current != Some(wanted)
}

impl VideoTarget {
    /// A target with no GL objects yet, on `handle`'s context.
    pub fn new(handle: &GlHandle) -> Self {
        Self {
            gl: Rc::clone(&handle.gl),
            objects: None,
            size: (0, 0),
        }
    }

    /// Makes the target `size` px (each side at least 1); `Ok(true)` when
    /// its texture is a new one, which the painter must adopt again (and
    /// forget the old one).
    pub fn ensure(&mut self, size: (u32, u32)) -> Result<bool, VideoTargetError> {
        let size = (size.0.max(1), size.1.max(1));
        let current = self.objects.map(|_| self.size);
        if !needs_new_target(current, size) {
            return Ok(false);
        }
        self.destroy();
        let side = |px: u32| i32::try_from(px).unwrap_or(i32::MAX);
        // SAFETY: called from a frame, so the shared GLES 3 context is
        // current on this thread and `self.gl` is its table. Every call
        // creates, sets up or checks GL names made right here; the two
        // bindings touched (TEXTURE_2D of the active unit, FRAMEBUFFER)
        // are reset to none before the block ends, and a failure deletes
        // what it made.
        let made = unsafe {
            let gl = &self.gl;
            let texture = gl.create_texture().map_err(VideoTargetError::Create)?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                side(size.0),
                side(size.1),
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
            for (name, value) in [
                (glow::TEXTURE_MIN_FILTER, glow::LINEAR),
                (glow::TEXTURE_MAG_FILTER, glow::LINEAR),
                (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
                (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
            ] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, name, value as i32);
            }
            gl.bind_texture(glow::TEXTURE_2D, None);
            match gl.create_framebuffer() {
                Ok(framebuffer) => {
                    gl.bind_framebuffer(glow::FRAMEBUFFER, Some(framebuffer));
                    gl.framebuffer_texture_2d(
                        glow::FRAMEBUFFER,
                        glow::COLOR_ATTACHMENT0,
                        glow::TEXTURE_2D,
                        Some(texture),
                        0,
                    );
                    let status = gl.check_framebuffer_status(glow::FRAMEBUFFER);
                    gl.bind_framebuffer(glow::FRAMEBUFFER, None);
                    if status == glow::FRAMEBUFFER_COMPLETE {
                        Ok((framebuffer, texture))
                    } else {
                        gl.delete_framebuffer(framebuffer);
                        gl.delete_texture(texture);
                        Err(VideoTargetError::Incomplete(status))
                    }
                }
                Err(err) => {
                    gl.delete_texture(texture);
                    Err(VideoTargetError::Create(err))
                }
            }
        }?;
        self.objects = Some(made);
        self.size = size;
        Ok(true)
    }

    /// The framebuffer object's name, as a video renderer takes it; 0 (the
    /// window's own) without a target.
    pub fn fbo(&self) -> i32 {
        self.objects
            .map_or(0, |(framebuffer, _)| framebuffer.0.get() as i32)
    }

    /// The texture's name, for `Painter::adopt_texture`.
    pub fn texture(&self) -> Option<NonZeroU32> {
        self.objects.map(|(_, texture)| texture.0)
    }

    /// The target's size, buffer px; (0, 0) without one.
    pub fn size(&self) -> (u32, u32) {
        self.objects.map_or((0, 0), |_| self.size)
    }

    /// Puts back what a video renderer moves and the painter does not set
    /// itself: the window's framebuffer and its `buffer`-sized viewport.
    pub fn restore(&self, buffer: (u32, u32)) {
        let side = |px: u32| i32::try_from(px).unwrap_or(i32::MAX);
        // SAFETY: called from a frame with the shared context current on
        // this thread; two state calls on its own table.
        unsafe {
            self.gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            self.gl.viewport(0, 0, side(buffer.0), side(buffer.1));
        }
    }

    /// Deletes the framebuffer and the texture; nothing without them.
    pub fn destroy(&mut self) {
        if let Some((framebuffer, texture)) = self.objects.take() {
            // SAFETY: called from a frame with the shared context current
            // on this thread; the names were made by `ensure` on it, and
            // `take` leaves none behind to use again.
            unsafe {
                self.gl.delete_framebuffer(framebuffer);
                self.gl.delete_texture(texture);
            }
        }
    }
}
