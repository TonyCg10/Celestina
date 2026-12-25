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
use celestina_tokens::generated::{control, spacing, type_scale};
use celestina_ui::{fit_end, fit_middle, view, Key, View};
use taffy::{AlignItems, LengthPercentageAuto};

use crate::{
    copy,
    recents::{recent_key, recent_menu_key},
};

/// The glyph of a recent row. Token candidate.
const ROW_ICON: f32 = 16.0;
/// A view has no text measure: a glyph is estimated this wide, in ems.
const GLYPH_EM: f32 = 0.6;
/// The name keeps at most this share of a row's text room.
const NAME_SHARE: f32 = 0.6;
/// What the page takes around the list (bar, title, lead, verb, label,
/// gaps), estimated: a low window shows fewer rows.
const AROUND_LIST: f32 = 300.0;
const NAME_GLYPH: f32 = GLYPH_EM * type_scale::BODY;
const FOLDER_GLYPH: f32 = GLYPH_EM * type_scale::CAPTION;
const ROW_AROUND: f32 = 2.0 * (spacing::CARD_INSET + spacing::SM + spacing::MD) + ROW_ICON;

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
        type_scale::BODY,
        Weight::Semibold,
        Role::TextHi,
    )
    .grow();
    let mut bar = view::row(bar_key())
        .height(spacing::TOP_BAR_HEIGHT)
        .padding_xy(spacing::LG, 0.0)
        .gap(spacing::SM)
        .child(name)
        .child(icon_button(
            open_key(),
            "folder-open",
            Label::new(copy::OPEN).key(copy::KEY_OPEN),
            true,
            cx,
        ));
    bar.style.align_items = AlignItems::CENTER;
    bar.style.padding.right = taffy::LengthPercentage::length(
        celestina_app_kit::size::corner_inset(cx.theme.material.radius_window),
    );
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

fn estimate(text: &str, glyph: f32) -> f32 {
    text.chars().count() as f32 * glyph
}

/// The name cut from its end and the folder from its middle to fit `room`.
fn fitted(name: &str, folder: &str, room: f32) -> (String, String) {
    let name_room = (room - estimate(folder, FOLDER_GLYPH)).max(room * NAME_SHARE);
    let name = fit_end(name, name_room, |n| estimate(n, NAME_GLYPH));
    let left = (room - estimate(&name, NAME_GLYPH)).max(0.0);
    let folder = fit_middle(folder, left, |f| estimate(f, FOLDER_GLYPH));
    (name, folder)
}

fn recent_row(cx: &ViewCx<'_>, at: usize, path: &Path, room: f32) -> View {
    let (name, folder) = parts(path);
    let (name, folder) = fitted(&name, &folder, room);
    let mut folder = view::text(
        Key::named("folder"),
        &folder,
        TextStyle {
            size: type_scale::CAPTION,
            weight: Weight::Mono,
            tabular: false,
            role: Role::TextFaint,
        },
    )
    .grow();
    folder.style.min_size.width = LengthPercentageAuto::length(0.0);
    let children = vec![
        view::icon(Key::named("icon"), "file-text", ROW_ICON).tint(Role::TextLo),
        text(
            "name",
            &name,
            type_scale::BODY,
            Weight::Regular,
            Role::TextHi,
        ),
        folder,
    ];
    // The cut is an estimate; the clip keeps a wider face inside.
    let mut recent = row(recent_key(at), children, RowState::Control, cx)
        .clip()
        .grow();
    recent.style.align_items = AlignItems::CENTER;
    // The right button opens the row's menu (as Menu and Shift+F10 do).
    let spec = PointerSpec {
        buttons: ButtonMask::RIGHT,
        ..PointerSpec::default()
    };
    view::pointer_area(recent_menu_key(at), spec).child(recent)
}

/// The recents card is as wide as the welcome block, and never wider than the page.
fn card_width(window_width: f32) -> f32 {
    let block = if window_width >= control::WELCOME_WIDE_FROM {
        control::WELCOME_WIDTH_WIDE
    } else {
        control::WELCOME_WIDTH
    };
    block.min((window_width - 2.0 * spacing::LG).max(0.0))
}

/// The page: the welcome block and, when there are any, the recents below it.
pub fn page(cx: &ViewCx<'_>, recents: &[Recent], scroll: &ScrollState) -> View {
    let width = card_width(cx.size.0);
    let open = button_with_icon(
        page_open_key(),
        "folder-open",
        copy::OPEN,
        ButtonKind::Main,
        true,
        cx,
    );
    let below = (!recents.is_empty()).then(|| {
        let room = (width - ROW_AROUND).max(0.0);
        let rows: Vec<View> = recents
            .iter()
            .enumerate()
            .map(|(at, recent)| recent_row(cx, at, &recent.path, room))
            .collect();
        let shown = (rows.len() as f32 * spacing::ROW_HEIGHT)
            .min(cx.size.1 * (1.0 - control::WELCOME_TOP_RATIO) - AROUND_LIST)
            .max(spacing::ROW_HEIGHT);
        let list = scroll_area(
            list_key(),
            scroll,
            shown,
            view::col(Key::named("calcita-recents-rows")).children(rows),
        );
        view::col(Key::named("calcita-recents"))
            .width(width)
            .gap(spacing::XS)
            .child(section_label(
                Key::named("calcita-recents-label"),
                copy::RECENTS,
                cx,
            ))
            .child(card(Key::named("calcita-recents-card"), vec![list], cx))
    });
    // The page is the drop target: the welcome page is placed inside it.
    view::col(page_key()).grow().child(welcome(
        cx.theme,
        "calcita",
        cx.size,
        copy::EMPTY_TITLE,
        copy::EMPTY_LEAD,
        vec![open],
        below,
    ))
}
