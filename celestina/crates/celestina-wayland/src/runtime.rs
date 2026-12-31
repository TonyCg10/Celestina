//! The runtime: the calloop loop, the `Shell` and `PopupShell` contracts,
//! the controls a shell drives surfaces and the runtime with, outputs,
//! layer surfaces and `run()`. The sctk handler impls live in `handlers`,
//! the popup side in `popup`, the window side in `window`.
#![forbid(unsafe_code)]

use std::{
    ffi::c_void,
    rc::Rc,
    time::{Duration, Instant},
};

use calloop::{
    channel::{self, Event as ChannelEvent},
    timer::{TimeoutAction, Timer},
    EventLoop, LoopHandle, LoopSignal,
};
use calloop_wayland_source::WaylandSource;
use smithay_client_toolkit::{
    compositor::CompositorState,
    error::GlobalError as SctkGlobalError,
    output::OutputState,
    registry::RegistryState,
    seat::{pointer::cursor_shape::CursorShapeManager, pointer::PointerData, SeatState},
    shell::{
        wlr_layer::{self, Anchor, LayerShell},
        WaylandSurface,
    },
};
use wayland_client::{
    globals::{registry_queue_init, BindError, GlobalError, GlobalList},
    protocol::{wl_keyboard, wl_output, wl_pointer, wl_seat, wl_surface},
    ConnectError, Connection, DispatchError, Proxy, QueueHandle,
};
use wayland_protocols::wp::{
    cursor_shape::v1::client::wp_cursor_shape_device_v1::{self, WpCursorShapeDeviceV1},
    fractional_scale::v1::client::wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1,
    viewporter::client::wp_viewporter::WpViewporter,
};

use crate::{
    activation::Activation,
    blur::Blur,
    data_device::Clipboard,
    egl::{Egl, EglError},
    exit_signals,
    geometry::Rect,
    input::{CursorShape, InputEvent, KeyboardFocus, Modifiers, SeatRequest, SeatRequests},
    metrics::{self, Metrics},
    popup::{
        panel_placement, CloseReason, GrabSerial, Placement, PopupAction, PopupEntry, PopupGrab,
        PopupId, PopupOwner, PopupQueue, WmBase,
    },
    subsurface::{GlassEnv, GlassRect},
    surface::{NoEvents, OutputRef, Protocols, Role, Surface},
    text_input::TextInput,
    window::WindowSpec,
};
pub use crate::{
    ids::SurfaceId,
    output::{OutputId, OutputInfo},
    sender::{RuntimeGone, Sender},
};

/// What a run of the shell is told from the command line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Config {
    /// Stop the loop after this long (`--exit-after`, for captures).
    pub exit_after: Option<Duration>,
    /// Hidden dev flag `--no-blur`: blur regions are never sent, to
    /// attribute frame cost to the blur.
    pub no_blur: bool,
    /// Count frame times, late frames and RSS, and return the summary.
    pub metrics: bool,
}

/// Hotplug, mode and scale changes, delivered to `Shell::output`.
#[derive(Clone, Debug, PartialEq)]
pub enum OutputEvent {
    Added(OutputInfo),
    Changed(OutputInfo),
    Removed(OutputId),
}

/// The layer-shell layers the shell uses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    /// Under every window: the wallpaper.
    Background,
    Top,
    Overlay,
}

/// The layer-shell keyboard policy (§5.6): `None` at rest, `OnDemand` with
/// a page open, `Exclusive` for the launcher.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyboardInteractivity {
    None,
    OnDemand,
    Exclusive,
}

/// Where a layer surface sits on its output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Anchoring {
    /// Anchored to the top edge, at the spec's size.
    Top,
    /// Anchored to the top, left and right edges: the compositor gives it
    /// the output's width and tells it in the configure; the height is the
    /// spec's.
    TopWide,
    /// Centred on the output, at the spec's size.
    Centred,
    /// Anchored to all four edges: the compositor sizes it to the output
    /// and tells the size in the configure; the spec's size is not sent.
    Fill,
    /// Anchored to the bottom edge, centred along it, at the spec's size.
    Bottom,
    /// Anchored to the bottom and right edges, at the spec's size.
    BottomRight,
    /// Anchored to the bottom and left edges, at the spec's size.
    BottomLeft,
}

impl Anchoring {
    /// The layer-shell anchor and the size to request for `size`: a filling
    /// surface asks for 0×0, which the protocol defines as "as large as the
    /// anchors allow".
    pub(crate) fn request(self, size: (u32, u32)) -> (Anchor, (u32, u32)) {
        match self {
            Anchoring::Top => (Anchor::TOP, size),
            Anchoring::TopWide => (Anchor::TOP | Anchor::LEFT | Anchor::RIGHT, (0, size.1)),
            Anchoring::Centred => (Anchor::empty(), size),
            Anchoring::Fill => (Anchor::all(), (0, 0)),
            Anchoring::Bottom => (Anchor::BOTTOM, size),
            Anchoring::BottomRight => (Anchor::BOTTOM | Anchor::RIGHT, size),
            Anchoring::BottomLeft => (Anchor::BOTTOM | Anchor::LEFT, size),
        }
    }
}

/// What a layer surface anchored so sends to `layer.set_size` to become
/// `size` (logical px), when it last asked for `last`: nothing for a
/// filling surface (the compositor sizes it), for a height of 0, for a
/// width of 0 unless the width is the output's ([`Anchoring::TopWide`]), or when the
/// request would be the one already sent.
pub(crate) fn resize_request(
    anchoring: Anchoring,
    size: (u32, u32),
    last: (u32, u32),
) -> Option<(u32, u32)> {
    if anchoring == Anchoring::Fill || size.1 == 0 {
        return None;
    }
    if size.0 == 0 && anchoring != Anchoring::TopWide {
        return None;
    }
    let (_, request) = anchoring.request(size);
    (request != last).then_some(request)
}

/// [`resize_request`] for any surface: a popup or a window has no anchoring
/// and sends nothing to a layer surface it is not.
pub(crate) fn layer_resize_request(
    anchoring: Option<Anchoring>,
    size: (u32, u32),
    last: (u32, u32),
) -> Option<(u32, u32)> {
    resize_request(anchoring?, size, last)
}

/// The margins of a layer surface from the edges it is anchored to,
/// logical px ([`SurfaceCtl::set_layer_margin`]); an edge it is not
/// anchored to ignores its margin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Margin {
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub left: i32,
}

/// How a layer surface is created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LayerSpec {
    /// The output it goes on; `None` leaves the choice to the compositor
    /// (niri puts it on the focused output). A surface placed by the
    /// compositor belongs to no output here: removing an output never
    /// destroys it, and the compositor's `closed` does.
    pub output: Option<OutputId>,
    pub namespace: &'static str,
    pub layer: Layer,
    pub anchor: Anchoring,
    /// Logical size; a [`Anchoring::Fill`] surface learns its size from the
    /// configure instead, a [`Anchoring::TopWide`] one its width.
    pub size: (u32, u32),
    pub exclusive_zone: i32,
    pub keyboard: KeyboardInteractivity,
}

/// The product side of the runtime: one implementation owns every surface.
pub trait Shell: 'static {
    /// What workers publish through the [`Sender`].
    type Message: Send + 'static;
    /// An output appeared, changed or went away (its layer surfaces and
    /// their popups are already destroyed when `Removed` arrives; a window
    /// that was on it lives on).
    fn output(&mut self, ev: OutputEvent, ctl: &mut RuntimeCtl<'_>);
    /// Called once per paced frame of a surface that requested a redraw.
    fn frame(&mut self, cx: &mut FrameCx<'_>);
    /// Pointer and keyboard input for a layer surface or a window, and a
    /// window's close request and state changes.
    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>);
    /// A message a worker sent through the [`Sender`].
    fn message(&mut self, msg: Self::Message, ctl: &mut RuntimeCtl<'_>);
    /// Called once per paced frame of a panel
    /// ([`SurfaceCtl::open_panel`]); `cx` is the panel's own surface. A
    /// panel's input never comes here: it reaches [`Shell::input`] as its
    /// parent's.
    fn panel_frame(&mut self, _panel: PanelFrame, _cx: &mut FrameCx<'_>) {}
}

/// The panel a frame is for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PanelFrame {
    pub id: PopupId,
    /// The surface it is a panel of.
    pub parent: SurfaceId,
    /// Its top left corner in logical px of the parent, as the compositor
    /// put it.
    pub origin: (f32, f32),
}

/// An `xdg_popup` child of a surface, with its own EGL window, fractional
/// scale, viewport and blur object, drawn with the same painter pipeline
/// (the GL context is shared; make-current per surface).
pub trait PopupShell: 'static {
    /// Called once per paced frame of the popup's surface.
    fn frame(&mut self, cx: &mut FrameCx<'_>);
    /// Pointer events on the popup's surface, and every key while the popup
    /// is open. `ctl` controls the popup's own surface.
    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) -> PopupAction;
    /// The compositor sent `popup_done` (e.g. a click outside); the popup is
    /// destroyed right after this returns.
    fn dismissed(&mut self);
}

/// One frame of one surface.
pub struct FrameCx<'a> {
    pub surface: SurfaceId,
    /// Name of the output the surface is on, as [`SurfaceCtl::output_name`]
    /// reports it; `""` for a window that is on no output (and for a popup
    /// of a window that was on none when the popup opened).
    pub output: &'a str,
    /// Logical size.
    pub size: (f32, f32),
    /// Device pixel ratio (1.5 on DP-1).
    pub scale: f64,
    pub now: Instant,
    /// `eglGetProcAddress`, for loaders that build their own GL table.
    pub proc_address: &'a dyn Fn(&str) -> *const c_void,
    /// The shared context's loader and table, for a video picture.
    pub gl: &'a crate::egl::GlHandle,
    /// The surface's buffer size, px: the viewport a video renderer must
    /// leave behind (`VideoTarget::restore`).
    pub buffer: (u32, u32),
    /// The compositor offers `ext_background_effect_v1`; without it the
    /// painter uses the opaque fallback.
    pub blur_available: bool,
    /// Plates work: [`SurfaceCtl::set_plates`] makes children. Without it they do
    /// nothing and the shell paints the single-region look.
    pub glass_available: bool,
    pub ctl: SurfaceCtl<'a>,
    /// The loop's stop, for [`FrameCx::stop`].
    signal: &'a LoopSignal,
}

impl FrameCx<'_> {
    /// Stops the loop once this frame is done, as `--exit-after` does: `run`
    /// returns after the shutdown. For a failure a frame cannot recover
    /// from (the painter cannot be created).
    pub fn stop(&self) {
        self.signal.stop();
    }
}

/// Borrows one surface. Everything it records is applied by the runtime
/// right after the shell call returns, or with the next frame for regions.
pub struct SurfaceCtl<'a> {
    surface: &'a mut Surface,
    popups: &'a mut PopupQueue,
    cursor: &'a mut Option<CursorShape>,
    seat: &'a mut SeatRequests,
    signal: &'a LoopSignal,
}

impl SurfaceCtl<'_> {
    /// The surface this control belongs to.
    pub fn id(&self) -> SurfaceId {
        self.surface.id
    }

    /// The xdg-foreign handle of this window, valid while it lives, for a
    /// dialog's parent (`wayland:<handle>`); `None` for another surface, when
    /// the compositor has no `zxdg_exporter_v2`, or before it sent the handle.
    pub fn export_handle(&mut self) -> Option<String> {
        self.surface.export_handle().map(str::to_owned)
    }

    /// Parents this window to another app's window, named by its xdg-foreign
    /// handle (`wayland:<handle>` without the scheme), until it closes.
    /// `false` for another surface, without `zxdg_importer_v2`, or when the
    /// import is refused.
    pub fn set_parent_handle(&mut self, handle: &str) -> bool {
        self.surface.set_parent_handle(handle)
    }

    /// Name of the output this surface was created on (a popup reports its
    /// parent's, as it was when the popup opened). A window reports the
    /// output it entered last and is still on, and `""` while it is on none;
    /// a popup of a window keeps the window's output of the moment it
    /// opened, `""` when the window was on none then.
    pub fn output_name(&self) -> &str {
        self.surface.output_name()
    }

    /// Schedules the next frame. Outside a frame the runtime commits a bare
    /// frame request; inside a frame the swap carries it.
    pub fn request_redraw(&mut self) {
        self.surface.request_redraw();
    }

    /// `request_redraw` after `d`, coalesced: one timer per surface, kept
    /// at the earliest deadline asked for.
    pub fn redraw_after(&mut self, d: Duration) {
        self.surface.redraw_timer_mut().arm(Instant::now() + d);
    }

    /// [`SurfaceCtl::redraw_after`] for a deadline that must be drawn even
    /// if the compositor never answers the frame callback already asked for
    /// (an output that shows nothing need not). Used sparingly: a forced
    /// frame skips the pacing once, so a late callback brings one more frame.
    pub fn redraw_after_forced(&mut self, d: Duration) {
        self.surface
            .redraw_timer_mut()
            .arm_forced(Instant::now() + d);
    }

    /// [`SurfaceCtl::redraw_after`] for a reason that may go away before its
    /// deadline: [`SurfaceCtl::withdraw_redraw`] takes the deadline back, and
    /// the surface's other deadlines are not touched. Asked again, it keeps
    /// the earliest. A surface has exactly one withdrawable deadline: a
    /// second user would replace or withdraw the first's, so only one reason
    /// may use it.
    pub fn redraw_after_withdrawable(&mut self, d: Duration) {
        self.surface
            .redraw_timer_mut()
            .arm_withdrawable(Instant::now() + d);
    }

    /// Takes back the deadline of [`SurfaceCtl::redraw_after_withdrawable`],
    /// so no frame is drawn for it; deadlines asked for with
    /// [`SurfaceCtl::redraw_after`] stay.
    pub fn withdraw_redraw(&mut self) {
        self.surface.redraw_timer_mut().withdraw();
    }

    /// Blur region in logical px; empty = no blur. Sent with the next
    /// frame's commit.
    pub fn set_blur_region(&mut self, rects: &[Rect]) {
        self.surface.pending_regions_mut().set_blur(rects);
    }

    /// The plates under this surface: empty children placed below it, each
    /// with its own blur region (the compositor blurs them at the plate
    /// strength). The whole list replaces the last one; children are reused
    /// by index, and a list equal to the last one in whole pixels sends
    /// nothing. Position, size and blur apply with the next frame's commit.
    /// Nothing happens while [`FrameCx::glass_available`] is false.
    pub fn set_plates(&mut self, plates: &[GlassRect]) {
        self.surface.set_plates(plates);
    }

    /// Input region in logical px; empty = pass-through. Sent with the next
    /// frame's commit.
    ///
    /// An empty slice is an explicit *empty* `wl_region`, never "the whole
    /// surface": `PendingRegions` keeps `Some(vec![])` as a value, the
    /// region cache reports it as a change, and `build_region` adds no
    /// rectangle before `wl_surface.set_input_region(Some(..))` (a `None`,
    /// which would mean the whole surface, is never sent). Every layer
    /// surface and popup also starts with that empty region
    /// (`Surface::new`), so one that never calls this — a wallpaper — takes
    /// no pointer or touch.
    ///
    /// A window is the exception: it starts with the protocol's default, its
    /// whole surface, so a window that never calls this takes input
    /// everywhere. Once it calls this, the region is what it set, as for
    /// any surface (an empty slice makes the window pass-through).
    pub fn set_input_region(&mut self, rects: &[Rect]) {
        self.surface.pending_regions_mut().set_input(rects);
    }

    /// Layer surfaces only; takes effect on the next commit. A no-op on a
    /// popup or a window.
    pub fn set_keyboard_interactivity(&mut self, k: KeyboardInteractivity) {
        self.surface.set_keyboard_interactivity(k);
    }

    /// Layer surfaces only; takes effect on the next commit. A no-op on a
    /// popup or a window.
    pub fn set_exclusive_zone(&mut self, zone: i32) {
        self.surface.set_exclusive_zone(zone);
    }

    /// Layer surfaces only: the distance from each anchored edge, logical
    /// px, sent with the next commit. On a popup or a window nothing is
    /// sent.
    pub fn set_layer_margin(&mut self, margin: Margin) {
        self.surface.set_layer_margin(margin);
    }

    /// Layer surfaces only: asks the compositor for `size` (logical px)
    /// after creation, with the next commit (a frame is requested for it).
    /// The compositor's `configure` then resizes the surface, and a later
    /// frame's `size` is the new one; until then the surface keeps the old
    /// size. A size already asked for sends nothing. The exclusive zone is
    /// not touched. On a popup or a window nothing is sent.
    pub fn set_layer_size(&mut self, size: (u32, u32)) {
        if self.surface.is_popup() {
            tracing::debug!(
                surface = self.surface.id.0,
                "set_layer_size on a popup; nothing sent"
            );
            return;
        }
        if self.surface.set_layer_size(size) {
            self.surface.request_redraw();
        }
    }

    /// Windows only; a no-op on a layer surface or a popup.
    pub fn set_title(&mut self, title: &str) {
        self.surface.set_title(title);
    }

    /// Windows only; a no-op on a layer surface or a popup. The state the
    /// compositor grants comes back as `InputEvent::WindowState`.
    pub fn set_fullscreen(&mut self, on: bool) {
        self.surface.set_fullscreen(on);
    }

    /// Windows only; a no-op elsewhere. `None` removes a limit. The limits
    /// are in force with the next commit (a frame is requested for it) and
    /// clamp the size of every later configure; a maximum below the minimum
    /// is raised to it.
    pub fn set_size_limits(&mut self, min: Option<(u32, u32)>, max: Option<(u32, u32)>) {
        if self.surface.set_size_limits(min, max) {
            self.surface.request_redraw();
        }
    }

    /// The cursor to show while the pointer is over this surface; a no-op
    /// on a compositor without `wp_cursor_shape_v1`.
    pub fn set_cursor(&mut self, shape: CursorShape) {
        *self.cursor = Some(shape);
    }

    /// IME text input for this surface while it has the keyboard focus:
    /// on while a text field of it is focused, off otherwise (the default).
    /// The input method's text then arrives as `InputEvent::Preedit` and
    /// `InputEvent::CommitText`. A no-op without `zwp_text_input_v3`.
    pub fn set_text_input_enabled(&mut self, enabled: bool) {
        self.seat
            .push(self.surface.id, SeatRequest::TextInput(enabled));
    }

    /// The caret's rectangle in logical px of this surface, where the input
    /// method places its candidates; sent when it changes while text input
    /// is enabled.
    pub fn set_text_input_rect(&mut self, rect: Rect) {
        self.seat
            .push(self.surface.id, SeatRequest::CursorRect(rect));
    }

    /// Reads the clipboard's text off the loop and delivers it to this
    /// surface as `InputEvent::Paste`. Nothing arrives when the clipboard
    /// holds no UTF-8 text, the text is not valid UTF-8, its owner does not
    /// answer in time, a read is already in flight, or the compositor has
    /// no `wl_data_device_manager`.
    pub fn request_paste(&mut self) {
        self.seat.push(self.surface.id, SeatRequest::Paste);
    }

    /// Starts a drag of `payload`, offered as `mime` only and as a copy,
    /// from the pointer press of `serial` on this surface; `icon` follows
    /// the pointer. When the drag is over this surface gets
    /// `InputEvent::DragEnded`, at once (without a drop) when it cannot
    /// start: no `wl_data_device_manager`, or a payload over the clipboard's
    /// bound. A drag still in flight ends first.
    pub fn start_drag(
        &mut self,
        serial: u32,
        mime: &str,
        payload: Vec<u8>,
        icon: Option<crate::dnd::DragIcon>,
    ) {
        self.start_drag_with(serial, mime, payload, icon, crate::DragActions::COPY);
    }

    /// [`SurfaceCtl::start_drag`] offering `actions` (a copy, a move or
    /// both); the end's action is the compositor's last choice.
    pub fn start_drag_with(
        &mut self,
        serial: u32,
        mime: &str,
        payload: Vec<u8>,
        icon: Option<crate::dnd::DragIcon>,
        actions: crate::DragActions,
    ) {
        let request = crate::dnd::DragRequest {
            serial,
            mime: mime.to_owned(),
            payload,
            icon,
            actions,
        };
        self.seat
            .push(self.surface.id, SeatRequest::StartDrag(request));
    }

    /// Lets drops onto this surface be moves from the next drag that enters
    /// it (Shift preferring a move); off, the default, they are copies.
    pub fn set_drop_accepts_moves(&mut self, on: bool) {
        self.seat
            .push(self.surface.id, SeatRequest::AcceptMoves(on));
    }

    /// Offers `entries` (bytes per MIME type, in order) as the clipboard's
    /// content, as [`SurfaceCtl::set_clipboard_text`] offers text. `false`,
    /// and nothing offered, without the manager, without a type, with a
    /// type named twice or with bytes of a type over the paste bound.
    pub fn set_clipboard_typed(&mut self, entries: Vec<(String, Vec<u8>)>) -> bool {
        self.seat.offer_typed(self.surface.id, entries)
    }

    /// Reads the clipboard's bytes of the first of `prefer` it offers, as
    /// `InputEvent::PasteTyped`; nothing arrives as for
    /// [`SurfaceCtl::request_paste`], or when it offers none of them.
    pub fn request_paste_typed(&mut self, prefer: &[&str]) {
        let prefer = prefer.iter().map(|m| (*m).to_owned()).collect();
        self.seat
            .push(self.surface.id, SeatRequest::PasteTyped(prefer));
    }

    /// The types the clipboard offers (ours too), as of its last change.
    pub fn clipboard_types(&self) -> &[String] {
        &self.seat.offered
    }

    /// Takes drag-and-drop offers of `mime` onto this surface from now on
    /// (`InputEvent::DropMotion`, `DropLeave`, `Dropped`); `None`, the
    /// default, refuses them all. Offers of other types are refused.
    pub fn set_drop_mime(&mut self, mime: Option<&'static str>) {
        self.surface.set_drop_mime(mime);
    }

    /// Windows only: asks the compositor to focus this window, through
    /// `xdg-activation` with the serial of the last key or button press when
    /// there is one. A no-op without the global, and on other roles.
    ///
    /// Applied right after the current shell call returns: a token is asked
    /// for, and this window's surface is activated with it when it arrives
    /// (a window destroyed meanwhile is not). The serial is sent only while
    /// one of the client's surfaces holds the keyboard; without it the
    /// compositor decides alone, and niri then marks the window urgent
    /// instead of focusing it.
    pub fn request_activation(&mut self) {
        self.seat
            .request_activation(self.surface.id, self.surface.is_window());
    }

    /// Asks the compositor for an `xdg_activation` token that lets the app
    /// `app_id`, started by this client, take the focus; the token arrives on
    /// this surface as `InputEvent::LaunchToken` with the id returned.
    ///
    /// Applied right after the current shell call returns, with this surface
    /// and the serial of the last key or button press while the client holds
    /// the keyboard (as [`SurfaceCtl::request_activation`]); without that
    /// serial niri gives a token that only marks the app urgent. Without the
    /// global the event comes at once with no token.
    pub fn request_launch_token(&mut self, app_id: &str) -> u64 {
        self.seat.request_launch_token(self.surface.id, app_id)
    }

    /// Offers `text` as the clipboard's content (`text/plain;charset=utf-8`
    /// and `text/plain`), with the serial of the last key or button press.
    /// Returns `false`, and offers nothing, when `text` is over the paste
    /// bound or the compositor has no `wl_data_device_manager`.
    ///
    /// The offer is made right after the current shell call returns, and
    /// replaces the previous one. A reader gets the text from a worker
    /// thread, never from the loop, and is abandoned after the paste
    /// deadline. `true` is the call's answer; the offer still needs the
    /// keyboard: while none of the client's surfaces holds it, before any key
    /// or button press, or on a seat without a data device, nothing is
    /// offered and the previous offer stays.
    pub fn set_clipboard_text(&mut self, text: String) -> bool {
        self.seat.offer_clipboard(self.surface.id, text)
    }

    /// Opens an `xdg_popup` of this surface at `placement` (logical px of
    /// this surface), grabbing with the serial of the most recent pointer
    /// or key press. Applied right after the current shell call returns;
    /// one popup per parent beside its panels (an open one is closed first); a popup may
    /// open its own (nested menus). However it ends, the parent gets
    /// `InputEvent::PopupClosed` with the reason. A layer surface, a window
    /// or a popup may parent one; a popup may leave its window's edge.
    pub fn open_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> PopupId {
        let owner = PopupOwner::Shell(shell);
        self.popups
            .open(self.surface.id, placement, size, owner, PopupGrab::Grab)
    }

    /// Opens an `xdg_popup` of this surface as [`SurfaceCtl::open_popup`]
    /// does, but without a grab: the keys stay with this surface, and the
    /// popup gets the pointer only where its input region lets it (a label
    /// sets an empty one). It still replaces an open popup of this surface.
    pub fn open_passive_popup(
        &mut self,
        placement: Placement,
        size: (f32, f32),
        shell: Box<dyn PopupShell>,
    ) -> PopupId {
        let owner = PopupOwner::Shell(shell);
        self.popups
            .open(self.surface.id, placement, size, owner, PopupGrab::None)
    }

    /// Opens a panel over `rect` (logical px of this surface): an
    /// `xdg_popup` this surface's own shell draws, in [`Shell::panel_frame`],
    /// and whose pointer events reach [`Shell::input`] as this surface's, in
    /// its coordinates. It takes no grab, so the keys stay here, and the
    /// compositor does not move it to fit the output. It closes no other
    /// popup and none closes it; a popup opened later is above it. Its input
    /// region starts empty. [`SurfaceCtl::move_panel`],
    /// [`SurfaceCtl::redraw_popup`] and [`SurfaceCtl::close_popup`] act on it.
    pub fn open_panel(&mut self, rect: Rect) -> PopupId {
        self.popups.open(
            self.surface.id,
            panel_placement(rect),
            (rect.w, rect.h),
            PopupOwner::Parent,
            PopupGrab::None,
        )
    }

    /// Moves the panel `id` over `rect`, as [`SurfaceCtl::move_popup`] does.
    pub fn move_panel(&mut self, id: PopupId, rect: Rect) {
        self.popups
            .move_to(id, panel_placement(rect), (rect.w, rect.h));
    }

    /// Moves popup `id` of this surface to `placement` at `size`
    /// (`xdg_popup.reposition`), keeping its surface: what a label does as
    /// the pointer sweeps from one control to the next. Applied right after
    /// the current shell call returns; the new size comes with a later
    /// frame's `size`. A no-op for a popup that is gone, and on a shell
    /// older than `xdg_wm_base` version 3.
    pub fn move_popup(&mut self, id: PopupId, placement: Placement, size: (f32, f32)) {
        self.popups.move_to(id, placement, size);
    }

    /// Asks popup `id` of this surface for its next frame: what changed is
    /// the parent's to know (a label shown or hidden over the same surface).
    /// A no-op for a popup that is gone.
    pub fn redraw_popup(&mut self, id: PopupId) {
        self.popups.redraw(id);
    }

    /// Closes popup `id` (no-op if it is already gone).
    pub fn close_popup(&mut self, id: PopupId) {
        self.popups.close(id);
    }

    /// Popups only: asks the compositor for `size` (logical px) at the
    /// placement this popup was opened with. Applied right after the
    /// current shell call returns; the new size comes with a later frame's
    /// `size`, and until then the popup keeps the old one. A no-op on a
    /// layer surface, and on a shell older than `xdg_wm_base` version 3.
    pub fn resize_popup(&mut self, size: (f32, f32)) {
        if self.surface.is_popup() {
            self.popups.resize(self.surface.id, size);
        }
    }

    /// Stops the loop once the current shell call returns; `run` returns
    /// after the shutdown. For an input that ends the shell (a menu's quit
    /// row), where no `RuntimeCtl` is at hand.
    pub fn stop(&mut self) {
        self.signal.stop();
    }
}

/// What the runtime does for the product outside a surface: surfaces come
/// and go, the loop stops.
pub struct RuntimeCtl<'a> {
    ops: &'a mut dyn RuntimeOps,
}

impl RuntimeCtl<'_> {
    /// Creates a layer surface on `spec.output`; its first frame follows
    /// the compositor's configure. Fails with `RuntimeError::MissingGlobal`
    /// when the compositor has no `zwlr_layer_shell_v1`.
    pub fn create_layer_surface(&mut self, spec: LayerSpec) -> Result<SurfaceId, RuntimeError> {
        self.ops.create_layer_surface(spec)
    }

    /// Creates an `xdg_toplevel`. Fails with `RuntimeError::NoWmBase` when
    /// the compositor has no `xdg_wm_base`. Its first frame follows the
    /// compositor's configure; it is on no output until it enters one.
    pub fn create_window(&mut self, spec: WindowSpec) -> Result<SurfaceId, RuntimeError> {
        self.ops.create_window(spec)
    }

    /// Destroys a layer surface or a window and its popups, deepest popup
    /// first (no `PopupClosed` follows).
    pub fn destroy_surface(&mut self, id: SurfaceId) {
        self.ops.destroy_surface(id);
    }

    /// The control of a live surface (layer, window or popup).
    pub fn surface(&mut self, id: SurfaceId) -> Option<SurfaceCtl<'_>> {
        self.ops.surface_ctl(id)
    }

    /// The surface of a live popup, so a shell can reach a popup it opened
    /// in an earlier call (to ask for its redraw when what it shows
    /// changed); `None` for a popup that is gone or not yet applied.
    pub fn popup_surface(&self, id: PopupId) -> Option<SurfaceId> {
        self.ops.popup_surface(id)
    }

    /// Ids of the live layer surfaces and windows, in creation order (one
    /// list for both; popups are not in it).
    pub fn surfaces(&self) -> Vec<SurfaceId> {
        self.ops.surfaces()
    }

    /// The model the compositor announced for the output (`wl_output`), when
    /// it announced one; `None` for an output that is gone. It may be empty
    /// or `Unknown`: the caller decides what that is worth.
    pub fn output_model(&self, id: OutputId) -> Option<String> {
        self.ops.output_model(id)
    }

    /// Stops the loop; `run` returns after the shutdown.
    pub fn stop(&mut self) {
        self.ops.stop();
    }
}

/// The runtime behind a `RuntimeCtl`, without the shell type.
trait RuntimeOps {
    fn create_layer_surface(&mut self, spec: LayerSpec) -> Result<SurfaceId, RuntimeError>;
    fn create_window(&mut self, spec: WindowSpec) -> Result<SurfaceId, RuntimeError>;
    fn destroy_surface(&mut self, id: SurfaceId);
    fn surface_ctl(&mut self, id: SurfaceId) -> Option<SurfaceCtl<'_>>;
    fn popup_surface(&self, id: PopupId) -> Option<SurfaceId>;
    fn surfaces(&self) -> Vec<SurfaceId>;
    fn output_model(&self, id: OutputId) -> Option<String>;
    fn stop(&mut self);
}

/// What `run` reports at exit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RunReport {
    /// Frames drawn over the run, every surface counted.
    pub frames: u64,
    /// The metrics summary when `Config.metrics` was set.
    pub metrics: Option<String>,
}

/// What stops the runtime from starting or serving a request.
#[derive(Debug, thiserror::Error)]
pub enum RuntimeError {
    #[error("cannot {what}")]
    Loop {
        what: &'static str,
        #[source]
        source: calloop::Error,
    },
    #[error("cannot connect to the Wayland display")]
    Connect(#[source] ConnectError),
    #[error("cannot read the Wayland registry")]
    Registry(#[source] GlobalError),
    #[error("the compositor lacks the required global {interface}")]
    MissingGlobal {
        interface: &'static str,
        #[source]
        source: BindError,
    },
    #[error("the Wayland round trip failed")]
    Dispatch(#[source] DispatchError),
    #[error(transparent)]
    Egl(#[from] EglError),
    #[error("output {0:?} is unknown")]
    UnknownOutput(OutputId),
    #[error("cannot create a wl_region")]
    Region(#[source] SctkGlobalError),
    #[error("the compositor has no xdg_wm_base: popups and windows are unavailable")]
    NoWmBase,
    #[error("popup parent {0:?} is not a live surface")]
    NoParent(SurfaceId),
    #[error("cannot create the popup")]
    Popup(#[source] SctkGlobalError),
}

/// The bound `xdg_wm_base`, which popups and windows need; without it a
/// typed refusal.
pub(crate) fn require_wm_base<T>(wm_base: Option<&T>) -> Result<&T, RuntimeError> {
    wm_base.ok_or(RuntimeError::NoWmBase)
}

/// The refusal of a layer surface on a compositor without
/// `zwlr_layer_shell_v1`, with the bind error of the start as its source
/// (`BindError` cannot be cloned, so it is rebuilt).
fn missing_layer_shell(source: &BindError) -> RuntimeError {
    RuntimeError::MissingGlobal {
        interface: "zwlr_layer_shell_v1",
        source: match source {
            BindError::UnsupportedVersion => BindError::UnsupportedVersion,
            BindError::NotPresent => BindError::NotPresent,
        },
    }
}

fn insert_error<T>(what: &'static str) -> impl FnOnce(calloop::InsertError<T>) -> RuntimeError {
    move |err| RuntimeError::Loop {
        what,
        source: err.error,
    }
}

/// The runtime with its shell: the loop's state type.
pub struct Runtime<S: Shell> {
    pub(crate) core: Core<S>,
    pub(crate) shell: S,
}

/// Everything of the runtime but the shell, so a shell call can borrow the
/// shell and the core disjointly.
pub(crate) struct Core<S: Shell> {
    pub(crate) config: Config,
    pub(crate) conn: Connection,
    pub(crate) qh: QueueHandle<Runtime<S>>,
    pub(crate) handle: LoopHandle<'static, Runtime<S>>,
    pub(crate) signal: LoopSignal,
    pub(crate) registry_state: RegistryState,
    pub(crate) output_state: OutputState,
    pub(crate) seat_state: SeatState,
    pub(crate) compositor: CompositorState,
    /// Optional: an application opens windows only. The bind error of the
    /// start is what the first `create_layer_surface` then answers with.
    layer_shell: Result<LayerShell, BindError>,
    pub(crate) wm_base: Option<WmBase>,
    /// Optional `zxdg_exporter_v2`: the handle a dialog takes as its parent.
    pub(crate) exporter: Option<crate::foreign::Exporter>,
    /// Optional `zxdg_importer_v2`: parents a window to another app's.
    importer: Option<crate::foreign::Importer>,
    pub(crate) viewporter: WpViewporter,
    pub(crate) fractional_scale: WpFractionalScaleManagerV1,
    pub(crate) blur: Blur,
    /// Plates: the subcompositor and the empty buffer.
    pub(crate) glass: GlassEnv,
    pub(crate) egl: Egl,
    cursor_shape: Option<CursorShapeManager>,
    pub(crate) text_input: TextInput,
    pub(crate) clipboard: Clipboard,
    /// The drag source, on the clipboard's data device.
    pub(crate) drag: crate::dnd::Drag,
    /// The drop target, on the same device.
    pub(crate) drop_target: crate::drop_target::DropTarget,
    /// Optional `xdg_activation_v1`.
    pub(crate) activation: Activation,
    /// Text-input, paste and activation requests of the running shell call.
    pub(crate) seat_requests: SeatRequests,
    shape_device: Option<WpCursorShapeDeviceV1>,
    pending_cursor: Option<CursorShape>,
    current_cursor: Option<CursorShape>,
    /// The layer surfaces and the windows, in creation order.
    pub(crate) surfaces: Vec<Surface>,
    pub(crate) popups: Vec<PopupEntry>,
    pub(crate) popup_queue: PopupQueue,
    /// The token of the last `xdg_popup.reposition` sent; each one is new.
    pub(crate) reposition_tokens: u32,
    /// Input events produced while a shell call was running (popup
    /// closures), delivered by the next flush.
    pub(crate) pending_events: Vec<(SurfaceId, InputEvent)>,
    pub(crate) seat: Option<wl_seat::WlSeat>,
    pub(crate) keyboard: Option<wl_keyboard::WlKeyboard>,
    pub(crate) pointer: Option<wl_pointer::WlPointer>,
    /// The modifiers of the last `update_modifiers`.
    pub(crate) modifiers: Modifiers,
    /// The last pointer and key press serials: the popup grab serial is
    /// the newer of the two.
    pub(crate) grab_serial: GrabSerial,
    /// Layer surface, window or popup surface.
    pub(crate) keyboard_focus: KeyboardFocus,
    pub(crate) next_surface_id: u32,
    frames_drawn: u64,
    pub(crate) metrics: Option<Metrics>,
}

/// Builds the runtime, delivers the outputs, lets `setup` start the
/// product's workers with a [`Sender`] and register extra calloop sources,
/// then runs until a signal, `exit_after` or `RuntimeCtl::stop`.
pub fn run<S: Shell>(
    cfg: Config,
    shell: S,
    setup: impl FnOnce(Sender<S::Message>, &LoopHandle<'static, Runtime<S>>),
) -> Result<RunReport, RuntimeError> {
    let mut event_loop: EventLoop<'static, Runtime<S>> =
        EventLoop::try_new().map_err(|source| RuntimeError::Loop {
            what: "create the event loop",
            source,
        })?;
    let handle = event_loop.handle();

    let conn = Connection::connect_to_env().map_err(RuntimeError::Connect)?;
    let (globals, mut queue) =
        registry_queue_init::<Runtime<S>>(&conn).map_err(RuntimeError::Registry)?;
    let qh = queue.handle();
    let core = Core::new(
        cfg,
        conn.clone(),
        &globals,
        &qh,
        handle.clone(),
        event_loop.get_signal(),
    )?;
    let mut rt = Runtime { core, shell };

    let (sender, receiver) = channel::channel::<S::Message>();
    handle
        .insert_source(receiver, |event, _, rt| {
            if let ChannelEvent::Msg(msg) = event {
                rt.message(msg);
            }
        })
        .map_err(insert_error("insert the message channel"))?;

    // Two round trips: the first binds the outputs, the second delivers
    // their names and geometry; `Shell::output(Added)` fires for each.
    queue.roundtrip(&mut rt).map_err(RuntimeError::Dispatch)?;
    queue.roundtrip(&mut rt).map_err(RuntimeError::Dispatch)?;

    WaylandSource::new(conn, queue)
        .insert(handle.clone())
        .map_err(insert_error("insert the Wayland source"))?;

    exit_signals::insert(&handle, |rt: &mut Runtime<S>, signal| {
        tracing::info!(signal, "signal received, exiting");
        rt.core.signal.stop();
    })?;

    if let Some(after) = rt.core.config.exit_after {
        handle
            .insert_source(Timer::from_duration(after), |_, _, rt| {
                tracing::info!("--exit-after elapsed, exiting");
                rt.core.signal.stop();
                TimeoutAction::Drop
            })
            .map_err(insert_error("insert the exit timer"))?;
    }

    if rt.core.metrics.is_some() {
        handle
            .insert_source(Timer::from_duration(metrics::RSS_EVERY), |_, _, rt| {
                if let Some(metrics) = &mut rt.core.metrics {
                    metrics.sample_rss();
                }
                TimeoutAction::ToDuration(metrics::RSS_EVERY)
            })
            .map_err(insert_error("insert the RSS timer"))?;
    }

    setup(Sender::new(sender), &handle);

    event_loop
        .run(None, &mut rt, |_| {})
        .map_err(|source| RuntimeError::Loop {
            what: "run the event loop",
            source,
        })?;
    Ok(rt.shutdown())
}

impl<S: Shell> Core<S> {
    fn new(
        config: Config,
        conn: Connection,
        globals: &GlobalList,
        qh: &QueueHandle<Runtime<S>>,
        handle: LoopHandle<'static, Runtime<S>>,
        signal: LoopSignal,
    ) -> Result<Self, RuntimeError> {
        let missing = |interface: &'static str| {
            move |source: BindError| RuntimeError::MissingGlobal { interface, source }
        };
        let compositor = CompositorState::bind(globals, qh).map_err(missing("wl_compositor"))?;
        let layer_shell = LayerShell::bind(globals, qh).inspect_err(
            |err| tracing::info!(%err, "no zwlr_layer_shell_v1: layer surfaces are unavailable"),
        );
        // Both are required: buffers are sized at the real (fractional) DPR
        // and scaled back by the viewport; there is no integer-scale path.
        let viewporter = globals
            .bind::<WpViewporter, _, _>(qh, 1..=1, NoEvents)
            .map_err(missing("wp_viewporter"))?;
        let fractional_scale = globals
            .bind::<WpFractionalScaleManagerV1, _, _>(qh, 1..=1, NoEvents)
            .map_err(missing("wp_fractional_scale_manager_v1"))?;
        let blur = Blur::bind(globals, qh);
        let glass = GlassEnv::bind(globals, qh, &compositor, &viewporter, blur.available());
        let wm_base = WmBase::bind(globals, qh)
            .inspect_err(|err| tracing::warn!(%err, "no xdg_wm_base: popups and windows disabled"))
            .ok();
        let exporter = crate::foreign::Exporter::bind(globals, qh);
        let importer = crate::foreign::Importer::bind(globals, qh);
        let cursor_shape = CursorShapeManager::bind(globals, qh)
            .inspect_err(|err| tracing::info!(%err, "no wp_cursor_shape_v1: set_cursor is a no-op"))
            .ok();
        let text_input = TextInput::bind(globals, qh);
        let (paste_tx, paste_rx) = channel::channel();
        handle
            .insert_source(paste_rx, |event, _, rt: &mut Runtime<S>| {
                if let ChannelEvent::Msg(done) = event {
                    rt.paste_done(done);
                }
            })
            .map_err(insert_error("insert the paste channel"))?;
        let clipboard = Clipboard::bind(globals, qh, paste_tx);
        let seat_requests = SeatRequests::new(clipboard.can_offer());
        let drag = crate::dnd::Drag::bind(globals, qh);
        let (drop_tx, drop_rx) = channel::channel();
        handle
            .insert_source(drop_rx, |event, _, rt: &mut Runtime<S>| {
                if let ChannelEvent::Msg(done) = event {
                    rt.drop_done(done);
                }
            })
            .map_err(insert_error("insert the drop channel"))?;
        let drop_target = crate::drop_target::DropTarget::new(drop_tx);
        let activation = Activation::bind(globals, qh);
        let egl = Egl::new(&conn)?;
        let metrics = config.metrics.then(Metrics::default);
        Ok(Self {
            config,
            conn,
            qh: qh.clone(),
            handle,
            signal,
            registry_state: RegistryState::new(globals),
            output_state: OutputState::new(globals, qh),
            seat_state: SeatState::new(globals, qh),
            compositor,
            layer_shell,
            wm_base,
            exporter,
            importer,
            viewporter,
            fractional_scale,
            blur,
            glass,
            egl,
            cursor_shape,
            text_input,
            clipboard,
            drag,
            drop_target,
            activation,
            seat_requests,
            shape_device: None,
            pending_cursor: None,
            current_cursor: None,
            surfaces: Vec::new(),
            popups: Vec::new(),
            popup_queue: PopupQueue::default(),
            reposition_tokens: 0,
            pending_events: Vec::new(),
            seat: None,
            keyboard: None,
            pointer: None,
            modifiers: Modifiers::default(),
            grab_serial: GrabSerial::default(),
            keyboard_focus: KeyboardFocus::default(),
            next_surface_id: 1,
            frames_drawn: 0,
            metrics,
        })
    }

    pub(crate) fn surface_index(&self, id: SurfaceId) -> Option<usize> {
        self.surfaces.iter().position(|s| s.id == id)
    }

    pub(crate) fn surface_index_by_wl(&self, wl_surface: &wl_surface::WlSurface) -> Option<usize> {
        self.surfaces
            .iter()
            .position(|s| s.wl_surface() == wl_surface)
    }

    pub(crate) fn target_by_wl(&self, wl_surface: &wl_surface::WlSurface) -> Option<Target> {
        self.surface_index_by_wl(wl_surface)
            .map(Target::Layer)
            .or_else(|| self.popup_index_by_wl(wl_surface).map(Target::Popup))
    }

    pub(crate) fn surface_at(&mut self, target: Target) -> &mut Surface {
        match target {
            Target::Layer(idx) => &mut self.surfaces[idx],
            Target::Popup(idx) => &mut self.popups[idx].surface,
        }
    }

    /// The target of a surface id: layer or window, or popup.
    pub(crate) fn target_of(&self, id: SurfaceId) -> Option<Target> {
        self.surface_index(id).map(Target::Layer).or_else(|| {
            self.popups
                .iter()
                .position(|p| p.surface.id == id)
                .map(Target::Popup)
        })
    }

    /// A layer surface, a window or a popup surface by id.
    pub(crate) fn surface_mut(&mut self, id: SurfaceId) -> Option<&mut Surface> {
        self.surfaces
            .iter_mut()
            .chain(self.popups.iter_mut().map(|p| &mut p.surface))
            .find(|s| s.id == id)
    }

    pub(crate) fn next_surface_id(&mut self) -> SurfaceId {
        let id = SurfaceId(self.next_surface_id);
        self.next_surface_id += 1;
        id
    }

    pub(crate) fn protocols(&self) -> Protocols<'_> {
        Protocols {
            compositor: &self.compositor,
            viewporter: &self.viewporter,
            fractional_scale: &self.fractional_scale,
            importer: self.importer.as_ref(),
        }
    }

    /// The product's view of an output, from sctk's info.
    pub(crate) fn output_info(&self, output: &wl_output::WlOutput) -> Option<OutputInfo> {
        OutputInfo::read(&self.output_state, output)
    }

    fn wl_output(&self, id: OutputId) -> Option<wl_output::WlOutput> {
        self.output_state
            .outputs()
            .find(|o| self.output_state.info(o).is_some_and(|i| i.id == id.0))
    }

    /// Refresh period of the output's current mode.
    fn refresh_period(&self, output: &wl_output::WlOutput) -> Option<Duration> {
        let info = self.output_state.info(output)?;
        let mode = info.modes.iter().find(|m| m.current)?;
        metrics::period_from_mhz(mode.refresh_rate)
    }

    /// The pure table of what lives on which output.
    pub(crate) fn targets(&self) -> Targets {
        let mut targets = Targets::default();
        for surface in &self.surfaces {
            match surface.output() {
                Some(output) if !surface.is_window() => targets.layer(surface.id, output.id),
                // A window, or a layer surface the compositor placed.
                _ => targets.window(surface.id),
            }
        }
        for popup in &self.popups {
            targets.popup(popup.id, popup.surface.id, popup.parent);
            if !popup.grabs {
                targets.passive(popup.id);
            }
            if popup.owner.is_panel() {
                targets.panel(popup.id);
            }
        }
        targets
    }

    /// Executes a removal plan of [`Targets`]: each popup closes because its
    /// parent goes (no `PopupClosed` follows), each surface is destroyed.
    pub(crate) fn destroy_steps(&mut self, steps: Vec<Destroy>) {
        for step in steps {
            match step {
                Destroy::Popup(popup) => {
                    if let Some(idx) = self.popups.iter().position(|p| p.id == popup) {
                        self.close_popup_at(idx, CloseReason::ParentGone);
                    }
                }
                Destroy::Surface(surface) => self.destroy_layer_surface(surface),
            }
        }
    }

    /// Removes a layer surface or a window and its loop timer; popups were
    /// closed first.
    pub(crate) fn destroy_layer_surface(&mut self, id: SurfaceId) {
        let Some(idx) = self.surface_index(id) else {
            return;
        };
        self.keyboard_focus.forget(id);
        let surface = self.surfaces.remove(idx);
        self.destroy_surface_object(surface);
    }

    /// Destroys a surface (layer, window or popup) after removing its redraw
    /// timer.
    pub(crate) fn destroy_surface_object(&mut self, mut surface: Surface) {
        self.text_input.forget(surface.id);
        self.drag.origin_gone(surface.id);
        self.drop_target.surface_gone(surface.id);
        if let Some(token) = surface.redraw_timer_mut().take_token() {
            self.handle.remove(token);
        }
        surface.destroy(&self.egl);
    }

    /// Registers the loop timer of every surface whose redraw deadline
    /// moved, replacing the stale one.
    fn arm_timers(&mut self) {
        let Core {
            surfaces,
            popups,
            handle,
            ..
        } = self;
        let all = surfaces
            .iter_mut()
            .chain(popups.iter_mut().map(|p| &mut p.surface));
        for surface in all {
            let id = surface.id;
            let timer = surface.redraw_timer_mut();
            if let Some(stale) = timer.take_stale_token() {
                handle.remove(stale);
            }
            let Some(deadline) = timer.take_rearm() else {
                continue;
            };
            let inserted = handle.insert_source(
                Timer::from_deadline(deadline),
                move |_, _, rt: &mut Runtime<S>| {
                    // A forced deadline draws a layer surface or a window
                    // now, even with its frame callback outstanding; popups
                    // and the rest wait for their callback as always.
                    let layer = rt.core.surface_index(id);
                    let mut draw_now = false;
                    if let Some(surface) = rt.core.surface_mut(id) {
                        let forced = surface.redraw_timer_mut().fire(Instant::now());
                        if forced && layer.is_some() {
                            draw_now = surface.force_redraw();
                        } else {
                            surface.request_redraw();
                        }
                    }
                    if let (true, Some(idx)) = (draw_now, layer) {
                        rt.draw(Target::Layer(idx));
                    }
                    rt.flush();
                    TimeoutAction::Drop
                },
            );
            match inserted {
                Ok(token) => {
                    if let Some(stale) = timer.replace_token(token) {
                        handle.remove(stale);
                    }
                }
                Err(err) => tracing::error!(%err, surface = id.0, "cannot insert the redraw timer"),
            }
        }
    }

    /// Sends the bare frame-request commits `request_redraw` made due.
    fn flush_commits(&mut self) {
        let Core {
            surfaces,
            popups,
            qh,
            ..
        } = self;
        for surface in surfaces
            .iter_mut()
            .chain(popups.iter_mut().map(|p| &mut p.surface))
        {
            surface.flush_commit(qh);
        }
    }

    /// Applies the text-input, paste, activation and clipboard requests the
    /// shell calls recorded; turning text input off may clear a composition
    /// (queued as events).
    /// The serial of the newest key or button press, while one of our
    /// surfaces holds the keyboard; `None` otherwise. A compositor refuses a
    /// selection from a client without the keyboard, and niri ignores an
    /// activation whose serial is older than the focus it lost, so neither
    /// is sent with a serial that cannot work.
    pub(crate) fn focused_serial(&self) -> Option<u32> {
        self.keyboard_focus.surface()?;
        self.grab_serial.current()
    }

    fn apply_seat_requests(&mut self) {
        for (id, request) in self.seat_requests.take() {
            match request {
                SeatRequest::Paste => self.clipboard.request(id, &self.conn),
                SeatRequest::Activate => self.request_activation(id),
                SeatRequest::LaunchToken { id: launch, app_id } => {
                    self.request_launch_token(id, launch, &app_id)
                }
                SeatRequest::Clipboard(text) => {
                    let serial = self.focused_serial();
                    self.clipboard.offer(text.0, serial, &self.qh);
                }
                SeatRequest::StartDrag(request) => self.start_drag(id, request),
                SeatRequest::ClipboardTyped(data) => {
                    let serial = self.focused_serial();
                    self.clipboard.offer_data(data, serial, &self.qh);
                }
                SeatRequest::PasteTyped(prefer) => {
                    let prefer: Vec<&str> = prefer.iter().map(String::as_str).collect();
                    self.clipboard.read_typed(id, &prefer, &self.conn);
                }
                SeatRequest::AcceptMoves(on) => self.drop_target.accept_moves(id, on),
                other => self.text_input.request(id, other),
            }
        }
        let events = self.text_input.sync();
        self.pending_events.extend(events);
    }

    /// Sends the cursor shape a shell asked for, through the shape device
    /// of the pointer, with its latest enter serial.
    fn apply_cursor(&mut self) {
        let Some(shape) = self.pending_cursor.take() else {
            return;
        };
        if self.current_cursor == Some(shape) {
            return;
        }
        let (Some(device), Some(pointer)) = (&self.shape_device, &self.pointer) else {
            return;
        };
        let serial = pointer
            .data::<PointerData<()>>()
            .and_then(PointerData::latest_enter_serial);
        let Some(serial) = serial else {
            return;
        };
        device.set_shape(serial, wp_shape(shape));
        self.current_cursor = Some(shape);
    }

    /// The pointer entered a surface: the compositor forgot our cursor.
    pub(crate) fn pointer_entered(&mut self) {
        self.current_cursor = None;
    }

    pub(crate) fn pointer_added(&mut self, pointer: wl_pointer::WlPointer) {
        if let Some(manager) = &self.cursor_shape {
            self.shape_device = Some(manager.get_shape_device(&pointer, &self.qh));
        }
        self.pointer = Some(pointer);
    }

    pub(crate) fn pointer_removed(&mut self) {
        if let Some(device) = self.shape_device.take() {
            device.destroy();
        }
        if let Some(pointer) = self.pointer.take() {
            pointer.release();
        }
        self.current_cursor = None;
    }
}

/// The `zwlr_layer_shell_v1` layer a [`Layer`] is created in.
fn wlr_layer_of(layer: Layer) -> wlr_layer::Layer {
    match layer {
        Layer::Background => wlr_layer::Layer::Background,
        Layer::Top => wlr_layer::Layer::Top,
        Layer::Overlay => wlr_layer::Layer::Overlay,
    }
}

fn wp_shape(shape: CursorShape) -> wp_cursor_shape_device_v1::Shape {
    match shape {
        CursorShape::Default => wp_cursor_shape_device_v1::Shape::Default,
        CursorShape::Pointer => wp_cursor_shape_device_v1::Shape::Pointer,
        CursorShape::Text => wp_cursor_shape_device_v1::Shape::Text,
        CursorShape::Grab => wp_cursor_shape_device_v1::Shape::Grab,
        CursorShape::Grabbing => wp_cursor_shape_device_v1::Shape::Grabbing,
        CursorShape::Crosshair => wp_cursor_shape_device_v1::Shape::Crosshair,
        CursorShape::Move => wp_cursor_shape_device_v1::Shape::Move,
        CursorShape::EwResize => wp_cursor_shape_device_v1::Shape::EwResize,
        CursorShape::NsResize => wp_cursor_shape_device_v1::Shape::NsResize,
        CursorShape::NotAllowed => wp_cursor_shape_device_v1::Shape::NotAllowed,
    }
}

impl<S: Shell> RuntimeOps for Core<S> {
    fn create_layer_surface(&mut self, spec: LayerSpec) -> Result<SurfaceId, RuntimeError> {
        let output = match spec.output {
            Some(id) => {
                let output = self.wl_output(id).ok_or(RuntimeError::UnknownOutput(id))?;
                let info = self
                    .output_info(&output)
                    .ok_or(RuntimeError::UnknownOutput(id))?;
                Some((id, output, info))
            }
            None => None,
        };
        let layer_shell = self.layer_shell.as_ref().map_err(missing_layer_shell)?;
        let wl_surface = self.compositor.create_surface(&self.qh);
        let layer = layer_shell.create_layer_surface(
            &self.qh,
            wl_surface,
            wlr_layer_of(spec.layer),
            Some(spec.namespace),
            output.as_ref().map(|(_, output, _)| output),
        );
        let (anchor, size) = spec.anchor.request(spec.size);
        layer.set_anchor(anchor);
        layer.set_size(size.0, size.1);
        layer.set_exclusive_zone(spec.exclusive_zone);
        layer.set_margin(0, 0, 0, 0);

        let blur = self.blur.surface(layer.wl_surface(), &self.qh);
        let id = self.next_surface_id();
        let output_ref = output.as_ref().map(|(id, _, info)| OutputRef {
            id: *id,
            name: Rc::from(info.name.as_str()),
        });
        let mut surface = Surface::new(
            id,
            Role::Layer(layer),
            size,
            output_ref,
            self.protocols(),
            blur,
            &self.qh,
        )
        .map_err(RuntimeError::Region)?
        .anchored(spec.anchor);
        surface.set_keyboard_interactivity(spec.keyboard);
        let name = output
            .as_ref()
            .map_or("", |(_, _, info)| info.name.as_str());
        let period = output
            .as_ref()
            .and_then(|(_, output, _)| self.refresh_period(output));
        if let Some(metrics) = &mut self.metrics {
            metrics.register(id, name.to_owned(), period);
        }
        // Initial commit without a buffer: the compositor answers with the
        // first configure.
        surface.wl_surface().commit();
        tracing::info!(
            surface = id.0,
            output = %name,
            namespace = spec.namespace,
            layer = ?spec.layer,
            size = ?spec.size,
            "layer surface created"
        );
        self.surfaces.push(surface);
        Ok(id)
    }

    fn create_window(&mut self, spec: WindowSpec) -> Result<SurfaceId, RuntimeError> {
        self.create_window_surface(spec)
    }

    fn destroy_surface(&mut self, id: SurfaceId) {
        self.destroy_steps(self.targets().remove_surface(id));
    }

    fn surface_ctl(&mut self, id: SurfaceId) -> Option<SurfaceCtl<'_>> {
        let Core {
            surfaces,
            popups,
            popup_queue,
            pending_cursor,
            seat_requests,
            signal,
            ..
        } = self;
        let surface = surfaces
            .iter_mut()
            .chain(popups.iter_mut().map(|p| &mut p.surface))
            .find(|s| s.id == id)?;
        Some(SurfaceCtl {
            surface,
            popups: popup_queue,
            cursor: pending_cursor,
            seat: seat_requests,
            signal,
        })
    }

    fn popup_surface(&self, id: PopupId) -> Option<SurfaceId> {
        self.popups
            .iter()
            .find(|p| p.id == id)
            .map(|p| p.surface.id)
    }

    fn output_model(&self, id: OutputId) -> Option<String> {
        let output = self.wl_output(id)?;
        self.output_state.info(&output).map(|info| info.model)
    }

    fn surfaces(&self) -> Vec<SurfaceId> {
        self.surfaces.iter().map(|s| s.id).collect()
    }

    fn stop(&mut self) {
        self.signal.stop();
    }
}

/// Who draws a target's frame.
enum Sink<'a> {
    Shell(&'a mut dyn FnMut(&mut FrameCx<'_>)),
    Popup(&'a mut dyn PopupShell),
}

/// A surface the runtime draws, by index: a layer surface or a window
/// (both live in `Core::surfaces` and are drawn by the shell), or a popup.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Target {
    /// An index into `Core::surfaces`: a layer surface or a window.
    Layer(usize),
    Popup(usize),
}

impl<S: Shell> Runtime<S> {
    /// Runs one frame of the target's shell and swaps (= commits), with the
    /// regions set since the last frame.
    pub(crate) fn draw(&mut self, target: Target) {
        let Runtime { core, shell } = self;
        let Core {
            surfaces,
            popups,
            egl,
            blur,
            glass,
            compositor,
            qh,
            frames_drawn,
            popup_queue,
            pending_cursor,
            seat_requests,
            metrics,
            config,
            signal,
            ..
        } = core;
        let signal: &LoopSignal = signal;
        let panel = match target {
            Target::Popup(idx) => Some(popups[idx].panel()),
            Target::Layer(_) => None,
        };
        let mut shell_frame = |cx: &mut FrameCx<'_>| match panel {
            Some(panel) => shell.panel_frame(panel, cx),
            None => shell.frame(cx),
        };
        let (surface, sink) = match target {
            Target::Layer(idx) => (&mut surfaces[idx], Sink::Shell(&mut shell_frame)),
            Target::Popup(idx) => {
                let PopupEntry { surface, owner, .. } = &mut popups[idx];
                let sink = match owner {
                    PopupOwner::Shell(own) => Sink::Popup(own.as_mut()),
                    PopupOwner::Parent => Sink::Shell(&mut shell_frame),
                };
                (surface, sink)
            }
        };
        let Some(window) = surface.egl_window() else {
            return;
        };
        let geometry = surface.geometry();
        if let Err(err) = egl.make_current(window, geometry.buffer()) {
            tracing::error!(%err, "cannot make the EGL context current");
            return;
        }

        surface.pacing_mut().begin_frame();
        let started = Instant::now();
        let output = surface.output().map(|output| Rc::clone(&output.name));
        {
            let proc_address = |name: &str| egl.proc_address(name);
            let mut cx = FrameCx {
                surface: surface.id,
                output: output.as_deref().unwrap_or(""),
                size: (geometry.logical.0 as f32, geometry.logical.1 as f32),
                scale: geometry.scale,
                now: Instant::now(),
                proc_address: &proc_address,
                gl: egl.handle(),
                buffer: geometry.buffer(),
                blur_available: blur.available(),
                glass_available: glass.available() && !config.no_blur,
                signal,
                ctl: SurfaceCtl {
                    surface,
                    popups: popup_queue,
                    cursor: pending_cursor,
                    seat: seat_requests,
                    signal,
                },
            };
            match sink {
                Sink::Shell(frame) => frame(&mut cx),
                Sink::Popup(shell) => shell.frame(&mut cx),
            }
        }

        // Regions travel with this frame's commit, never with a bare one.
        surface.apply_pending_regions(compositor, config.no_blur);
        // The children's requests come after the regions and before the
        // swap: synchronized, they apply with this frame's commit.
        surface.apply_glass(glass, blur, compositor, config.no_blur, qh);
        let next_callback = surface.pacing_mut().end_frame();
        if next_callback {
            surface.request_frame_callback(qh);
        }
        match surface.egl_window() {
            Some(window) => {
                if let Err(err) = egl.swap_buffers(window) {
                    tracing::error!(%err, "eglSwapBuffers failed");
                }
            }
            None => tracing::error!(
                surface = surface.id.0,
                "EGL window vanished during the frame"
            ),
        }
        // A frame that asks for another redraw is part of an animation.
        if let Some(metrics) = metrics {
            metrics.on_frame(surface.id, started, started.elapsed(), next_callback);
        }
        *frames_drawn += 1;
        tracing::debug!(
            frame = *frames_drawn,
            surface = surface.id.0,
            next_callback,
            "frame drawn"
        );
        if let Target::Popup(idx) = target {
            self.core.popups[idx].frames += 1;
        }
        self.flush();
    }

    /// Routes an input event to the shell (a layer surface or a window) or
    /// the popup shell that owns surface `id`; events for a surface that is gone are dropped.
    fn deliver(&mut self, id: SurfaceId, ev: InputEvent) {
        match self.core.target_of(id) {
            Some(Target::Layer(idx)) => {
                let Runtime { core, shell } = self;
                let mut ctl = SurfaceCtl {
                    surface: &mut core.surfaces[idx],
                    popups: &mut core.popup_queue,
                    cursor: &mut core.pending_cursor,
                    seat: &mut core.seat_requests,
                    signal: &core.signal,
                };
                shell.input(ev, &mut ctl);
            }
            Some(Target::Popup(idx)) => self.deliver_to_popup(idx, ev),
            None => tracing::debug!(surface = id.0, ?ev, "input for a surface that is gone"),
        }
    }

    fn deliver_to_popup(&mut self, idx: usize, ev: InputEvent) {
        let core = &mut self.core;
        let panel = core.popups[idx].panel();
        let PopupEntry { surface, owner, .. } = &mut core.popups[idx];
        let PopupOwner::Shell(shell) = owner else {
            return self.deliver(panel.parent, ev.moved(panel.origin));
        };
        let mut ctl = SurfaceCtl {
            surface,
            popups: &mut core.popup_queue,
            cursor: &mut core.pending_cursor,
            seat: &mut core.seat_requests,
            signal: &core.signal,
        };
        if shell.input(ev, &mut ctl) == PopupAction::Close {
            core.close_popup_at(idx, CloseReason::Shell);
        }
    }

    /// Delivers an input event to the shell of surface `id` and applies
    /// what the call recorded.
    pub(crate) fn dispatch_input(&mut self, id: SurfaceId, ev: InputEvent) {
        self.deliver(id, ev);
        self.flush();
    }

    pub(crate) fn dispatch_popup_input(&mut self, idx: usize, ev: InputEvent) {
        self.deliver_to_popup(idx, ev);
        self.flush();
    }

    /// Delivers a worker's message.
    pub(crate) fn message(&mut self, msg: S::Message) {
        let Runtime { core, shell } = self;
        shell.message(msg, &mut RuntimeCtl { ops: core });
        self.flush();
    }

    pub(crate) fn output_event(&mut self, ev: OutputEvent) {
        let Runtime { core, shell } = self;
        shell.output(ev, &mut RuntimeCtl { ops: core });
        self.flush();
    }

    /// An output went away: its popups, then its layer surfaces, then the
    /// product is told. A window that was on it lives on, on the output it
    /// entered before or on none.
    pub(crate) fn output_destroyed(&mut self, id: OutputId) {
        let steps = self.core.targets().remove_output(id);
        self.core.destroy_steps(steps);
        for surface in &mut self.core.surfaces {
            surface.output_left(id);
        }
        self.output_event(OutputEvent::Removed(id));
    }

    /// Applies everything the shell calls recorded: popup requests, text
    /// input and paste requests, the input events they produced (until none
    /// remain), timers, the cursor and the bare frame-request commits.
    pub(crate) fn flush(&mut self) {
        loop {
            self.core.flush_popup_ops();
            self.core.apply_seat_requests();
            let events = std::mem::take(&mut self.core.pending_events);
            if events.is_empty() {
                break;
            }
            for (id, ev) in events {
                self.deliver(id, ev);
            }
        }
        self.core.arm_timers();
        self.core.apply_cursor();
        self.core.flush_commits();
    }

    fn shutdown(mut self) -> RunReport {
        // Popups before their parents: a parent must outlive its popups.
        // Then the layer surfaces and the windows, and `xdg_wm_base` after
        // every `xdg_surface` made on it.
        while !self.core.popups.is_empty() {
            let last = self.core.popups.len() - 1;
            self.core.close_popup_at(last, CloseReason::Exit);
        }
        while let Some(surface) = self.core.surfaces.pop() {
            self.core.destroy_surface_object(surface);
        }
        if let Some(wm_base) = self.core.wm_base.take() {
            wm_base.destroy();
        }
        self.core.pointer_removed();
        self.core.drag.shutdown();
        self.core.drop_target.shutdown();
        self.core.clipboard.shutdown();
        self.core.activation.destroy();
        self.core.text_input.destroy();
        self.core.fractional_scale.destroy();
        self.core.glass.shutdown();
        self.core.viewporter.destroy();
        self.core.egl.shutdown();
        if let Err(err) = self.core.conn.flush() {
            tracing::warn!(%err, "final flush failed");
        }
        tracing::info!(frames = self.core.frames_drawn, "clean exit");
        RunReport {
            frames: self.core.frames_drawn,
            metrics: self.core.metrics.as_mut().map(Metrics::summary),
        }
    }
}

/// What the runtime holds on which output, as a pure table: the destroy
/// order of an output's or a surface's removal is computed here and executed
/// by the runtime.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Targets {
    layers: Vec<(SurfaceId, OutputId)>,
    /// Windows belong to no output: none is removed with one.
    windows: Vec<SurfaceId>,
    popups: Vec<PopupRow>,
}

#[derive(Debug, PartialEq, Eq)]
struct PopupRow {
    id: PopupId,
    surface: SurfaceId,
    parent: SurfaceId,
    /// Opened without a grab ([`SurfaceCtl::open_passive_popup`]): it
    /// never takes the keys.
    passive: bool,
    /// Drawn by its parent's shell ([`SurfaceCtl::open_panel`]).
    panel: bool,
}

/// One step of a removal plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Destroy {
    Popup(PopupId),
    Surface(SurfaceId),
}

/// What a popup is parented on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Parent {
    /// A layer surface: `zwlr_layer_surface_v1.get_popup`.
    Layer,
    /// A live popup: the child's `xdg_popup` parent is that popup's
    /// `xdg_surface`, and its grab nests in the parent's.
    Popup(PopupId),
    /// A window: the `xdg_popup` parent is the window's `xdg_surface`.
    Window,
}

impl Targets {
    /// What a popup opened on `surface` is parented on; a surface that is
    /// not live (a closed or unknown popup) is refused.
    pub(crate) fn parent_of(&self, surface: SurfaceId) -> Result<Parent, RuntimeError> {
        if self.windows.contains(&surface) {
            return Ok(Parent::Window);
        }
        if self.layers.iter().any(|(s, _)| *s == surface) {
            return Ok(Parent::Layer);
        }
        self.popups
            .iter()
            .find(|row| row.surface == surface)
            .map(|row| Parent::Popup(row.id))
            .ok_or(RuntimeError::NoParent(surface))
    }

    /// The order popup `id` closes in: every descendant first, deepest
    /// first, each with `CloseReason::Parent`, then `id` itself with
    /// `reason`. Empty for an unknown popup.
    pub(crate) fn close_popup(
        &self,
        id: PopupId,
        reason: CloseReason,
    ) -> Vec<(PopupId, CloseReason)> {
        let Some(own) = self.popups.iter().find(|row| row.id == id) else {
            return Vec::new();
        };
        let mut chain = vec![(id, reason)];
        for descendant in self.descendants(own.surface) {
            chain.push((descendant, CloseReason::Parent));
        }
        chain.reverse();
        chain
    }

    /// The popup that gets the keys while `focus` has the keyboard: the
    /// newest popup of the chain rooted on `focus` (the one holding the
    /// grab), which is `focus` itself when it is a leaf popup; `None` when
    /// nothing is open on it.
    /// A passive popup (no grab) is never the target: the keys stay with
    /// its parent.
    pub(crate) fn key_target(&self, focus: SurfaceId) -> Option<PopupId> {
        let grabbing = |id: &PopupId| self.popups.iter().any(|row| row.id == *id && !row.passive);
        self.descendants(focus)
            .into_iter()
            .rfind(grabbing)
            .or_else(|| {
                self.popups
                    .iter()
                    .find(|row| row.surface == focus && !row.passive)
                    .map(|row| row.id)
            })
    }

    /// Every popup rooted on `surface`, in creation order (parents before
    /// children).
    fn descendants(&self, surface: SurfaceId) -> Vec<PopupId> {
        let mut rooted = vec![surface];
        let mut found = Vec::new();
        // A child is created after its parent, so one pass in creation
        // order finds every descendant.
        for row in &self.popups {
            if rooted.contains(&row.parent) {
                rooted.push(row.surface);
                found.push(row.id);
            }
        }
        found
    }

    pub(crate) fn layer(&mut self, surface: SurfaceId, output: OutputId) {
        self.layers.push((surface, output));
    }

    pub(crate) fn window(&mut self, surface: SurfaceId) {
        self.windows.push(surface);
    }

    /// A popup `id` drawn on `surface`, child of `parent` (a layer surface,
    /// a window or another popup's surface). Call in creation order.
    pub(crate) fn popup(&mut self, id: PopupId, surface: SurfaceId, parent: SurfaceId) {
        self.popups.push(PopupRow {
            id,
            surface,
            parent,
            passive: false,
            panel: false,
        });
    }

    /// Marks popup `id` as opened without a grab.
    pub(crate) fn passive(&mut self, id: PopupId) {
        if let Some(row) = self.popups.iter_mut().find(|row| row.id == id) {
            row.passive = true;
        }
    }

    /// Marks popup `id` as a panel.
    pub(crate) fn panel(&mut self, id: PopupId) {
        if let Some(row) = self.popups.iter_mut().find(|row| row.id == id) {
            row.panel = true;
        }
    }

    /// The popup of `parent` that closes for a new one: a menu or a label
    /// replaces the other, a panel (`panel`) replaces nothing and stays.
    pub(crate) fn replaced_by(&self, parent: SurfaceId, panel: bool) -> Option<PopupId> {
        self.popups
            .iter()
            .find(|row| !panel && !row.panel && row.parent == parent)
            .map(|row| row.id)
    }

    /// The destroy order of layer surface or window `surface`: every popup
    /// rooted on it, children before parents (the order
    /// [`Targets::close_popup`] gives), then the surface itself.
    pub(crate) fn remove_surface(&self, surface: SurfaceId) -> Vec<Destroy> {
        self.descendants(surface)
            .into_iter()
            .rev()
            .map(Destroy::Popup)
            .chain([Destroy::Surface(surface)])
            .collect()
    }

    /// The destroy order when `output` goes away: every popup rooted on one
    /// of its layer surfaces, children before parents, then those layer
    /// surfaces in creation order. Nothing of another output appears, and no
    /// window: a window outlives its output.
    pub(crate) fn remove_output(&self, output: OutputId) -> Vec<Destroy> {
        let layers: Vec<SurfaceId> = self
            .layers
            .iter()
            .filter(|(_, o)| *o == output)
            .map(|(s, _)| *s)
            .collect();
        let mut popups: Vec<PopupId> = layers
            .iter()
            .flat_map(|layer| self.descendants(*layer))
            .collect();
        popups.reverse();
        popups
            .into_iter()
            .map(Destroy::Popup)
            .chain(layers.into_iter().map(Destroy::Surface))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_cursor_shapes_are_unchanged() {
        use wp_cursor_shape_device_v1::Shape;
        assert_eq!(wp_shape(CursorShape::Default), Shape::Default);
        assert_eq!(wp_shape(CursorShape::Pointer), Shape::Pointer);
        assert_eq!(wp_shape(CursorShape::Text), Shape::Text);
    }

    /// Every shape is in the protocol's version 1 at the pinned
    /// `wayland-protocols`, so none needs a stand-in; without the global
    /// `set_cursor` sends nothing and the compositor's default stays.
    #[test]
    fn missing_shapes_fall_back_to_default() {
        use wp_cursor_shape_device_v1::Shape;
        let shapes = [
            (CursorShape::Grab, Shape::Grab),
            (CursorShape::Grabbing, Shape::Grabbing),
            (CursorShape::Crosshair, Shape::Crosshair),
            (CursorShape::Move, Shape::Move),
            (CursorShape::EwResize, Shape::EwResize),
            (CursorShape::NsResize, Shape::NsResize),
            (CursorShape::NotAllowed, Shape::NotAllowed),
        ];
        for (shape, wire) in shapes {
            assert_eq!(wp_shape(shape), wire, "{shape:?}");
        }
    }

    #[test]
    fn each_layer_maps_to_its_layer_shell_layer() {
        assert_eq!(
            wlr_layer_of(Layer::Background),
            wlr_layer::Layer::Background
        );
        assert_eq!(wlr_layer_of(Layer::Top), wlr_layer::Layer::Top);
        assert_eq!(wlr_layer_of(Layer::Overlay), wlr_layer::Layer::Overlay);
    }

    #[test]
    fn a_filling_surface_anchors_every_edge_and_asks_for_no_size() {
        assert_eq!(Anchoring::Top.request((760, 40)), (Anchor::TOP, (760, 40)));
        assert_eq!(
            Anchoring::Centred.request((560, 400)),
            (Anchor::empty(), (560, 400))
        );
        let (anchor, size) = Anchoring::Fill.request((560, 400));
        assert_eq!(
            anchor,
            Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT
        );
        assert_eq!(size, (0, 0), "the compositor sizes it to the output");
    }

    #[test]
    fn a_bottom_surface_anchors_the_bottom_edge_and_keeps_its_size() {
        assert_eq!(
            Anchoring::Bottom.request((396, 88)),
            (Anchor::BOTTOM, (396, 88))
        );
        assert_eq!(
            Anchoring::BottomRight.request((396, 88)),
            (Anchor::BOTTOM | Anchor::RIGHT, (396, 88))
        );
    }

    #[test]
    fn a_bottom_left_surface_anchors_the_bottom_and_left_edges_at_its_size() {
        assert_eq!(
            Anchoring::BottomLeft.request((220, 220)),
            (Anchor::BOTTOM | Anchor::LEFT, (220, 220))
        );
    }

    #[test]
    fn a_wide_surface_spans_the_top_edge_and_asks_only_for_its_height() {
        let (anchor, size) = Anchoring::TopWide.request((760, 560));
        assert_eq!(anchor, Anchor::TOP | Anchor::LEFT | Anchor::RIGHT);
        assert_eq!(size, (0, 560), "the compositor gives it the output's width");
    }

    #[test]
    fn a_wide_surface_resizes_by_its_height_only() {
        assert_eq!(
            resize_request(Anchoring::TopWide, (2560, 1072), (0, 560)),
            Some((0, 1072))
        );
        assert_eq!(
            resize_request(Anchoring::TopWide, (0, 1072), (0, 560)),
            Some((0, 1072))
        );
    }

    #[test]
    fn the_same_size_or_no_height_asks_nothing() {
        assert_eq!(
            resize_request(Anchoring::TopWide, (2560, 560), (0, 560)),
            None
        );
        assert_eq!(
            resize_request(Anchoring::TopWide, (2560, 0), (0, 560)),
            None
        );
        assert_eq!(resize_request(Anchoring::Top, (0, 300), (200, 200)), None);
    }

    #[test]
    fn a_filling_surface_never_resizes() {
        assert_eq!(resize_request(Anchoring::Fill, (800, 600), (0, 0)), None);
    }

    #[test]
    fn a_sized_surface_resizes_both_sides() {
        assert_eq!(
            resize_request(Anchoring::Top, (400, 300), (200, 200)),
            Some((400, 300))
        );
    }

    #[test]
    fn removing_an_output_destroys_its_popups_before_its_surfaces_and_nothing_else() {
        let (a, b) = (OutputId(1), OutputId(2));
        let mut targets = Targets::default();
        targets.layer(SurfaceId(1), a);
        targets.layer(SurfaceId(2), a);
        targets.layer(SurfaceId(3), b);
        // A menu on surface 1, a submenu nested in it, and a menu on output B.
        targets.popup(PopupId(1), SurfaceId(10), SurfaceId(1));
        targets.popup(PopupId(2), SurfaceId(11), SurfaceId(10));
        targets.popup(PopupId(3), SurfaceId(12), SurfaceId(3));

        assert_eq!(
            targets.remove_output(a),
            vec![
                Destroy::Popup(PopupId(2)),
                Destroy::Popup(PopupId(1)),
                Destroy::Surface(SurfaceId(1)),
                Destroy::Surface(SurfaceId(2)),
            ]
        );
        assert_eq!(
            targets.remove_output(b),
            vec![Destroy::Popup(PopupId(3)), Destroy::Surface(SurfaceId(3))]
        );
        assert_eq!(targets.remove_output(OutputId(9)), Vec::new());
    }

    /// A menu on the Island (popup 1), its submenu (2), a sub-submenu (3)
    /// and an unrelated menu on another surface (4).
    fn nested() -> Targets {
        let mut targets = Targets::default();
        targets.layer(SurfaceId(1), OutputId(1));
        targets.layer(SurfaceId(2), OutputId(1));
        targets.popup(PopupId(1), SurfaceId(10), SurfaceId(1));
        targets.popup(PopupId(2), SurfaceId(11), SurfaceId(10));
        targets.popup(PopupId(3), SurfaceId(12), SurfaceId(11));
        targets.popup(PopupId(4), SurfaceId(13), SurfaceId(2));
        targets
    }

    #[test]
    fn a_passive_popup_never_takes_the_keys() {
        let mut targets = Targets::default();
        targets.window(SurfaceId(1));
        // A label on the window: the keys stay with the window.
        targets.popup(PopupId(1), SurfaceId(10), SurfaceId(1));
        targets.passive(PopupId(1));
        assert_eq!(targets.key_target(SurfaceId(1)), None);
        assert_eq!(targets.key_target(SurfaceId(10)), None);
        // A menu on another window keeps taking them.
        targets.window(SurfaceId(2));
        targets.popup(PopupId(2), SurfaceId(11), SurfaceId(2));
        assert_eq!(targets.key_target(SurfaceId(2)), Some(PopupId(2)));
    }

    #[test]
    fn a_label_does_not_replace_a_panel() {
        let mut targets = Targets::default();
        targets.window(SurfaceId(1));
        targets.popup(PopupId(1), SurfaceId(10), SurfaceId(1));
        targets.passive(PopupId(1));
        targets.panel(PopupId(1));
        // A label or a menu opens over the panel, which stays; a second
        // panel closes nothing either.
        assert_eq!(targets.replaced_by(SurfaceId(1), false), None);
        targets.popup(PopupId(2), SurfaceId(11), SurfaceId(1));
        assert_eq!(targets.replaced_by(SurfaceId(1), true), None);
        // A menu still replaces the label.
        assert_eq!(targets.replaced_by(SurfaceId(1), false), Some(PopupId(2)));
        // The keys of the menu are its own; without it they are the window's.
        assert_eq!(targets.key_target(SurfaceId(1)), Some(PopupId(2)));
        targets.passive(PopupId(2));
        assert_eq!(targets.key_target(SurfaceId(1)), None);
    }

    #[test]
    fn nested_popups_close_children_first() {
        let targets = nested();
        // Dismissing the menu: the deepest child goes first, each child
        // because its parent closes, the menu itself for the given reason.
        assert_eq!(
            targets.close_popup(PopupId(1), CloseReason::Dismissed),
            vec![
                (PopupId(3), CloseReason::Parent),
                (PopupId(2), CloseReason::Parent),
                (PopupId(1), CloseReason::Dismissed),
            ]
        );
        // Closing the submenu leaves the menu alone.
        assert_eq!(
            targets.close_popup(PopupId(2), CloseReason::Shell),
            vec![
                (PopupId(3), CloseReason::Parent),
                (PopupId(2), CloseReason::Shell),
            ]
        );
        // A leaf closes alone; an unknown popup closes nothing.
        assert_eq!(
            targets.close_popup(PopupId(3), CloseReason::Dismissed),
            vec![(PopupId(3), CloseReason::Dismissed)]
        );
        assert_eq!(targets.close_popup(PopupId(9), CloseReason::Parent), vec![]);
    }

    #[test]
    fn removing_an_output_destroys_a_popup_chain_deepest_first() {
        assert_eq!(
            nested().remove_output(OutputId(1)),
            vec![
                Destroy::Popup(PopupId(4)),
                Destroy::Popup(PopupId(3)),
                Destroy::Popup(PopupId(2)),
                Destroy::Popup(PopupId(1)),
                Destroy::Surface(SurfaceId(1)),
                Destroy::Surface(SurfaceId(2)),
            ]
        );
    }

    #[test]
    fn a_popup_parents_on_a_layer_surface_a_window_or_a_live_popup_only() {
        assert_eq!(
            with_a_window().parent_of(SurfaceId(2)).ok(),
            Some(Parent::Window)
        );
        let targets = nested();
        assert_eq!(targets.parent_of(SurfaceId(1)).ok(), Some(Parent::Layer));
        assert_eq!(
            targets.parent_of(SurfaceId(11)).ok(),
            Some(Parent::Popup(PopupId(2)))
        );
        // A closed or never-opened popup's surface: a typed refusal.
        assert!(matches!(
            targets.parent_of(SurfaceId(99)),
            Err(RuntimeError::NoParent(SurfaceId(99)))
        ));
        let mut closed = targets;
        closed.popups.retain(|row| row.id != PopupId(3));
        assert!(matches!(
            closed.parent_of(SurfaceId(12)),
            Err(RuntimeError::NoParent(SurfaceId(12)))
        ));
    }

    /// A layer surface with a menu on output 1, and a window with a menu
    /// (popup 2) and its submenu (popup 3).
    fn with_a_window() -> Targets {
        let mut targets = Targets::default();
        targets.layer(SurfaceId(1), OutputId(1));
        targets.window(SurfaceId(2));
        targets.popup(PopupId(1), SurfaceId(10), SurfaceId(1));
        targets.popup(PopupId(2), SurfaceId(11), SurfaceId(2));
        targets.popup(PopupId(3), SurfaceId(12), SurfaceId(11));
        targets
    }

    #[test]
    fn a_window_is_a_target_and_outlives_its_output() {
        let targets = with_a_window();
        // Removing the output lists the layer surface and its menu; the
        // window and what hangs from it stay.
        assert_eq!(
            targets.remove_output(OutputId(1)),
            vec![Destroy::Popup(PopupId(1)), Destroy::Surface(SurfaceId(1))]
        );
        // The window is a target like a layer surface: the keys it holds go
        // to the newest popup of its chain.
        assert_eq!(targets.key_target(SurfaceId(2)), Some(PopupId(3)));
        let mut bare = Targets::default();
        bare.window(SurfaceId(7));
        assert_eq!(bare.key_target(SurfaceId(7)), None);
        assert_eq!(bare.remove_output(OutputId(1)), Vec::new());
    }

    #[test]
    fn destroying_a_window_closes_its_popups_deepest_first() {
        let targets = with_a_window();
        assert_eq!(
            targets.remove_surface(SurfaceId(2)),
            vec![
                Destroy::Popup(PopupId(3)),
                Destroy::Popup(PopupId(2)),
                Destroy::Surface(SurfaceId(2)),
            ]
        );
        // The layer surface's menu is not the window's.
        assert_eq!(
            targets.remove_surface(SurfaceId(1)),
            vec![Destroy::Popup(PopupId(1)), Destroy::Surface(SurfaceId(1))]
        );
        // The order `close_popup` gives for the window's menu is the same.
        assert_eq!(
            targets.close_popup(PopupId(2), CloseReason::ParentGone),
            vec![
                (PopupId(3), CloseReason::Parent),
                (PopupId(2), CloseReason::ParentGone),
            ]
        );
        // A surface with nothing open goes alone.
        let mut bare = Targets::default();
        bare.window(SurfaceId(7));
        assert_eq!(
            bare.remove_surface(SurfaceId(7)),
            vec![Destroy::Surface(SurfaceId(7))]
        );
    }

    /// The compositor's `close` on a window only reaches the app as
    /// `CloseRequested`; nothing closes by itself. What follows is the app's:
    /// it closes its menu (`SurfaceCtl::close_popup`, applied with
    /// `CloseReason::Parent`) or destroys the window. Either way each popup
    /// of the chain closes exactly once, deepest first.
    #[test]
    fn closing_a_window_reports_each_popup_closed_once() {
        let targets = with_a_window();
        // The window's menu closed by the app: the submenu first, both for
        // `CloseReason::Parent`, each once.
        let plan = targets.close_popup(PopupId(2), CloseReason::Parent);
        assert_eq!(
            plan,
            vec![
                (PopupId(3), CloseReason::Parent),
                (PopupId(2), CloseReason::Parent),
            ]
        );
        // Once the chain is gone, destroying the window closes nothing more.
        let mut closed = with_a_window();
        closed
            .popups
            .retain(|row| !plan.iter().any(|(id, _)| *id == row.id));
        assert_eq!(
            closed.remove_surface(SurfaceId(2)),
            vec![Destroy::Surface(SurfaceId(2))]
        );
        // The window destroyed with the chain open: each popup once, deepest
        // first, then the window; the layer surface's menu is not touched.
        let steps = targets.remove_surface(SurfaceId(2));
        assert_eq!(
            steps,
            vec![
                Destroy::Popup(PopupId(3)),
                Destroy::Popup(PopupId(2)),
                Destroy::Surface(SurfaceId(2)),
            ]
        );
        // The window stays a parent after its chain closed.
        assert_eq!(closed.parent_of(SurfaceId(2)).ok(), Some(Parent::Window));
    }

    #[test]
    fn the_layer_only_calls_do_nothing_on_a_window() {
        // A window (like a popup) has no anchoring: whatever size is asked,
        // no `layer.set_size` request comes out.
        assert_eq!(layer_resize_request(None, (400, 300), (200, 200)), None);
        assert_eq!(layer_resize_request(None, (0, 0), (880, 640)), None);
        // A layer surface still resizes as before.
        assert_eq!(
            layer_resize_request(Some(Anchoring::Top), (400, 300), (200, 200)),
            Some((400, 300))
        );
    }

    #[test]
    fn a_missing_shell_global_is_a_typed_refusal() {
        // No `xdg_wm_base`: no popup and no window.
        assert!(matches!(
            require_wm_base::<()>(None),
            Err(RuntimeError::NoWmBase)
        ));
        assert_eq!(
            RuntimeError::NoWmBase.to_string(),
            "the compositor has no xdg_wm_base: popups and windows are unavailable"
        );
        assert!(require_wm_base(Some(&7)).is_ok_and(|wm| *wm == 7));
        // No `zwlr_layer_shell_v1`: the runtime starts, and the first layer
        // surface is refused with the bind error of the start.
        for source in [BindError::NotPresent, BindError::UnsupportedVersion] {
            let expected = source.to_string();
            let err = missing_layer_shell(&source);
            assert_eq!(
                err.to_string(),
                "the compositor lacks the required global zwlr_layer_shell_v1"
            );
            let RuntimeError::MissingGlobal { interface, source } = err else {
                unreachable!("missing_layer_shell builds MissingGlobal");
            };
            assert_eq!(interface, "zwlr_layer_shell_v1");
            assert_eq!(source.to_string(), expected);
        }
    }

    #[test]
    fn keys_go_to_the_newest_popup_of_the_focused_chain() {
        let targets = nested();
        // The keyboard on the Island: the sub-submenu holds the grab.
        assert_eq!(targets.key_target(SurfaceId(1)), Some(PopupId(3)));
        // On the menu or the submenu: still the deepest one.
        assert_eq!(targets.key_target(SurfaceId(10)), Some(PopupId(3)));
        assert_eq!(targets.key_target(SurfaceId(11)), Some(PopupId(3)));
        // On the leaf: itself. On the other surface: its own menu.
        assert_eq!(targets.key_target(SurfaceId(12)), Some(PopupId(3)));
        assert_eq!(targets.key_target(SurfaceId(2)), Some(PopupId(4)));
        // A surface without popups: the keys are its own.
        let mut bare = Targets::default();
        bare.layer(SurfaceId(5), OutputId(1));
        assert_eq!(bare.key_target(SurfaceId(5)), None);
    }

    #[test]
    fn senders_cross_threads() {
        fn assert_send_and_clone<T: Send + Clone + 'static>() {}
        assert_send_and_clone::<Sender<String>>();
        assert_eq!(
            RuntimeGone.to_string(),
            "the runtime stopped receiving messages"
        );
    }

    #[test]
    fn config_defaults_to_a_plain_run() {
        let cfg = Config::default();
        assert_eq!(cfg.exit_after, None);
        assert!(!cfg.no_blur);
        assert!(!cfg.metrics);
    }
}
