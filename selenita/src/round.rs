//! The round buttons of the tool card: the accent camera of the capture line,
//! a 40 px circle that shows an icon or a short text such as the seconds
//! left (off, the accent's disabled fill), and the neutral record button of
//! the recording line, an icon button's circle on the control fill.

use celestina_app::{controls::Label, ViewCx};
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
    let (fill, ink) = if !enabled {
        (Role::AccentDisabledFill, Role::AccentDisabledInk)
    } else if lit.pressed {
        (Role::AccentPressed, Role::AccentInk)
    } else if lit.hovered {
        (Role::AccentHover, Role::AccentInk)
    } else {
        (Role::Accent, Role::AccentInk)
    };
    let plate = DrawPart {
        shape: DrawShape::Plate {
            radius: ROUND_SIZE / 2.0,
        },
        ink: Ink::of(fill),
    };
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
    let mut node = view::draw(key, vec![plate])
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
    let fill = if lit.pressed {
        Role::ControlPressed
    } else if lit.hovered {
        Role::ControlHover
    } else {
        Role::ControlFill
    };
    let plate = DrawPart {
        shape: DrawShape::Plate { radius: side / 2.0 },
        ink: Ink::of(fill),
    };
    let mut node = view::draw(key, vec![plate])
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
