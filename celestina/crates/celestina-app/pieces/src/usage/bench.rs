//! The bench of the usage views' tests: a view laid out in a 600×400 window and driven with a synthetic pointer and Tab, without a window host.

use std::time::Instant;

use celestina_app::controls::testing::{laid_out, rect_of};
use celestina_app::{ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::{Rect, Theme};
use celestina_ui::{Interaction, Key, Tree, UiEvent, View, BTN_LEFT};
use celestina_wayland::{InputEvent, Modifiers};

const WINDOW: (f32, f32) = (600.0, 400.0);
/// `XKB_KEY_Tab`.
const TAB: u32 = 0xff09;

pub struct Bench {
    tree: Tree,
    view: View,
    hands: Interaction,
    events: Vec<UiEvent>,
}

impl Bench {
    pub fn new(build: impl FnOnce(&ViewCx<'_>) -> View) -> Bench {
        let theme = Theme::dark();
        let look = SurfaceLook {
            theme: &theme,
            size: WINDOW,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let blank = Tree::new(false, &theme);
        let view = ControlSurface::new().build(&look, &blank, Instant::now(), build);
        Bench {
            tree: laid_out(view.clone(), WINDOW),
            view,
            hands: Interaction::new(),
            events: Vec::new(),
        }
    }

    pub fn view_of(&self, key: Key) -> Option<&View> {
        crate::tests::find(&self.view, key)
    }

    #[track_caller]
    pub fn rect(&self, key: Key) -> Rect {
        rect_of(&self.tree, key)
    }

    /// Presses and lets go in the middle of `key`.
    #[track_caller]
    pub fn click(&mut self, key: Key) {
        let rect = self.rect(key);
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let (button, serial) = (BTN_LEFT, 1);
        for ev in [
            InputEvent::PointerMotion { x, y },
            InputEvent::PointerPress {
                x,
                y,
                button,
                serial,
            },
            InputEvent::PointerRelease {
                x,
                y,
                button,
                serial,
            },
        ] {
            let told = self.hands.pointer(&mut self.tree, &ev, Instant::now());
            self.events.extend(told);
        }
    }

    pub fn tab(&mut self) {
        let ev = InputEvent::Key {
            keysym: TAB,
            code: 0,
            serial: 1,
            utf8: None,
            modifiers: Modifiers::default(),
            pressed: true,
        };
        self.events.extend(self.hands.key(&mut self.tree, &ev));
    }

    pub fn focused(&self) -> Option<Key> {
        let id = self.tree.highlight().focused?;
        Some(self.tree.key_of(id))
    }

    pub fn events(&self) -> &[UiEvent] {
        &self.events
    }
}
