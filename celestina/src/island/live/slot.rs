//! The drop slot under the resting Island's line (CEL-D-050): what is dragged
//! near the Island opens it, what is over it lights it. Who drags is the
//! caller's: this module knows no source.

use celestina_app::ViewCx;
use celestina_paint::{Rect, Role, Weight};
use celestina_tokens::generated::{border, icon};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};
use taffy::JustifyContent;

use super::{geometry::dashes, Island, Live};
use crate::{
    copy,
    island::{
        state::{CAPSULE_H, TOP_GAP},
        view::{centred, text_style},
    },
};

/// The glass left on both sides of the slot and under it, and the slot's
/// corner, as the approved preview draws them.
pub(super) const MARGIN: f32 = 6.0;
const RADIUS: f32 = 14.0;

/// How the slot shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Slot {
    #[default]
    Closed,
    /// Something is dragged near the Island.
    Open,
    /// Letting go now drops it here.
    Lit,
}

/// The slot, below the line.
#[must_use]
pub fn slot_key() -> Key {
    Key::named("live-drop-slot")
}

impl Live {
    /// The slot as it shows: a ringing call keeps its card, and a locked
    /// session shows nothing.
    pub(super) fn slot(&self) -> Slot {
        if self.takes_drops() {
            self.slot
        } else {
            Slot::Closed
        }
    }

    fn takes_drops(&self) -> bool {
        !self.locked && !self.ringing()
    }
}

impl Island {
    /// Opens, lights or closes the drop slot; whether a frame is owed. The
    /// card or the dots open under the line close for it, and an open page
    /// has none.
    pub fn set_drop_slot(&mut self, slot: Slot) -> bool {
        let slot = if self.state.is_open() {
            Slot::Closed
        } else {
            slot
        };
        if slot == self.live.slot {
            return false;
        }
        let before = self.live.slot();
        self.live.slot = slot;
        if self.live.slot() == before {
            return false;
        }
        if before == Slot::Closed {
            self.live.announced = None;
            self.live.pending = None;
            self.live.hovered = None;
        }
        self.live.arrange();
        self.stale = true;
        true
    }

    /// The line of an Island that no test laid out.
    #[cfg(test)]
    pub(crate) fn set_line(&mut self, w: f32) {
        self.live.line = Some(super::geometry::RestShape::centred(w, CAPSULE_H));
    }

    /// Where a drop lands, in the output's coordinates: from its top edge down
    /// to the end of the Island as the slot makes it, whether it shows yet or
    /// not. `None` while the Island takes no drop: something of it is open, a
    /// call rings, the session is locked or nothing is laid out.
    #[must_use]
    pub fn drop_area(&self) -> Option<Rect> {
        if self.anything_open() || !self.live.takes_drops() {
            return None;
        }
        let settings = &self.live.settings;
        let grown = self
            .live
            .line?
            .with_slot(settings.drop_slot_w as f32, settings.drop_slot_h as f32)
            .rect(self.size.0, TOP_GAP);
        Some(Rect {
            y: 0.0,
            h: grown.y + grown.h,
            ..grown
        })
    }
}

/// The slot on a surface `surface_w` wide, under an Island `island_w` wide,
/// `h` tall and `lit` or not.
pub(super) fn view(island_w: f32, h: f32, lit: bool, surface_w: f32, cx: &ViewCx<'_>) -> View {
    let w = (island_w - 2.0 * MARGIN).max(0.0);
    let ink = if lit { Role::TextHi } else { Role::TextLo };
    let edge = DrawPart {
        shape: DrawShape::Line {
            path: dashes(w, h, border::HAIRLINE / 2.0, RADIUS),
            width: border::HAIRLINE,
        },
        ink: Ink::of(if lit {
            Role::TextHi
        } else {
            Role::DividerStrong
        }),
    };
    let fill = lit.then(|| DrawPart {
        shape: DrawShape::Plate { radius: RADIUS },
        ink: Ink::of(Role::ControlFill),
    });
    let mut body = centred(view::row(slot_key()))
        .absolute((surface_w - w) / 2.0, CAPSULE_H)
        .size(w, h)
        .gap(cx.theme.spacing.sm)
        .child(
            view::draw(
                Key::named("live-drop-edge"),
                fill.into_iter().chain([edge]).collect(),
            )
            .absolute(0.0, 0.0)
            .size(w, h),
        )
        .child(view::icon(Key::named("live-drop-icon"), "arrow-down", icon::SM).tint(ink))
        .child(view::text(
            Key::named("live-drop-text"),
            copy::LIVE_DROP,
            text_style(cx.theme.type_scale.body, Weight::Regular, true, ink),
        ));
    body.style.justify_content = JustifyContent::CENTER;
    body
}
