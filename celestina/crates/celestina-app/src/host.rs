//! The window host: the runtime's [`Shell`] of one app window. It owns the
//! window's [`Tree`], its [`Interaction`] and the process's [`Painter`]
//! (made on the first frame, as the greeter makes its own).
//!
//! Each frame builds the app's view, applies and lays it out, paints the
//! backdrop and then the tree, and asks for the next frame while the tree
//! animates. Input reaches the tree through `Interaction`, and every
//! [`UiEvent`] goes to [`App::event`]; before that the host takes the
//! shortcut table, and Ctrl+C and Ctrl+X on a focused text field with a
//! selection. The close request goes to [`App::close_requested`] and the
//! window's state sets [`ViewCx::activated`].
//!
//! What the host does to the window (redraw, quit, title, activation,
//! clipboard) goes through [`Effects`], so the tests drive it with
//! synthetic input and record the effects without a compositor.
#![forbid(unsafe_code)]

use std::{cell::Cell, rc::Rc, time::Instant};

use celestina_paint::{Color, IconThemes, Painter, Rect, TextSystem, Theme};
use celestina_settings::Appearance;
use celestina_tokens::{border, radius};
use celestina_ui::{EditOp, FieldId, Interaction, Key, Tree, UiEvent, View, ViewKind};
use celestina_wayland::{
    FrameCx, InputEvent, OutputEvent, RuntimeCtl, Shell, SurfaceCtl, SurfaceId, WindowSpec,
};

use crate::app::{App, AppCx, Effects, HostMessage, Shortcut, TickCx, ViewCx, WindowOptions};
use crate::appearance::Reading;
use crate::error::AppError;

/// `XKB_KEY_c` and `XKB_KEY_C`: with Ctrl, copy.
const XKB_KEY_LOWER_C: u32 = 0x63;
const XKB_KEY_UPPER_C: u32 = 0x43;
/// `XKB_KEY_x` and `XKB_KEY_X`: with Ctrl, cut.
const XKB_KEY_LOWER_X: u32 = 0x78;
const XKB_KEY_UPPER_X: u32 = 0x58;

/// The window's background, under the tree: a rectangle filled with the
/// window tint (over the compositor's blur) or the opaque fallback, and the
/// window's hairline inset half its width at the window radius less that
/// half, so its outer edge follows the corner niri clips.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Backdrop {
    /// The whole window's fill.
    pub fill: Color,
    /// The hairline's colour.
    pub edge: Color,
    /// The rectangle the hairline is centred on.
    pub edge_rect: Rect,
    /// The hairline's width.
    pub width: f32,
    /// The hairline's corner radius.
    pub radius: f32,
}

impl Backdrop {
    /// The backdrop of a window of logical `size`: the tint follows
    /// `blur_available`, nothing else does.
    pub(crate) fn of(theme: &Theme, blur_available: bool, size: (f32, f32)) -> Backdrop {
        let width = border::HAIRLINE;
        let inset = width / 2.0;
        Backdrop {
            fill: if blur_available {
                theme.compositor_glass_tint
            } else {
                theme.glass_fallback
            },
            edge: theme.hairline_window,
            edge_rect: Rect {
                x: inset,
                y: inset,
                w: (size.0 - width).max(0.0),
                h: (size.1 - width).max(0.0),
            },
            width,
            radius: radius::WINDOW - inset,
        }
    }

    fn paint(&self, painter: &mut Painter, size: (f32, f32)) {
        painter.fill_rounded(Rect::whole(size), 0.0, self.fill);
        painter.stroke_rounded(self.edge_rect, self.radius, self.width, self.edge);
    }
}

/// The window's effects through the control of its surface.
impl Effects for SurfaceCtl<'_> {
    fn redraw(&mut self) {
        self.request_redraw();
    }
    fn quit(&mut self) {
        self.stop();
    }
    fn set_title(&mut self, title: &str) {
        SurfaceCtl::set_title(self, title);
    }
    fn activate(&mut self) {
        self.request_activation();
    }
    fn copy(&mut self, text: String) -> bool {
        self.set_clipboard_text(text)
    }
}

/// The window's effects from a worker's message, where the runtime's
/// control is at hand and the window is reached through it.
struct RuntimeFx<'a, 'b> {
    ctl: &'a mut RuntimeCtl<'b>,
    window: Option<SurfaceId>,
}

impl RuntimeFx<'_, '_> {
    fn window(&mut self) -> Option<SurfaceCtl<'_>> {
        self.window.and_then(|id| self.ctl.surface(id))
    }
}

impl Effects for RuntimeFx<'_, '_> {
    fn redraw(&mut self) {
        if let Some(mut window) = self.window() {
            window.request_redraw();
        }
    }
    fn quit(&mut self) {
        self.ctl.stop();
    }
    fn set_title(&mut self, title: &str) {
        if let Some(mut window) = self.window() {
            window.set_title(title);
        }
    }
    fn activate(&mut self) {
        if let Some(mut window) = self.window() {
            window.request_activation();
        }
    }
    fn copy(&mut self, text: String) -> bool {
        self.window()
            .is_some_and(|mut window| window.set_clipboard_text(text))
    }
}

/// One app window.
pub(crate) struct Host<A: App> {
    app: A,
    spec: WindowSpec,
    shortcuts: Vec<Shortcut>,
    /// The theme at text scale 1.
    base: Theme,
    /// The theme at the appearance's text scale.
    theme: Theme,
    appearance: Appearance,
    activated: bool,
    tree: Tree,
    interaction: Interaction,
    /// The view last applied, which the tree was last laid out from: the
    /// focused node's kind is read from it, and a tick reads its layout.
    /// `None` before the first frame.
    view: Option<View>,
    /// A focus the app asked for that the tree could not take yet.
    focus: Option<Key>,
    /// The logical size and scale of the last layout.
    geometry: Option<((f32, f32), f32)>,
    /// The theme was rescaled since the last layout.
    rescaled: bool,
    window: Option<SurfaceId>,
    /// The fonts until the painter takes them.
    fonts: Option<TextSystem>,
    painter: Option<Painter>,
    /// Where a failure that stops the loop is told to `run`.
    failure: Rc<Cell<Option<AppError>>>,
}

impl<A: App> Host<A> {
    pub(crate) fn new(
        app: A,
        options: &WindowOptions,
        appearance: Appearance,
        fonts: Option<TextSystem>,
        failure: Rc<Cell<Option<AppError>>>,
    ) -> Host<A> {
        let base = Theme::dark();
        let theme = base.scaled(appearance.text_scale.factor());
        Host {
            app,
            spec: options.window_spec(),
            shortcuts: options.shortcuts.clone(),
            tree: Tree::new(appearance.reduced_motion, &theme),
            interaction: Interaction::new(),
            base,
            theme,
            appearance,
            activated: false,
            view: None,
            focus: None,
            geometry: None,
            rescaled: false,
            window: None,
            fonts,
            painter: None,
            failure,
        }
    }

    /// Keeps the first failure for `run` to return.
    fn fail(&self, error: AppError) {
        let first = self.failure.take().unwrap_or(error);
        self.failure.set(Some(first));
    }

    /// Builds the app's view at `size` and applies it, then gives the
    /// focus the app asked for to a node the view now shows (a request for
    /// a node it does not show waits for a later view). Whether the view
    /// differs from the one before.
    fn rebuild(&mut self, size: (f32, f32), now: Instant) -> bool {
        let cx = ViewCx {
            theme: &self.theme,
            size,
            text_scale: self.appearance.text_scale.factor() as f32,
            reduced_motion: self.appearance.reduced_motion,
            activated: self.activated,
        };
        let view = self.app.view(&cx);
        let changed = self.view.as_ref() != Some(&view);
        self.view = Some(view.clone());
        self.tree.apply(view, now);
        if let Some(key) = self.focus {
            if self.interaction.focus_key(&mut self.tree, key) {
                self.focus = None;
            }
        }
        changed
    }

    /// What a frame does before painting: the tick (over the last layout),
    /// [`Host::rebuild`] and `lay_out` at `size` and `scale`. Whether one
    /// more frame is due: the tick asked for it, or what the layout depends
    /// on changed in this frame (the view, the size, the scale or the
    /// theme's text scale), so the next tick reads the new layout. A frame
    /// that changed none of them asks for nothing.
    fn prepare(
        &mut self,
        size: (f32, f32),
        scale: f32,
        now: Instant,
        lay_out: impl FnOnce(&mut Tree),
    ) -> bool {
        let again = self.tick(now);
        let changed = self.rebuild(size, now);
        lay_out(&mut self.tree);
        let moved = self.geometry.replace((size, scale)) != Some((size, scale));
        let rescaled = std::mem::take(&mut self.rescaled);
        again || changed || moved || rescaled
    }

    /// [`Host::prepare`] at scale 1 with `measure` instead of the painter's
    /// text system.
    #[cfg(test)]
    pub(crate) fn lay_out_measured(
        &mut self,
        size: (f32, f32),
        now: Instant,
        measure: impl FnMut(&str, &celestina_paint::TextStyle, Option<f32>) -> (f32, f32),
    ) -> bool {
        self.prepare(size, 1.0, now, |tree| tree.layout_measured(size, measure))
    }

    /// Runs the app's tick at `now` over the last layout; whether it asked
    /// for another frame.
    fn tick(&mut self, now: Instant) -> bool {
        let mut cx = TickCx::new(
            now,
            self.appearance.reduced_motion,
            &self.tree,
            self.view.as_ref(),
        );
        self.app.tick(&mut cx);
        cx.wants_redraw()
    }

    /// One input event of the window.
    pub(crate) fn handle_input(&mut self, ev: InputEvent, fx: &mut dyn Effects, now: Instant) {
        match ev {
            InputEvent::CloseRequested => {
                self.app
                    .close_requested(&mut AppCx::new(fx, &mut self.focus));
                self.take_focus(fx);
            }
            // `tiled` is not read: niri keeps reporting it for a window
            // toggled to floating.
            InputEvent::WindowState(state) => {
                if state.activated != self.activated {
                    self.activated = state.activated;
                    fx.redraw();
                }
            }
            InputEvent::PointerMotion { .. }
            | InputEvent::PointerPress { .. }
            | InputEvent::PointerRelease { .. }
            | InputEvent::PointerLeave
            | InputEvent::Axis { .. } => {
                let before = self.tree.highlight();
                let events = self.interaction.pointer(&mut self.tree, &ev, now);
                self.deliver(events, before, fx);
            }
            InputEvent::Key { .. }
            | InputEvent::KeyRepeat { .. }
            | InputEvent::FocusLost
            | InputEvent::Preedit { .. }
            | InputEvent::CommitText(_)
            | InputEvent::Paste(_) => {
                if let Some(id) = self.shortcut_of(&ev) {
                    self.app.shortcut(id, &mut AppCx::new(fx, &mut self.focus));
                    self.take_focus(fx);
                    return;
                }
                if self.clipboard_key(&ev, fx) {
                    return;
                }
                let before = self.tree.highlight();
                let events = self.interaction.key(&mut self.tree, &ev);
                self.deliver(events, before, fx);
            }
            InputEvent::Modifiers(_)
            | InputEvent::FocusEnter { .. }
            | InputEvent::PopupClosed { .. } => {}
        }
    }

    /// Hands `events` to the app, and redraws when there were any or the
    /// highlight moved from `before`.
    fn deliver(
        &mut self,
        events: Vec<UiEvent>,
        before: celestina_ui::Highlight,
        fx: &mut dyn Effects,
    ) {
        let changed = !events.is_empty() || self.tree.highlight() != before;
        for event in events {
            self.app.event(event, &mut AppCx::new(fx, &mut self.focus));
        }
        self.take_focus(fx);
        if changed {
            fx.redraw();
        }
    }

    /// Gives a focus the app asked for to its node when the tree shows it;
    /// else it waits for the next view.
    fn take_focus(&mut self, fx: &mut dyn Effects) {
        if let Some(key) = self.focus {
            if self.interaction.focus_key(&mut self.tree, key) {
                self.focus = None;
                fx.redraw();
            }
        }
    }

    /// The id of the shortcut a key press fires, if one does.
    fn shortcut_of(&self, ev: &InputEvent) -> Option<u16> {
        let InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        } = ev
        else {
            return None;
        };
        if modifiers.logo {
            return None;
        }
        self.shortcuts
            .iter()
            .find(|s| {
                s.keysym == *keysym
                    && s.ctrl == modifiers.ctrl
                    && s.shift == modifiers.shift
                    && s.alt == modifiers.alt
            })
            .map(|s| s.id)
    }

    /// Ctrl+C and Ctrl+X on the focused text field while it has a
    /// selection: the selected text is offered to the clipboard and, for a
    /// cut whose offer was taken, deleted. Whether the key was taken here.
    fn clipboard_key(&mut self, ev: &InputEvent, fx: &mut dyn Effects) -> bool {
        let InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        } = ev
        else {
            return false;
        };
        if !modifiers.ctrl || modifiers.shift || modifiers.alt || modifiers.logo {
            return false;
        }
        let cut = match *keysym {
            XKB_KEY_LOWER_C | XKB_KEY_UPPER_C => false,
            XKB_KEY_LOWER_X | XKB_KEY_UPPER_X => true,
            _ => return false,
        };
        let Some(id) = self.focused_field() else {
            return false;
        };
        let Some(selected) = self.tree.field(id).and_then(|field| {
            let range = field.selection()?;
            field.text().get(range).map(str::to_owned)
        }) else {
            return false;
        };
        if fx.copy(selected) && cut {
            let edited = self
                .tree
                .field_mut(id)
                .is_some_and(|field| field.edit(EditOp::Backspace));
            if edited {
                let before = self.tree.highlight();
                self.deliver(vec![UiEvent::FieldChanged(id)], before, fx);
            }
        }
        true
    }

    /// The text field that has the keyboard focus: the focused node's path
    /// of keys, followed through the view last applied. A `SecretField` is
    /// never one: the tree holds no secret.
    fn focused_field(&self) -> Option<FieldId> {
        let mut path = Vec::new();
        let mut node = self.tree.highlight().focused;
        while let Some(id) = node {
            path.push(self.tree.key_of(id));
            node = self.tree.parent_of(id);
        }
        let mut keys = path.iter().rev();
        let mut view = self.view.as_ref().filter(|v| keys.next() == Some(&v.key))?;
        for key in keys {
            view = view.children.iter().find(|child| child.key == *key)?;
        }
        match view.kind {
            ViewKind::Field { id, .. } => Some(id),
            _ => None,
        }
    }

    /// The appearance follower read the file: a new text scale or reduced
    /// motion rescales the theme and redraws; an unreadable file keeps the
    /// last values.
    pub(crate) fn appearance(&mut self, reading: Reading, fx: &mut dyn Effects) {
        let Reading::Read(appearance) = reading else {
            return;
        };
        let changed = appearance.text_scale != self.appearance.text_scale
            || appearance.reduced_motion != self.appearance.reduced_motion;
        self.appearance = appearance;
        if !changed {
            return;
        }
        // As the shell does: the dark theme at the file's text scale.
        self.theme = self.base.scaled(appearance.text_scale.factor());
        self.rescaled = true;
        self.tree.set_theme(&self.theme);
        self.tree.set_reduced_motion(appearance.reduced_motion);
        if let Some(painter) = self.painter.as_mut() {
            painter.set_theme(self.theme.clone());
        }
        fx.redraw();
    }

    /// The painter, made on the first frame. `false` when it cannot be
    /// made: the loop is then stopping.
    fn ensure_painter(&mut self, cx: &FrameCx<'_>) -> bool {
        if self.painter.is_some() {
            return true;
        }
        let Some(fonts) = self.fonts.take() else {
            // It failed once and the loop is stopping.
            return false;
        };
        // The suite's own icons only, as the greeter: no desktop setting is
        // read and no program runs to find an icon theme.
        match Painter::with_icon_themes(
            cx.proc_address,
            self.theme.clone(),
            fonts,
            IconThemes::SuiteOnly,
        ) {
            Ok(painter) => {
                self.painter = Some(painter);
                true
            }
            Err(error) => {
                self.fail(AppError::Paint(error));
                cx.stop();
                false
            }
        }
    }
}

impl<A: App> Shell for Host<A> {
    type Message = HostMessage<A::Message>;

    fn output(&mut self, _ev: OutputEvent, _ctl: &mut RuntimeCtl<'_>) {}

    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        if !self.ensure_painter(cx) {
            return;
        }
        let Some(mut painter) = self.painter.take() else {
            return;
        };
        let (now, size, dpr) = (cx.now, cx.size, cx.scale as f32);
        // The tick runs before the view: the tree still holds the last
        // layout.
        let again = self.prepare(size, dpr, now, |tree| {
            tree.layout(size, painter.text(), dpr);
        });
        if let Some(fault) = self.tree.take_fault() {
            tracing::warn!(%fault, "layout fault");
        }
        if cx.blur_available {
            cx.ctl.set_blur_region(&[Rect::whole(size)]);
        }
        painter.begin(size, dpr, cx.blur_available);
        Backdrop::of(&self.theme, cx.blur_available, size).paint(&mut painter, size);
        self.tree.paint(&mut painter, now);
        painter.end();
        self.painter = Some(painter);
        if again || self.tree.is_animating(now) {
            cx.ctl.request_redraw();
        }
        if let Some(wait) = self.tree.ambient_wait(now) {
            cx.ctl.redraw_after(wait);
        }
    }

    fn input(&mut self, ev: InputEvent, ctl: &mut SurfaceCtl<'_>) {
        self.handle_input(ev, ctl, Instant::now());
    }

    fn message(&mut self, msg: Self::Message, ctl: &mut RuntimeCtl<'_>) {
        match msg {
            HostMessage::Start => match ctl.create_window(self.spec.clone()) {
                Ok(id) => self.window = Some(id),
                Err(error) => {
                    self.fail(AppError::Runtime(error));
                    ctl.stop();
                }
            },
            HostMessage::Appearance(reading) => {
                let window = self.window;
                self.appearance(reading, &mut RuntimeFx { ctl, window });
            }
            HostMessage::App(msg) => {
                let window = self.window;
                let mut fx = RuntimeFx { ctl, window };
                self.app
                    .message(msg, &mut AppCx::new(&mut fx, &mut self.focus));
                self.take_focus(&mut fx);
            }
        }
    }
}

#[cfg(test)]
mod tests;
