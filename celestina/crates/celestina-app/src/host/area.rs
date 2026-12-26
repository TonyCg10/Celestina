//! Raw page areas (`view::raw_area`) of the main window and of `Controls` second windows: pointer, wheel, keys and focus go to `App::area_input`.

use std::time::Instant;

use celestina_ui::Key;
use celestina_wayland::{CursorShape, InputEvent};

use super::{app_cx, is_modifier, Effects, Host};
use crate::app::{App, AreaInput, PointerPhase};

/// What the host remembers of the raw areas of a window.
#[derive(Debug, Default)]
pub(super) struct AreaState {
    hover: Option<Key>,
    /// The area a press began on, and the button of it: it hears the pointer
    /// until that button is released.
    capture: Option<(Key, u32)>,
    /// Where the pointer is while an area has it, logical px of the window.
    at: Option<(f32, f32)>,
    /// `None` until the app sets one: the default cursor.
    cursor: Option<CursorShape>,
    /// The area the app was last told has the keyboard.
    told_focus: Option<Key>,
    /// The window's keyboard focus is elsewhere.
    unfocused: bool,
    /// Keycodes whose press fired a shortcut; their repeats and release do
    /// not reach the area.
    swallowed: Vec<u32>,
}

impl AreaState {
    fn active(&self) -> bool {
        self.hover.is_some() || self.capture.is_some()
    }
}

impl<A: App> Host<A> {
    fn area_blocked(&self) -> bool {
        self.menu.is_some()
    }

    fn send_area(&mut self, key: Key, ev: AreaInput, fx: &mut dyn Effects) {
        let cx = &mut app_cx(fx, &mut self.asks, &mut self.layer, &mut self.modal);
        self.app.area_input(key, ev, cx);
        self.settle(fx);
    }

    /// `at` in logical px of the window, from the top left of the area `key`;
    /// `None` once the area is not shown.
    fn area_local(&self, key: Key, at: (f32, f32)) -> Option<(f32, f32)> {
        let (ox, oy) = self.layer.tree.raw_area_origin(key)?;
        Some((at.0 - ox, at.1 - oy))
    }

    fn area_cursor_now(&mut self, fx: &mut dyn Effects) {
        let shape = self.cursor();
        fx.set_cursor(shape);
    }

    /// Takes a pointer event for a raw area when one is under the pointer or
    /// holds a capture; whether it was taken.
    pub(super) fn area_pointer(
        &mut self,
        ev: &InputEvent,
        now: Instant,
        fx: &mut dyn Effects,
    ) -> bool {
        if self.area_blocked() {
            return false;
        }
        if let Some((key, held)) = self.area.capture {
            return self.area_captured(key, held, ev, now, fx);
        }
        if self.on_notice(ev) {
            self.area_leave(fx);
            return false;
        }
        match *ev {
            InputEvent::PointerMotion { x, y } => {
                let Some(key) = self.layer.tree.raw_area_at(x, y, now) else {
                    self.area_leave(fx);
                    return false;
                };
                self.area_enter(key, now, fx);
                self.area_move(key, x, y, fx);
                true
            }
            InputEvent::PointerLeave => {
                self.area_leave(fx);
                false
            }
            InputEvent::PointerPress { x, y, button, .. } => {
                let Some(key) = self.layer.tree.raw_area_at(x, y, now) else {
                    return false;
                };
                self.area_enter(key, now, fx);
                self.area.capture = Some((key, button));
                if self.layer.interaction.focus_key(&mut self.layer.tree, key) {
                    self.sync_area_focus(fx);
                }
                self.area_button(key, button, true, (x, y), fx);
                true
            }
            InputEvent::Axis {
                x,
                y,
                horizontal,
                vertical,
                notches,
            } => {
                let Some(key) = self.layer.tree.raw_area_at(x, y, now) else {
                    return false;
                };
                if let Some((lx, ly)) = self.area_local(key, (x, y)) {
                    let wheel = AreaInput::Wheel {
                        dx: horizontal,
                        dy: vertical,
                        notches,
                        x: lx,
                        y: ly,
                    };
                    self.send_area(key, wheel, fx);
                }
                true
            }
            _ => false,
        }
    }

    /// Whether `ev` falls on what the notice takes the pointer for, which is
    /// drawn over the areas.
    fn on_notice(&self, ev: &InputEvent) -> bool {
        let closes = self.app.notice_closes_on_click();
        match (&self.notice, ev) {
            (
                Some(layer),
                InputEvent::PointerMotion { x, y }
                | InputEvent::PointerPress { x, y, .. }
                | InputEvent::Axis { x, y, .. },
            ) => layer.over(*x, *y, closes),
            _ => false,
        }
    }

    /// Where the pointer is over a raw area.
    pub(super) fn area_pointer_at(&self) -> Option<(f32, f32)> {
        self.area.at
    }

    /// A menu opens over the window: the release of the button an area holds
    /// goes to the menu's surface, so the area gets it now, and the pointer
    /// leaves it, to enter again (and take it off the controls) once the menu
    /// is gone.
    pub(super) fn area_release(&mut self, fx: &mut dyn Effects) {
        if let (Some((key, held)), Some(at)) = (self.area.capture.take(), self.area.at) {
            self.area_button(key, held, false, at, fx);
        }
        self.area_leave(fx);
    }

    fn area_captured(
        &mut self,
        key: Key,
        held: u32,
        ev: &InputEvent,
        now: Instant,
        fx: &mut dyn Effects,
    ) -> bool {
        if self.layer.tree.raw_area_origin(key).is_none() {
            self.area.capture = None;
            self.area.hover = None;
            return false;
        }
        match *ev {
            InputEvent::PointerMotion { x, y } => self.area_move(key, x, y, fx),
            InputEvent::PointerPress { x, y, button, .. } => {
                self.area_button(key, button, true, (x, y), fx)
            }
            InputEvent::PointerRelease { x, y, button, .. } => {
                self.area_button(key, button, false, (x, y), fx);
                if button == held {
                    self.area.capture = None;
                    self.area_after_release(key, (x, y), now, fx);
                }
            }
            InputEvent::Axis {
                x,
                y,
                horizontal,
                vertical,
                notches,
            } => {
                if let Some((lx, ly)) = self.area_local(key, (x, y)) {
                    let wheel = AreaInput::Wheel {
                        dx: horizontal,
                        dy: vertical,
                        notches,
                        x: lx,
                        y: ly,
                    };
                    self.send_area(key, wheel, fx);
                }
            }
            // The compositor keeps the grab; the next release ends it.
            _ => {}
        }
        true
    }

    /// The capture ended with the pointer at `at`: back to the usual hover.
    fn area_after_release(&mut self, key: Key, at: (f32, f32), now: Instant, fx: &mut dyn Effects) {
        if self.layer.tree.raw_area_at(at.0, at.1, now) == Some(key) {
            self.area_cursor_now(fx);
            return;
        }
        self.area_leave(fx);
        let before = self.layer.tree.highlight();
        let motion = InputEvent::PointerMotion { x: at.0, y: at.1 };
        let events = self
            .layer
            .interaction
            .pointer(&mut self.layer.tree, &motion, now);
        self.deliver(events, before, fx);
        self.area_cursor_now(fx);
    }

    fn area_enter(&mut self, key: Key, now: Instant, fx: &mut dyn Effects) {
        if self.area.hover == Some(key) {
            return;
        }
        self.area_leave(fx);
        self.area.hover = Some(key);
        // The controls under the pointer before it came here stop hovering.
        let before = self.layer.tree.highlight();
        let events =
            self.layer
                .interaction
                .pointer(&mut self.layer.tree, &InputEvent::PointerLeave, now);
        self.deliver(events, before, fx);
    }

    fn area_leave(&mut self, fx: &mut dyn Effects) {
        self.area.at = None;
        if let Some(key) = self.area.hover.take() {
            let leave = AreaInput::Pointer {
                x: 0.0,
                y: 0.0,
                phase: PointerPhase::Leave,
            };
            self.send_area(key, leave, fx);
        }
    }

    fn area_move(&mut self, key: Key, x: f32, y: f32, fx: &mut dyn Effects) {
        self.area.at = Some((x, y));
        if let Some((lx, ly)) = self.area_local(key, (x, y)) {
            let motion = AreaInput::Pointer {
                x: lx,
                y: ly,
                phase: PointerPhase::Motion,
            };
            self.send_area(key, motion, fx);
        }
        self.area_cursor_now(fx);
    }

    fn area_button(
        &mut self,
        key: Key,
        button: u32,
        pressed: bool,
        at: (f32, f32),
        fx: &mut dyn Effects,
    ) {
        self.area.at = Some(at);
        if let Some((x, y)) = self.area_local(key, at) {
            self.send_area(
                key,
                AreaInput::Button {
                    button,
                    pressed,
                    x,
                    y,
                },
                fx,
            );
        }
    }

    /// The shape the pointer shows while a raw area has it, if one does.
    pub(super) fn area_shape(&self) -> Option<CursorShape> {
        self.area
            .active()
            .then(|| self.area.cursor.unwrap_or(CursorShape::Default))
    }

    /// The cursor the app set with `AppCx::set_area_cursor`, once its handler
    /// returned.
    pub(super) fn apply_area_cursor(&mut self, fx: &mut dyn Effects) {
        if let Some(shape) = self.asks.area_cursor.take() {
            self.area.cursor = Some(shape);
            if self.area.active() {
                fx.set_cursor(shape);
            }
        }
    }

    /// A key, text or focus event of the focused raw area when no shortcut
    /// takes it; whether it was taken.
    pub(super) fn area_key(&mut self, ev: &InputEvent, fx: &mut dyn Effects) -> bool {
        if self.area_blocked() || self.area.unfocused {
            return false;
        }
        let Some(key) = self.layer.tree.focused_raw_area() else {
            return false;
        };
        let raw = match ev {
            InputEvent::Key {
                keysym,
                code,
                utf8,
                modifiers,
                pressed,
                ..
            } => {
                if is_modifier(*keysym) {
                    self.layer.interaction.note_key(&mut self.layer.tree, ev);
                }
                if !*pressed && self.area.swallowed.contains(code) {
                    self.area.swallowed.retain(|held| held != code);
                    return true;
                }
                if *pressed && self.fired_shortcut(ev).is_some() {
                    self.area.swallowed.push(*code);
                    return false;
                }
                AreaInput::Key {
                    keysym: *keysym,
                    code: *code,
                    text: utf8.clone(),
                    mods: *modifiers,
                    pressed: *pressed,
                    repeat: false,
                }
            }
            InputEvent::KeyRepeat {
                keysym,
                code,
                utf8,
                modifiers,
                ..
            } => {
                if self.area.swallowed.contains(code) {
                    return true;
                }
                AreaInput::Key {
                    keysym: *keysym,
                    code: *code,
                    text: utf8.clone(),
                    mods: *modifiers,
                    pressed: true,
                    repeat: true,
                }
            }
            InputEvent::CommitText(text) => AreaInput::Text(text.clone()),
            _ => return false,
        };
        self.send_area(key, raw, fx);
        true
    }

    /// The window's keyboard focus came back or left.
    pub(super) fn area_window_focus(&mut self, focused: bool, fx: &mut dyn Effects) {
        self.area.unfocused = !focused;
        self.sync_area_focus(fx);
    }

    /// Tells the app which raw area has the keyboard, when that changed.
    pub(super) fn sync_area_focus(&mut self, fx: &mut dyn Effects) {
        if self.asks.window.is_some() {
            return;
        }
        let want = self
            .layer
            .tree
            .focused_raw_area()
            .filter(|_| !self.area.unfocused);
        if want == self.area.told_focus {
            return;
        }
        let old = std::mem::replace(&mut self.area.told_focus, want);
        if let Some(key) = old {
            self.area.swallowed.clear();
            self.send_area(key, AreaInput::Focus(false), fx);
        }
        if let Some(key) = want {
            self.send_area(key, AreaInput::Focus(true), fx);
        }
    }
}
