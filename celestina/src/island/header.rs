//! The header of a sheet or page (CEL-D-047): the master switches and actions
//! of a piece as round icon buttons at the right of its name.

use celestina_app::{
    controls::{icon_toggle_glyph_in, ToggleGlyph},
    ViewCx,
};
use celestina_paint::{Role, Theme};
use celestina_tokens::generated::opacity;
use celestina_ui::{view, Key, Plate, View};
use taffy::JustifyContent;

use super::view::centred;

/// A round button's side, logical px.
pub const ROUND: f32 = 40.0;
/// Its glyph's side.
pub const GLYPH: f32 = 18.0;

/// What a round button draws.
#[derive(Clone, Copy, Debug)]
pub enum RoundGlyph {
    /// A semantic icon.
    Icon(&'static str),
    /// A glyph that moves with a state, and that state.
    Toggle(ToggleGlyph, bool),
}

/// One button of a header.
#[derive(Clone, Copy, Debug)]
pub struct Round {
    pub key: Key,
    /// The accessible name; the button shows no text.
    pub name: &'static str,
    pub glyph: RoundGlyph,
    /// Drawn filled with the accent: a switch that is on.
    pub on: bool,
    /// The danger fill, for the confirmation of a destructive action.
    pub danger: bool,
    /// Else dimmed, out of the focus order and hit testing.
    pub enabled: bool,
}

impl Round {
    /// An enabled plain action.
    #[must_use]
    pub fn action(key: Key, name: &'static str, icon: &'static str) -> Round {
        Round {
            key,
            name,
            glyph: RoundGlyph::Icon(icon),
            on: false,
            danger: false,
            enabled: true,
        }
    }
}

/// The circle of `button`.
#[must_use]
pub fn round_button(cx: &ViewCx<'_>, button: Round) -> View {
    let (fill, ink) = if button.danger {
        (Role::Danger, Role::DangerInk)
    } else if button.on {
        (Role::Accent, Role::AccentInk)
    } else {
        (Role::RowHover, Role::TextHi)
    };
    let glyph_key = Key::named(&format!("header-glyph:{}", button.name));
    let glyph = match button.glyph {
        RoundGlyph::Icon(name) => view::icon(glyph_key, name, GLYPH).tint(ink),
        RoundGlyph::Toggle(glyph, on) => icon_toggle_glyph_in(glyph_key, glyph, on, GLYPH, ink, cx),
    };
    let mut circle = centred(view::row(button.key))
        .size(ROUND, ROUND)
        .radius(ROUND / 2.0)
        .label(button.name)
        .child(glyph)
        .child(crate::sheet::tile::name(cx.theme, button.name, ROUND))
        .tile(celestina_ui::Tile::Bubble);
    circle.style.flex_shrink = 0.0;
    circle.style.justify_content = JustifyContent::CENTER;
    if button.on || button.danger {
        circle = circle.fill(fill);
    }
    if button.enabled {
        circle = circle.interactive().plate(Plate::Row).focusable();
    } else {
        circle = circle.opacity(opacity::DISABLED);
    }
    circle
}

/// The buttons side by side, as far apart as the header's other parts;
/// `None` when there is none.
#[must_use]
pub fn bar(theme: &Theme, cx: &ViewCx<'_>, buttons: Vec<Round>) -> Option<View> {
    (!buttons.is_empty()).then(|| {
        centred(view::row(Key::named("header-bar")))
            .gap(theme.spacing.sm)
            .children(buttons.into_iter().map(|b| round_button(cx, b)))
    })
}
