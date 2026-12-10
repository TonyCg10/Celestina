//! What the connectivity pieces (network, Bluetooth, battery, power
//! profile) share: a small clickable glyph in the bar, built the way the
//! notification bell is, and the accessible name their states give it.

use celestina_paint::{Role, Theme};
use celestina_ui::{view, Key, Plate, View};

use crate::island::view::centred;

/// A glyph's size, logical px.
pub const ICON: f32 = 18.0;
/// The space around a glyph that still counts as the glyph.
pub const HIT_PAD: f32 = 5.0;
/// How wide a piece that is a lone glyph is: its pill, and 4 px less than its
/// cell on each side.
pub const LONE_W: f32 = ICON + 2.0 * HIT_PAD;

/// The clickable node `key` around `children` (already sized to the glyph
/// box): keyed, interactive and focusable.
#[must_use]
pub fn tap(theme: &Theme, key: Key, children: impl IntoIterator<Item = View>) -> View {
    centred(view::row(key))
        .padding(HIT_PAD)
        .gap(theme.spacing.xs)
        .radius(theme.radius_md)
        .interactive()
        .plate(Plate::Piece)
        .focusable()
        .children(children)
}

/// An icon `name` in `role`, in a [`ICON`] square.
#[must_use]
pub fn icon(key: Key, name: &'static str, role: Role) -> View {
    view::icon(key, name, ICON).tint(role)
}
