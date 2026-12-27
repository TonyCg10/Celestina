//! The hairline between two groups of a sheet, with its margins.

use celestina_paint::{Role, Theme};
use celestina_ui::{view, Key, View};

/// The line's thickness, logical px.
pub const LINE: f32 = 1.0;

/// The room a divider takes: the line and `spacing.xs` over and under it.
#[must_use]
pub fn height(theme: &Theme) -> f32 {
    LINE + 2.0 * theme.spacing.xs
}

/// The divider keyed `key`.
#[must_use]
pub fn divider(theme: &Theme, key: Key) -> View {
    view::col(key).padding_xy(0.0, theme.spacing.xs).child(
        view::row(Key::named("sheet-divider-line"))
            .height(LINE)
            .fill(Role::Divider),
    )
}
