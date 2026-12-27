//! The icon column's frame: bar thickness, the one hover size, corner radius and the hover wash.

use berilo_settings::BarThickness;
use celestina_app::{Glide, Key, ViewCx};
use celestina_paint::Role;
use celestina_ui::{view, DrawPart, DrawShape, Ink, Motion, View, ViewKind};

use crate::kit::spread;

/// The corner never gets sharper than this.
const MIN_RADIUS: f32 = 3.0;
/// The glide slot of a wash, past the ones the shared controls take.
const WASH_SLOT: u8 = 9;

/// What a bar thickness measures, in px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    /// The bar's height and the column's width.
    pub thickness: f32,
    /// The side of every hover plate of the bar and the column, and the
    /// address field's height.
    pub element: f32,
}

impl Frame {
    pub fn of(thickness: BarThickness) -> Self {
        let (thickness, element) = match thickness {
            BarThickness::Thin => (48.0, 36.0),
            BarThickness::Medium => (56.0, 40.0),
            BarThickness::Wide => (64.0, 44.0),
        };
        Self { thickness, element }
    }

    /// Between an element and the edge of the bar or column, and at the bar's
    /// two ends.
    pub fn inset(self) -> f32 {
        (self.thickness - self.element) / 2.0
    }

    /// Concentric with a window rounded by `window`: the radius of plates,
    /// the address field and the frame's inner curve.
    pub fn radius(self, window: f32) -> f32 {
        (window - self.inset())
            .max(MIN_RADIUS)
            .min(self.element / 2.0)
    }
}

/// A shared control at the frame's size and corner; its own wash follows.
pub fn reshape(node: View, side: f32, radius: f32) -> View {
    let mut node = node.size(side, side).radius(radius);
    if let ViewKind::Draw { parts, .. } = &mut node.kind {
        if let Some(DrawPart {
            shape: DrawShape::Plate { radius: plate },
            ..
        }) = parts.first_mut()
        {
            *plate = radius;
        }
    }
    node
}

/// The icon buttons' wash, fading in while `over`; for what draws its own.
pub fn wash_ink(key: Key, over: bool, cx: &ViewCx<'_>) -> Ink {
    let fast = Glide::linear(Motion::Fast.duration(&cx.theme.motion));
    let at = cx.glide(key, WASH_SLOT, if over { 1.0 } else { 0.0 }, fast);
    Ink::of(Role::SurfaceHover).alpha(at)
}

fn plate(radius: f32, ink: Ink) -> DrawPart {
    DrawPart {
        shape: DrawShape::Plate { radius },
        ink,
    }
}

/// The wash over an element that is not a button of its own; the view goes
/// first inside it, and the element must be `Position::Relative`.
pub fn wash(name: &str, key: Key, radius: f32, over: bool, cx: &ViewCx<'_>) -> View {
    spread(view::draw(
        Key::named(name),
        vec![plate(radius, wash_ink(key, over, cx))],
    ))
}

/// A pressable element of its own with the same wash. Drawn, not a box: the
/// toolkit would lift a box with a second fill under the pointer.
pub fn button(key: Key, side: f32, radius: f32, cx: &ViewCx<'_>) -> View {
    let lit = cx.lit(key);
    let ink = wash_ink(key, lit.hovered || lit.pressed, cx);
    let mut node = view::draw(key, vec![plate(radius, ink)])
        .size(side, side)
        .radius(radius)
        .interactive()
        .focusable();
    node.style.align_items = taffy::AlignItems::CENTER;
    node.style.justify_content = taffy::JustifyContent::CENTER;
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_thickness_has_its_element_and_inset() {
        for (thickness, frame) in [
            (BarThickness::Thin, (48.0, 36.0, 6.0)),
            (BarThickness::Medium, (56.0, 40.0, 8.0)),
            (BarThickness::Wide, (64.0, 44.0, 10.0)),
        ] {
            let f = Frame::of(thickness);
            assert_eq!((f.thickness, f.element, f.inset()), frame);
        }
    }

    #[test]
    fn the_radius_is_concentric_with_the_window() {
        let thin = Frame::of(BarThickness::Thin);
        assert_eq!(thin.radius(20.0), 14.0);
        assert_eq!(thin.radius(64.0), 18.0, "never past a circle");
        assert_eq!(thin.radius(0.0), 3.0, "never quite square");
    }
}
