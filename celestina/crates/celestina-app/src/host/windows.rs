//! The second toplevel windows of an app (a phone mirror): opened from a
//! handler, drawn from `App::window_view`, their input handed to the app raw.

use std::{rc::Rc, time::Instant};

use celestina_paint::Rect;
use celestina_ui::{Key, Tree};
use celestina_wayland::{FrameCx, InputEvent, SurfaceId, WindowSpec};

use super::{app_cx, Backdrop, Host, Layer, Look, Surfaces};
use crate::app::{App, Effects, ImageCx, PointerPhase, RawInput, SecondWindowSpec, WindowId};

/// A second window the app opened.
pub(super) struct SecondWindow {
    pub(super) id: WindowId,
    /// `None` when the compositor could not make it.
    pub(super) surface: Option<SurfaceId>,
    pub(super) content: Layer,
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
                content: Layer::new(self.appearance.reduced_motion, &self.theme),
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

    /// Asks a frame of the second window `id` alone: its video has a new
    /// picture, which the other surfaces do not show.
    pub(super) fn redraw_second_window(&mut self, id: WindowId, ops: &mut impl Surfaces) {
        let surface = self
            .windows
            .iter()
            .find(|window| window.id == id)
            .and_then(|window| window.surface);
        if let Some(surface) = surface {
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
        let surface = self
            .windows
            .iter()
            .find(|window| window.id == id)
            .and_then(|window| window.surface);
        if let Some(surface) = surface {
            ops.set_surface_title(surface, title);
        }
    }

    /// One input event of the second window at `at`: a close request goes
    /// to [`App::window_closed`] and the window is destroyed; the rest
    /// reaches [`App::window_input`] raw.
    pub(super) fn handle_window_input(&mut self, at: usize, ev: InputEvent, fx: &mut dyn Effects) {
        let id = self.windows[at].id;
        if ev == InputEvent::CloseRequested {
            self.asks
                .surfaces
                .push(crate::app::SurfaceAsk::CloseWindow(id));
            self.app.window_closed(
                id,
                &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
            );
            return;
        }
        if let Some(raw) = raw(&ev) {
            self.app.window_input(
                id,
                raw,
                &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal),
            );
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
        let look = Look::of(&self.theme, self.appearance, false, size);
        let app = &self.app;
        let window = &mut self.windows[at];
        let id = window.id;
        let view = window
            .content
            .build(&look, now, |cx| app.window_view(id, cx))
            .unwrap_or_else(|| celestina_ui::view::col(Key::named("celestina-app-no-window-view")));
        let changed = window.content.apply(view, now);
        lay_out(&mut window.content.tree);
        if let Some(fault) = window.content.tree.take_fault() {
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
        self.video_step(painter, cx, Some(id));
        self.app.images(&mut ImageCx::new(painter));
        let again = self.tick(now);
        let changed = self.prepare_window(at, size, now, |tree| {
            tree.layout(size, painter.text(), dpr);
        });
        let content = &mut self.windows[at].content;
        painter.begin(size, dpr, false);
        Backdrop::of(&self.theme, false, size).paint(painter, size);
        content.tree.paint(painter, now);
        painter.end();
        cx.ctl.set_input_region(&[Rect::whole(size)]);
        if again || changed || content.is_animating(now) {
            cx.ctl.request_redraw();
        }
        if let Some(wait) = content.tree.ambient_wait(now) {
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
        mut measure: impl FnMut(&str, &celestina_paint::TextStyle, Option<f32>) -> (f32, f32),
    ) -> bool {
        let Some(at) = self.second_window_at(surface) else {
            return false;
        };
        self.prepare_window(at, size, now, |tree| {
            tree.layout_measured(size, &mut measure);
        })
    }

    /// The tree of the second window on `surface`.
    #[cfg(test)]
    pub(crate) fn window_tree(&self, surface: SurfaceId) -> Option<&Tree> {
        self.second_window_at(surface)
            .map(|at| &self.windows[at].content.tree)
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
