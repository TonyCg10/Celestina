//! What every input box does under the pointer and the keyboard: one short fade, no press.

use celestina_paint::Role;
use celestina_ui::{view, Key, Motion, View};
use taffy::{LengthPercentageAuto, Position};

use super::{field::part, SLOT_OWN};
use crate::{Glide, ViewCx};

const SLOT_EDGE: u8 = SLOT_OWN;
const SLOT_WASH: u8 = SLOT_OWN + 1;

/// The two layers of an input box keyed `key`, to put under its content: a
/// wash that fades in while the pointer is over it and an edge that fades in
/// while it is typed in (`focused`) or refused (`error`). The box itself
/// takes [`celestina_ui::Plate::Field`], so a press changes nothing.
pub fn field_states(
    key: Key,
    (hovered, focused, error): (bool, bool, bool),
    radius: f32,
    cx: &ViewCx<'_>,
) -> [View; 2] {
    let travel = Glide::standard(Motion::Normal.duration(&cx.theme.motion));
    let amount = |on: bool| if on { 1.0 } else { 0.0 };
    let layer = |name: &str| {
        let none = LengthPercentageAuto::length(0.0);
        let mut layer = view::row(part(key, name)).radius(radius).still();
        layer.style.position = Position::Absolute;
        layer.style.inset = taffy::Rect {
            left: none,
            right: none,
            top: none,
            bottom: none,
        };
        layer
    };
    // The glide moves the opacity itself: `opacity_now` keeps the tree from
    // fading it a second time.
    let wash = layer("wash").fill(Role::ControlHover).opacity_now(cx.glide(
        key,
        SLOT_WASH,
        amount(hovered),
        travel,
    ));
    let tone = if error { Role::Danger } else { Role::Accent };
    let edge = layer("edge").stroke(tone).opacity_now(cx.glide(
        key,
        SLOT_EDGE,
        amount(focused || error),
        travel,
    ));
    [wash, edge]
}
