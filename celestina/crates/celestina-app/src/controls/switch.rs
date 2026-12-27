//! The icon switch: a plain icon that holds on or off, a 32 px circle that
//! lights under the selected plate while on (a scope filter of a list; the
//! animated glyph of the quick settings is the icon toggle's).
#![forbid(unsafe_code)]

use celestina_paint::Role;
use celestina_tokens::generated::{control, icon, opacity};
use celestina_ui::{view, Key, Motion, Plate, View};
use taffy::{AlignItems, JustifyContent};

use super::{amount, Label, SLOT_OWN};
use crate::{Glide, ViewCx};

/// A 32 px circle with `icon`; on, it holds the selected plate and the link
/// accent, off the faint ink. The plate glides in and out over the fast
/// step at constant speed; the icon's ink changes at once. Disabled it is
/// dimmed and answers the pointer only for its label. `label` names it.
pub fn icon_switch(
    key: Key,
    icon: &'static str,
    label: Label,
    on: bool,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    round_switch(key, icon, label, on, enabled, control::ICON_BUTTON_SIZE, cx)
}

/// An [`icon_switch`] of a bar or a tool row: as tall as the theme's
/// `control.capsule_height`; on, it keeps the link accent.
pub fn tool_switch(
    key: Key,
    icon: &'static str,
    label: Label,
    on: bool,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    round_switch(
        key,
        icon,
        label,
        on,
        enabled,
        cx.theme.control.capsule_height,
        cx,
    )
}

fn round_switch(
    key: Key,
    icon: &'static str,
    label: Label,
    on: bool,
    enabled: bool,
    side: f32,
    cx: &ViewCx<'_>,
) -> View {
    let fast = Glide::linear(Motion::Fast.duration(&cx.theme.motion));
    let lit = cx.glide(key, SLOT_OWN, amount(on), fast);
    let ink = if on { Role::AccentLink } else { Role::TextLo };
    let mut node = view::row(key)
        .size(side, side)
        .radius(side / 2.0)
        .plate(Plate::Piece)
        .label(label.text(enabled));
    // Settled on, the plate is the switch's own fill, which keeps its
    // colour under the pointer's wash; on its way it is a plate beneath
    // the icon.
    if lit >= 1.0 {
        node = node.fill(Role::SelectedWash);
    } else if lit > 0.0 {
        let plate = view::col(Key::named("plate"))
            .absolute(0.0, 0.0)
            .size(side, side)
            .radius(side / 2.0)
            .fill(Role::SelectedWash)
            .at_once()
            .opacity_now(lit);
        node = node.child(plate);
    }
    let mut node = node.child(view::icon(Key::named("icon"), icon, icon::SM).tint(ink));
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node.style.position = taffy::Position::Relative;
    if enabled {
        node.interactive().focusable()
    } else {
        node.opacity(opacity::DISABLED).hover_only()
    }
}

#[cfg(test)]
mod tests;
