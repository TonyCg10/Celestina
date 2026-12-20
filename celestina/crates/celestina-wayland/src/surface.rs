//! One surface with a role (a layer surface, an xdg_popup or a window):
//! configure, viewport, fractional scale, blur and input regions, EGL
//! window, frame pacing, the coalesced redraw timer and the regions pending
//! for the next frame. The roles share all of it; the role object differs,
//! and a window keeps its own model (`window::WindowModel`).
#![forbid(unsafe_code)]

use std::{rc::Rc, time::Instant};

use calloop::RegistrationToken;
use smithay_client_toolkit::{
    compositor::{CompositorState, FrameCallbackData, SurfaceData},
    dispatch2::Dispatch2,
    error::GlobalError,
    globals::GlobalData,
    shell::{
        wlr_layer::{self, LayerSurface},
        xdg::{popup::Popup, window::Window},
        WaylandSurface,
    },
    subcompositor::SubsurfaceData,
};
use wayland_client::{
    protocol::{wl_callback::WlCallback, wl_subsurface::WlSubsurface, wl_surface::WlSurface},
    Connection, Dispatch, Proxy, QueueHandle,
};
use wayland_protocols::{
    ext::background_effect::v1::client::ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
    wp::{
        fractional_scale::v1::client::{
            wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
            wp_fractional_scale_v1::{self, WpFractionalScaleV1},
        },
        text_input::zv3::client::zwp_text_input_manager_v3::ZwpTextInputManagerV3,
        viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
    },
};

use crate::{
    blur::{build_region, Blur, BlurSurface, RegionCache},
    egl::{Egl, EglError, EglWindow},
    geometry::Rect,
    runtime::{layer_resize_request, Anchoring, KeyboardInteractivity, OutputId, SurfaceId},
    subsurface::{GlassEnv, GlassRect, GlassSet},
    window::{limit_requests, WindowModel, WindowState},
};

/// Buffer size for a logical size at a scale: round, never truncate, and
/// never zero.
pub fn buffer_size(logical: (u32, u32), scale: f64) -> (u32, u32) {
    let side = |px: u32| ((f64::from(px) * scale).round() as u32).max(1);
    (side(logical.0), side(logical.1))
}

/// `wp_fractional_scale_v1.preferred_scale` carries the scale in 120ths.
pub fn scale_from_preferred(preferred: u32) -> f64 {
    f64::from(preferred) / 120.0
}

/// Frame pacing state. Redraws are paced by `wl_surface.frame` callbacks
/// only; an idle surface requests no callback and draws no frame.
#[derive(Debug, Default)]
pub struct FramePacing {
    in_frame: bool,
    callback_pending: bool,
    redraw_requested: bool,
}

impl FramePacing {
    /// Records a redraw request. Returns `true` when the caller must request
    /// a frame callback and commit now (outside a frame, nothing in flight,
    /// surface mapped); otherwise the swap or the pending callback covers it.
    pub fn request_redraw(&mut self, mapped: bool) -> bool {
        self.redraw_requested = true;
        if !mapped || self.in_frame || self.callback_pending {
            return false;
        }
        self.callback_pending = true;
        true
    }

    pub fn begin_frame(&mut self) {
        self.in_frame = true;
        self.redraw_requested = false;
    }

    /// Ends the frame; returns whether a frame callback must be requested
    /// before the swap.
    pub fn end_frame(&mut self) -> bool {
        self.in_frame = false;
        if self.redraw_requested {
            self.callback_pending = true;
        }
        self.redraw_requested
    }

    /// The frame callback fired; returns whether to draw.
    pub fn frame_done(&mut self) -> bool {
        self.callback_pending = false;
        self.redraw_requested
    }

    /// A deadline that must be drawn even if the callback asked for never
    /// comes (the compositor need not answer one for an output that shows
    /// nothing). Returns `true` when the caller must draw now (outside a
    /// frame, surface mapped); the callback outstanding is no longer waited
    /// for. If it still arrives it only brings one more frame, and the frame
    /// drawn now asks for its own.
    pub fn force(&mut self, mapped: bool) -> bool {
        if !mapped || self.in_frame {
            return false;
        }
        self.callback_pending = false;
        self.redraw_requested = true;
        true
    }
}

/// The one redraw timer of a surface: `redraw_after` calls coalesce into
/// the earliest deadline, and the runtime keeps a single calloop timer for
/// it, re-armed whenever the deadline moves.
///
/// A deadline asked for with [`RedrawTimer::arm_withdrawable`] is kept
/// apart, so that its owner can take it back when the reason for it goes
/// away. A surface has exactly one withdrawable deadline: a second user
/// would replace or withdraw the first's; the timer then falls to the earliest deadline of the others, or to
/// none.
#[derive(Debug, Default)]
pub struct RedrawTimer {
    /// The earliest deadline of the plain asks.
    plain: Option<Instant>,
    /// The earliest deadline of the withdrawable asks.
    withdrawable: Option<Instant>,
    /// The earliest deadline that draws even with a frame callback
    /// outstanding ([`RedrawTimer::arm_forced`]).
    forced: Option<Instant>,
    /// The deadline the loop timer must be (re)registered for, until the
    /// runtime takes it.
    rearm: Option<Instant>,
    token: Option<RegistrationToken>,
}

impl RedrawTimer {
    /// Arms the timer for `deadline`, or keeps the earlier deadline already
    /// armed.
    pub fn arm(&mut self, deadline: Instant) {
        let before = self.deadline();
        self.plain = earliest(self.plain, deadline);
        self.moved_from(before);
    }

    /// [`RedrawTimer::arm`] for a deadline its owner may take back with
    /// [`RedrawTimer::withdraw`].
    pub fn arm_withdrawable(&mut self, deadline: Instant) {
        let before = self.deadline();
        self.withdrawable = earliest(self.withdrawable, deadline);
        self.moved_from(before);
    }

    /// [`RedrawTimer::arm`] for a deadline that is drawn even while a frame
    /// callback is outstanding ([`FramePacing::force`]). It outlives an
    /// earlier plain deadline's firing.
    pub fn arm_forced(&mut self, deadline: Instant) {
        let before = self.deadline();
        self.forced = earliest(self.forced, deadline);
        self.moved_from(before);
    }

    /// Takes back the withdrawable deadline; the plain ones stay. When it
    /// was the one armed, the loop timer moves to the next deadline or, with
    /// none left, is removed ([`RedrawTimer::take_stale_token`]).
    pub fn withdraw(&mut self) {
        let before = self.deadline();
        self.withdrawable = None;
        self.moved_from(before);
    }

    /// Records that the earliest deadline moved, for the runtime to follow.
    fn moved_from(&mut self, before: Option<Instant>) {
        let now = self.deadline();
        if now != before {
            self.rearm = now;
        }
    }

    /// The earliest deadline asked for and not withdrawn.
    pub fn deadline(&self) -> Option<Instant> {
        [self.plain, self.withdrawable, self.forced]
            .into_iter()
            .flatten()
            .min()
    }

    /// The deadline the runtime must register a loop timer for, once per
    /// change.
    pub fn take_rearm(&mut self) -> Option<Instant> {
        self.rearm.take()
    }

    /// The loop timer fired: nothing is armed any more.
    pub fn fired(&mut self) {
        let _ = self.fire(Instant::now());
    }

    /// The loop timer fired at `now`: the plain and withdrawable deadlines
    /// go, as with [`RedrawTimer::fired`]. Returns whether a forced deadline
    /// was due; one still ahead stays armed, for the runtime to register.
    pub fn fire(&mut self, now: Instant) -> bool {
        self.plain = None;
        self.withdrawable = None;
        self.token = None;
        let due = self.forced.is_some_and(|forced| forced <= now);
        if due {
            self.forced = None;
        }
        self.rearm = self.forced;
        due
    }

    /// The registered loop timer, once nothing is armed any more: the
    /// runtime removes it so it does not fire for a deadline taken back.
    pub fn take_stale_token(&mut self) -> Option<RegistrationToken> {
        if self.deadline().is_none() {
            self.rearm = None;
            self.token.take()
        } else {
            None
        }
    }

    /// Stores the token of the registered loop timer, returning the stale
    /// one to remove.
    pub fn replace_token(&mut self, token: RegistrationToken) -> Option<RegistrationToken> {
        self.token.replace(token)
    }

    /// The registered loop timer, when the surface goes away.
    pub fn take_token(&mut self) -> Option<RegistrationToken> {
        self.token.take()
    }
}

fn earliest(armed: Option<Instant>, deadline: Instant) -> Option<Instant> {
    Some(armed.map_or(deadline, |armed| armed.min(deadline)))
}

/// Regions a shell set since the last frame; they reach the compositor
/// with that frame's commit, never with a bare one.
#[derive(Debug, Default)]
pub struct PendingRegions {
    blur: Option<Vec<Rect>>,
    input: Option<Vec<Rect>>,
}

impl PendingRegions {
    pub fn set_blur(&mut self, rects: &[Rect]) {
        self.blur = Some(rects.to_vec());
    }

    pub fn set_input(&mut self, rects: &[Rect]) {
        self.input = Some(rects.to_vec());
    }

    /// Both regions set since the last frame, each once; `None` when
    /// nothing was set.
    pub fn take_for_frame(&mut self) -> (Option<Vec<Rect>>, Option<Vec<Rect>>) {
        (self.blur.take(), self.input.take())
    }
}

/// Logical size and scale of a surface.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    pub logical: (u32, u32),
    pub scale: f64,
}

impl Geometry {
    pub fn buffer(&self) -> (u32, u32) {
        buffer_size(self.logical, self.scale)
    }

    /// Takes a new scale; whether it differs from the one in force, so the
    /// next frame needs the new buffer size.
    pub fn rescale(&mut self, scale: f64) -> bool {
        if (scale - self.scale).abs() < f64::EPSILON {
            return false;
        }
        self.scale = scale;
        true
    }
}

/// The role object of a surface. Dropping it destroys the role, then the
/// `wl_surface` (sctk orders both).
pub enum Role {
    Layer(LayerSurface),
    Popup(Popup),
    /// An `xdg_toplevel`; its drop also destroys the decoration object
    /// first, when there is one.
    Window(Window),
}

impl Role {
    fn wl_surface(&self) -> &WlSurface {
        match self {
            Role::Layer(layer) => layer.wl_surface(),
            Role::Popup(popup) => popup.wl_surface(),
            Role::Window(window) => window.wl_surface(),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Role::Layer(_) => "layer",
            Role::Popup(_) => "popup",
            Role::Window(_) => "window",
        }
    }
}

/// Which output a surface is on: the one a layer surface was created on (a
/// popup inherits its parent's), or the one a window entered last.
#[derive(Clone, Debug)]
pub struct OutputRef {
    pub id: OutputId,
    pub name: Rc<str>,
}

/// Protocol objects for one surface (layer surface, popup or window).
pub struct Surface {
    pub id: SurfaceId,
    /// Before the role: the children go before the parent surface.
    glass: GlassSet,
    role: Role,
    viewport: WpViewport,
    fractional: WpFractionalScaleV1,
    blur: Option<BlurSurface>,
    egl_window: Option<EglWindow>,
    geometry: Geometry,
    pacing: FramePacing,
    /// The output a layer surface or a popup was created on; a window's is
    /// in its model, so this stays `None` for one.
    output: Option<OutputRef>,
    blur_cache: RegionCache,
    input_cache: RegionCache,
    pending: PendingRegions,
    redraw_timer: RedrawTimer,
    keyboard: KeyboardInteractivity,
    /// A bare commit carrying a frame request is due (outside a frame).
    commit_pending: bool,
    /// How a layer surface is anchored; `None` for a popup or a window.
    anchoring: Option<Anchoring>,
    /// What a window remembers between configures; `None` for the others.
    window: Option<WindowModel>,
    /// The size last sent to `layer.set_size` (logical px, as sent: 0 for
    /// a side the compositor gives).
    asked: (u32, u32),
    /// The one type of drag-and-drop offer this surface takes.
    drop_mime: Option<&'static str>,
    /// A window's xdg-foreign export, when the compositor has the global.
    exported: Option<crate::foreign::Exported>,
    /// A window's xdg-foreign parent, imported from another app's handle.
    parent: crate::foreign::ParentLink,
}

/// User data of the per-surface fractional-scale object.
pub struct ScaleData(pub SurfaceId);

/// User data for objects that never send events.
pub struct NoEvents;

/// The globals a surface needs at creation.
#[derive(Clone, Copy)]
pub struct Protocols<'a> {
    pub compositor: &'a CompositorState,
    pub viewporter: &'a WpViewporter,
    pub fractional_scale: &'a WpFractionalScaleManagerV1,
    pub(crate) importer: Option<&'a crate::foreign::Importer>,
}

/// The runtime side of `wp_fractional_scale_v1.preferred_scale`.
pub trait PreferredScaleSink {
    fn preferred_scale(&mut self, id: SurfaceId, preferred: u32);
}

impl Surface {
    /// Wraps a freshly created role object (initial commit sent by the
    /// caller after this returns). The input region of a layer surface or a
    /// popup starts empty so the transparent surface never swallows input
    /// before the first frame; a window keeps the protocol's default, its
    /// whole surface, until `SurfaceCtl::set_input_region` says otherwise.
    pub fn new<D>(
        id: SurfaceId,
        role: Role,
        logical: (u32, u32),
        output: Option<OutputRef>,
        protocols: Protocols<'_>,
        blur: Option<BlurSurface>,
        qh: &QueueHandle<D>,
    ) -> Result<Self, GlobalError>
    where
        D: Dispatch<WpViewport, NoEvents> + Dispatch<WpFractionalScaleV1, ScaleData> + 'static,
    {
        let wl_surface = role.wl_surface();
        let viewport = protocols.viewporter.get_viewport(wl_surface, qh, NoEvents);
        let fractional =
            protocols
                .fractional_scale
                .get_fractional_scale(wl_surface, qh, ScaleData(id));
        let mut surface = Self {
            id,
            glass: GlassSet::default(),
            role,
            viewport,
            fractional,
            blur,
            egl_window: None,
            geometry: Geometry {
                logical,
                scale: 1.0,
            },
            pacing: FramePacing::default(),
            output,
            blur_cache: RegionCache::default(),
            input_cache: RegionCache::default(),
            pending: PendingRegions::default(),
            redraw_timer: RedrawTimer::default(),
            keyboard: KeyboardInteractivity::None,
            commit_pending: false,
            anchoring: None,
            window: None,
            asked: logical,
            drop_mime: None,
            exported: None,
            parent: crate::foreign::ParentLink::new(protocols.importer.cloned()),
        };
        if !surface.is_window() {
            surface.send_input_region(protocols.compositor, &[])?;
        }
        Ok(surface)
    }

    /// A layer surface's anchoring, given right after [`Surface::new`]
    /// (whose `logical` is then the size sent to `layer.set_size`).
    #[must_use]
    pub fn anchored(mut self, anchoring: Anchoring) -> Self {
        if matches!(self.role, Role::Layer(_)) {
            self.anchoring = Some(anchoring);
        }
        self
    }

    /// A window's model, given right after [`Surface::new`] (whose
    /// `logical` is then the size the model gives a configure without one).
    #[must_use]
    pub(crate) fn windowed(mut self, model: WindowModel) -> Self {
        if self.is_window() {
            self.window = Some(model);
        }
        self
    }

    /// A window's export, given right after [`Surface::new`].
    #[must_use]
    pub(crate) fn exported(mut self, exported: Option<crate::foreign::Exported>) -> Self {
        self.exported = exported;
        self
    }

    /// The xdg-foreign handle of a window: `None` for another role, without
    /// the compositor's global, or before it sent the handle.
    pub fn export_handle(&self) -> Option<&str> {
        self.exported
            .as_ref()
            .and_then(crate::foreign::Exported::handle)
    }

    /// Parents this window to the foreign window `handle` names; `false`
    /// for another role or without the compositor's global.
    pub fn set_parent_handle(&mut self, handle: &str) -> bool {
        if !self.is_window() {
            return false;
        }
        let child = self.role.wl_surface().clone();
        self.parent.set(handle, &child)
    }

    pub fn wl_surface(&self) -> &WlSurface {
        self.role.wl_surface()
    }

    /// The layer surface, when that is the role.
    pub fn layer(&self) -> Option<&LayerSurface> {
        match &self.role {
            Role::Layer(layer) => Some(layer),
            Role::Popup(_) | Role::Window(_) => None,
        }
    }

    /// The popup, when that is the role.
    pub fn popup(&self) -> Option<&Popup> {
        match &self.role {
            Role::Popup(popup) => Some(popup),
            Role::Layer(_) | Role::Window(_) => None,
        }
    }

    /// The window, when that is the role.
    pub(crate) fn window(&self) -> Option<&Window> {
        match &self.role {
            Role::Window(window) => Some(window),
            Role::Layer(_) | Role::Popup(_) => None,
        }
    }

    /// A window's application id; `None` for the other roles.
    pub(crate) fn app_id(&self) -> Option<&'static str> {
        self.window.as_ref().map(WindowModel::app_id)
    }

    pub fn is_popup(&self) -> bool {
        matches!(self.role, Role::Popup(_))
    }

    pub fn is_window(&self) -> bool {
        matches!(self.role, Role::Window(_))
    }

    /// The output the surface lives on; `None` for a window that is on no
    /// output (before it enters one, and after its last one went away).
    pub fn output(&self) -> Option<&OutputRef> {
        match &self.window {
            Some(model) => model.output(),
            None => self.output.as_ref(),
        }
    }

    /// The name of [`Surface::output`], `""` without one.
    pub fn output_name(&self) -> &str {
        self.output().map_or("", |output| &output.name)
    }

    /// `wl_surface.enter`: a window follows the outputs it is on. The other
    /// roles keep the output they were created on.
    pub fn output_entered(&mut self, output: OutputRef) {
        if let Some(model) = &mut self.window {
            model.output_entered(output);
        }
    }

    /// `wl_surface.leave`, or the output went away: a window that was on it
    /// falls back to the one it entered before, or to none, and lives on.
    pub fn output_left(&mut self, output: OutputId) {
        if let Some(model) = &mut self.window {
            model.output_left(output);
        }
    }

    pub fn geometry(&self) -> Geometry {
        self.geometry
    }

    pub fn egl_window(&self) -> Option<&EglWindow> {
        self.egl_window.as_ref()
    }

    pub fn is_mapped(&self) -> bool {
        self.egl_window.is_some()
    }

    pub fn pacing_mut(&mut self) -> &mut FramePacing {
        &mut self.pacing
    }

    pub fn pending_regions_mut(&mut self) -> &mut PendingRegions {
        &mut self.pending
    }

    pub fn redraw_timer_mut(&mut self) -> &mut RedrawTimer {
        &mut self.redraw_timer
    }

    /// Applies a `configure`. Returns `true` on the first configure, when the
    /// caller must draw directly (the surface is not mapped yet, so no frame
    /// callback would arrive).
    pub fn configure(&mut self, new_size: (u32, u32), egl: &Egl) -> Result<bool, EglError> {
        if new_size.0 != 0 && new_size.1 != 0 {
            self.geometry.logical = new_size;
        }
        if self.egl_window.is_some() {
            self.apply_geometry();
            self.request_redraw();
            return Ok(false);
        }
        let buffer = self.geometry.buffer();
        let window = egl.create_window(self.wl_surface(), buffer)?;
        self.egl_window = Some(window);
        if self.wl_surface().version() >= 3 {
            self.wl_surface().set_buffer_scale(1);
        }
        self.apply_geometry();
        Ok(true)
    }

    /// Applies the `configure` of a window: the size is the one its model
    /// gives (`WindowModel::resize_for`: the spec's for a side left to the
    /// client, clamped to the limits), and a later configure that changes no
    /// size redraws nothing: it is answered with a bare commit, so the
    /// compositor sees the configure it had acked applied. Returns `true` on
    /// the first configure, as [`Surface::configure`] does. Another role
    /// takes `configure` as is.
    pub(crate) fn configure_window(
        &mut self,
        configure: (u32, u32),
        egl: &Egl,
    ) -> Result<bool, EglError> {
        let Some(model) = &self.window else {
            return self.configure(configure, egl);
        };
        match model.resize_for(configure, self.geometry.logical, self.is_mapped()) {
            Some(size) => self.configure(size, egl),
            None => {
                self.wl_surface().commit();
                Ok(false)
            }
        }
    }

    /// The state to tell a window's shell for a configure reporting
    /// `state`; `None` when it was told already, or for another role.
    pub(crate) fn window_state_event(&mut self, state: WindowState) -> Option<WindowState> {
        self.window.as_mut()?.state_event(state)
    }

    /// `wp_fractional_scale_v1.preferred_scale`.
    pub fn set_preferred_scale(&mut self, preferred: u32) {
        self.set_scale(scale_from_preferred(preferred));
    }

    fn set_scale(&mut self, scale: f64) {
        if !self.geometry.rescale(scale) {
            return;
        }
        if self.egl_window.is_some() {
            self.apply_geometry();
            self.request_redraw();
        }
    }

    fn apply_geometry(&mut self) {
        let logical = self.geometry.logical;
        let buffer = self.geometry.buffer();
        if let Some(window) = &self.egl_window {
            window.resize(buffer);
        }
        self.viewport
            .set_destination(logical.0 as i32, logical.1 as i32);
        tracing::debug!(
            surface = self.id.0,
            role = self.role.name(),
            scale = self.geometry.scale,
            logical = ?logical,
            buffer = ?buffer,
            "geometry applied"
        );
    }

    /// Schedules the next frame. Outside a frame a bare commit carrying the
    /// frame request is due, sent by the runtime's flush; inside a frame the
    /// swap carries it.
    pub fn request_redraw(&mut self) {
        if self.pacing.request_redraw(self.is_mapped()) {
            self.commit_pending = true;
        }
    }

    /// A forced deadline came: `true` when the runtime must draw now even
    /// with a frame callback outstanding; otherwise the request is an
    /// ordinary [`Surface::request_redraw`].
    pub fn force_redraw(&mut self) -> bool {
        if self.pacing.force(self.is_mapped()) {
            return true;
        }
        self.request_redraw();
        false
    }

    /// Sends the bare frame-request commit that `request_redraw` made due,
    /// if any.
    pub fn flush_commit<D>(&mut self, qh: &QueueHandle<D>)
    where
        D: Dispatch<WlCallback, FrameCallbackData> + 'static,
    {
        if !std::mem::take(&mut self.commit_pending) {
            return;
        }
        self.request_frame_callback(qh);
        self.wl_surface().commit();
    }

    pub fn request_frame_callback<D>(&self, qh: &QueueHandle<D>)
    where
        D: Dispatch<WlCallback, FrameCallbackData> + 'static,
    {
        let wl_surface = self.wl_surface();
        wl_surface.frame(qh, FrameCallbackData(wl_surface.clone()));
    }

    /// Sends the regions the shell set since the last frame, right before
    /// that frame's swap commits them. `no_blur` drops the blur region (the
    /// `--no-blur` attribution run).
    pub fn apply_pending_regions(&mut self, compositor: &CompositorState, no_blur: bool) {
        let (blur, input) = self.pending.take_for_frame();
        // A layer surface says "no blur anywhere" on its first commit: with no region
        // ever sent, the compositor's layer rule blurs the whole surface.
        let blur = blur.or_else(|| {
            (matches!(self.role, Role::Layer(_)) && self.blur_cache.is_unset()).then(Vec::new)
        });
        if let Some(rects) = blur.filter(|_| !no_blur) {
            if let Err(err) = self.send_blur_region(compositor, &rects) {
                tracing::error!(%err, surface = self.id.0, "cannot build the blur region");
            }
        }
        if let Some(rects) = input {
            if let Err(err) = self.send_input_region(compositor, &rects) {
                tracing::error!(%err, surface = self.id.0, "cannot build the input region");
            }
        }
    }

    /// The plates a shell wants under this surface, sent with the next frame.
    pub(crate) fn set_plates(&mut self, plates: &[GlassRect]) {
        self.glass.set(plates);
    }

    /// Sends the plate changes, right before the frame's swap
    /// commits this surface (their children are synchronized to it).
    pub(crate) fn apply_glass<D>(
        &mut self,
        env: &GlassEnv,
        blur: &Blur,
        compositor: &CompositorState,
        no_blur: bool,
        qh: &QueueHandle<D>,
    ) where
        D: Dispatch<WlSurface, SurfaceData<()>>
            + Dispatch<WlSubsurface, SubsurfaceData>
            + Dispatch<WpViewport, NoEvents>
            + Dispatch<ExtBackgroundEffectSurfaceV1, GlobalData>
            + 'static,
    {
        let Self { glass, role, .. } = self;
        glass.apply(env, role.wl_surface(), blur, compositor, no_blur, qh);
    }

    /// Blur region in logical px; empty disables blur. Sent only on change.
    fn send_blur_region(
        &mut self,
        compositor: &CompositorState,
        rects: &[Rect],
    ) -> Result<(), GlobalError> {
        let Some(blur) = &self.blur else {
            return Ok(());
        };
        let Some(pixels) = self.blur_cache.update(rects) else {
            return Ok(());
        };
        if pixels.is_empty() && !matches!(self.role, Role::Layer(_)) {
            blur.set_blur_region(None);
        } else {
            let region = build_region(compositor, pixels)?;
            blur.set_blur_region(Some(&region));
        }
        tracing::trace!(surface = self.id.0, ?pixels, "blur region updated");
        Ok(())
    }

    /// Input region in logical px; empty means pass-through. Sent only on
    /// change.
    fn send_input_region(
        &mut self,
        compositor: &CompositorState,
        rects: &[Rect],
    ) -> Result<(), GlobalError> {
        let Some(pixels) = self.input_cache.update(rects) else {
            return Ok(());
        };
        let region = build_region(compositor, pixels)?;
        self.role
            .wl_surface()
            .set_input_region(Some(region.wl_region()));
        tracing::trace!(surface = self.id.0, ?pixels, "input region updated");
        Ok(())
    }

    /// Takes effect on the next commit. Layer surfaces only: a popup's
    /// keyboard follows its grab, and a window's the compositor's focus.
    pub fn set_keyboard_interactivity(&mut self, keyboard: KeyboardInteractivity) {
        let Role::Layer(layer) = &self.role else {
            return;
        };
        if self.keyboard == keyboard {
            return;
        }
        self.keyboard = keyboard;
        layer.set_keyboard_interactivity(match keyboard {
            KeyboardInteractivity::None => wlr_layer::KeyboardInteractivity::None,
            KeyboardInteractivity::OnDemand => wlr_layer::KeyboardInteractivity::OnDemand,
            KeyboardInteractivity::Exclusive => wlr_layer::KeyboardInteractivity::Exclusive,
        });
    }

    /// Asks the compositor for `size` (logical px) with the next commit:
    /// `layer.set_size` with what [`resize_request`] answers, remembered as
    /// the last size asked. Layer surfaces only. Whether a request was sent.
    pub fn set_layer_size(&mut self, size: (u32, u32)) -> bool {
        let Role::Layer(layer) = &self.role else {
            return false;
        };
        let Some(request) = layer_resize_request(self.anchoring, size, self.asked) else {
            return false;
        };
        layer.set_size(request.0, request.1);
        self.asked = request;
        tracing::debug!(
            surface = self.id.0,
            size = ?request,
            "layer size asked"
        );
        true
    }

    /// Takes effect on the next commit. Layer surfaces only.
    pub fn set_layer_margin(&mut self, margin: crate::runtime::Margin) {
        if let Role::Layer(layer) = &self.role {
            layer.set_margin(margin.top, margin.right, margin.bottom, margin.left);
        }
    }

    /// Layer surfaces only: the exclusive zone, sent with the next commit.
    pub fn set_exclusive_zone(&mut self, zone: i32) {
        if let Role::Layer(layer) = &self.role {
            layer.set_exclusive_zone(zone);
        }
    }

    /// The one type of drag-and-drop offer this surface takes.
    pub fn drop_mime(&self) -> Option<&'static str> {
        self.drop_mime
    }

    /// Takes drops of `mime` from now on; `None` refuses every drop.
    pub fn set_drop_mime(&mut self, mime: Option<&'static str>) {
        self.drop_mime = mime;
    }

    /// Windows only: the title the compositor shows.
    pub fn set_title(&self, title: &str) {
        if let Role::Window(window) = &self.role {
            window.set_title(title);
        }
    }

    /// Windows only: asks the compositor to make the window fullscreen on the
    /// output it chooses, or to leave fullscreen. The configure that follows
    /// reports the state the compositor granted.
    pub fn set_fullscreen(&self, on: bool) {
        if let Role::Window(window) = &self.role {
            if on {
                window.set_fullscreen(None);
            } else {
                window.unset_fullscreen();
            }
        }
    }

    /// Windows only: new size limits, sent as `window::limit_requests` gives them
    /// and in force with the next commit; later configures are clamped to
    /// them. Whether a request was sent (limits already in force send none).
    pub fn set_size_limits(&mut self, min: Option<(u32, u32)>, max: Option<(u32, u32)>) -> bool {
        let (Role::Window(window), Some(model)) = (&self.role, &mut self.window) else {
            return false;
        };
        if !model.set_limits(min, max) {
            return false;
        }
        let (min, max) = limit_requests(min, max);
        window.set_min_size(Some(min));
        window.set_max_size(Some(max));
        tracing::debug!(surface = self.id.0, ?min, ?max, "window limits asked");
        true
    }

    /// Destroys the EGL window and every protocol object, in order: EGL
    /// window, blur, fractional scale, viewport, then the role and the
    /// `wl_surface` (dropped with `self`). The caller removes the redraw
    /// timer from the loop first.
    pub fn destroy(mut self, egl: &Egl) {
        if let Some(window) = self.egl_window.take() {
            egl.destroy_window(window);
        }
        self.glass.clear();
        self.blur = None;
        self.fractional.destroy();
        self.viewport.destroy();
        tracing::debug!(
            surface = self.id.0,
            role = self.role.name(),
            "surface destroyed"
        );
    }
}

impl<D: PreferredScaleSink> Dispatch2<WpFractionalScaleV1, D> for ScaleData {
    fn event(
        &self,
        runtime: &mut D,
        _: &WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            tracing::debug!(surface = self.0 .0, preferred = scale, "preferred_scale");
            runtime.preferred_scale(self.0, scale);
        }
    }
}

/// Objects whose interface declares no events: an event is a compositor
/// bug, logged and ignored rather than a crash of the shell.
macro_rules! no_events {
    ($($iface:ty),* $(,)?) => {
        $(
            impl<D> Dispatch2<$iface, D> for NoEvents {
                fn event(
                    &self,
                    _: &mut D,
                    _: &$iface,
                    event: <$iface as Proxy>::Event,
                    _: &Connection,
                    _: &QueueHandle<D>,
                ) {
                    tracing::warn!(
                        interface = <$iface as Proxy>::interface().name,
                        ?event,
                        "event on an interface that declares none"
                    );
                }
            }
        )*
    };
}

no_events!(
    WpFractionalScaleManagerV1,
    WpViewporter,
    WpViewport,
    ZwpTextInputManagerV3,
    wayland_protocols::xdg::foreign::zv2::client::zxdg_exporter_v2::ZxdgExporterV2,
    wayland_protocols::xdg::foreign::zv2::client::zxdg_importer_v2::ZxdgImporterV2,
);

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn buffer_size_at_integer_scales() {
        assert_eq!(buffer_size((760, 560), 1.0), (760, 560));
        assert_eq!(buffer_size((760, 560), 2.0), (1520, 1120));
    }

    #[test]
    fn buffer_size_at_fractional_scale() {
        assert_eq!(buffer_size((760, 560), 1.5), (1140, 840));
    }

    #[test]
    fn buffer_size_rounds_instead_of_truncating() {
        // 333 × 1.5 = 499.5 → 500, 101 × 1.5 = 151.5 → 152.
        assert_eq!(buffer_size((333, 101), 1.5), (500, 152));
        // 761 × 1.25 = 951.25 → 951.
        assert_eq!(buffer_size((761, 560), 1.25), (951, 700));
    }

    #[test]
    fn buffer_size_is_never_zero() {
        assert_eq!(buffer_size((0, 0), 1.5), (1, 1));
    }

    #[test]
    fn a_new_scale_changes_the_buffer_of_the_next_frame() {
        // A window moved to an output with another scale, or left without
        // one, learns its scale from `wp_fractional_scale_v1` like every
        // surface: the next frame is drawn at the new buffer size.
        let mut geometry = Geometry {
            logical: (880, 640),
            scale: 1.0,
        };
        assert!(!geometry.rescale(1.0), "the same scale redraws nothing");
        assert!(geometry.rescale(1.5));
        assert_eq!(geometry.buffer(), (1320, 960));
        assert!(geometry.rescale(2.0));
        assert_eq!(geometry.buffer(), (1760, 1280));
        assert_eq!(geometry.logical, (880, 640));
    }

    #[test]
    fn preferred_scale_is_in_120ths() {
        assert_eq!(scale_from_preferred(120), 1.0);
        assert_eq!(scale_from_preferred(180), 1.5);
        assert_eq!(scale_from_preferred(240), 2.0);
    }

    #[test]
    fn pacing_idle_surface_requests_no_callback() {
        let mut p = FramePacing::default();
        p.begin_frame();
        assert!(!p.end_frame(), "no request_redraw → no frame callback");
        // A frame callback that was never requested cannot arrive, but be safe.
        assert!(!p.frame_done());
    }

    #[test]
    fn pacing_request_inside_frame_defers_to_callback() {
        let mut p = FramePacing::default();
        p.begin_frame();
        assert!(
            !p.request_redraw(true),
            "inside a frame the swap carries the request"
        );
        assert!(p.end_frame());
        assert!(
            !p.request_redraw(true),
            "callback pending → nothing to send now"
        );
        assert!(p.frame_done(), "callback arrived → draw");
    }

    #[test]
    fn pacing_request_outside_frame_sends_a_callback_once() {
        let mut p = FramePacing::default();
        assert!(p.request_redraw(true));
        assert!(!p.request_redraw(true));
        assert!(p.frame_done());
        p.begin_frame();
        assert!(!p.end_frame());
    }

    #[test]
    fn a_forced_draw_does_not_wait_for_a_callback_that_never_comes() {
        let mut p = FramePacing::default();
        // A frame asked for the next one; its callback never arrives.
        p.begin_frame();
        assert!(!p.request_redraw(true));
        assert!(p.end_frame());
        assert!(!p.request_redraw(true), "the plain path waits");
        // The forced path draws now.
        assert!(p.force(true));
        p.begin_frame();
        assert!(!p.request_redraw(true));
        assert!(p.end_frame(), "the forced frame asks for its callback");
        // The old callback arrives late: one more frame, nothing stuck.
        assert!(p.frame_done());
        p.begin_frame();
        assert!(!p.end_frame());
        // Idle again: a plain request goes out as before.
        assert!(p.request_redraw(true));
        // Forcing is refused inside a frame and before the map.
        let mut q = FramePacing::default();
        q.begin_frame();
        assert!(!q.force(true));
        assert!(!FramePacing::default().force(false));
    }

    #[test]
    fn a_forced_frame_without_a_request_leaves_no_callback_waited_for() {
        let mut p = FramePacing::default();
        p.begin_frame();
        assert!(!p.request_redraw(true));
        assert!(p.end_frame());
        assert!(p.force(true));
        p.begin_frame();
        assert!(!p.end_frame(), "nothing asked for the next frame");
        // The stale callback is not waited for: a request goes out at once.
        assert!(p.request_redraw(true));
    }

    #[test]
    fn a_forced_deadline_survives_an_earlier_plain_one() {
        let now = Instant::now();
        let ms = Duration::from_millis;
        let mut timer = RedrawTimer::default();
        timer.arm_forced(now + ms(500));
        timer.arm(now + ms(100));
        assert_eq!(timer.deadline(), Some(now + ms(100)));
        assert_eq!(timer.take_rearm(), Some(now + ms(100)));
        // The plain one fires: not forced, and the forced one is armed again.
        assert!(!timer.fire(now + ms(100)));
        assert_eq!(timer.deadline(), Some(now + ms(500)));
        assert_eq!(timer.take_rearm(), Some(now + ms(500)));
        // The forced one fires: forced, and nothing is left.
        assert!(timer.fire(now + ms(500)));
        assert_eq!(timer.deadline(), None);
        assert_eq!(timer.take_rearm(), None);
        // Without a forced deadline, firing is what it always was.
        timer.arm(now + ms(900));
        assert!(!timer.fire(now + ms(900)));
        assert_eq!(timer.deadline(), None);
    }

    #[test]
    fn pacing_request_before_map_only_flags() {
        let mut p = FramePacing::default();
        assert!(!p.request_redraw(false));
        assert!(p.redraw_requested);
    }

    #[test]
    fn redraw_after_rearms_one_timer_per_surface() {
        let now = Instant::now();
        let mut timer = RedrawTimer::default();
        assert_eq!(timer.take_rearm(), None, "nothing armed yet");

        timer.arm(now + Duration::from_millis(100));
        assert_eq!(timer.deadline(), Some(now + Duration::from_millis(100)));
        // A later deadline never postpones the armed one.
        timer.arm(now + Duration::from_millis(500));
        assert_eq!(timer.deadline(), Some(now + Duration::from_millis(100)));
        // The runtime registers one calloop timer for it, once.
        assert_eq!(timer.take_rearm(), Some(now + Duration::from_millis(100)));
        assert_eq!(timer.take_rearm(), None);

        // An earlier deadline replaces it: the loop timer is re-armed.
        timer.arm(now + Duration::from_millis(40));
        assert_eq!(timer.deadline(), Some(now + Duration::from_millis(40)));
        assert_eq!(timer.take_rearm(), Some(now + Duration::from_millis(40)));

        // Firing clears everything; the next arm starts over.
        timer.fired();
        assert_eq!(timer.deadline(), None);
        assert_eq!(timer.take_rearm(), None);
        timer.arm(now + Duration::from_millis(900));
        assert_eq!(timer.take_rearm(), Some(now + Duration::from_millis(900)));
    }

    #[test]
    fn a_withdrawable_deadline_goes_without_touching_the_others() {
        let now = Instant::now();
        let ms = Duration::from_millis;
        let mut timer = RedrawTimer::default();

        // Alone, a withdrawn deadline leaves nothing armed and the loop
        // timer registered for it to be removed.
        timer.arm_withdrawable(now + ms(100));
        assert_eq!(timer.deadline(), Some(now + ms(100)));
        assert_eq!(timer.take_rearm(), Some(now + ms(100)));
        assert!(timer.take_stale_token().is_none(), "still armed");
        timer.withdraw();
        assert_eq!(timer.deadline(), None);
        assert_eq!(timer.take_rearm(), None);
        // No loop timer was registered here, so no token is stale.
        assert!(timer.take_stale_token().is_none());

        // With a plain deadline later than the withdrawable one, the plain
        // one is what remains, and the loop timer moves to it.
        timer.arm(now + ms(500));
        timer.arm_withdrawable(now + ms(100));
        assert_eq!(timer.deadline(), Some(now + ms(100)));
        assert_eq!(timer.take_rearm(), Some(now + ms(100)));
        timer.withdraw();
        assert_eq!(timer.deadline(), Some(now + ms(500)));
        assert_eq!(timer.take_rearm(), Some(now + ms(500)));

        // A plain deadline earlier than the withdrawable one never moves.
        timer.fired();
        timer.arm(now + ms(40));
        timer.arm_withdrawable(now + ms(100));
        assert_eq!(timer.take_rearm(), Some(now + ms(40)));
        timer.withdraw();
        assert_eq!(timer.deadline(), Some(now + ms(40)));
        assert_eq!(timer.take_rearm(), None, "the loop timer is right");

        // Withdrawing what was never asked for changes nothing.
        timer.withdraw();
        assert_eq!(timer.deadline(), Some(now + ms(40)));

        // Asked again after a withdrawal, it arms afresh; firing clears both.
        timer.arm_withdrawable(now + ms(20));
        assert_eq!(timer.take_rearm(), Some(now + ms(20)));
        timer.fired();
        assert_eq!(timer.deadline(), None);
        timer.withdraw();
        assert_eq!(timer.deadline(), None);
        assert_eq!(timer.take_rearm(), None);
    }

    #[test]
    fn regions_apply_only_with_the_next_frame() {
        let mut pending = PendingRegions::default();
        assert_eq!(
            pending.take_for_frame(),
            (None, None),
            "nothing before a set"
        );

        let blur = [Rect::whole((100.0, 40.0))];
        let input = [Rect {
            x: 10.0,
            y: 0.0,
            w: 80.0,
            h: 40.0,
        }];
        pending.set_blur(&blur);
        pending.set_input(&input);
        // The last value before the frame wins.
        pending.set_blur(&[blur[0], input[0]]);
        assert_eq!(
            pending.take_for_frame(),
            (Some(vec![blur[0], input[0]]), Some(input.to_vec()))
        );
        assert_eq!(pending.take_for_frame(), (None, None), "taken once");

        pending.set_input(&[]);
        assert_eq!(
            pending.take_for_frame(),
            (None, Some(Vec::new())),
            "an empty region is a value, not an absence"
        );
    }

    #[test]
    fn an_empty_input_region_reaches_the_compositor_as_an_empty_region() {
        // What `apply_pending_regions` does with `set_input_region(&[])`:
        // the pending value is taken, the cache reports it (the first send,
        // made by `Surface::new`, and any later change back to empty), and
        // `build_region` gets no rectangle, so the `wl_region` passed with
        // `set_input_region(Some(..))` is empty: pass-through, not the whole
        // surface.
        let mut pending = PendingRegions::default();
        let mut cache = crate::blur::RegionCache::default();
        assert_eq!(cache.update(&[]), Some(&[][..]), "Surface::new sends it");

        pending.set_input(&[Rect::whole((100.0, 40.0))]);
        let (_, input) = pending.take_for_frame();
        let input = input.unwrap_or_default();
        assert_eq!(cache.update(&input).map(<[_]>::len), Some(1));

        pending.set_input(&[]);
        let (_, input) = pending.take_for_frame();
        assert_eq!(input.as_deref(), Some(&[][..]));
        let input = input.unwrap_or_default();
        assert_eq!(
            cache.update(&input),
            Some(&[][..]),
            "back to empty is sent, with no rectangle"
        );
    }
}
