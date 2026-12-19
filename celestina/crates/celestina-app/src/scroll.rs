//! The scroll area, from `celestina-app-kit` (moved there for the crate
//! size cap): the paths under `celestina_app::scroll` stay; the tick's
//! context feeds `ScrollState::follow` through `Follow`.

use std::time::Instant;

use celestina_ui::Key;

pub use celestina_app_kit::scroll::*;

use crate::{app::TickCx, Rect};

#[cfg(test)]
#[path = "scroll_tests.rs"]
mod tests;

impl Follow for TickCx<'_> {
    fn now(&self) -> Instant {
        TickCx::now(self)
    }

    fn reduced_motion(&self) -> bool {
        TickCx::reduced_motion(self)
    }

    fn rect_of(&self, key: Key) -> Option<Rect> {
        TickCx::rect_of(self, key)
    }

    fn focused_within(&self, key: Key) -> Option<(Key, Rect)> {
        TickCx::focused_within(self, key)
    }

    fn scroll_gesture(&self) -> ScrollGesture {
        TickCx::scroll_gesture(self)
    }

    fn redraw(&mut self) {
        TickCx::redraw(self);
    }
}
