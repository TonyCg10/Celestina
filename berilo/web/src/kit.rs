//! The view helpers Berilo's cards and frame share: centred rows, one-line labels, icons and the floating card.

use celestina_app::ViewCx;
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, ButtonMask, Key, Plate, PointerSpec, View};

/// A trailing button of the address bar (D13).
pub const BUTTON: f32 = 28.0;

pub fn text_style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// A one-line label cut with an ellipsis past `room` px.
pub fn line(key: Key, text: &str, room: f32, size: f32, weight: Weight, role: Role) -> View {
    view::text(key, text, text_style(size, weight, role))
        .elide()
        .max_width(room)
}

/// `node` over its whole parent, out of its flow.
pub fn spread(node: View) -> View {
    let mut node = node.absolute(0.0, 0.0);
    node.style.size.width = taffy::Dimension::percent(1.0);
    node.style.size.height = taffy::Dimension::percent(1.0);
    node
}

/// What takes the presses around a card over the page: a click on it closes
/// the card. A field's plate, since a button's would light the whole page up
/// under the pointer.
pub fn scrim(key: Key) -> View {
    crate::layer(view::row(key))
        .at_once()
        .interactive()
        .plate(Plate::Field)
}

/// A flex box whose children sit on its middle line.
pub fn centred(mut node: View) -> View {
    node.style.align_items = taffy::AlignItems::CENTER;
    node
}

/// `node` as a card over the window's own content: liquid over what lies
/// behind it, blurred, and nothing under it gets the pointer.
pub fn floating_card(node: View, cx: &ViewCx<'_>) -> View {
    let spec = PointerSpec {
        buttons: ButtonMask::NONE,
        ..PointerSpec::default()
    };
    node.haze(cx.theme.radius_lg)
        .frosted()
        .child(spread(view::pointer_area(Key::named("card-catcher"), spec)))
}

/// `node` as a card of liquid on a surface of its own
/// ([`View::own_surface`]): the compositor blurs what lies behind it, and
/// `catcher` covers it so that nothing under it gets the pointer.
pub fn liquid_card(node: View, catcher: Key, cx: &ViewCx<'_>) -> View {
    let spec = PointerSpec {
        buttons: ButtonMask::NONE,
        ..PointerSpec::default()
    };
    node.haze(cx.theme.radius_lg)
        .own_surface()
        .child(spread(view::pointer_area(catcher, spec)))
}

/// A glyph in `role`'s ink.
pub fn glyph(key: Key, name: &'static str, size: f32, role: Role) -> View {
    view::icon(key, name, size).tint(role)
}

/// What the address bar shows for a tab until the address field exists: the
/// host of its URL.
pub fn display_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or("").to_owned()
}
