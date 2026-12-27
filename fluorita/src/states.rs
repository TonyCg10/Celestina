//! What the content says while it has no cell to show: scanning, no folder,
//! empty, no search match, scan error.

use celestina_app::{
    controls::{button_with_icon, ButtonKind},
    ViewCx,
};
use celestina_app_pieces::{state, State};
use celestina_ui::{view, Key, View};
use taffy::LengthPercentage;

use crate::{
    copy,
    library::{project::Phase, Library},
};

/// The first run's primary button.
pub fn add_key() -> Key {
    Key::named("fluorita-placeholder-add")
}

/// What the placeholder shows: the glyph (none while busy), the
/// headline and a second line.
fn words(library: &Library) -> (&'static str, String, Option<&'static str>) {
    match library.phase() {
        Phase::Scanning | Phase::Empty => ("", copy::SCANNING.to_owned(), None),
        Phase::Error => (
            "circle-alert",
            library.summary().to_owned(),
            Some(copy::SCAN_ERROR_LINE),
        ),
        Phase::Stored | Phase::Ready if library.sources().is_empty() => (
            "folder-plus",
            copy::NO_FOLDERS_TITLE.to_owned(),
            Some(copy::NO_FOLDERS_TEXT),
        ),
        Phase::Stored | Phase::Ready if !library.query().is_empty() => (
            "search",
            copy::nothing_named(
                library.selected_name().unwrap_or(copy::ALL),
                library.query(),
            ),
            None,
        ),
        Phase::Stored | Phase::Ready => ("image", library.summary().to_owned(), None),
    }
}

/// The content area of `size` in place of the grid and the list.
pub fn placeholder(library: &Library, size: (f32, f32), cx: &ViewCx<'_>) -> View {
    let (glyph, headline, second) = words(library);
    let action = (glyph == "folder-plus").then(|| {
        let label = if library.choosing_folder() {
            copy::CHOOSING_FOLDER
        } else {
            copy::ADD_FOLDER
        };
        button_with_icon(
            add_key(),
            "folder-plus",
            label,
            ButtonKind::Main,
            !library.choosing_folder(),
            cx,
        )
    });
    let spec = State {
        icon: glyph,
        busy: glyph.is_empty(),
        phrase: &headline,
        explanation: second,
        action,
    };
    let mut shown = state("fluorita-placeholder", spec, cx);
    // The piece's tall padding pushes the button out of the smallest window at
    // the roomy density; the block is centred, so elsewhere nothing moves.
    let pad = LengthPercentage::length(cx.theme.spacing.sm);
    shown.style.padding.top = pad;
    shown.style.padding.bottom = pad;
    view::col(Key::named("fluorita-placeholder-frame"))
        .size(size.0, size.1)
        .child(shown)
}
