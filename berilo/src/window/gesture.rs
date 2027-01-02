//! The window's side of mouse gestures: what of the page's input the held right press takes, the click it turns back into, and what a gesture does. The rules are `berilo_gesture`, the trail `web::gesture`.

use std::time::Instant;

use berilo_engine::ViewId;
use berilo_gesture::{Gesture, Verdict, BTN_RIGHT};
use celestina_app::{AppCx, AreaInput, PointerPhase};

use super::{pager::Want, Browser, Host};
use crate::{
    page_input,
    ui::{Effect, Shortcut},
};

const ESCAPE: u32 = 0xff1b;
const MENU: u32 = 0xff67;
const F10: u32 = 0xffc7;

impl<E: Host + 'static> Browser<E> {
    /// Whether the held press takes `ev` of the page at `view`, so the page
    /// does not get it.
    pub(super) fn gesture_takes(
        &mut self,
        view: ViewId,
        ev: &AreaInput,
        cx: &mut AppCx<'_>,
    ) -> bool {
        // A press whose page left the front does nothing.
        if self.ui.web.gesture.of() != Some(view) && self.ui.web.gesture.held.holding() {
            self.gesture_cancel(cx);
        }
        let may_start = self.gesture_may_start();
        let trail = &mut self.ui.web.gesture;
        let drawn = trail.held.drawing().is_some();
        let (verdict, taken) = match *ev {
            AreaInput::Button {
                button,
                pressed: true,
                x,
                y,
            } => {
                let verdict = trail.held.press(button, x, y, may_start);
                if button == BTN_RIGHT && verdict == Verdict::Held {
                    trail.on(view);
                }
                (Some(verdict), false)
            }
            AreaInput::Button {
                button,
                pressed: false,
                x,
                y,
            } => (Some(trail.held.release(button, x, y)), false),
            AreaInput::Pointer {
                x,
                y,
                phase: PointerPhase::Motion,
            } => (None, trail.held.motion(x, y)),
            AreaInput::Wheel { .. } => (None, drawn),
            AreaInput::Key {
                keysym: ESCAPE,
                pressed,
                repeat,
                ..
            } => (None, trail.held.takes_escape(pressed, repeat)),
            // The keyboard's menu comes at once, and nothing follows it.
            AreaInput::Key {
                keysym,
                mods,
                pressed: true,
                ..
            } if keysym == MENU || (keysym == F10 && mods.shift) => {
                trail.held.cancel();
                (None, false)
            }
            AreaInput::Focus(false) => {
                trail.held.lost();
                (None, false)
            }
            _ => (None, false),
        };
        // The trail grew, came or went.
        if drawn || trail.held.drawing().is_some() {
            self.redraw_here(cx);
        }
        match verdict {
            None => taken,
            Some(Verdict::Page) => false,
            Some(Verdict::Held) => true,
            Some(Verdict::Click { x, y }) => {
                self.gesture_click(view, x, y, cx);
                true
            }
            Some(Verdict::Gesture(gesture)) => {
                let here = self.ui.web.gesture.of() == Some(view) && !self.page_blocked();
                if let Some(gesture) = gesture.filter(|_| here) {
                    self.gesture_does(gesture, cx);
                }
                true
            }
        }
    }

    fn page_blocked(&self) -> bool {
        self.ui.sheet().is_some_and(|s| s.blocks_page())
    }

    fn gesture_may_start(&self) -> bool {
        self.settings.mouse_gestures
            && !self.stopped
            && self.tabs.glance().is_none()
            && !self.page_blocked()
    }

    /// The held press was a click: the page gets both halves now, so its menu
    /// and its `contextmenu` come on the release.
    fn gesture_click(&mut self, view: ViewId, x: f32, y: f32, cx: &mut AppCx<'_>) {
        if self.page_blocked() {
            return;
        }
        for pressed in [true, false] {
            let button = AreaInput::Button {
                button: BTN_RIGHT,
                pressed,
                x,
                y,
            };
            if let Some(event) =
                page_input::to_engine(button, cx.modifiers(), Instant::now(), &mut self.pointer)
            {
                self.page_send(view, event, false);
            }
        }
    }

    fn gesture_does(&mut self, gesture: Gesture, cx: &mut AppCx<'_>) {
        // A second gesture closes the question; a page gesture does only that.
        let asked = self.pager_cancel();
        let effects = match gesture {
            Gesture::Back => vec![Effect::Back],
            Gesture::Forward => vec![Effect::Forward],
            Gesture::Reload => vec![Effect::Reload],
            Gesture::NewTab => self.ui.shortcut(Shortcut::NewTab, &mut self.profile),
            Gesture::CloseTab => self.ui.shortcut(Shortcut::CloseTab, &mut self.profile),
            Gesture::NextPage | Gesture::PrevPage | Gesture::LoadMore => {
                if !asked {
                    self.turn_page(match gesture {
                        Gesture::NextPage => Want::Next,
                        Gesture::PrevPage => Want::Prev,
                        _ => Want::More,
                    });
                }
                Vec::new()
            }
        };
        self.apply(effects, cx);
    }

    /// Gives the window's held press up, if it has one.
    pub(super) fn gesture_cancel(&mut self, cx: &mut AppCx<'_>) {
        let drawn = self.ui.web.gesture.held.drawing().is_some();
        if self.ui.web.gesture.held.cancel() && drawn {
            self.redraw_here(cx);
        }
    }

    /// Escape over a held press; `true` when it gave one up.
    pub(super) fn gesture_escape(&mut self, cx: &mut AppCx<'_>) -> bool {
        let drawn = self.ui.web.gesture.held.drawing().is_some();
        let took = self.ui.web.gesture.held.escape();
        if drawn {
            self.redraw_here(cx);
        }
        took
    }
}
