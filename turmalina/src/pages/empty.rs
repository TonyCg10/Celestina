//! Board 8D: no device at all; and the window while the daemon is away. Both
//! are the suite's welcome page.

use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    ViewCx,
};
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

/// The daemon does not answer: the same page with nothing to press.
pub fn down(cx: &ViewCx<'_>) -> View {
    celestina_app::page::welcome(
        cx.theme,
        "turmalina",
        cx.size,
        copy::SERVICE_DOWN,
        copy::SERVICE_DOWN_DETAIL,
        Vec::new(),
        None,
    )
}
