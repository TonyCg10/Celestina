//! What the content says while it has no cell to show: scanning, no folder,
//! empty, no search match, scan error.

use celestina_app::{
    controls::{button_with_icon, spinner, ButtonKind},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::spacing;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, JustifyContent};

use crate::{
    copy,
    library::{project::Phase, Library},
};

/// The glyph of an empty state. Token candidate.
const GLYPH: f32 = 40.0;

/// The first run's primary button.
pub fn add_key() -> Key {
    Key::named("fluorita-placeholder-add")
}

/// What the placeholder shows: the glyph (none while a spinner turns), the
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
    let style = |size: f32, weight: Weight, role: Role| TextStyle {
        size,
        weight,
        tabular: false,
        role,
    };
    let danger = library.phase() == Phase::Error;
    // A long line wraps inside the window instead of passing its edges.
    let room = (size.0 - 2.0 * spacing::LG).max(0.0);
    let mut body = view::col(Key::named("fluorita-placeholder")).gap(spacing::SM);
    body.style.align_items = AlignItems::CENTER;
    body = if glyph.is_empty() {
        body.child(spinner(Key::named("fluorita-placeholder-spinner"), cx))
    } else {
        let tone = if danger { Role::Danger } else { Role::TextLo };
        body.child(view::icon(Key::named("fluorita-placeholder-glyph"), glyph, GLYPH).tint(tone))
    };
    body = body.child(
        view::text(
            Key::named("fluorita-placeholder-title"),
            &headline,
            style(cx.theme.type_scale.title, Weight::Semibold, Role::TextHi),
        )
        .max_width(room),
    );
    if let Some(second) = second {
        body = body.child(
            view::text(
                Key::named("fluorita-placeholder-line"),
                second,
                style(cx.theme.type_scale.body, Weight::Regular, Role::TextLo),
            )
            .max_width(room),
        );
    }
    if glyph == "folder-plus" {
        let label = if library.choosing_folder() {
            copy::CHOOSING_FOLDER
        } else {
            copy::ADD_FOLDER
        };
        body = body.child(button_with_icon(
            add_key(),
            "folder-plus",
            label,
            ButtonKind::Main,
            !library.choosing_folder(),
            cx,
        ));
    }
    let mut frame = view::col(Key::named("fluorita-placeholder-frame")).size(size.0, size.1);
    frame.style.align_items = AlignItems::CENTER;
    frame.style.justify_content = JustifyContent::CENTER;
    frame.child(body)
}
