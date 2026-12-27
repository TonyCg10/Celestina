//! The capsule button and the icon button (identity direction §5.5, the
//! preview's `.bt` and `.ib`). Each draws its own plate, so its colours
//! travel between states as the reference's do and a gallery can pose it.
#![forbid(unsafe_code)]

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, control, icon, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Key, View};
use taffy::{AlignItems, JustifyContent, LengthPercentageAuto};

use super::{state_amounts, Label, StateRoles};
use crate::{Lit, ViewCx};

/// What a button asks of the person.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// An ordinary action.
    Normal,
    /// The one action of a surface that is the point of it: the only solid
    /// accent fill.
    Main,
    /// A way out. In an app window it has the ordinary plate, so it reads
    /// as a button; in the shell it has none until the pointer comes.
    Cancel,
    /// An action that destroys something: a danger fill.
    Destructive,
}

/// The roles of a button's plate, its label and its edge.
struct Look {
    /// The plate at rest; none for a button with no plate until the pointer
    /// comes.
    rest: Option<Role>,
    hover: Role,
    pressed: Role,
    ink: Role,
    /// A hairline at rest and under the pointer (an ordinary control's: it
    /// goes while the button is pressed).
    edge: Option<(Role, Role)>,
    /// The share of the button that shows: a dimmed button is see-through.
    opacity: f32,
}

fn look(kind: ButtonKind, enabled: bool, cancel_plate: bool) -> Look {
    if !enabled {
        return match kind {
            ButtonKind::Main => Look {
                rest: Some(Role::AccentDisabledFill),
                hover: Role::AccentDisabledFill,
                pressed: Role::AccentDisabledFill,
                ink: Role::AccentDisabledInk,
                edge: None,
                opacity: 1.0,
            },
            _ => Look {
                rest: Some(Role::ControlFill),
                hover: Role::ControlFill,
                pressed: Role::ControlFill,
                ink: Role::TextLo,
                edge: None,
                opacity: opacity::DISABLED,
            },
        };
    }
    match kind {
        ButtonKind::Normal => Look {
            rest: Some(Role::ControlFill),
            hover: Role::ControlHover,
            pressed: Role::ControlPressed,
            ink: Role::TextHi,
            edge: Some((Role::HairlineControl, Role::HairlineControlHover)),
            opacity: 1.0,
        },
        ButtonKind::Main => Look {
            rest: Some(Role::Accent),
            hover: Role::AccentHover,
            pressed: Role::AccentPressed,
            ink: Role::AccentInk,
            edge: None,
            opacity: 1.0,
        },
        ButtonKind::Cancel if cancel_plate => Look {
            rest: Some(Role::ControlFill),
            hover: Role::ControlHover,
            pressed: Role::ControlPressed,
            ink: Role::TextHi,
            edge: Some((Role::HairlineControl, Role::HairlineControlHover)),
            opacity: 1.0,
        },
        ButtonKind::Cancel => Look {
            rest: None,
            hover: Role::SurfaceHover,
            pressed: Role::ControlPressed,
            ink: Role::TextHi,
            edge: None,
            opacity: 1.0,
        },
        ButtonKind::Destructive => Look {
            rest: Some(Role::Danger),
            hover: Role::DangerHover,
            pressed: Role::DangerPressed,
            ink: Role::DangerInk,
            edge: None,
            opacity: 1.0,
        },
    }
}

/// A flex container that centres what it holds on both axes.
fn centred(mut node: View) -> View {
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node
}

/// A capsule as tall as the theme's `control.capsule_height`, with the
/// theme's button radius. A label wider than the window ends in an
/// ellipsis.
pub fn button(key: Key, label: &str, kind: ButtonKind, enabled: bool, cx: &ViewCx<'_>) -> View {
    capsule(key, None, label, kind, enabled, None, cx)
}

/// The glyph before a capsule's label. Token candidate: none names it.
pub const CAPSULE_ICON: f32 = 16.0;

/// A [`button`] with the glyph `icon` before its label, in the label's ink.
pub fn button_with_icon(
    key: Key,
    icon: &'static str,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    capsule(key, Some(icon), label, kind, enabled, None, cx)
}

/// A capsule no wider than `max_width`: a label that does not fit ends in an
/// ellipsis, and the accessible name stays whole.
pub fn button_within(
    key: Key,
    icon: Option<&'static str>,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    max_width: f32,
    cx: &ViewCx<'_>,
) -> View {
    capsule(key, icon, label, kind, enabled, Some(max_width), cx)
}

fn capsule(
    key: Key,
    glyph: Option<&'static str>,
    label: &str,
    kind: ButtonKind,
    enabled: bool,
    max_width: Option<f32>,
    cx: &ViewCx<'_>,
) -> View {
    let look = look(kind, enabled, cx.theme.control.cancel_plate);
    let lit = if enabled { cx.lit(key) } else { Lit::default() };
    let height = cx.theme.control.capsule_height;
    let round = cx.theme.metrics.radius.button.unwrap_or(height / 2.0);
    let (hover, press) = state_amounts(cx, key, 0, lit);
    // A button with no plate at rest shows its hover plate as the pointer
    // comes.
    let plate = match look.rest {
        Some(rest) => StateRoles {
            rest,
            hover: look.hover,
            pressed: look.pressed,
        }
        .ink((hover, press)),
        None => StateRoles {
            rest: look.hover,
            hover: look.hover,
            pressed: look.pressed,
        }
        .ink((hover, press))
        .alpha(hover.max(press)),
    };
    let mut parts = vec![DrawPart {
        shape: DrawShape::Plate { radius: round },
        ink: plate,
    }];
    // An ordinary control's hairline goes while it is held down.
    if let Some((rest, hovered)) = look.edge {
        parts.push(DrawPart {
            shape: DrawShape::Rim {
                radius: round,
                width: border::HAIRLINE,
            },
            ink: celestina_ui::Ink::mixed(rest, hovered, hover).alpha(1.0 - press),
        });
    }
    let size = cx.theme.control.button_text;
    let pad = cx.theme.control.button_padding;
    let text = view::text(
        Key::named("label"),
        label,
        TextStyle {
            size,
            weight: Weight::Semibold,
            tabular: false,
            role: look.ink,
        },
    )
    .elide();
    // The padding is the capsule's: a text paints from its node's edge.
    let mut node = centred(view::draw(key, parts))
        .padding_xy(pad, 0.0)
        .radius(round)
        .height(height)
        .ring_outside(border::FOCUS)
        .opacity(look.opacity);
    // Natural width beside its neighbours; only its widest cuts the label.
    node.style.flex_shrink = 0.0;
    node.style.max_size.width = LengthPercentageAuto::length(max_width.unwrap_or(cx.size.0));
    if let Some(glyph) = glyph {
        node = node
            .gap(cx.theme.spacing.sm)
            .child(view::icon(Key::named("icon"), glyph, CAPSULE_ICON).tint(look.ink));
    }
    let mut node = node.child(text);
    if max_width.is_some() {
        node = node.label(label.to_owned());
    }
    if enabled {
        node.interactive().focusable()
    } else {
        node
    }
}

/// A 32 px circle with a plate only under the pointer. `label` names it;
/// disabled, it answers the pointer for its label alone and draws no plate.
pub fn icon_button(
    key: Key,
    icon: &'static str,
    label: Label,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    round_icon(
        key,
        icon,
        label,
        enabled,
        control::ICON_BUTTON_SIZE,
        false,
        cx,
    )
}

/// An icon button of a bar or a tool row: a circle as tall as the theme's
/// `control.capsule_height`, with the control fill at rest when `filled`
/// (its bar has a text button, field, segmented or select), else a plate
/// only under the pointer.
pub fn tool_button(
    key: Key,
    icon: &'static str,
    label: Label,
    filled: bool,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let side = cx.theme.control.capsule_height;
    round_icon(key, icon, label, enabled, side, filled, cx)
}

fn round_icon(
    key: Key,
    icon: &'static str,
    label: Label,
    enabled: bool,
    size: f32,
    filled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let lit = if enabled { cx.lit(key) } else { Lit::default() };
    let round = cx.theme.metrics.radius.button.unwrap_or(size / 2.0);
    let (hover, press) = state_amounts(cx, key, 0, lit);
    let roles = StateRoles {
        rest: if filled {
            Role::ControlFill
        } else {
            Role::SurfaceHover
        },
        hover: if filled {
            Role::ControlHover
        } else {
            Role::SurfaceHover
        },
        pressed: Role::ControlPressed,
    };
    let ink = roles.ink((hover, press));
    let plate = DrawPart {
        shape: DrawShape::Plate { radius: round },
        ink: if filled {
            ink
        } else {
            ink.alpha(hover.max(press))
        },
    };
    let node = centred(view::draw(key, vec![plate]))
        .radius(round)
        .size(size, size)
        .ring_outside(border::FOCUS)
        .opacity(if enabled { 1.0 } else { opacity::DISABLED })
        .label(label.label_text(enabled))
        .child(view::icon(Key::named("icon"), icon, icon::SM).tint(Role::TextHi));
    if enabled {
        node.interactive().focusable()
    } else {
        node.hover_only()
    }
}

#[cfg(test)]
mod tests;
