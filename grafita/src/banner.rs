//! The card over the text when the file changed on disk under the document
//! (spec "Pages and states"): `circle-alert` in `warning` and the core's words.

use celestina_app::{controls::card, ViewCx};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentageAuto};

/// The icon before the words. Token candidate.
const ICON: f32 = 16.0;

pub fn key() -> Key {
    Key::named("grafita-conflict")
}

pub fn view(cx: &ViewCx<'_>, text: &str) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.body,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let mut line = view::row(Key::named("grafita-conflict-line"))
        .gap(spacing::SM)
        .child(view::icon(Key::named("icon"), "circle-alert", ICON).tint(Role::Warning))
        .child(view::text(Key::named("text"), text, style));
    line.style.align_items = AlignItems::CENTER;
    let mut banner = card(key(), vec![line], cx)
        .absolute(spacing::MD, spacing::MD)
        .fades_in();
    banner.style.inset.right = LengthPercentageAuto::length(spacing::MD);
    banner
}
