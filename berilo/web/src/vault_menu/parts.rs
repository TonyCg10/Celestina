//! The pieces the menu's screens are made of: header, sections, cards, rows,
//! chips, the scrolling body and the bottom tabs.

use celestina_app::{
    controls::{button, button_with_icon, icon_button, ButtonKind, ImageHandle, Label},
    scroll_area, Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use berilo_copy as copy;
use berilo_vault_io::{
    items::ItemKind,
    menu::{MenuShown, Screen},
};

use super::State;
use crate::kit::{centred, glyph, text_style, BUTTON};

/// The preview's header, row, chip, icon box and bottom tab heights.
const HEAD: f32 = 40.0;
pub(crate) const ROW: f32 = 52.0;
const CHIP: f32 = 28.0;
const ICON_BOX: f32 = 28.0;
const GLYPH: f32 = 18.0;
const ROW_GLYPH: f32 = 20.0;
/// What the body is tall before its first layout says.
const FIRST_BODY: f32 = 200.0;

pub(crate) fn k_body() -> Key {
    Key::named("vm-body")
}
pub(crate) fn k_scroll() -> Key {
    Key::named("vm-scroll")
}

pub(crate) fn text(key: Key, s: &str, size: f32, weight: Weight, role: Role) -> View {
    view::text(key, s, text_style(size, weight, role))
}

/// A wrapped line in the secondary size.
pub(crate) fn note(key: &str, s: &str, role: Role, cx: &ViewCx<'_>) -> View {
    let size = cx.theme.type_scale.caption;
    text(Key::named(key), s, size, Weight::Regular, role)
        .wrap()
        .min_width(0.0)
}

/// One line that gives way with an ellipsis.
pub(crate) fn elided(key: Key, s: &str, size: f32, weight: Weight, role: Role) -> View {
    text(key, s, size, weight, role).elide().min_width(0.0)
}

pub(crate) fn small_button(
    key: Key,
    icon: &'static str,
    label: &'static str,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    icon_button(key, icon, Label::new(label), enabled, cx).size(BUTTON, BUTTON)
}

/// A pill that is `on` or not.
pub(crate) fn chip(key: Key, label: &str, on: bool, cx: &ViewCx<'_>) -> View {
    let kind = if on {
        ButtonKind::Main
    } else {
        ButtonKind::Normal
    };
    button(key, label, kind, true, cx).height(CHIP)
}

/// A row of the header's height: what leads, the title and what follows.
pub(crate) fn head(back: bool, title: &str, actions: Vec<View>, cx: &ViewCx<'_>) -> View {
    let lead = if back {
        small_button(
            Key::named("vm-back"),
            "chevron-left",
            copy::VAULT_BACK,
            true,
            cx,
        )
    } else {
        let mut lead = centred(view::row(Key::named("vm-lead")))
            .width(HEAD - cx.theme.spacing.xs)
            .child(glyph(
                Key::named("vm-lead-key"),
                "key",
                ROW_GLYPH,
                Role::TextHi,
            ));
        lead.style.justify_content = taffy::JustifyContent::CENTER;
        lead
    };
    let title = elided(
        Key::named("vm-title"),
        title,
        cx.theme.type_scale.row_title,
        Weight::Semibold,
        Role::TextHi,
    )
    .grow();
    let mut row = centred(view::row(Key::named("vm-head")))
        .height(HEAD)
        .gap(cx.theme.spacing.xs)
        .child(lead)
        .child(title)
        .children(actions);
    row.style.flex_shrink = 0.0;
    row
}

/// The part that takes what is left of the card and scrolls.
pub(crate) fn body(state: &State, children: Vec<View>, cx: &ViewCx<'_>) -> View {
    let content = view::col(Key::named("vm-content"))
        .gap(cx.theme.spacing.xs)
        .children(children);
    let tall = state.body.unwrap_or(FIRST_BODY);
    let mut body = view::col(k_body()).grow().clip().child(scroll_area(
        k_scroll(),
        &state.scroll,
        tall,
        content,
    ));
    body.style.flex_basis = taffy::Dimension::length(0.0);
    body.style.min_size.height = taffy::LengthPercentageAuto::length(0.0);
    body
}

/// A row that keeps its own height at the bottom of the card.
pub(crate) fn foot(key: &str, mut row: View) -> View {
    row.key = Key::named(key);
    row.style.flex_shrink = 0.0;
    row
}

pub(crate) fn line(key: &str) -> View {
    let mut line = view::row(Key::named(key)).fill(Role::Divider).height(1.0);
    line.style.flex_shrink = 0.0;
    line
}

/// The three tabs, `screen`'s lit.
pub(crate) fn tabs(screen: Screen, cx: &ViewCx<'_>) -> View {
    let tab = |key: &str, icon: &'static str, label: &str, on: bool| {
        let role = if on { Role::Accent } else { Role::TextHi };
        let mut tab = view::col(Key::named(key))
            .grow()
            .padding_xy(0.0, cx.theme.spacing.xs)
            .gap(cx.theme.spacing.xs)
            .radius(cx.theme.metrics.radius.field)
            .interactive()
            .focusable()
            .child(glyph(Key::named(&format!("{key}-icon")), icon, GLYPH, role))
            .child(text(
                Key::named(&format!("{key}-label")),
                label,
                cx.theme.type_scale.caption,
                Weight::Regular,
                role,
            ));
        tab.style.align_items = taffy::AlignItems::CENTER;
        if on {
            tab = tab.fill(Role::AccentSoft);
        }
        tab
    };
    let row = view::row(Key::named("vm-tabs"))
        .child(tab(
            "vm-tab-vault",
            "key",
            copy::VAULT_TAB_VAULT,
            screen == Screen::List,
        ))
        .child(tab(
            "vm-tab-generator",
            "view-refresh",
            copy::VAULT_TAB_GENERATOR,
            screen == Screen::Generator,
        ))
        .child(tab(
            "vm-tab-trash",
            "user-trash",
            copy::VAULT_TAB_TRASH,
            screen == Screen::Trash,
        ));
    foot("vm-tabs", row)
}

/// A section's title and, at its end, how many it holds.
pub(crate) fn section(key: &str, title: &str, count: Option<usize>, cx: &ViewCx<'_>) -> View {
    let mut row = view::row(Key::named(key))
        .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.xs)
        .child(
            elided(
                Key::named(&format!("{key}-title")),
                title,
                cx.theme.type_scale.row_secondary,
                Weight::Semibold,
                Role::TextHi,
            )
            .grow(),
        );
    if let Some(count) = count {
        row = row.child(text(
            Key::named(&format!("{key}-count")),
            &count.to_string(),
            cx.theme.type_scale.caption,
            Weight::Regular,
            Role::TextFaint,
        ));
    }
    row
}

pub(crate) fn card(key: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    view::col(Key::named(key))
        .fill(Role::Card)
        .radius(cx.theme.metrics.radius.field)
        .padding(cx.theme.spacing.xs)
        .children(rows)
}

pub(crate) fn kind_name(kind: ItemKind) -> &'static str {
    match kind {
        ItemKind::Login => copy::VAULT_TYPE_LOGIN,
        ItemKind::Note => copy::VAULT_TYPE_NOTE,
        ItemKind::Card => copy::VAULT_TYPE_CARD,
        ItemKind::Identity => copy::VAULT_IDENTITY,
        ItemKind::SshKey => copy::VAULT_SSH_KEY,
    }
}

/// The type's glyph, in the box a site's icon will stand in.
pub(crate) fn icon_box(key: Key, kind: ItemKind) -> View {
    let name = match kind {
        ItemKind::Login => "globe",
        ItemKind::Note => "file-text",
        ItemKind::Card => "layout-template",
        ItemKind::Identity => "smile",
        ItemKind::SshKey => "terminal",
    };
    let mut boxed = centred(view::row(key))
        .size(ICON_BOX, ICON_BOX)
        .child(glyph(
            Key::named("vm-kind-glyph"),
            name,
            ROW_GLYPH,
            Role::TextHi,
        ));
    boxed.style.justify_content = taffy::JustifyContent::CENTER;
    boxed.style.flex_shrink = 0.0;
    boxed
}

/// An item's row: its box, name over `sub`, and `actions`.
pub(crate) fn item_row(
    key: Key,
    kind: ItemKind,
    name: &str,
    sub: &str,
    actions: Vec<View>,
    site: Option<ImageHandle>,
    cx: &ViewCx<'_>,
) -> View {
    let mut words = view::col(Key::named("vm-row-words"))
        .grow()
        .child(elided(
            Key::named("vm-row-name"),
            name,
            cx.theme.type_scale.body,
            Weight::Regular,
            Role::TextHi,
        ))
        .child(elided(
            Key::named("vm-row-sub"),
            sub,
            cx.theme.type_scale.caption,
            Weight::Regular,
            Role::TextFaint,
        ));
    words.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    centred(view::row(key))
        .height(ROW)
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .gap(cx.theme.spacing.sm)
        .child(row_icon(kind, site))
        .child(words)
        .children(actions)
}

/// A row's icon box: its site's picture, else the type's glyph.
fn row_icon(kind: ItemKind, site: Option<ImageHandle>) -> View {
    let key = Key::named("vm-row-icon");
    let Some(image) = site else {
        return icon_box(key, kind);
    };
    let picture = view::picture(
        Key::named("vm-row-site"),
        image.id,
        image.size,
        ROW_GLYPH / 4.0,
    )
    .size(ROW_GLYPH, ROW_GLYPH);
    let mut held = centred(view::row(key))
        .size(ICON_BOX, ICON_BOX)
        .child(picture);
    held.style.justify_content = taffy::JustifyContent::CENTER;
    held.style.flex_shrink = 0.0;
    held
}

/// A screen with nothing but its words: locked, off or not read yet.
pub(crate) fn message(off: Option<&str>, shown: &MenuShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut col = view::col(Key::named("vm-message"))
        .grow()
        .gap(cx.theme.spacing.sm);
    col.style.align_items = taffy::AlignItems::CENTER;
    col.style.justify_content = taffy::JustifyContent::CENTER;
    col = col.child(glyph(
        Key::named("vm-locked-icon"),
        "lock",
        BUTTON,
        Role::TextHi,
    ));
    match off {
        Some(reason) => col = col.child(note("vm-off", reason, Role::TextHi, cx)),
        None => {
            col = col
                .child(text(
                    Key::named("vm-locked"),
                    copy::VAULT_LOCKED,
                    cx.theme.type_scale.row_title,
                    Weight::Semibold,
                    Role::TextHi,
                ))
                .child(note(
                    "vm-locked-hint",
                    copy::VAULT_LOCKED_HINT,
                    Role::TextFaint,
                    cx,
                ))
                .child(button(
                    Key::named("vm-unlock"),
                    copy::VAULT_UNLOCK,
                    ButtonKind::Main,
                    !shown.busy,
                    cx,
                ));
        }
    }
    if let Some(notice) = shown.notice {
        col = col.child(note("vm-notice", notice, Role::TextHi, cx));
    }
    vec![head(false, copy::VAULT_TITLE, Vec::new(), cx), col]
}

/// The line a fill asks first.
pub(crate) fn confirm(line: &str, cx: &ViewCx<'_>) -> View {
    let actions = view::row(Key::named("vm-confirm-actions"))
        .gap(cx.theme.spacing.sm)
        .child(button(
            Key::named("vm-confirm"),
            copy::VAULT_SEND,
            ButtonKind::Main,
            true,
            cx,
        ))
        .child(button(
            Key::named("vm-cancel-confirm"),
            copy::VAULT_CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ));
    let col = view::col(Key::named("vm-confirm-row"))
        .gap(cx.theme.spacing.xs)
        .child(note("vm-confirm-line", line, Role::TextHi, cx))
        .child(actions);
    foot("vm-confirm-row", col)
}

/// The notice and the offline line, at the top of what scrolls.
pub(crate) fn warnings(shown: &MenuShown, cx: &ViewCx<'_>) -> Vec<View> {
    let mut out = Vec::new();
    if let Some(notice) = shown.notice {
        out.push(foot(
            "vm-notice-row",
            view::col(Key::named("vm-notice-row")).child(note(
                "vm-notice",
                notice,
                Role::TextHi,
                cx,
            )),
        ));
    }
    if shown.offline {
        let col = view::col(Key::named("vm-offline"))
            .gap(cx.theme.spacing.xs)
            .child(note(
                "vm-offline-title",
                copy::VAULT_OFFLINE,
                Role::TextHi,
                cx,
            ))
            .child(note(
                "vm-offline-line",
                copy::VAULT_OFFLINE_LINE,
                Role::TextFaint,
                cx,
            ))
            .child(
                view::row(Key::named("vm-offline-actions")).child(button_with_icon(
                    Key::named("vm-retry"),
                    "view-refresh",
                    copy::VAULT_RETRY,
                    ButtonKind::Normal,
                    true,
                    cx,
                )),
            );
        out.push(foot("vm-offline", col));
    }
    out
}
