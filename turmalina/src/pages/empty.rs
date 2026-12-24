//! Board 8D: no device at all; and the window while the daemon is away.

use celestina_app::{
    controls::{button_with_icon, card, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};

use crate::{copy, look, page};

/// The plate's width. Token candidate.
const PLATE_WIDTH: f32 = 440.0;
/// The plate's glyph. Token candidate.
const GLYPH: f32 = 48.0;

/// The key of the empty state's add-device button.
pub fn add_key() -> Key {
    Key::named("turmalina-empty-add")
}

/// The plate with its two buttons, centred in the pane.
pub fn view(cx: &ViewCx<'_>) -> View {
    let scale = &cx.theme.type_scale;
    let buttons = view::row(Key::named("turmalina-empty-buttons"))
        .gap(spacing::SM)
        .child(button_with_icon(
            add_key(),
            "plus",
            copy::ADD_DEVICE,
            ButtonKind::Normal,
            true,
            cx,
        ))
        .child(button_with_icon(
            page::cuprita_key(),
            "bluetooth",
            copy::OPEN_BLUETOOTH,
            ButtonKind::Normal,
            true,
            cx,
        ));
    plate(
        vec![
            view::icon(Key::named("turmalina-empty-glyph"), "unplug", GLYPH).tint(Role::TextLo),
            look::text(
                Key::named("turmalina-empty-title"),
                copy::EMPTY_TITLE,
                scale.title,
                Weight::Regular,
                Role::TextHi,
            ),
            look::text(
                Key::named("turmalina-empty-detail"),
                copy::EMPTY_DETAIL,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            ),
            look::middle(buttons.padding_xy(0.0, spacing::XS)),
        ],
        cx,
    )
}

/// The same plate with one line: the daemon does not answer.
pub fn down(cx: &ViewCx<'_>) -> View {
    plate(
        vec![look::text(
            Key::named("turmalina-down-text"),
            copy::SERVICE_DOWN,
            cx.theme.type_scale.title,
            Weight::Regular,
            Role::TextHi,
        )],
        cx,
    )
}

fn plate(children: Vec<View>, cx: &ViewCx<'_>) -> View {
    let mut inner = view::col(Key::named("turmalina-empty-inner"))
        .gap(spacing::SM)
        .padding(spacing::XXL)
        .children(children);
    inner.style.align_items = taffy::AlignItems::CENTER;
    let mut card = card(Key::named("turmalina-empty"), vec![inner], cx).width(PLATE_WIDTH);
    card.style.flex_shrink = 0.0;
    let mut pane = view::col(Key::named("turmalina-empty-pane")).child(card);
    pane.style.align_items = taffy::AlignItems::CENTER;
    pane.style.justify_content = taffy::JustifyContent::CENTER;
    pane.grow()
}
