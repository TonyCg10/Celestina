//! The mark of a selected row, side-list item or active entry: the accent
//! wash with a leading bar (COH-1 selection B).
#![forbid(unsafe_code)]

use celestina_paint::Role;
use celestina_tokens::generated::control;
use celestina_ui::{view, Key, View};

/// The leading bar in a box of `radius`, as tall as the box and cut to its
/// corners. Place it over a row (absolute) to add the bar alone; give it
/// `fill(Role::SelectedWash)` for the wash too.
pub fn mark(key: Key, radius: f32) -> View {
    view::row(key).radius(radius).clip().child(
        view::col(bar_key(key))
            .width(control::SELECTION_INDICATOR_WIDTH)
            .fill(Role::SelectedBar),
    )
}

/// The key of the bar of the mark keyed `key`.
pub fn bar_key(key: Key) -> Key {
    Key::named(&format!("{key:?}/bar"))
}
