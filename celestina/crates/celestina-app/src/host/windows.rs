//! The second toplevel windows of an app: opened from a handler, drawn from
//! `App::window_view`; a `Raw` one (a phone mirror) hands its input to the app
//! unmapped, a `Controls` one (a document, an editor) runs the main window's
//! routing over a `Pane` of its own.

use std::{rc::Rc, time::Instant};

use celestina_paint::{Rect, Theme};
use celestina_ui::{Key, OutsideClick, Tree};
use celestina_wayland::{FrameCx, InputEvent, SurfaceId, WindowSpec};

use super::{app_cx, Backdrop, Host, Layer, Look, OpenMenu, OpenModal, Surfaces};
use crate::app::{
    App, Effects, ImageCx, PointerPhase, RawInput, SecondWindowSpec, WindowId, WindowInput,
};
use crate::label_popup::Labels;
use crate::menu::MenuItem;
use crate::notice::{Notice, NoticeAction, NoticeLayer};
use crate::scroll::ScrollInput;

/// A second window the app opened.
pub(super) struct SecondWindow {
    pub(super) id: WindowId,
    /// `None` when the compositor could not make it.
    pub(super) surface: Option<SurfaceId>,
    pub(super) input: WindowInput,
    /// A `Raw` window draws only `pane.layer`.
    pub(super) pane: Pane,
}

/// The routing state the host keeps for one window, under the names of its
/// own fields (`Host::layer`, `Host::modal`, …): the main window's lives in
/// the host, a `Controls` window's here, swapped in while its input or frame
/// is handled ([`Host::in_window`]).
pub(super) struct Pane {
    activated: bool,
    pub(super) layer: Layer,
    modal: Option<OpenModal>,
    outside: OutsideClick,
    menu: Option<OpenMenu>,
    pub(super) notice: Option<NoticeLayer>,
    labels: Labels,
    panels: super::panels::Panels,
    scroll_input: ScrollInput,
    area: super::area::AreaState,
    geometry: Option<((f32, f32), f32)>,
    text_input: bool,
    /// `Asks::focus` and `Asks::notice` waiting for this window's frame.
    focus: Option<Key>,
    notice_ask: Option<Notice>,
    notice_action_ask: Option<NoticeAction>,
}

impl Pane {
    fn new(reduced_motion: bool, theme: &Theme) -> Pane {
        Pane {
            activated: false,
            layer: Layer::new(reduced_motion, theme),
            modal: None,
            outside: OutsideClick::default(),
            menu: None,
            notice: None,
            labels: Labels::default(),
            panels: super::panels::Panels::default(),
            scroll_input: ScrollInput::default(),
            area: super::area::AreaState::default(),
            geometry: None,
            text_input: false,
            focus: None,
            notice_ask: None,
            notice_action_ask: None,
        }
    }

    /// Its trees, which follow the theme.
    pub(super) fn trees(&mut self) -> impl Iterator<Item = &mut Tree> {
        let beneath = self.modal.as_mut().map(|open| &mut open.beneath.tree);
        let notice = self.notice.as_mut().map(|layer| &mut layer.tree);
        std::iter::once(&mut self.layer.tree)
            .chain(beneath)
            .chain(notice)
    }
}

/// The raw form of a window's input event; `None` for what the app is not
/// told (repeats, focus, states, the input method).
pub(super) fn raw(ev: &InputEvent) -> Option<RawInput> {
    Some(match *ev {
        InputEvent::PointerMotion { x, y } => RawInput::Pointer {
            x,
            y,
            phase: PointerPhase::Motion,
        },
        InputEvent::PointerLeave => RawInput::Pointer {
            x: 0.0,
            y: 0.0,
            phase: PointerPhase::Leave,
        },
        InputEvent::PointerPress { x, y, button, .. } => RawInput::Button {
            button,
            pressed: true,
            x,
            y,
        },
        InputEvent::PointerRelease { x, y, button, .. } => RawInput::Button {
            button,
            pressed: false,
            x,
            y,
        },
        InputEvent::Axis {
            x,
            y,
            horizontal,
            vertical,
            ..
        } => RawInput::Wheel {
            dx: horizontal,
            dy: vertical,
            x,
            y,
        },
        InputEvent::Key {
            keysym, pressed, ..
        } => RawInput::Key { keysym, pressed },
        _ => return None,
    })
}

impl<A: App> Host<A> {
    /// Runs `f` as the `Controls` second window at `at`'s: `Asks::window`
    /// names it and its pane is swapped with the main window's state, so the
    /// main window's routing runs over it. `f` must not open or close a
    /// second window: the pane goes back to `at`.
    pub(super) fn in_window<R>(&mut self, at: usize, f: impl FnOnce(&mut Self) -> R) -> R {
        self.swap_pane(at);
        self.asks.window = Some(self.windows[at].id);
        let out = f(self);
        self.asks.window = None;
        self.swap_pane(at);
        out
    }

    fn swap_pane(&mut self, at: usize) {
        use std::mem::swap;
        let pane = &mut self.windows[at].pane;
        swap(&mut self.activated, &mut pane.activated);
        swap(&mut self.layer, &mut pane.layer);
        swap(&mut self.modal, &mut pane.modal);
        swap(&mut self.outside, &mut pane.outside);
        swap(&mut self.menu, &mut pane.menu);
        swap(&mut self.notice, &mut pane.notice);
        swap(&mut self.labels, &mut pane.labels);
        swap(&mut self.panels, &mut pane.panels);
        swap(&mut self.scroll_input, &mut pane.scroll_input);
        swap(&mut self.area, &mut pane.area);
        swap(&mut self.geometry, &mut pane.geometry);
        swap(&mut self.text_input, &mut pane.text_input);
        swap(&mut self.asks.focus, &mut pane.focus);
        swap(&mut self.asks.notice, &mut pane.notice_ask);
        swap(&mut self.asks.notice_action, &mut pane.notice_action_ask);
    }

    /// The surface the input being handled came from: the second window's
    /// inside [`Host::in_window`], else the main window's.
    pub(super) fn input_surface(&self) -> Option<SurfaceId> {
        match self.asks.window {
            Some(id) => self.second_window_surface(id),
            None => self.window,
        }
    }

    pub(super) fn window_at(&self, id: WindowId) -> Option<usize> {
        self.windows.iter().position(|window| window.id == id)
    }

    /// The surface of the second window `id`, while it has one.
    pub(super) fn second_window_surface(&self, id: WindowId) -> Option<SurfaceId> {
        self.windows
            .iter()
            .find(|window| window.id == id)
            .and_then(|window| window.surface)
    }

    /// The index of the second window on `surface`.
    pub(super) fn second_window_at(&self, surface: SurfaceId) -> Option<usize> {
        self.windows
            .iter()
            .position(|window| window.surface == Some(surface))
    }

    /// Opens the second window `id`; one the compositor cannot make is
    /// reported closed to the app at once.
    pub(super) fn open_second_window(
        &mut self,
        id: WindowId,
        spec: SecondWindowSpec,
        ops: &mut (impl Surfaces + Effects),
    ) {
        let shell = WindowSpec {
            app_id: self.namespace,
            title: spec.title,
            size: spec.size,
            min_size: spec.min_size,
            max_size: None,
        };
        match ops.create_window(shell) {
            Ok(surface) => self.windows.push(SecondWindow {
                id,
                surface: Some(surface),
                input: spec.input,
                pane: Pane::new(self.appearance.reduced_motion, &self.theme),
            }),
            Err(error) => {
                tracing::warn!(%error, "cannot create a second window");
                self.app.window_closed(
                    id,
                    &mut app_cx(ops, &mut self.asks, &mut self.layer, &mut self.modal),
                );
            }
        }
    }

    /// Destroys the second window `id`, if it is still there.
    pub(super) fn close_second_window(
        &mut self,
        id: WindowId,
        ops: &mut (impl Surfaces + Effects),
    ) {
        if let Some(at) = self.windows.iter().position(|window| window.id == id) {
            if let Some(surface) = self.windows.remove(at).surface {
                ops.destroy(surface);
                self.surface_gone(surface, ops);
            }
        }
    }

    /// Opens a menu at the pointer of the `Controls` second window `id`.
    pub(super) fn second_window_menu(
        &mut self,
        id: WindowId,
        anchor: Key,
        items: Vec<MenuItem>,
        ops: &mut (impl Surfaces + Effects),
    ) {
        let Some(at) = self.windows.iter().position(|window| window.id == id) else {
            return;
        };
        let back = ops.aim(self.windows[at].surface);
        self.in_window(at, |host| host.open_menu(anchor, items, true, ops));
        ops.aim(back);
    }

    /// Shows a notice in the `Controls` second window `id`, with its next frame.
    pub(super) fn second_window_notice(
        &mut self,
        id: WindowId,
        notice: Notice,
        action: Option<NoticeAction>,
        ops: &mut impl Surfaces,
    ) {
        if let Some(window) = self.windows.iter_mut().find(|window| window.id == id) {
            window.pane.notice_ask = Some(notice);
            window.pane.notice_action_ask = action;
            self.redraw_second_window(id, ops);
        }
    }

    /// Asks a frame of the second window `id` alone: its video has a new
    /// picture, which the other surfaces do not show.
    pub(super) fn redraw_second_window(&mut self, id: WindowId, ops: &mut impl Surfaces) {
        if let Some(surface) = self.second_window_surface(id) {
            ops.redraw_surface(surface);
        }
    }

    /// Sets the title of the second window `id`.
    pub(super) fn second_window_title(
        &mut self,
        id: WindowId,
        title: &str,
        ops: &mut impl Surfaces,
    ) {
        if let Some(surface) = self.second_window_surface(id) {
            ops.set_surface_title(surface, title);
        }
    }

    /// One input event of the second window at `at`: a close request asks
    /// [`App::window_close_requested`], and one granted reaches
    /// [`App::window_closed`] and destroys the window. The rest reaches a
    /// `Raw` window's [`App::window_input`], or a `Controls` window's
    /// controls as the main window's input reaches its own.
    pub(super) fn handle_window_input(
        &mut self,
        at: usize,
        ev: InputEvent,
        fx: &mut dyn Effects,
        now: Instant,
    ) {
        let id = self.windows[at].id;
        let close = ev == InputEvent::CloseRequested;
        if self.windows[at].input == WindowInput::Controls {
            return self.in_window(at, |host| {
                if !close {
                    return host.handle_input(ev, fx, now);
                }
                host.dismiss_menu(true, fx);
                host.close_request(id, fx);
                host.settle(fx);
            });
        }
        if close {
            self.close_request(id, fx);
        } else if let Some(raw) = raw(&ev) {
            let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
            self.app.window_input(id, raw, cx);
        }
    }

    /// The compositor asked to close the second window `id`.
    fn close_request(&mut self, id: WindowId, fx: &mut dyn Effects) {
        let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
        if self.app.window_close_requested(id, cx) {
            cx.close_window(id);
            self.app.window_closed(id, cx);
        }
    }

    /// Builds the view of the second window at `at` and lays it out;
    /// whether the tree changed.
    pub(super) fn prepare_window(
        &mut self,
        at: usize,
        size: (f32, f32),
        now: Instant,
        lay_out: impl FnOnce(&mut Tree),
    ) -> bool {
        let id = self.windows[at].id;
        let look = Look::of(
            &self.theme,
            self.appearance,
            self.windows[at].pane.activated,
            size,
            Some(id),
            self.scale,
        );
        let app = &self.app;
        let content = &mut self.windows[at].pane.layer;
        let view = content
            .build(&look, now, |cx| app.window_view(id, cx))
            .unwrap_or_else(|| celestina_ui::view::col(Key::named("celestina-app-no-window-view")));
        let changed = content.apply(view, now);
        lay_out(&mut content.tree);
        if let Some(fault) = content.tree.take_fault() {
            tracing::warn!(%fault, "second window: layout fault");
        }
        changed
    }

    /// A frame of the second window at `at`: the backdrop, then its view.
    pub(super) fn window_frame(&mut self, at: usize, cx: &mut FrameCx<'_>) {
        let shared = Rc::clone(&self.painter);
        let Ok(mut slot) = shared.try_borrow_mut() else {
            tracing::warn!("the painter is in use; second window frame skipped");
            cx.ctl.request_redraw();
            return;
        };
        let Some(painter) = slot.as_mut() else {
            return;
        };
        let (now, size, dpr) = (cx.now, cx.size, cx.scale as f32);
        let id = self.windows[at].id;
        self.video_step(painter, cx, Some(id), None);
        self.app.images(&mut ImageCx::new(painter));
        self.scale = dpr;
        let again = self.tick(now);
        let changed = self.prepare_window(at, size, now, |tree| {
            tree.layout(size, painter.text(), dpr);
        });
        let content = &mut self.windows[at].pane.layer;
        painter.begin(size, dpr, false);
        Backdrop::of(&self.theme, false, size).paint(painter, size);
        content.tree.paint(painter, now);
        painter.end();
        cx.ctl.set_input_region(&[Rect::whole(size)]);
        let unread = changed && !content.paced(now);
        if again || unread || content.is_animating(now) {
            cx.ctl.request_redraw();
        }
        if let Some(wait) = content.wait(now) {
            cx.ctl.redraw_after(wait);
        }
    }

    /// Lays the second window on `surface` out at `size` with `measure`, as
    /// a frame would; whether its tree changed.
    #[cfg(test)]
    pub(crate) fn lay_out_window_measured(
        &mut self,
        surface: SurfaceId,
        size: (f32, f32),
        now: Instant,
        fx: &mut dyn Effects,
        mut measure: impl FnMut(&str, &celestina_paint::TextStyle, Option<f32>) -> (f32, f32),
    ) -> bool {
        let Some(at) = self.second_window_at(surface) else {
            return false;
        };
        if self.windows[at].input == WindowInput::Raw {
            return self.prepare_window(at, size, now, |tree| {
                tree.layout_measured(size, &mut measure);
            });
        }
        self.in_window(at, |host| host.lay_out_measured(size, now, fx, measure))
    }

    /// The tree of the second window on `surface`.
    #[cfg(test)]
    pub(crate) fn window_tree(&self, surface: SurfaceId) -> Option<&Tree> {
        self.second_window_at(surface)
            .map(|at| &self.windows[at].pane.layer.tree)
    }

    /// The surfaces of the app's second windows.
    #[cfg(test)]
    pub(crate) fn second_windows(&self) -> Vec<SurfaceId> {
        self.windows
            .iter()
            .filter_map(|window| window.surface)
            .collect()
    }
}
