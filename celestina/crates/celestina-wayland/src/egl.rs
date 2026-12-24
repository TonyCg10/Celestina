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
/// `EGL_PLATFORM_SURFACELESS_MESA`, for [`Egl::headless`].
const EGL_PLATFORM_SURFACELESS_MESA: egl::Enum = 0x31DD;
/// `EGL_LINUX_DMA_BUF_EXT`, the target of a dmabuf `eglCreateImage`.
const EGL_LINUX_DMA_BUF_EXT: egl::Enum = 0x3270;

fn load() -> Result<Rc<Api>, EglError> {
    // SAFETY: loading libEGL.so.1 from the system; the EGL ABI is what the
    // crate expects.
    let api = unsafe { Api::load_required() }.map_err(|e| EglError::Load(Box::new(e)))?;
    Ok(Rc::new(api))
}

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
        let api = load()?;
        let native = conn.backend().display_ptr().cast::<c_void>();
        // SAFETY: `native` is the live `wl_display*` of `conn`, which outlives
        // this struct (the runtime keeps the connection until shutdown).
        let display = unsafe {
            api.get_platform_display(EGL_PLATFORM_WAYLAND_KHR, native, &[egl::ATTRIB_NONE])
        }
        .map_err(call("eglGetPlatformDisplay(EGL_PLATFORM_WAYLAND_KHR)"))?;
        Self::on_display(api, display, native, egl::WINDOW_BIT)
    }

    /// The same context on Mesa's surfaceless platform, with no compositor:
    /// for GL tests. `Err` where there is no GPU or no such platform.
    pub fn headless() -> Result<Self, EglError> {
        let api = load()?;
        // SAFETY: the surfaceless platform takes `EGL_DEFAULT_DISPLAY` (null)
        // as its native display.
        let display = unsafe {
            api.get_platform_display(
                EGL_PLATFORM_SURFACELESS_MESA,
                std::ptr::null_mut(),
                &[egl::ATTRIB_NONE],
            )
        }
        .map_err(call("eglGetPlatformDisplay(EGL_PLATFORM_SURFACELESS_MESA)"))?;
        Self::on_display(api, display, std::ptr::null_mut(), 0)
    }

    fn on_display(
        api: Rc<Api>,
        display: egl::Display,
        native: *mut c_void,
        surface_type: egl::Int,
    ) -> Result<Self, EglError> {
        let (major, minor) = api.initialize(display).map_err(call("eglInitialize"))?;
        api.bind_api(egl::OPENGL_ES_API)
            .map_err(call("eglBindAPI(OPENGL_ES)"))?;

        let config_attribs = [
            egl::SURFACE_TYPE,
            surface_type,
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
            egl_display: display,
            context,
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
    egl_display: egl::Display,
    context: egl::Context,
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

/// `glEGLImageTargetTexture2DOES` (`GL_OES_EGL_image`).
type ImageTargetFn = unsafe extern "C" fn(target: u32, image: *const c_void);

/// A picture fed by dmabuf frames another process renders (a browser
/// engine's GPU process): each frame is imported as an `EGLImage`, copied
/// into a texture this picture owns and released before
/// [`DmabufPicture::update`] returns, so the producer may reuse its buffer at
/// once. The owned texture is what the painter adopts
/// (`Painter::adopt_texture`). [`DmabufPicture::destroy`] needs the shared
/// context current, as [`VideoTarget::destroy`] does.
pub struct DmabufPicture {
    api: Rc<Api>,
    gl: Rc<glow::Context>,
    display: egl::Display,
    context: egl::Context,
    image_target: ImageTargetFn,
    framebuffers: Option<(glow::Framebuffer, glow::Framebuffer)>,
    texture: Option<(glow::Texture, (u32, u32))>,
}

impl DmabufPicture {
    /// A picture on `handle`'s context; `Err` when EGL cannot import dmabufs
    /// with modifiers (a GPU frame without its modifier would be garbage).
    pub fn new(handle: &GlHandle) -> Result<Self, crate::dmabuf::ImportError> {
        use crate::dmabuf::ImportError;
        let extensions = handle
            .api
            .query_string(Some(handle.egl_display), egl::EXTENSIONS)
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        for needed in [
            "EGL_EXT_image_dma_buf_import",
            "EGL_EXT_image_dma_buf_import_modifiers",
        ] {
            if !extensions.split(' ').any(|ext| ext == needed) {
                return Err(ImportError::Extension(needed));
            }
        }
        let address = proc_address(&handle.api, "glEGLImageTargetTexture2DOES");
        if address.is_null() {
            return Err(ImportError::Extension("GL_OES_EGL_image"));
        }
        // SAFETY: a non-null address of `glEGLImageTargetTexture2DOES`, whose
        // C signature `OES_EGL_image` fixes as `void (GLenum, GLeglImageOES)`.
        let image_target = unsafe { std::mem::transmute::<*const c_void, ImageTargetFn>(address) };
        Ok(Self {
            api: Rc::clone(&handle.api),
            gl: Rc::clone(&handle.gl),
            display: handle.egl_display,
            context: handle.context,
            image_target,
            framebuffers: None,
            texture: None,
        })
    }

    /// Copies the visible rect of `frame` into the owned texture; `Ok(true)`
    /// when that texture is a new one, which the painter must adopt again
    /// (and forget the old one). Makes the shared context current without a
    /// surface when none is (the producer's callback runs between frames);
    /// the next frame binds its surface again. Returns after the GPU has
    /// read the frame.
    pub fn update(
        &mut self,
        frame: &crate::dmabuf::DmabufFrame<'_>,
    ) -> Result<bool, crate::dmabuf::ImportError> {
        use crate::dmabuf::ImportError;
        frame.validate()?;
        if self.api.get_current_context() != Some(self.context) {
            self.api
                .make_current(self.display, None, None, Some(self.context))
                .map_err(|_| ImportError::Call("eglMakeCurrent"))?;
        }
        let attributes = frame.attributes(true);
        // SAFETY: a dmabuf import takes no context and a null client buffer
        // (`EGL_EXT_image_dma_buf_import`); the attribute list ends in
        // EGL_NONE and its fds are borrowed for the duration of this call.
        let image = unsafe {
            self.api.create_image(
                self.display,
                egl::Context::from_ptr(egl::NO_CONTEXT),
                EGL_LINUX_DMA_BUF_EXT,
                egl::ClientBuffer::from_ptr(std::ptr::null_mut()),
                &attributes,
            )
        }
        .map_err(|_| ImportError::Call("eglCreateImage(EGL_LINUX_DMA_BUF_EXT)"))?;
        let size = (frame.visible.width, frame.visible.height);
        let copied = self.copy(image, frame.visible, size);
        if self.api.destroy_image(self.display, image).is_err() {
            tracing::warn!("eglDestroyImage failed");
        }
        copied
    }

    fn copy(
        &mut self,
        image: egl::Image,
        visible: crate::dmabuf::Crop,
        size: (u32, u32),
    ) -> Result<bool, crate::dmabuf::ImportError> {
        use crate::dmabuf::ImportError;
        let fresh = self.ensure(size)?;
        let (read, draw) = self.framebuffers()?;
        let Some((target, _)) = self.texture else {
            return Err(ImportError::Call("glCreateTexture"));
        };
        // Sides are at most `dmabuf::MAX_SIDE`, checked by `validate`.
        let side = |px: u32| i32::try_from(px).unwrap_or(i32::MAX);
        let (x, y, w, h) = (
            side(visible.x),
            side(visible.y),
            side(visible.width),
            side(visible.height),
        );
        // SAFETY: the shared context is current on this thread (`update`);
        // `image` is a live EGLImage made just now, bound to a texture made
        // and deleted in this block; both framebuffers and the target are
        // this picture's. The read and draw bindings and the texture binding
        // are reset to none before the block ends. `finish` waits until the
        // GPU has read the source, so the producer may reuse it after return.
        unsafe {
            let gl = &self.gl;
            let source = gl
                .create_texture()
                .map_err(|_| ImportError::Call("glCreateTexture"))?;
            gl.bind_texture(glow::TEXTURE_2D, Some(source));
            (self.image_target)(glow::TEXTURE_2D, image.as_ptr());
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, Some(read));
            gl.framebuffer_texture_2d(
                glow::READ_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(source),
                0,
            );
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(draw));
            gl.framebuffer_texture_2d(
                glow::DRAW_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(target),
                0,
            );
            gl.disable(glow::SCISSOR_TEST);
            gl.blit_framebuffer(
                x,
                y,
                x + w,
                y + h,
                0,
                0,
                w,
                h,
                glow::COLOR_BUFFER_BIT,
                glow::NEAREST,
            );
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, None);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
            gl.finish();
            gl.delete_texture(source);
        }
        Ok(fresh)
    }

    fn framebuffers(
        &mut self,
    ) -> Result<(glow::Framebuffer, glow::Framebuffer), crate::dmabuf::ImportError> {
        if let Some(pair) = self.framebuffers {
            return Ok(pair);
        }
        let fail = |_| crate::dmabuf::ImportError::Call("glCreateFramebuffer");
        // SAFETY: the shared context is current on this thread (`update`);
        // two names made on it, deleted by `destroy`.
        let pair = unsafe {
            let read = self.gl.create_framebuffer().map_err(fail)?;
            match self.gl.create_framebuffer() {
                Ok(draw) => (read, draw),
                Err(err) => {
                    self.gl.delete_framebuffer(read);
                    return Err(fail(err));
                }
            }
        };
        self.framebuffers = Some(pair);
        Ok(pair)
    }

    /// Makes the owned texture `size` px; `Ok(true)` when it is a new one.
    fn ensure(&mut self, size: (u32, u32)) -> Result<bool, crate::dmabuf::ImportError> {
        if self.texture.is_some_and(|(_, current)| current == size) {
            return Ok(false);
        }
        let side = |px: u32| i32::try_from(px).unwrap_or(i32::MAX);
        // SAFETY: the shared context is current on this thread (`update`);
        // the old texture is this picture's own, the new one is made and set
        // up here, and the TEXTURE_2D binding is reset to none.
        let texture = unsafe {
            let gl = &self.gl;
            if let Some((old, _)) = self.texture.take() {
                gl.delete_texture(old);
            }
            let texture = gl
                .create_texture()
                .map_err(|_| crate::dmabuf::ImportError::Call("glCreateTexture"))?;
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
            texture
        };
        self.texture = Some((texture, size));
        Ok(true)
    }

    /// The owned texture's name, for `Painter::adopt_texture`.
    pub fn texture(&self) -> Option<NonZeroU32> {
        self.texture.map(|(texture, _)| texture.0)
    }

    /// The owned texture's size, px; (0, 0) before the first frame.
    pub fn size(&self) -> (u32, u32) {
        self.texture.map_or((0, 0), |(_, size)| size)
    }

    /// Deletes the owned texture and the framebuffers; needs the shared
    /// context current (a frame, or right after `update`).
    pub fn destroy(&mut self) {
        // SAFETY: the caller makes the shared context current on this
        // thread; the names are this picture's own and `take` leaves none
        // to use again.
        unsafe {
            if let Some((texture, _)) = self.texture.take() {
                self.gl.delete_texture(texture);
            }
            if let Some((read, draw)) = self.framebuffers.take() {
                self.gl.delete_framebuffer(read);
                self.gl.delete_framebuffer(draw);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::os::fd::{AsFd, FromRawFd, OwnedFd};

    use super::*;
    use crate::dmabuf::{Crop, DmabufFrame, DmabufPlane};

    const EGL_GL_TEXTURE_2D_KHR: egl::Enum = 0x30B1;
    type QueryFn =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut i32, *mut i32, *mut u64) -> u32;
    type ExportFn =
        unsafe extern "C" fn(*mut c_void, *mut c_void, *mut i32, *mut i32, *mut i32) -> u32;
    /// The texture, its fds, fourcc, modifier and (offset, stride) per plane.
    type Exported = (glow::Texture, Vec<OwnedFd>, u32, u64, Vec<(i32, i32)>);

    /// A 4×2 RGBA texture exported as a dmabuf through
    /// `EGL_MESA_image_dma_buf_export`: the texture, its fds and the frame
    /// fields; `None` where the driver cannot export.
    fn exported(egl: &Egl, texels: &[u8]) -> Option<Exported> {
        let gl = &egl.gl;
        let query = proc_address(&egl.api, "eglExportDMABUFImageQueryMESA");
        let export = proc_address(&egl.api, "eglExportDMABUFImageMESA");
        if query.is_null() || export.is_null() {
            return None;
        }
        // SAFETY: non-null addresses of the two entry points, whose C
        // signatures `EGL_MESA_image_dma_buf_export` fixes as above.
        let (query, export) = unsafe {
            (
                std::mem::transmute::<*const c_void, QueryFn>(query),
                std::mem::transmute::<*const c_void, ExportFn>(export),
            )
        };
        // SAFETY: the headless context is current; a texture made, filled
        // and unbound here, then an EGLImage of it and its export, with
        // out-arrays of four entries as the extension allows at most.
        unsafe {
            let texture = gl.create_texture().ok()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                4,
                2,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(texels)),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.finish();
            let image = egl
                .api
                .create_image(
                    egl.display,
                    egl.context,
                    EGL_GL_TEXTURE_2D_KHR,
                    egl::ClientBuffer::from_ptr(texture.0.get() as usize as *mut c_void),
                    &[egl::ATTRIB_NONE],
                )
                .ok()?;
            let (mut fourcc, mut planes, mut modifier) = (0i32, 0i32, 0u64);
            let ok = query(
                egl.display.as_ptr(),
                image.as_ptr(),
                &mut fourcc,
                &mut planes,
                &mut modifier,
            );
            let (mut fds, mut strides, mut offsets) = ([-1i32; 4], [0i32; 4], [0i32; 4]);
            let exported = ok != 0
                && (1..=4).contains(&planes)
                && export(
                    egl.display.as_ptr(),
                    image.as_ptr(),
                    fds.as_mut_ptr(),
                    strides.as_mut_ptr(),
                    offsets.as_mut_ptr(),
                ) != 0;
            let _ = egl.api.destroy_image(egl.display, image);
            let count = usize::try_from(planes).unwrap_or(0);
            // A software driver (llvmpipe on CI) can report success with no
            // descriptors.
            if !exported || fds[..count].iter().any(|&fd| fd < 0) {
                return None;
            }
            let owned = fds[..count]
                .iter()
                .map(|&fd| OwnedFd::from_raw_fd(fd))
                .collect();
            let layout = strides[..count]
                .iter()
                .zip(&offsets[..count])
                .map(|(&s, &o)| (s, o))
                .collect();
            Some((texture, owned, fourcc as u32, modifier, layout))
        }
    }

    #[test]
    fn owned_texture_survives_source_close() {
        let egl = match Egl::headless() {
            Ok(egl) => egl,
            Err(err) => {
                eprintln!("skipped: no headless EGL (no GPU?): {err}");
                return;
            }
        };
        let texels: Vec<u8> = (0u8..32).map(|i| i.wrapping_mul(7)).collect();
        let Some((source, fds, fourcc, modifier, layout)) = exported(&egl, &texels) else {
            eprintln!("skipped: the driver cannot export a dmabuf");
            return;
        };
        let mut picture = match DmabufPicture::new(egl.handle()) {
            Ok(picture) => picture,
            Err(err) => {
                eprintln!("skipped: {err}");
                return;
            }
        };
        let frame = DmabufFrame {
            width: 4,
            height: 2,
            fourcc,
            modifier,
            planes: fds
                .iter()
                .zip(&layout)
                .map(|(fd, &(stride, offset))| DmabufPlane {
                    fd: fd.as_fd(),
                    offset: offset as u32,
                    stride: stride as u32,
                })
                .collect(),
            visible: Crop {
                x: 0,
                y: 0,
                width: 4,
                height: 2,
            },
        };
        assert_eq!(picture.update(&frame), Ok(true));
        assert_eq!(picture.update(&frame), Ok(false), "same size, same texture");
        drop(frame);
        drop(fds);
        let gl = &egl.gl;
        let mut read = vec![0u8; 32];
        // SAFETY: the headless context is current; the source texture is
        // this test's, the framebuffer is made, used and deleted here.
        unsafe {
            gl.delete_texture(source);
            gl.finish();
            let fbo = gl.create_framebuffer().expect("framebuffer");
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            let target = glow::NativeTexture(picture.texture().expect("texture"));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(target),
                0,
            );
            gl.read_pixels(
                0,
                0,
                4,
                2,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelPackData::Slice(Some(&mut read)),
            );
            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.delete_framebuffer(fbo);
        }
        assert_eq!(read, texels, "the copy outlives the source and its fds");
        assert_eq!(picture.size(), (4, 2));
        picture.destroy();
        egl.shutdown();
    }
}
