//! The icon switch: a plain icon that holds on or off, a 32 px circle that
//! lights under the selected plate while on (a scope filter of a list; the
//! animated glyph of the quick settings is the icon toggle's).
#![forbid(unsafe_code)]

use celestina_paint::Role;
use celestina_tokens::generated::{control, icon, opacity};
use celestina_ui::{view, Key, Plate, View};
use taffy::{AlignItems, JustifyContent};

use super::Label;
use crate::ViewCx;

/// A 32 px circle with `icon`; on, it holds the selected plate and the link
/// accent, off the faint ink. Disabled it is dimmed and answers the pointer
/// only for its label. `label` names it.
pub fn icon_switch(
    key: Key,
    icon: &'static str,
    label: Label,
    on: bool,
    enabled: bool,
    _cx: &ViewCx<'_>,
) -> View {
    let side = control::ICON_BUTTON_SIZE;
    let ink = if on { Role::AccentLink } else { Role::TextLo };
    let mut node = view::row(key)
        .size(side, side)
        .radius(side / 2.0)
        .plate(Plate::Piece)
        .label(label.text(enabled))
        .child(view::icon(Key::named("icon"), icon, icon::SM).tint(ink));
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    if on {
        node = node.fill(Role::SurfaceSelected);
    }
    if enabled {
        node.interactive().focusable()
    } else {
        node.opacity(opacity::DISABLED).hover_only()
    }
}

#[cfg(test)]
mod tests;
