//! The small view helpers every page of the window shares: a text style
//! from size, weight and role, and the row and column layouts they repeat.

use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::View;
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
