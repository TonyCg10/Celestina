//! The main window's content: its top bar (the brand alone), and the suite's
//! welcome page with the open verb and the recent documents below.

use celestina_app::controls::RowState;
use std::path::Path;

use calcita_core::recent::Recent;
use celestina_app::{
    controls::{
        button_with_icon, card, icon_button, row, section_label, ButtonKind, ButtonMask, Label,
        PointerSpec,
    },
    page::welcome,
    scroll_area, ScrollState, ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::control;
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentageAuto};

use crate::{
    copy,
    recents::{recent_key, recent_menu_key},
};

/// The glyph of a recent row. Token candidate.
const ROW_ICON: f32 = 16.0;
/// A long name takes at most this share of its row; the folder has the rest.
const NAME_SHARE: f32 = 0.6;
/// What the page takes around the list (bar, title, lead, verb, label,
/// gaps), estimated: a low window shows fewer rows.
const AROUND_LIST: f32 = 300.0;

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
        .child(icon_button(
            open_key(),
            "folder-open",
            Label::new(copy::OPEN).key(copy::KEY_OPEN),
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

fn parts(path: &Path) -> (String, String) {
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let folder = path
        .parent()
        .map_or_else(String::new, |p| p.display().to_string());
    (name, folder)
}

fn recent_row(cx: &ViewCx<'_>, at: usize, path: &Path) -> View {
    let (name, folder) = parts(path);
    let scale = cx.theme.type_scale;
    let mut folder = view::text(
        Key::named("folder"),
        &folder,
        TextStyle {
            size: scale.caption,
            weight: Weight::Mono,
            tabular: false,
            role: Role::TextFaint,
        },
    )
    .elide_middle()
    .grow()
    .min_width(0.0);
    folder.style.flex_basis = taffy::Dimension::length(0.0);
    let mut name = text("name", &name, scale.body, Weight::Regular, Role::TextHi).elide();
    name.style.flex_shrink = 0.0;
    name.style.max_size.width = LengthPercentageAuto::percent(NAME_SHARE);
    let children = vec![
        view::icon(Key::named("icon"), "file-text", ROW_ICON).tint(Role::TextLo),
        name,
        folder,
    ];
    let mut recent = row(recent_key(at), children, RowState::Control, cx).grow();
    recent.style.align_items = AlignItems::CENTER;
    // The right button opens the row's menu (as Menu and Shift+F10 do).
    let spec = PointerSpec {
        buttons: ButtonMask::RIGHT,
        ..PointerSpec::default()
    };
    view::pointer_area(recent_menu_key(at), spec).child(recent)
}

/// The recents card is as wide as the welcome block, and never wider than the page.
fn card_width(window_width: f32, inset: f32) -> f32 {
    let block = if window_width >= control::WELCOME_WIDE_FROM {
        control::WELCOME_WIDTH_WIDE
    } else {
        control::WELCOME_WIDTH
    };
    block.min((window_width - 2.0 * inset).max(0.0))
}

/// The page: the welcome block and, when there are any, the recents below it.
pub fn page(cx: &ViewCx<'_>, recents: &[Recent], scroll: &ScrollState) -> View {
    let width = card_width(cx.size.0, cx.theme.spacing.lg);
    let open = button_with_icon(
        page_open_key(),
        "folder-open",
        copy::OPEN,
        ButtonKind::Main,
        true,
        cx,
    );
    let room = cx.size.1 * (1.0 - control::WELCOME_TOP_RATIO) - AROUND_LIST;
    // Without room for one row under the welcome block, the whole page
    // scrolls, and the list shows every row inside it.
    let low = !recents.is_empty() && room < cx.theme.metrics.window_row;
    let below = (!recents.is_empty()).then(|| {
        let row_height = cx.theme.metrics.window_row;
        let rows: Vec<View> = recents
            .iter()
            .enumerate()
            .map(|(at, recent)| recent_row(cx, at, &recent.path))
            .collect();
        let shown = (rows.len() as f32 * row_height).min(room).max(row_height);
        let rows = view::col(Key::named("calcita-recents-rows")).children(rows);
        let list = if low {
            rows
        } else {
            scroll_area(list_key(), scroll, shown, rows)
        };
        view::col(Key::named("calcita-recents"))
            .width(width)
            .gap(cx.theme.spacing.xs)
            .child(section_label(
                Key::named("calcita-recents-label"),
                copy::RECENTS,
                cx,
            ))
            .child(card(Key::named("calcita-recents-card"), vec![list], cx))
    });
    let mut content = welcome(
        cx.theme,
        "calcita",
        cx.size,
        copy::EMPTY_TITLE,
        copy::EMPTY_LEAD,
        vec![open],
        below,
    );
    if low {
        let height = (cx.size.1 - cx.theme.metrics.title_band).max(0.0);
        content = scroll_area(list_key(), scroll, height, content);
    }
    // The page is the drop target: the welcome page is placed inside it.
    view::col(page_key()).grow().child(content)
}
