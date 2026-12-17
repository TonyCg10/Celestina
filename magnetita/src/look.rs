//! The small view helpers every page of the window shares: a text style
//! from size, weight and role, and the row and column layouts they repeat.

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, Key, View, ViewKind};
use taffy::AlignItems;

/// Proportional text of `size`, `weight` and `role`.
pub fn style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// `node` with its children centred across its axis.
pub fn centred(mut node: View) -> View {
    node.style.align_items = AlignItems::CENTER;
    node
}

/// `node` as wide as its parent.
pub fn full(mut node: View) -> View {
    node.style.size.width = taffy::Dimension::percent(1.0);
    node
}

/// A capsule `node` of [`button`] with an icon before its label and/or one
/// after it, in the tone `ink` (the label keeps its own unless `ink` is
/// given). The capsule's padding is the node's own, so the icons sit inside it.
pub fn with_icons(
    mut node: View,
    lead: Option<&'static str>,
    trail: Option<&'static str>,
    ink: Role,
) -> View {
    if let Some(name) = lead {
        node.children.insert(
            0,
            view::icon(Key::named("lead-icon"), name, icon::SM).tint(ink),
        );
    }
    if let Some(name) = trail {
        node = node.child(view::icon(Key::named("trail-icon"), name, icon::SM).tint(ink));
    }
    node.gap(spacing::XS)
}

/// The label of a capsule `node` of [`button`] in the tone `role`.
pub fn inked(mut node: View, role: Role) -> View {
    for child in &mut node.children {
        if let ViewKind::Text { style, .. } = &mut child.kind {
            style.role = role;
        }
    }
    node
}

/// `text` cut with an ellipsis to fit one line of `room` px at type `size`.
/// A view has no text measure: each glyph is taken as `0.6 * size` wide (at
/// least 7 px), wider than the suite's font sets any of them.
pub fn ellipsize(text: &str, room: f32, size: f32) -> String {
    let glyph = (size * 0.6).max(7.0);
    celestina_ui::fit_end(text, room.max(glyph), |cut| {
        cut.chars().count() as f32 * glyph
    })
}
