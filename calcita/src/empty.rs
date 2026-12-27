//! The main window's content: its top bar (the brand alone), and the suite's
//! start screen with the open verb and the recent documents below.

use calcita_core::recent::Recent;
use celestina_app::{
    controls::{button_with_icon, tool_button, ButtonKind, ButtonMask, Label, PointerSpec},
    ScrollState, ViewCx,
};
use celestina_app_pieces::{recent_row, start, Recents, Start};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, Key, View};
use taffy::AlignItems;

use crate::{
    copy,
    recents::{recent_key, recent_menu_key},
};

pub fn bar_key() -> Key {
    Key::named("calcita-empty-bar")
}

/// The bar's and the page's open buttons.
pub fn open_key() -> Key {
    Key::named("calcita-open")
}

pub fn page_open_key() -> Key {
    Key::named("calcita-empty-open")
}

pub fn page_key() -> Key {
    Key::named("calcita-page")
}

pub fn list_key() -> Key {
    Key::named("calcita-recents-list")
}

fn text(key: &str, words: &str, size: f32, weight: Weight, role: Role) -> View {
    view::text(
        Key::named(key),
        words,
        TextStyle {
            size,
            weight,
            tabular: false,
            role,
        },
    )
}

/// The window's bar: the name and the open button.
pub fn bar(cx: &ViewCx<'_>) -> View {
    let name = text(
        "calcita-empty-name",
        copy::APP_NAME,
        cx.theme.type_scale.body,
        Weight::Semibold,
        Role::TextHi,
    )
    .grow();
    let mut bar = view::row(bar_key())
        .height(cx.theme.metrics.title_band)
        .padding_xy(cx.theme.spacing.lg, 0.0)
        .gap(cx.theme.spacing.sm)
        .child(name)
        .child(tool_button(
            open_key(),
            "folder-open",
            Label::new(copy::OPEN).key(copy::KEY_OPEN),
            false,
            true,
            cx,
        ));
    bar.style.align_items = AlignItems::CENTER;
    bar.style.flex_shrink = 0.0;
    let end = celestina_app_kit::size::corner_inset(cx.theme.metrics.radius.window);
    bar.style.padding.right = taffy::LengthPercentage::length(end);
    // The name stays outside the corner's arc too; a bare text clears it one
    // px nearer the edge than a button.
    bar.style.padding.left = taffy::LengthPercentage::length(cx.theme.spacing.lg.max(end - 1.0));
    bar
}

/// The page: the start screen and, when there are any, the recents below it.
/// The right button on a recent opens its menu (as Menu and Shift+F10 do).
pub fn page(cx: &ViewCx<'_>, recents: &[Recent], scroll: &ScrollState) -> View {
    let open = button_with_icon(
        page_open_key(),
        "folder-open",
        copy::OPEN,
        ButtonKind::Main,
        true,
        cx,
    );
    let rows = recents
        .iter()
        .enumerate()
        .map(|(at, recent)| {
            let spec = PointerSpec {
                buttons: ButtonMask::RIGHT,
                ..PointerSpec::default()
            };
            // The area lays its child out as a row: the row grows to the card.
            let row = recent_row(recent_key(at), &recent.path, cx).grow();
            view::pointer_area(recent_menu_key(at), spec).child(row)
        })
        .collect();
    let spec = Start {
        icon: "file-text",
        title: copy::EMPTY_TITLE,
        lead: Some(copy::EMPTY_LEAD),
        actions: vec![open],
        refusal: None,
        recents: Some(Recents {
            label: copy::RECENTS,
            rows,
            list_key: list_key(),
            scroll,
        }),
    };
    // The page is the drop target: the start screen is placed inside it.
    view::col(page_key())
        .grow()
        .child(start("calcita", spec, cx))
}
