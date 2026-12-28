//! The resting Island while the notices surface paints it (CEL-D-011,
//! CEL-D-049): a notice or a level grows under its line, over the pointerless
//! part of the panel; the line keeps answering here, and an open card waits
//! for its turn to come back.

use std::time::{Duration, Instant};

use celestina_paint::{Caster, Rect};
use celestina_ui::{Tree, UiEvent};
use celestina_wayland::InputEvent;

use super::{geometry::RestShape, Island, Live, TOP_GAP};
use crate::notifications::island_notice::Rest;

impl Live {
    /// The Island is covered from `now` on, or shown again: what the pointer
    /// or an announcement opened keeps the time it had left.
    fn cover(&mut self, covered: bool, now: Instant) {
        if covered {
            self.covered.get_or_insert(now);
            return;
        }
        let Some(since) = self.covered.take() else {
            return;
        };
        // What began under the cover has its whole time.
        let later = |at: Instant, whole: u32| {
            now + at
                .saturating_duration_since(since)
                .min(Duration::from_millis(whole.into()))
        };
        if let Some((_, until)) = &mut self.announced {
            *until = later(*until, self.settings.announce_ms);
        }
        if let Some((to, at)) = &mut self.pending {
            let whole = if to.is_some() {
                self.settings.hover_open_ms
            } else {
                self.settings.hover_close_ms
            };
            *at = later(*at, whole);
        }
    }
}

impl Island {
    /// Lends the resting Island to the notices surface (`true`) or takes it
    /// back: while lent, the panel paints no glass or tree of it and leaves it
    /// out of its blur, and takes the pointer over its line alone, which the
    /// notices surface leaves free. The bar keeps the width it placed itself
    /// around. A page that opens is the Island's again.
    pub fn lend_capsule(&mut self, lent: bool) {
        self.lend_capsule_at(lent, Instant::now());
    }

    pub(in crate::island) fn lend_capsule_at(&mut self, lent: bool, now: Instant) {
        if lent && self.state.is_open() {
            // The page is the Island's: it is not lent while it is out.
            return;
        }
        if lent && !self.lent {
            let line = self.rest_line();
            let below = |(x, y): (f32, f32)| !line.contains(x, y);
            if self.capsule_input.pointer_at().is_some_and(below) {
                // The notice comes between it and the pointer.
                self.capsule_pointer(&InputEvent::PointerLeave, now);
            }
        }
        self.lent = lent;
        self.live.cover(lent, now);
    }

    /// Whether the capsule is lent out.
    #[must_use]
    pub fn capsule_lent(&self) -> bool {
        self.lent
    }

    /// Whether the panel paints its capsule at `now`: not while lent at
    /// rest.
    pub(in crate::island) fn paints_capsule(&self, now: Instant) -> bool {
        !(self.lent && !self.state.is_open() && self.state.progress(now) <= 0.0)
    }

    /// The clock and the sides of the resting Island, without its card.
    fn rest_line(&self) -> Rect {
        Rest::line(self.rest_rect())
    }

    /// Where the pointer is the panel's though the notices surface paints:
    /// the line of the lent Island.
    pub(in crate::island) fn lent_input(&self, now: Instant) -> Option<Rect> {
        (!self.paints_capsule(now)).then(|| self.rest_line())
    }

    /// The pointer on the lent Island: its line's, and nobody's below it.
    pub(in crate::island) fn lent_pointer(
        &mut self,
        ev: &InputEvent,
        now: Instant,
    ) -> Vec<UiEvent> {
        let line = self.rest_line();
        let outside = match *ev {
            InputEvent::PointerMotion { x, y }
            | InputEvent::PointerPress { x, y, .. }
            | InputEvent::PointerRelease { x, y, .. }
            | InputEvent::Axis { x, y, .. } => !line.contains(x, y),
            _ => false,
        };
        if outside {
            self.capsule_pointer(&InputEvent::PointerLeave, now)
        } else {
            self.capsule_pointer(ev, now)
        }
    }

    /// The resting Island around its clock, as it is or is growing to: what
    /// the notices surface puts a notice under and goes back to.
    #[must_use]
    pub fn rest_for_notices(&self) -> Rest {
        self.notices_rest(self.state.rest())
    }

    /// [`Island::rest_for_notices`] as it shows at `now`: what a new notices
    /// surface starts as.
    #[must_use]
    pub fn shown_for_notices(&self, now: Instant) -> Rest {
        self.notices_rest(self.state.shown_rest(now))
    }

    fn notices_rest(&self, shape: RestShape) -> Rest {
        Rest {
            rect: shape.rect(self.size.0, TOP_GAP),
            centre: self.size.0 / 2.0,
        }
    }

    /// The resting Island's own tree, for the notices surface to paint: the
    /// highlights and the measures are the panel's.
    pub fn capsule_tree(&mut self) -> &mut Tree {
        &mut self.capsule
    }

    /// Whether the resting Island's view was built again since the last call:
    /// the notices surface that holds it owes a frame.
    pub fn take_rebuilt(&mut self) -> bool {
        std::mem::take(&mut self.live.rebuilt)
    }

    /// The Island as a caster of the capsule shadow, fading as it grows into a
    /// page; none while it is lent.
    pub(in crate::island) fn own_caster(&self, now: Instant) -> Option<Caster> {
        self.paints_capsule(now).then(|| Caster {
            rect: self.state.rect(now, self.size.0),
            radius: self.theme.radius_lg,
            weight: 1.0 - self.state.progress(now).clamp(0.0, 1.0),
        })
    }
}
