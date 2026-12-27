//! The capsule Berilo draws at the top of a full-screen page: which site has
//! the screen and how to take it back (preview 1A).

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key, View};

/// The capsule's distance from the top, its height and side padding (preview).
const TOP: f32 = 24.0;
const HEIGHT: f32 = 40.0;
const PADDING: f32 = 18.0;
const GAP: f32 = 10.0;

fn style(theme: &Theme, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size: theme.type_scale.row_secondary,
        weight,
        tabular: false,
        role,
    }
}

/// The notice naming `host`, centred at the top of a `width` px window.
pub fn view(host: &str, width: f32, theme: &Theme) -> View {
    let text = |key, words: &str, weight, role| {
        view::text(Key::named(key), words, style(theme, weight, role))
    };
    let mut capsule = view::row(Key::named("fullscreen-notice"))
        .height(HEIGHT)
        .haze(HEIGHT / 2.0)
        .stroke(Role::HairlineCard)
        .radius(HEIGHT / 2.0)
        .padding_xy(PADDING, 0.0)
        .gap(GAP)
        .child(text(
            "fullscreen-site",
            host,
            Weight::Semibold,
            Role::TextHi,
        ))
        .child(text(
            "fullscreen-is-on",
            berilo_copy::FULLSCREEN_IS_ON,
            Weight::Regular,
            Role::TextHi,
        ))
        .child(text(
            "fullscreen-how",
            berilo_copy::FULLSCREEN_HOW,
            Weight::Regular,
            Role::TextLo,
        ));
    capsule.style.align_items = taffy::AlignItems::CENTER;
    let mut band = view::row(Key::named("fullscreen-band"))
        .absolute(0.0, TOP)
        .width(width)
        .height(HEIGHT)
        .child(capsule);
    band.style.justify_content = taffy::JustifyContent::CENTER;
    band
}
