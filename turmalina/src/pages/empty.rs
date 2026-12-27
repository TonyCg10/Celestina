//! Board 8D: no device at all, as the suite's welcome page; and the state of
//! the window while the daemon is away.

use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    ViewCx,
};
use celestina_app_pieces::{state, State};
use celestina_ui::{Key, View};

use crate::{copy, page};

/// The key of the empty state's add-device button.
pub fn add_key() -> Key {
    Key::named("turmalina-empty-add")
}

/// No device: what to do next, as the welcome of an empty window.
pub fn view(cx: &ViewCx<'_>) -> View {
    celestina_app::page::welcome(
        cx.theme,
        "turmalina",
        cx.size,
        copy::EMPTY_TITLE,
        copy::EMPTY_DETAIL,
        vec![
            button_with_icon(
                add_key(),
                "plus",
                copy::ADD_DEVICE,
                ButtonKind::Main,
                true,
                cx,
            ),
            button_with_icon(
                page::cuprita_key(),
                "bluetooth",
                copy::OPEN_BLUETOOTH,
                ButtonKind::Normal,
                true,
                cx,
            ),
        ],
        None,
    )
}

/// The daemon does not answer: a state with nothing to press.
pub fn down(cx: &ViewCx<'_>) -> View {
    let spec = State {
        icon: "circle-alert",
        busy: false,
        phrase: copy::SERVICE_DOWN,
        explanation: Some(copy::SERVICE_DOWN_DETAIL),
        action: None,
    };
    state("turmalina", spec, cx)
}
