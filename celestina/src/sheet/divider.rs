//! The gap that parts two groups of a sheet: its pieces hang loose, so no
//! line is drawn between them.

use celestina_paint::Theme;
use celestina_ui::{view, Key, View};

/// What the gap has over its two margins, logical px.
const MIDDLE: f32 = 1.0;

/// The room a divider takes: `spacing.xs` over and under its middle.
#[must_use]
pub fn height(theme: &Theme) -> f32 {
    MIDDLE + 2.0 * theme.spacing.xs
}

/// The divider keyed `key`.
#[must_use]
pub fn divider(theme: &Theme, key: Key) -> View {
    view::row(key).height(height(theme))
}
