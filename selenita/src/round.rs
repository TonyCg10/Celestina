//! The round buttons of the tool card: the accent camera of the capture line,
//! a 40 px circle that shows an icon or a short text such as the seconds
//! left (off, the accent's disabled fill), and the neutral record button of
//! the recording line, an icon button's circle on the control fill.

use std::time::Duration;

use celestina_app::{controls::Label, Glide, ViewCx};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::{
    border,
    generated::{control, icon, opacity},
};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};
use taffy::{AlignItems, JustifyContent};

/// The button's diameter. Token candidate: the preview's camera is a little
/// larger than the 32 px icon button and no token names it.
pub const ROUND_SIZE: f32 = 40.0;

/// A button's hover and press come in and go over this long, as the kit's.
const WASH: Duration = Duration::from_millis(100);

/// The plate at rest, with the hovered and the pressed fills laid over it at
/// the amounts that glide to the pointer's state.
fn washed(
    key: Key,
    radius: f32,
    rest: Role,
    hover: Role,
    pressed: Role,
    lit: celestina_app::Lit,
    cx: &ViewCx<'_>,
) -> Vec<DrawPart> {
    let amount = |on: bool| if on { 1.0 } else { 0.0 };
    let glide = Glide::linear(WASH);
    let over = cx.glide(key, 0, amount(lit.hovered), glide);
    let down = cx.glide(key, 1, amount(lit.pressed), glide);
    let plate = |ink: Ink| DrawPart {
        shape: DrawShape::Plate { radius },
        ink,
    };
    vec![
        plate(Ink::of(rest)),
        plate(Ink::of(hover).alpha(over * (1.0 - down))),
        plate(Ink::of(pressed).alpha(down)),
    ]
}

/// What the button shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Face {
    /// A semantic icon.
    Icon(&'static str),
    /// A short text, in the button's ink.
    Text(String),
}

/// The accent circle keyed `key` with `face`, named by `label` in its popup.
/// Off, it answers the pointer only for its label and shows the disabled
/// fill; on, it is interactive, focusable and takes the accent's hover and
/// pressed fills.
pub fn accent_round(key: Key, face: &Face, label: &Label, enabled: bool, cx: &ViewCx<'_>) -> View {
    let lit = if enabled {
        cx.lit(key)
    } else {
        Default::default()
    };
    let (fill, ink) = if enabled {
        (Role::Accent, Role::AccentInk)
    } else {
        (Role::AccentDisabledFill, Role::AccentDisabledInk)
    };
    let plates = washed(
        key,
        ROUND_SIZE / 2.0,
        fill,
        Role::AccentHover,
        Role::AccentPressed,
        lit,
        cx,
    );
    let content = match face {
        Face::Icon(name) => view::icon(Key::named("selenita-round-icon"), name, icon::SM).tint(ink),
        Face::Text(text) => view::text(
            Key::named("selenita-round-text"),
            text,
            TextStyle {
                size: cx.theme.type_scale.body,
                weight: Weight::Semibold,
                tabular: true,
                role: ink,
            },
        ),
    };
    let mut node = view::draw(key, plates)
        .size(ROUND_SIZE, ROUND_SIZE)
        .radius(ROUND_SIZE / 2.0)
        .ring_outside(border::FOCUS)
        .label(label.text(enabled))
        .child(content);
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    if enabled {
        node.interactive().focusable()
    } else {
        node.hover_only()
    }
}

/// The neutral circle keyed `key`, an icon button's size on the control
/// fill, holding `content` (the record button's dot or square), named by
/// `label` in its popup. Off, it is dimmed and answers the pointer only for
/// its label.
pub fn neutral_round(
    key: Key,
    content: View,
    label: &Label,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let side = control::ICON_BUTTON_SIZE;
    let lit = if enabled {
        cx.lit(key)
    } else {
        Default::default()
    };
    let plates = washed(
        key,
        side / 2.0,
        Role::ControlFill,
        Role::ControlHover,
        Role::ControlPressed,
        lit,
        cx,
    );
    let mut node = view::draw(key, plates)
        .size(side, side)
        .radius(side / 2.0)
        .ring_outside(border::FOCUS)
        .label(label.text(enabled))
        .child(content);
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    if enabled {
        node.interactive().focusable()
    } else {
        node.opacity(opacity::DISABLED).hover_only()
    }
}

#[cfg(test)]
mod tests {
    use celestina_app::controls::Label;
    use celestina_ui::{Key, ViewKind};

    use super::*;
    use crate::testing::surface_view;

    #[test]
    fn a_round_button_lays_the_hover_and_the_press_over_its_rest_fill() {
        let key = Key::named("round");
        let view =
            surface_view(|cx| accent_round(key, &Face::Icon("camera"), &Label::new("x"), true, cx));
        let ViewKind::Draw { parts, .. } = &view.kind else {
            unreachable!("a round button is a drawing");
        };
        assert_eq!(parts.len(), 3, "rest, hover and press");
        let still = surface_view(|cx| {
            neutral_round(key, view::col(Key::named("c")), &Label::new("x"), true, cx)
        });
        assert!(matches!(&still.kind, ViewKind::Draw { parts, .. } if parts.len() == 3));
    }
}
