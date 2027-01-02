//! What a page asked of its window: full screen (threat model 5.3), the
//! hovered link, the page's tooltip, the loading line and its drag. The state lives in each window's
//! `ui.web`; this is what moves the engine and the compositor after it.

use std::time::{Duration, Instant};

use berilo_engine::{DragImage, DragOp, DragStep, ViewId};
use celestina_app::{AppCx, AreaInput, CursorShape, PointerPhase, UiEvent, WindowId};

use super::{page_key, Browser, Host};
use crate::web::{files, fullscreen::NOTICE_FOR, hover::Capsule};

impl<E: Host> Browser<E> {
    /// The page of `view` asked for the screen, or gave it back.
    pub(super) fn page_fullscreen(&mut self, view: ViewId, on: bool, cx: &mut AppCx<'_>) {
        if !on {
            if self.ui.web.fullscreen.view() == Some(view) {
                self.leave_fullscreen(cx);
            } else if self.ui.web.fullscreen.owes_unset(view) {
                set_compositor(self.window, false, cx);
            }
            return;
        }
        let now = Instant::now();
        if self.float_filled(view, now, cx) {
            return;
        }
        let url = self
            .tabs
            .tab_of(view)
            .and_then(|tab| self.profile.tab(tab))
            .map(|tab| tab.url.clone());
        let entered = url.is_some_and(|url| {
            self.active_view() == Some(view)
                && !self.covered()
                && self.ui.web.fullscreen.enter(
                    view,
                    &url,
                    self.guard.fullscreen_gesture(view, now),
                    now,
                )
        });
        if !entered {
            self.engine.exit_fullscreen(view);
            return;
        }
        set_compositor(self.window, true, cx);
        self.wake_after(NOTICE_FOR + Duration::from_millis(20));
        self.redraw_here(cx);
    }

    /// The page of `view` reports the link the pointer or the focus is on.
    pub(super) fn page_status(&mut self, view: ViewId, url: Option<&str>) {
        self.ui.web.glance.link(view, url);
        let lookalike = self.ui.settings_values().lookalike;
        let capsule = url.and_then(|url| Capsule::of(url, self.ui.address().known(), lookalike));
        // A view behind may only take its own back.
        if capsule.is_none() || self.front_view() == Some(view) {
            self.ui.web.hover.link(view, capsule);
        }
    }

    /// The page of `view` started a drag: its picture follows the pointer
    /// in place of what hovering showed.
    pub(super) fn page_drag_started(
        &mut self,
        view: ViewId,
        image: Option<DragImage>,
        cx: &mut AppCx<'_>,
    ) {
        // A glance's page drags nothing: the picture would be placed by the
        // page area underneath.
        if self.tabs.glance().is_some_and(|g| g.view == view) {
            self.engine.drag(view, DragStep::Cancel);
            return;
        }
        self.ui.web.hover.forget(view);
        self.ui.web.drag.start(view, image);
        set_cursor(self.window, CursorShape::Grabbing, cx);
    }

    pub(super) fn page_drag_cursor(&mut self, view: ViewId, op: DragOp, cx: &mut AppCx<'_>) {
        if self.ui.web.drag.cursor(view, op) {
            let shape = if self.ui.web.drag.refused() {
                CursorShape::NotAllowed
            } else {
                CursorShape::Grabbing
            };
            set_cursor(self.window, shape, cx);
        }
    }

    /// True when this window showed the drag.
    pub(super) fn page_drag_ended(&mut self, view: ViewId, cx: &mut AppCx<'_>) -> bool {
        let shown = self.ui.web.drag.end(view);
        if shown {
            set_cursor(self.window, CursorShape::Default, cx);
        }
        shown
    }

    /// Where another app's drag is over the page, in the page's px, while the
    /// page can take it: not one of Berilo's own, and nothing over it.
    fn file_point(&self, cx: &AppCx<'_>) -> Option<(ViewId, f32, f32)> {
        if self.stopped || self.covered() {
            return None;
        }
        let (at, _) = cx.drop_point()?;
        let (x, y) = self.ui.web.files.in_page(at);
        Some((self.active_view()?, x, y))
    }

    fn end_file_hover(&mut self) {
        if let Some(view) = self.ui.web.files.end() {
            self.engine.drag(view, DragStep::Cancel);
        }
    }

    /// Files from another app over the page or dropped on it; true when `ev`
    /// was about them.
    pub(super) fn page_files(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::DropHover { key } => {
                match self.file_point(cx).filter(|_| *key == Some(page_key())) {
                    Some((view, x, y)) => {
                        if let Some(left) = self.ui.web.files.over(view) {
                            self.engine.drag(left, DragStep::Cancel);
                        }
                        self.engine.drag(view, DragStep::FilesOver { x, y });
                    }
                    None => {
                        // Over the page but refused: a late drop is too.
                        if *key == Some(page_key()) {
                            self.ui.web.files.disaim();
                        }
                        self.end_file_hover();
                    }
                }
            }
            UiEvent::Dropped { key, bytes } => {
                self.end_file_hover();
                if let Some((view, x, y)) = self.file_point(cx).filter(|_| *key == page_key()) {
                    let paths = files::named(bytes);
                    if !paths.is_empty() && self.ui.web.files.take_aim(view) {
                        self.guard.input(view, Instant::now());
                        self.engine.drag(view, DragStep::Files { paths, x, y });
                    }
                }
            }
            _ => return false,
        }
        true
    }

    /// Cancels a drag whose page is no longer in front or is covered.
    fn reconcile_drag(&mut self, cx: &mut AppCx<'_>) {
        let front = self.active_view();
        let covered = self.covered();
        if let Some(view) = self.ui.web.drag.stale(front, covered) {
            self.engine.drag(view, DragStep::Cancel);
            self.page_drag_ended(view, cx);
            self.redraw_here(cx);
        }
        if let Some(view) = self.ui.web.files.stale(front, covered) {
            self.engine.drag(view, DragStep::Cancel);
        }
    }

    /// What the input over the page means for its tooltip, capsule and
    /// dragged picture.
    pub(super) fn hover_input(&mut self, ev: &AreaInput, cx: &mut AppCx<'_>) {
        if let AreaInput::Pointer {
            x,
            y,
            phase: PointerPhase::Motion,
        } = ev
        {
            if self.ui.web.drag.moved(*x, *y) {
                self.redraw_here(cx);
            }
        }
        let hover = &mut self.ui.web.hover;
        let changed = match ev {
            AreaInput::Pointer {
                phase: PointerPhase::Leave,
                ..
            } => hover.left(),
            AreaInput::Pointer { x, y, .. } => hover.moved(*x, *y, Instant::now()),
            AreaInput::Button { pressed: true, .. }
            | AreaInput::Key { pressed: true, .. }
            | AreaInput::Wheel { .. } => hover.dismiss(),
            _ => false,
        };
        self.arm_hover();
        if changed {
            self.redraw_here(cx);
        }
    }

    fn arm_hover(&mut self) {
        if let Some(wait) = self.ui.web.hover.arm(Instant::now()) {
            self.wake_after(wait);
        }
    }

    /// Drops the hover of a view no longer in front and shows a tooltip whose
    /// time came.
    fn reconcile_hover(&mut self, cx: &mut AppCx<'_>) {
        let front = self.front_view();
        let went = self.ui.web.hover.keep(front);
        let came = self.ui.web.hover.ripen(Instant::now());
        self.arm_hover();
        if went || came {
            self.redraw_here(cx);
        }
    }

    /// Takes the page and the window out of full screen; whether they were in.
    pub(super) fn leave_fullscreen(&mut self, cx: &mut AppCx<'_>) -> bool {
        let Some(view) = self.ui.web.fullscreen.leave() else {
            return false;
        };
        self.engine.exit_fullscreen(view);
        // Its picture is the full screen's until it paints again.
        self.previews.unpainted.insert(view);
        set_compositor(self.window, false, cx);
        self.redraw_here(cx);
        true
    }

    /// Leaves once the tab in front changed or Berilo has something to show
    /// over the page or in its place.
    pub(super) fn reconcile_fullscreen(&mut self, cx: &mut AppCx<'_>) {
        let front = self.active_view();
        let covered = self.covered();
        if self.ui.web.fullscreen.must_leave(front, covered) {
            self.leave_fullscreen(cx);
        }
    }

    /// The same for every window, after a message that belongs to none; one
    /// still full screen is drawn again, for its notice to go.
    pub(super) fn reconcile_windows(&mut self, cx: &mut AppCx<'_>) {
        let back = self.live_window();
        for window in self.windows() {
            if self.enter(window) {
                self.reconcile_glance(cx);
                self.reconcile_fullscreen(cx);
                self.reconcile_hover(cx);
                self.reconcile_video(cx);
                self.reconcile_drag(cx);
                if self.ui.web.fullscreen.view().is_some() {
                    self.redraw_here(cx);
                }
            }
        }
        self.enter(back);
    }

    /// The compositor's word on `window`.
    pub(super) fn window_filled(&mut self, window: Option<WindowId>, expanded: bool) {
        let back = self.live_window();
        if self.enter(window) {
            if let Some(view) = self.ui.web.fullscreen.drop_out(expanded) {
                self.engine.exit_fullscreen(view);
            }
        }
        self.enter(back);
    }
}

fn set_cursor(window: Option<WindowId>, shape: CursorShape, cx: &mut AppCx<'_>) {
    match window {
        Some(id) => cx.set_window_area_cursor(id, shape),
        None => cx.set_area_cursor(shape),
    }
}

fn set_compositor(window: Option<WindowId>, on: bool, cx: &mut AppCx<'_>) {
    match window {
        Some(id) => cx.set_window_fullscreen(id, on),
        None => cx.set_fullscreen(on),
    }
}
