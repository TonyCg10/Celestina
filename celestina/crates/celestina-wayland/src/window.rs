//! The window role: how a normal `xdg_toplevel` window is described, how
//! the size a compositor configures turns into the size the window takes,
//! what the runtime remembers of a window between configures (its limits,
//! the state last told, the outputs it is on) and the runtime side of
//! creating, configuring and closing one. The decisions are pure values and
//! arithmetic, testable without a display; sctk's `Window` carries the
//! protocol objects and acks each configure before the runtime sees it.
#![forbid(unsafe_code)]

use std::num::NonZeroU32;

use smithay_client_toolkit::shell::{
    xdg::window::{Window, WindowConfigure},
    WaylandSurface,
};

pub use crate::ids::WindowState;
use crate::{
    input::InputEvent,
    output::OutputId,
    runtime::{require_wm_base, Core, Runtime, RuntimeError, Shell, SurfaceId, Target},
    surface::{OutputRef, Role, Surface},
};

/// How a window is created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSpec {
    /// The application id the compositor uses to match the window to its
    /// desktop entry and to window rules.
    pub app_id: &'static str,
    /// The title the compositor shows for the window.
    pub title: String,
    /// Logical size used until the compositor configures another.
    pub size: (u32, u32),
    /// The smallest logical size the window accepts, if any.
    pub min_size: Option<(u32, u32)>,
    /// The largest logical size the window accepts, if any.
    pub max_size: Option<(u32, u32)>,
}

/// The logical size a window takes for a configure: a 0 side means "the
/// client chooses" and takes `spec`; the result is clamped to the limits.
///
/// Each side is resolved on its own. The minimum raises and the maximum
/// lowers; when a minimum exceeds its maximum, the minimum wins. A 0 side of
/// a limit is no limit on that side, as in `xdg_toplevel`, and no side of
/// the result is 0 (a surface has no zero side) or above the protocol's
/// `int`.
pub(crate) fn configured_size(
    configure: (u32, u32),
    spec: (u32, u32),
    min: Option<(u32, u32)>,
    max: Option<(u32, u32)>,
) -> (u32, u32) {
    let side = |configured: u32, spec: u32, min: Option<u32>, max: Option<u32>| {
        let mut value = if configured == 0 { spec } else { configured };
        if let Some(max) = max.filter(|max| *max != 0) {
            value = value.min(max);
        }
        if let Some(min) = min {
            value = value.max(min);
        }
        value.clamp(1, i32::MAX.unsigned_abs())
    };
    (
        side(configure.0, spec.0, min.map(|m| m.0), max.map(|m| m.0)),
        side(configure.1, spec.1, min.map(|m| m.1), max.map(|m| m.1)),
    )
}

/// The size of an `xdg_toplevel.configure` as [`configured_size`] takes it:
/// a side the compositor leaves to the client is 0.
pub(crate) fn requested_size(new_size: (Option<NonZeroU32>, Option<NonZeroU32>)) -> (u32, u32) {
    let side = |side: Option<NonZeroU32>| side.map_or(0, NonZeroU32::get);
    (side(new_size.0), side(new_size.1))
}

/// The state a configure reports, in the terms a product sees: tiled when
/// any edge is, and nothing for the states it has no use for (resizing,
/// suspended).
pub(crate) fn window_state(configure: &WindowConfigure) -> WindowState {
    WindowState {
        activated: configure.is_activated(),
        maximized: configure.is_maximized(),
        fullscreen: configure.is_fullscreen(),
        tiled: configure.is_tiled_left()
            || configure.is_tiled_right()
            || configure.is_tiled_top()
            || configure.is_tiled_bottom(),
    }
}

/// What `xdg_toplevel.set_min_size` and `set_max_size` are sent for the
/// limits `min` and `max`: 0 × 0 removes a limit, no side exceeds the
/// protocol's `int`, and a maximum side below its minimum (a protocol
/// error) becomes that minimum, as in [`configured_size`].
pub(crate) fn limit_requests(
    min: Option<(u32, u32)>,
    max: Option<(u32, u32)>,
) -> ((u32, u32), (u32, u32)) {
    let top = i32::MAX.unsigned_abs();
    let (min, max) = (min.unwrap_or_default(), max.unwrap_or_default());
    let min = (min.0.min(top), min.1.min(top));
    let side = |min: u32, max: u32| if max == 0 { 0 } else { max.min(top).max(min) };
    (min, (side(min.0, max.0), side(min.1, max.1)))
}

/// What the runtime remembers of a window between configures: the size it
/// takes when the compositor leaves one to it, its limits, the state last
/// told to its shell and the outputs it is on.
#[derive(Debug)]
pub(crate) struct WindowModel {
    /// The application id, which an activation request names.
    app_id: &'static str,
    spec: (u32, u32),
    min: Option<(u32, u32)>,
    max: Option<(u32, u32)>,
    /// The state of the last `InputEvent::WindowState`; a new window has
    /// none set.
    told: WindowState,
    /// The outputs the window is on, in the order it entered them.
    outputs: Vec<OutputRef>,
}

impl WindowModel {
    pub(crate) fn new(spec: &WindowSpec) -> Self {
        Self {
            app_id: spec.app_id,
            spec: spec.size,
            min: spec.min_size,
            max: spec.max_size,
            told: WindowState::default(),
            outputs: Vec::new(),
        }
    }

    /// The application id the window was created with.
    pub(crate) fn app_id(&self) -> &'static str {
        self.app_id
    }

    /// The logical size the window takes for a configure of `configure`
    /// (0 for a side left to the client), within its current limits.
    pub(crate) fn size_for(&self, configure: (u32, u32)) -> (u32, u32) {
        configured_size(configure, self.spec, self.min, self.max)
    }

    /// The size a configure makes the surface take, or `None` when nothing
    /// changes: the first configure (`mapped` false) always applies, since
    /// the first frame follows it, and a side left to the client takes the
    /// spec's; a later one applies only with a size other than `current`,
    /// and a side left to the client keeps the current one, so a configure
    /// that carries a state alone redraws nothing and a window the user
    /// resized does not jump back to its spec.
    pub(crate) fn resize_for(
        &self,
        configure: (u32, u32),
        current: (u32, u32),
        mapped: bool,
    ) -> Option<(u32, u32)> {
        let fallback = if mapped { current } else { self.spec };
        let size = configured_size(configure, fallback, self.min, self.max);
        (!mapped || size != current).then_some(size)
    }

    /// Records new limits; whether they differ from the ones in force.
    pub(crate) fn set_limits(&mut self, min: Option<(u32, u32)>, max: Option<(u32, u32)>) -> bool {
        if (self.min, self.max) == (min, max) {
            return false;
        }
        self.min = min;
        self.max = max;
        true
    }

    /// The state to tell the shell for a configure reporting `state`:
    /// `None` when it is the one last told.
    pub(crate) fn state_event(&mut self, state: WindowState) -> Option<WindowState> {
        if self.told == state {
            return None;
        }
        self.told = state;
        Some(state)
    }

    /// `wl_surface.enter`.
    pub(crate) fn output_entered(&mut self, output: OutputRef) {
        if !self.outputs.iter().any(|o| o.id == output.id) {
            self.outputs.push(output);
        }
    }

    /// `wl_surface.leave`, or the output went away.
    pub(crate) fn output_left(&mut self, output: OutputId) {
        self.outputs.retain(|o| o.id != output);
    }

    /// The output that names the window: the one it entered last and is
    /// still on; `None` while it is on no output.
    pub(crate) fn output(&self) -> Option<&OutputRef> {
        self.outputs.last()
    }
}

impl<S: Shell> Core<S> {
    /// Creates the window in protocol order: `xdg_surface` + `xdg_toplevel`,
    /// the server-side decoration request when the compositor has
    /// `zxdg_decoration_manager_v1` (its answer is ignored: no client-side
    /// decoration is drawn in any case), the application id, title and
    /// limits, the scale and blur objects, then the initial commit without a
    /// buffer. The EGL window waits for the first `configure`. The input
    /// region is left as the protocol's default, the whole surface.
    pub(crate) fn create_window_surface(
        &mut self,
        spec: WindowSpec,
    ) -> Result<SurfaceId, RuntimeError> {
        let wm = require_wm_base(self.wm_base.as_ref())?;
        let wl_surface = self.compositor.create_surface(&self.qh);
        let window = wm.create_window(wl_surface.clone(), &self.qh);
        window.set_app_id(spec.app_id);
        window.set_title(spec.title.as_str());
        let (min, max) = limit_requests(spec.min_size, spec.max_size);
        window.set_min_size(Some(min));
        window.set_max_size(Some(max));

        let blur = self.blur.surface(window.wl_surface(), &self.qh);
        let blur_bound = blur.is_some();
        let id = self.next_surface_id();
        let model = WindowModel::new(&spec);
        let size = model.size_for((0, 0));
        let surface = Surface::new(
            id,
            Role::Window(window),
            size,
            None,
            self.protocols(),
            blur,
            &self.qh,
        )
        .map_err(RuntimeError::Region)?
        .windowed(model)
        .exported(
            self.exporter
                .as_ref()
                .map(|exporter| exporter.export(&wl_surface, &self.qh)),
        );
        if let Some(metrics) = &mut self.metrics {
            // On no output yet: no refresh period to compare frames with.
            metrics.register(id, format!("window {}", spec.app_id), None);
        }
        // Initial commit without a buffer: the compositor answers with the
        // first configure.
        surface.wl_surface().commit();
        tracing::info!(
            surface = id.0,
            app_id = spec.app_id,
            ?size,
            blur_bound,
            "window created, waiting for configure"
        );
        self.surfaces.push(surface);
        Ok(id)
    }
}

impl<S: Shell> Runtime<S> {
    /// `xdg_surface.configure` of a window (already acked by sctk, so the
    /// ack precedes the first buffer): a changed state is told first, then
    /// the first configure creates the EGL window and draws, and a later one
    /// with a new size asks for a redraw.
    pub(crate) fn window_configure(&mut self, window: &Window, configure: &WindowConfigure) {
        let Some(idx) = self.core.surface_index_by_wl(window.wl_surface()) else {
            return;
        };
        let id = self.core.surfaces[idx].id;
        let size = requested_size(configure.new_size);
        let state = window_state(configure);
        tracing::debug!(
            surface = id.0,
            ?size,
            ?state,
            decoration = ?configure.decoration_mode,
            "window: configured"
        );
        if let Some(state) = self.core.surfaces[idx].window_state_event(state) {
            self.dispatch_input(id, InputEvent::WindowState(state));
        }
        // The shell call above cannot destroy a surface, but it is cheap to
        // not rely on it.
        let Some(idx) = self.core.surface_index(id) else {
            return;
        };
        match self.core.surfaces[idx].configure_window(size, &self.core.egl) {
            Ok(true) => self.draw(Target::Layer(idx)),
            Ok(false) => self.flush(),
            Err(err) => {
                tracing::error!(%err, "cannot create the EGL window, exiting");
                self.core.signal.stop();
            }
        }
    }

    /// `xdg_toplevel.close`: the shell is told, once per request, and
    /// decides; the runtime closes nothing.
    pub(crate) fn window_close_requested(&mut self, window: &Window) {
        let Some(idx) = self.core.surface_index_by_wl(window.wl_surface()) else {
            return;
        };
        let id = self.core.surfaces[idx].id;
        tracing::info!(surface = id.0, "window: close requested");
        self.dispatch_input(id, InputEvent::CloseRequested);
    }
}

#[cfg(test)]
mod tests {
    use std::{num::NonZeroU32, rc::Rc};

    use super::*;
    use crate::output::OutputId;

    #[test]
    fn a_zero_configure_takes_the_spec_size() {
        assert_eq!(configured_size((0, 0), (880, 640), None, None), (880, 640));
        assert_eq!(
            configured_size((1200, 0), (880, 640), None, None),
            (1200, 640)
        );
    }

    #[test]
    fn a_configure_is_clamped_to_the_limits() {
        assert_eq!(
            configured_size((300, 200), (880, 640), Some((560, 420)), None),
            (560, 420)
        );
        assert_eq!(
            configured_size((4000, 3000), (880, 640), None, Some((1600, 1200))),
            (1600, 1200)
        );
    }

    #[test]
    fn a_spec_below_the_minimum_is_raised_to_it() {
        assert_eq!(
            configured_size((0, 0), (100, 100), Some((560, 420)), None),
            (560, 420)
        );
    }

    #[test]
    fn a_zero_side_of_a_limit_is_no_limit_and_no_size_is_zero() {
        // As in `xdg_toplevel.set_max_size`: 0 leaves that side unbounded.
        assert_eq!(
            configured_size((1200, 900), (880, 640), None, Some((0, 700))),
            (1200, 700)
        );
        // A surface never has a zero side, nor one the protocol cannot carry.
        assert_eq!(configured_size((0, 0), (0, 0), None, None), (1, 1));
        let top = i32::MAX.unsigned_abs();
        assert_eq!(
            configured_size((0, 0), (880, 640), Some((u32::MAX, 1)), None),
            (top, 640)
        );
    }

    fn spec() -> WindowSpec {
        WindowSpec {
            app_id: "org.celestina.Test",
            title: "Test".to_owned(),
            size: (880, 640),
            min_size: Some((560, 420)),
            max_size: None,
        }
    }

    fn output(id: u32, name: &str) -> OutputRef {
        OutputRef {
            id: OutputId(id),
            name: Rc::from(name),
        }
    }

    #[test]
    fn the_first_configure_always_applies_and_a_later_one_only_with_a_new_size() {
        let model = WindowModel::new(&spec());
        // Floating under niri: the first configure carries no size.
        assert_eq!(
            model.resize_for((0, 0), (880, 640), false),
            Some((880, 640))
        );
        // Tiled: it carries one, clamped to the limits.
        assert_eq!(
            model.resize_for((607, 1336), (880, 640), false),
            Some((607, 1336))
        );
        assert_eq!(
            model.resize_for((300, 200), (880, 640), false),
            Some((560, 420))
        );
        // Mapped: a configure for the size it has (a focus change) does not
        // redraw; a new size does.
        assert_eq!(model.resize_for((880, 640), (880, 640), true), None);
        assert_eq!(model.resize_for((0, 0), (880, 640), true), None);
        assert_eq!(
            model.resize_for((1200, 800), (880, 640), true),
            Some((1200, 800))
        );
        // Resized by the user, then a configure that leaves the size to the
        // client: it keeps the size it has, side by side.
        assert_eq!(model.resize_for((0, 0), (1200, 800), true), None);
        assert_eq!(
            model.resize_for((900, 0), (1200, 800), true),
            Some((900, 800))
        );
    }

    #[test]
    fn a_window_state_is_delivered_only_when_it_changes() {
        let mut model = WindowModel::new(&spec());
        let plain = WindowState::default();
        let active = WindowState {
            activated: true,
            ..plain
        };
        // Nothing to tell while the state is the one a new window has.
        assert_eq!(model.state_event(plain), None);
        assert_eq!(model.state_event(active), Some(active));
        // The same state again (a resize configure): told once.
        assert_eq!(model.state_event(active), None);
        let tiled = WindowState {
            tiled: true,
            ..active
        };
        assert_eq!(model.state_event(tiled), Some(tiled));
        assert_eq!(model.state_event(plain), Some(plain));
        assert_eq!(model.state_event(plain), None);
    }

    #[test]
    fn the_toplevel_states_map_to_the_window_state() {
        use smithay_client_toolkit::reexports::csd_frame::WindowState as Flags;
        let of = |state: Flags| {
            let mut configure = WindowConfigure::default();
            configure.state = state;
            window_state(&configure)
        };
        assert_eq!(of(Flags::empty()), WindowState::default());
        assert_eq!(
            of(Flags::ACTIVATED | Flags::MAXIMIZED),
            WindowState {
                activated: true,
                maximized: true,
                ..WindowState::default()
            }
        );
        assert!(of(Flags::FULLSCREEN).fullscreen);
        // One tiled edge is enough; resizing and suspended are not states
        // the window reports.
        assert!(of(Flags::TILED_LEFT).tiled);
        assert!(of(Flags::TILED_TOP | Flags::TILED_BOTTOM).tiled);
        assert_eq!(
            of(Flags::RESIZING | Flags::SUSPENDED),
            WindowState::default()
        );
    }

    #[test]
    fn a_configure_without_a_size_asks_the_client_to_choose() {
        let side = NonZeroU32::new;
        assert_eq!(requested_size((None, None)), (0, 0));
        assert_eq!(requested_size((side(607), side(1336))), (607, 1336));
        assert_eq!(requested_size((side(1200), None)), (1200, 0));
    }

    #[test]
    fn size_limits_are_sent_as_the_protocol_wants_them() {
        // `None` removes a limit: 0 × 0.
        assert_eq!(limit_requests(None, None), ((0, 0), (0, 0)));
        assert_eq!(
            limit_requests(Some((560, 420)), Some((1600, 1200))),
            ((560, 420), (1600, 1200))
        );
        // A maximum below the minimum is a protocol error: the minimum wins,
        // side by side, and a 0 side of the maximum stays "no limit".
        assert_eq!(
            limit_requests(Some((700, 500)), Some((600, 0))),
            ((700, 500), (700, 0))
        );
        // The protocol carries `int`: nothing above it is sent.
        let top = i32::MAX as u32;
        assert_eq!(
            limit_requests(Some((u32::MAX, 1)), Some((u32::MAX, u32::MAX))),
            ((top, 1), (top, top))
        );
    }

    #[test]
    fn new_limits_are_recorded_once_and_feed_the_next_configure() {
        let mut model = WindowModel::new(&spec());
        assert!(!model.set_limits(Some((560, 420)), None), "the spec's");
        assert!(model.set_limits(None, Some((800, 600))));
        assert!(!model.set_limits(None, Some((800, 600))));
        assert_eq!(model.size_for((300, 200)), (300, 200));
        assert_eq!(model.size_for((4000, 3000)), (800, 600));
    }

    #[test]
    fn a_window_follows_the_outputs_it_enters_and_outlives_them() {
        let mut model = WindowModel::new(&spec());
        // On no output until the compositor says so.
        assert!(model.output().is_none());
        model.output_entered(output(1, "DP-1"));
        assert_eq!(model.output().map(|o| &*o.name), Some("DP-1"));
        // Dragged onto a second output: the newest one names it.
        model.output_entered(output(2, "HDMI-A-1"));
        model.output_entered(output(2, "HDMI-A-1"));
        assert_eq!(model.output().map(|o| o.id), Some(OutputId(2)));
        // It leaves the second: back on the first.
        model.output_left(OutputId(2));
        assert_eq!(model.output().map(|o| &*o.name), Some("DP-1"));
        // Its last output is removed: the window is on none and still there,
        // with its size and limits.
        model.output_left(OutputId(1));
        assert!(model.output().is_none());
        model.output_left(OutputId(1));
        assert_eq!(model.size_for((0, 0)), (880, 640));
    }

    #[test]
    fn the_minimum_wins_when_it_exceeds_the_maximum() {
        assert_eq!(
            configured_size((800, 600), (880, 640), Some((700, 500)), Some((600, 400))),
            (700, 500)
        );
    }
}
