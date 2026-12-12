//! The widget the Volume and Brightness pieces share: an icon and the level
//! as `NN %`, one interactive node. Not a piece itself; the two pieces differ
//! in what they read and what their gestures ask for, not in how they look.

use celestina_paint::{Role, Weight};
use celestina_ui::{view, Key, Plate, View};

use super::BarCx;
use crate::{
    copy,
    island::view::{centred, text_style},
};

/// The space around the widget that still counts as it.
const HIT_PAD: f32 = 5.0;
/// The space between the icon and the percentage.
const GAP: f32 = 4.0;

/// The level as the bar writes it and the sheet's subtitle repeats it: one
/// function, so the two never differ.
pub(super) fn percent_text(percent: u8) -> String {
    copy::osd_percent(percent.min(100))
}

/// The ink of the widget's icon and text: faint while `muted`.
pub(super) fn role_of(muted: bool) -> Role {
    if muted {
        Role::TextFaint
    } else {
        Role::TextHi
    }
}

/// The key of the icon of the piece `id`'s widget.
pub(super) fn icon_key(id: &str) -> Key {
    Key::named(&format!("{id}-icon"))
}

/// The widget of the piece `id`: `glyph` (keyed [`icon_key`], in the ink
/// [`role_of`] `muted`) and `percent`, the text faint while `muted` (the
/// level is the one the device remembers). Every node is keyed from `id`,
/// the widget's own node as `id` itself: two pieces share this widget in one
/// bar, and a key two pieces draw would hand the second one's input to the
/// first (`bar::view::own`).
pub(super) fn widget(cx: &BarCx<'_>, id: &str, glyph: View, percent: u8, muted: bool) -> View {
    let role = role_of(muted);
    centred(view::row(Key::named(id)))
        .padding(HIT_PAD)
        .gap(GAP)
        .radius(cx.theme.radius_md)
        .interactive()
        .plate(Plate::Piece)
        .focusable()
        .child(glyph)
        .child(view::text(
            Key::named(&format!("{id}-percent")),
            &percent_text(percent),
            text_style(cx.theme.type_scale.body, Weight::Regular, true, role),
        ))
}
