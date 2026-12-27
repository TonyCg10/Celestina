//! What a pane shows with nothing to list: empty, busy or failed.

use celestina_app::controls::spinner;
use celestina_app::ViewCx;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Align, Justify, Key, View};

use crate::{part, style};

/// The side of a state's icon tile.
pub const STATE_TILE: f32 = 56.0;

pub struct State<'a> {
    pub icon: &'static str,
    /// Something is running: the spinner takes the icon's place.
    pub busy: bool,
    pub phrase: &'a str,
    pub explanation: Option<&'a str>,
    /// At most one thing to do about it.
    pub action: Option<View>,
}

/// An icon tile, a phrase, an explanation and an action, centred in the room
/// the pane gives it. A long explanation wraps.
pub fn state(prefix: &'static str, spec: State<'_>, cx: &ViewCx<'_>) -> View {
    let theme = cx.theme;
    let key = Key::named(&format!("{prefix}/state"));
    let mut tile = view::col(part(key, "tile"))
        .size(STATE_TILE, STATE_TILE)
        .shrink(0.0)
        .radius(theme.metrics.radius.md)
        .align(Align::Center)
        .justify(Justify::Center);
    tile = if spec.busy {
        tile.child(spinner(part(key, "spinner"), cx))
    } else {
        let glyph = view::icon(part(key, "icon"), spec.icon, icon::MD);
        tile.fill(Role::ControlFill).child(glyph.tint(Role::TextLo))
    };
    // The measure of a dialog: lines stay readable in a wide window.
    let words = |name, text, look| {
        view::text(part(key, name), text, look)
            .wrap()
            .max_width(control::DIALOG_WIDTH)
    };
    let phrase = style(theme.type_scale.row_title, Weight::Semibold, Role::TextHi);
    let small = style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        Role::TextLo,
    );
    view::col(key)
        .grow()
        .align(Align::Center)
        .justify(Justify::Center)
        .gap(theme.spacing.sm)
        .padding_xy(theme.spacing.lg, theme.spacing.xxxl)
        .child(tile)
        .child(words("phrase", spec.phrase, phrase))
        .children(
            spec.explanation
                .map(|text| words("explanation", text, small)),
        )
        .children(spec.action)
}
