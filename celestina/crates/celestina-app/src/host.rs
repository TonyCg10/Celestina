//! The window host: the runtime's [`Shell`] of one app window. It owns the
//! window's [`Tree`], its [`Interaction`] and the process's [`Painter`]
//! (made on the first frame, as the greeter makes its own).
//!
//! Each frame builds the app's view, applies and lays it out, paints the
//! backdrop and then the tree, and asks for the next frame while the tree
//! animates. Input reaches the tree through `Interaction`, and every
//! [`UiEvent`] goes to [`App::event`]; before that the host takes the
//! shortcut table, the keys of a focused password field ([`App::secret`]),
//! and Ctrl+C, Ctrl+X and Ctrl+V on a focused text field. The close request
//! goes to [`App::close_requested`] and the window's state sets
//! [`ViewCx::activated`]. The input method is on while a text field has the
//! focus, and the pointer is a text cursor over a text or password field.
//!
//! What the host does to the window (redraw, quit, title, activation,
//! clipboard, input method, cursor) goes through [`Effects`], so the tests
//! drive it with synthetic input and record the effects without a
//! compositor.
#![forbid(unsafe_code)]

use std::{cell::Cell, rc::Rc, time::Instant};

use celestina_paint::{Color, IconThemes, Painter, Rect, TextSystem, Theme};
use celestina_settings::Appearance;
use celestina_tokens::{border, radius};
use celestina_ui::{
    EditOp, FieldId, Interaction, Key, NodeId, SecretKey, Tree, UiEvent, View, ViewKind, BTN_LEFT,
};
use celestina_wayland::{
    CursorShape, FrameCx, InputEvent, OutputEvent, RuntimeCtl, Shell, SurfaceCtl, SurfaceId,
    WindowSpec,
};

use crate::app::{App, AppCx, Effects, HostMessage, Shortcut, TickCx, ViewCx, WindowOptions};
use crate::appearance::Reading;
use crate::error::AppError;
use crate::motion::{LitKeys, Motions, Slide};
use crate::secret::discard;

/// `XKB_KEY_c` and `XKB_KEY_C`: with Ctrl, copy.
const XKB_KEY_LOWER_C: u32 = 0x63;
const XKB_KEY_UPPER_C: u32 = 0x43;
/// `XKB_KEY_x` and `XKB_KEY_X`: with Ctrl, cut.
const XKB_KEY_LOWER_X: u32 = 0x78;
const XKB_KEY_UPPER_X: u32 = 0x58;
/// `XKB_KEY_v` and `XKB_KEY_V`: with Ctrl, paste.
const XKB_KEY_LOWER_V: u32 = 0x76;
const XKB_KEY_UPPER_V: u32 = 0x56;
/// `XKB_KEY_Left` and `XKB_KEY_Right`: they walk a group of options.
const XKB_KEY_LEFT: u32 = 0xff51;
const XKB_KEY_RIGHT: u32 = 0xff53;
/// The other keys of a slider: `XKB_KEY_Up`, `XKB_KEY_Down`, `XKB_KEY_Home`,
/// `XKB_KEY_End`, `XKB_KEY_Page_Up` and `XKB_KEY_Page_Down`.
const XKB_KEY_UP: u32 = 0xff52;
const XKB_KEY_DOWN: u32 = 0xff54;
const XKB_KEY_HOME: u32 = 0xff50;
const XKB_KEY_END: u32 = 0xff57;
const XKB_KEY_PAGE_UP: u32 = 0xff55;
const XKB_KEY_PAGE_DOWN: u32 = 0xff56;
/// `XKB_KEY_Return`, `XKB_KEY_KP_Enter` and `XKB_KEY_space`: the keys that
/// activate a focused node.
const XKB_KEY_RETURN: u32 = 0xff0d;
const XKB_KEY_KP_ENTER: u32 = 0xff8d;
const XKB_KEY_SPACE: u32 = 0x20;
/// Tab, and Shift+Tab's `ISO_Left_Tab`: they leave a password field.
const XKB_KEY_TAB: u32 = 0xff09;
const XKB_KEY_ISO_LEFT_TAB: u32 = 0xfe20;

/// What Ctrl and a Latin letter do to the focused text field.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Clip {
    Copy,
    Cut,
    Paste,
}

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
                theme.compositor_glass_fallback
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
    fn paste(&mut self) {
        self.request_paste();
    }
    fn set_text_input(&mut self, enabled: bool) {
        self.set_text_input_enabled(enabled);
    }
    fn set_text_input_rect(&mut self, rect: Rect) {
        SurfaceCtl::set_text_input_rect(self, rect);
    }
    fn set_cursor(&mut self, shape: CursorShape) {
        SurfaceCtl::set_cursor(self, shape);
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
    fn paste(&mut self) {
        if let Some(mut window) = self.window() {
            window.request_paste();
        }
    }
    fn set_text_input(&mut self, enabled: bool) {
        if let Some(mut window) = self.window() {
            window.set_text_input_enabled(enabled);
        }
    }
    fn set_text_input_rect(&mut self, rect: Rect) {
        if let Some(mut window) = self.window() {
            window.set_text_input_rect(rect);
        }
    }
    fn set_cursor(&mut self, shape: CursorShape) {
        if let Some(mut window) = self.window() {
            window.set_cursor(shape);
        }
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
    /// The input method was last turned on (it starts off).
    text_input: bool,
    /// What the controls of the view glide with, between frames.
    motions: Motions,
    /// The slider the pointer drags and the level it last asked for.
    sliding: Option<(Key, u8)>,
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
            text_input: false,
            motions: Motions::default(),
            sliding: None,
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
            now,
            lit: LitKeys::of(&self.tree, self.tree.highlight()),
            motions: &self.motions,
        };
        self.motions.begin();
        let view = self.app.view(&cx);
        self.motions.end();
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

    /// Whether the tree or a control's gliding value moves at `now`.
    pub(crate) fn is_animating(&self, now: Instant) -> bool {
        self.tree.is_animating(now) || self.motions.is_animating(now)
    }

    /// The window's tree, as last laid out.
    #[cfg(test)]
    pub(crate) fn tree(&self) -> &Tree {
        &self.tree
    }

    #[cfg(test)]
    pub(crate) fn app(&self) -> &A {
        &self.app
    }

    /// The root of the view last built; `None` before the first frame.
    #[cfg(test)]
    pub(crate) fn view(&self) -> Option<&View> {
        self.view.as_ref()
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
        self.input_event(ev, fx, now);
        self.sync_text_input(fx);
    }

    fn input_event(&mut self, ev: InputEvent, fx: &mut dyn Effects, now: Instant) {
        match ev {
            InputEvent::CloseRequested => {
                self.app
                    .close_requested(&mut AppCx::new(fx, &mut self.focus, &mut self.tree));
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
                let events = self.slide_pointer(&ev, events);
                self.focus_clicked_secret(&events);
                self.deliver(events, before, fx);
                let shape = self.cursor();
                fx.set_cursor(shape);
            }
            InputEvent::Key { .. }
            | InputEvent::KeyRepeat { .. }
            | InputEvent::FocusLost
            | InputEvent::Preedit { .. }
            | InputEvent::CommitText(_)
            | InputEvent::Paste(_) => self.key(ev, fx),
            InputEvent::Modifiers(_)
            | InputEvent::FocusEnter { .. }
            | InputEvent::PopupClosed { .. } => {}
        }
    }

    /// A keyboard event: the shortcut table, then a focused password field,
    /// then the clipboard keys of a focused text field, then the tree.
    fn key(&mut self, ev: InputEvent, fx: &mut dyn Effects) {
        let secret = self.focused_secret();
        if let Some(id) = self.shortcut_of(&ev) {
            if secret.is_some() {
                discard(ev);
            }
            self.app
                .shortcut(id, &mut AppCx::new(fx, &mut self.focus, &mut self.tree));
            self.take_focus(fx);
            return;
        }
        if let Some(key) = secret {
            self.secret_key(key, ev, fx);
            return;
        }
        if self.clipboard_key(&ev, fx) || self.group_key(&ev, fx) || self.slide_key(&ev, fx) {
            return;
        }
        let before = self.tree.highlight();
        let events = self.interaction.key(&mut self.tree, &ev);
        self.deliver(events, before, fx);
    }

    /// A keyboard event while the password field keyed `key` has the focus:
    /// the field spends it, as the shell's prompts hand theirs every key.
    /// Tab and the keyboard leaving also reach the tree, which moves or
    /// clears the focus. Enter on a non-empty secret is `Activate(key)` and
    /// Escape is `Escape`; an edit, and a wipe, call `App::secret_changed`.
    fn secret_key(&mut self, key: Key, ev: InputEvent, fx: &mut dyn Effects) {
        let before = self.tree.highlight();
        let leaves = matches!(
            ev,
            InputEvent::FocusLost
                | InputEvent::Key {
                    keysym: XKB_KEY_TAB | XKB_KEY_ISO_LEFT_TAB,
                    pressed: true,
                    ..
                }
        );
        let mut events = if leaves {
            self.interaction.key(&mut self.tree, &ev)
        } else {
            Vec::new()
        };
        let Some(input) = self.app.secret(key) else {
            discard(ev);
            return;
        };
        let was_empty = input.is_empty();
        let outcome = input.handle(ev);
        let wiped = !was_empty && input.is_empty();
        match outcome {
            SecretKey::Submit => events.push(UiEvent::Activate(key)),
            SecretKey::Cancel => events.push(UiEvent::Escape),
            SecretKey::Edited | SecretKey::Refused | SecretKey::Ignored => {}
        }
        if outcome == SecretKey::Edited || wiped {
            self.app
                .secret_changed(key, &mut AppCx::new(fx, &mut self.focus, &mut self.tree));
            fx.redraw();
        }
        self.deliver(events, before, fx);
    }

    /// The pointer on a slider (`ViewCx::slides`): a left press on one
    /// starts a drag, which asks for the level under the pointer then and at
    /// every motion until the release, wherever the pointer goes. `events`
    /// are the tree's for the same input; the slider's own click is taken
    /// out of them and its level changes are added.
    fn slide_pointer(&mut self, ev: &InputEvent, mut events: Vec<UiEvent>) -> Vec<UiEvent> {
        let x = match *ev {
            InputEvent::PointerPress {
                x,
                button: BTN_LEFT,
                ..
            } => {
                let pressed = self.tree.highlight().pressed.map(|id| self.tree.key_of(id));
                self.sliding =
                    pressed.and_then(|key| self.motions.slide(key).map(|slide| (key, slide.level)));
                x
            }
            InputEvent::PointerMotion { x, .. } => x,
            // The button that started the drag ends it.
            InputEvent::PointerRelease {
                button: BTN_LEFT, ..
            }
            | InputEvent::PointerLeave => {
                if let Some((key, _)) = self.sliding.take() {
                    events.retain(|event| *event != UiEvent::Click(key));
                }
                return events;
            }
            _ => return events,
        };
        let Some((key, last)) = self.sliding else {
            return events;
        };
        let (Some(slide), Some(node)) = (self.motions.slide(key), self.tree.node_by_key(key))
        else {
            self.sliding = None;
            return events;
        };
        let rect = self.tree.rect(node);
        let level = slide.level_at(x, rect.x, rect.w);
        if level != last {
            self.sliding = Some((key, level));
            events.push(UiEvent::SliderChanged(key, level));
        }
        events
    }

    /// The keys of a focused slider (`ViewCx::slides`), with no modifier:
    /// the arrows step its level, Page Up and Page Down move it a tenth of
    /// its range, Home and End take it to its ends; Enter and Space are
    /// taken and do nothing. Whether the key was taken here.
    fn slide_key(&mut self, ev: &InputEvent, fx: &mut dyn Effects) -> bool {
        let (InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        }
        | InputEvent::KeyRepeat {
            keysym, modifiers, ..
        }) = ev
        else {
            return false;
        };
        if modifiers.ctrl || modifiers.shift || modifiers.alt || modifiers.logo {
            return false;
        }
        let Some(focused) = self.tree.highlight().focused else {
            return false;
        };
        let key = self.tree.key_of(focused);
        let Some(slide) = self.motions.slide(key) else {
            return false;
        };
        let page = (slide.max / 10).max(1);
        let at = slide.level.min(slide.max);
        let level = match *keysym {
            XKB_KEY_LEFT | XKB_KEY_DOWN => at.saturating_sub(1),
            XKB_KEY_RIGHT | XKB_KEY_UP => at.saturating_add(1),
            XKB_KEY_PAGE_DOWN => at.saturating_sub(page),
            XKB_KEY_PAGE_UP => at.saturating_add(page),
            XKB_KEY_HOME => 0,
            XKB_KEY_END => slide.max,
            // A slider has nothing to activate: the keys end here.
            XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE => at,
            _ => return false,
        }
        .min(slide.max);
        if level != at {
            // The next key may come before the next view: it steps from here.
            self.motions.set_slide(key, Slide { level, ..slide });
            let was = self.tree.highlight();
            self.deliver(vec![UiEvent::SliderChanged(key, level)], was, fx);
        }
        true
    }

    /// Left and Right, with no modifier, on a focused node the last view put
    /// in a group (`ViewCx::neighbours`): the focus moves to the node beside
    /// it and the app is told that node was activated; at an end of the
    /// group nothing moves. Whether the key was taken here.
    fn group_key(&mut self, ev: &InputEvent, fx: &mut dyn Effects) -> bool {
        let InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        } = ev
        else {
            return false;
        };
        if modifiers.ctrl || modifiers.shift || modifiers.alt || modifiers.logo {
            return false;
        }
        let Some(focused) = self.tree.highlight().focused else {
            return false;
        };
        let Some((before, after)) = self.motions.neighbours(self.tree.key_of(focused)) else {
            return false;
        };
        let beside = match *keysym {
            XKB_KEY_LEFT => before,
            XKB_KEY_RIGHT => after,
            _ => return false,
        };
        if let Some(key) = beside {
            let was = self.tree.highlight();
            if self.interaction.focus_key(&mut self.tree, key) {
                self.deliver(vec![UiEvent::Activate(key)], was, fx);
            }
        }
        true
    }

    /// The key of the focused node when the app shows a password field
    /// there.
    fn focused_secret(&mut self) -> Option<Key> {
        let key = self.tree.key_of(self.tree.highlight().focused?);
        self.app.secret(key).map(|_| key)
    }

    /// A click on a password field gives it the focus, as a press gives a
    /// text field its own.
    fn focus_clicked_secret(&mut self, events: &[UiEvent]) {
        for event in events {
            if let UiEvent::Click(key) = *event {
                if self.app.secret(key).is_some() {
                    self.interaction.focus_key(&mut self.tree, key);
                }
            }
        }
    }

    /// The pointer's shape: a text cursor over a text or password field,
    /// the default elsewhere.
    fn cursor(&mut self) -> CursorShape {
        let Some(node) = self.tree.highlight().hovered else {
            return CursorShape::Default;
        };
        let field = self
            .view_of(node)
            .is_some_and(|view| matches!(view.kind, ViewKind::Field { .. }));
        if field || self.app.secret(self.tree.key_of(node)).is_some() {
            CursorShape::Text
        } else {
            CursorShape::Default
        }
    }

    /// Turns the input method on while a text field has the focus and off
    /// otherwise, sending only a change. A password field never takes it.
    fn sync_text_input(&mut self, fx: &mut dyn Effects) {
        let wanted = self.focused_field().is_some();
        if wanted != self.text_input {
            self.text_input = wanted;
            fx.set_text_input(wanted);
        }
    }

    /// Tells the input method where the focused text field's caret is in the
    /// last layout: a line the field's height tall. Nothing without one.
    pub(crate) fn place_caret(&self, fx: &mut dyn Effects) {
        let Some(node) = self.tree.highlight().focused else {
            return;
        };
        let Some(field) = self.focused_field().and_then(|id| self.tree.field(id)) else {
            return;
        };
        let rect = self.tree.rect(node);
        fx.set_text_input_rect(Rect {
            x: rect.x + field.caret_x() - field.scroll_x(),
            y: rect.y,
            w: 0.0,
            h: rect.h,
        });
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
            self.app
                .event(event, &mut AppCx::new(fx, &mut self.focus, &mut self.tree));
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

    /// Ctrl+C, Ctrl+X and Ctrl+V on the focused text field. With a
    /// selection, a copy offers the selected text to the clipboard and a cut
    /// whose offer was taken deletes it; a paste asks for the clipboard's
    /// text, which comes back as `InputEvent::Paste` and edits the field
    /// through the tree. Whether the key was taken here.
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
        let clip = match *keysym {
            XKB_KEY_LOWER_C | XKB_KEY_UPPER_C => Clip::Copy,
            XKB_KEY_LOWER_X | XKB_KEY_UPPER_X => Clip::Cut,
            XKB_KEY_LOWER_V | XKB_KEY_UPPER_V => Clip::Paste,
            _ => return false,
        };
        let Some(id) = self.focused_field() else {
            return false;
        };
        if clip == Clip::Paste {
            fx.paste();
            return true;
        }
        let Some(selected) = self.tree.field(id).and_then(|field| {
            let range = field.selection()?;
            field.text().get(range).map(str::to_owned)
        }) else {
            return false;
        };
        if fx.copy(selected) && clip == Clip::Cut {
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

    /// The text field that has the keyboard focus. A password field is
    /// never one: the tree holds no secret.
    fn focused_field(&self) -> Option<FieldId> {
        match self.view_of(self.tree.highlight().focused?)?.kind {
            ViewKind::Field { id, .. } => Some(id),
            _ => None,
        }
    }

    /// The view `node` was built from: its path of keys, followed through
    /// the view last applied.
    fn view_of(&self, node: NodeId) -> Option<&View> {
        let mut path = Vec::new();
        let mut node = Some(node);
        while let Some(id) = node {
            path.push(self.tree.key_of(id));
            node = self.tree.parent_of(id);
        }
        let mut keys = path.iter().rev();
        let mut view = self.view.as_ref().filter(|v| keys.next() == Some(&v.key))?;
        for key in keys {
            view = view.children.iter().find(|child| child.key == *key)?;
        }
        Some(view)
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
        // A new view may have taken the focus from a text field.
        self.sync_text_input(&mut cx.ctl);
        self.place_caret(&mut cx.ctl);
        if cx.blur_available {
            cx.ctl.set_blur_region(&[Rect::whole(size)]);
        }
        painter.begin(size, dpr, cx.blur_available);
        Backdrop::of(&self.theme, cx.blur_available, size).paint(&mut painter, size);
        self.tree.paint(&mut painter, now);
        painter.end();
        self.painter = Some(painter);
        if again || self.is_animating(now) {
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
                self.app.message(
                    msg,
                    &mut AppCx::new(&mut fx, &mut self.focus, &mut self.tree),
                );
                self.take_focus(&mut fx);
                self.sync_text_input(&mut fx);
            }
        }
    }
}

#[cfg(test)]
mod tests;
