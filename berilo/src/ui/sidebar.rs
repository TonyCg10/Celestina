//! The sidebar column: profile chip and navigation, address slot, pins, the space's tabs and the bottom row.

use berilo_core::Profile;
use celestina_app::{
    controls::{icon_button, Label},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    address, centred, dot, glyph, k_back, k_forward, k_new_tab, k_profile, k_reload, k_sidebar,
    line, pins::pin_grid, spaces, tabs::tab_row, text_style, Ui, ADDRESS_HEIGHT, SIDEBAR_INNER,
    SIDEBAR_WIDTH, TAB_GAP, TAB_RADIUS, TAB_ROW, TOP_ROW,
};
use crate::copy;

/// Padding that turns the 276 px column into its 264 px interior.
pub const SIDE_PAD: f32 = (SIDEBAR_WIDTH - SIDEBAR_INNER) / 2.0;
pub const SECTION_GAP: f32 = 8.0;

fn top_row(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let chip = centred(view::row(k_profile()))
        .height(32.0)
        .radius(16.0)
        .padding_xy(8.0, 0.0)
        .gap(8.0)
        .interactive()
        .focusable()
        .child(dot(Key::named("profile-dot"), &profile.colour, 10.0))
        .child(line(
            Key::named("profile-name"),
            &profile.name,
            110.0,
            cx.theme.type_scale.row_secondary,
            Weight::Semibold,
            Role::TextHi,
        ))
        .child(glyph(
            Key::named("profile-chevron"),
            "chevron-down",
            16.0,
            Role::TextFaint,
        ));
    let _ = ui;
    centred(view::row(Key::named("top-row")))
        .height(TOP_ROW)
        .child(chip)
        .child(view::row(Key::named("top-fill")).grow())
        .child(icon_button(
            k_back(),
            "chevron-left",
            Label::new(copy::BACK),
            true,
            cx,
        ))
        .child(icon_button(
            k_forward(),
            "chevron-right",
            Label::new(copy::FORWARD),
            true,
            cx,
        ))
        .child(icon_button(
            k_reload(),
            "view-refresh",
            Label::new(copy::RELOAD),
            true,
            cx,
        ))
}

fn tab_list(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let ids = ui.shown_tabs(profile);
    let mut list = view::col(Key::named("tabs")).grow().gap(TAB_GAP);
    if ids.is_empty() {
        return list.child(empty_space(ui, profile, cx));
    }
    for id in ids {
        if let Some(row) = tab_row(ui, profile, id, cx) {
            list = list.child(row);
        }
    }
    list.child(
        centred(view::row(k_new_tab()))
            .height(TAB_ROW)
            .radius(TAB_RADIUS)
            .padding_xy(10.0, 0.0)
            .gap(8.0)
            .interactive()
            .focusable()
            .child(glyph(
                Key::named("new-tab-icon"),
                "plus",
                16.0,
                Role::TextLo,
            ))
            .child(view::text(
                Key::named("new-tab-text"),
                copy::NEW_TAB,
                text_style(
                    cx.theme.type_scale.row_secondary,
                    Weight::Regular,
                    Role::TextLo,
                ),
            )),
    )
}

/// What a space with no tab shows (preview 1E).
fn empty_space(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let name = profile
        .space(ui.space)
        .map(|s| s.name.as_str())
        .unwrap_or("");
    let mut col = centred(view::col(Key::named("empty-space")))
        .grow()
        .gap(6.0)
        .padding(20.0);
    col.style.justify_content = taffy::JustifyContent::CENTER;
    col.child(glyph(
        Key::named("empty-icon"),
        "folder",
        32.0,
        Role::TextFaint,
    ))
    .child(view::text(
        Key::named("empty-title"),
        copy::EMPTY_SPACE,
        text_style(cx.theme.type_scale.body, Weight::Regular, Role::TextHi),
    ))
    .child(line(
        Key::named("empty-hint"),
        &copy::empty_space_hint(name),
        SIDEBAR_INNER - 40.0,
        cx.theme.type_scale.caption,
        Weight::Regular,
        Role::TextLo,
    ))
}

/// Where the popovers hang: under the profile row, or under the space header.
pub fn popover_origin(profile: &Profile, list: bool) -> (f32, f32) {
    let rows = profile.pinned.len().div_ceil(super::PIN_COLUMNS);
    let pins = if rows == 0 {
        0.0
    } else {
        rows as f32 * (super::PIN_HEIGHT + 4.0) - 4.0 + SECTION_GAP
    };
    let header = SECTION_GAP + TOP_ROW + SECTION_GAP + ADDRESS_HEIGHT + SECTION_GAP + pins;
    if list {
        (SIDE_PAD + 8.0, header + super::SPACE_HEADER)
    } else {
        (SIDE_PAD + 8.0, SECTION_GAP + TOP_ROW)
    }
}

/// The column, as wide as the sidebar. It is the compact overlay's content too.
pub fn sidebar(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let mut col = view::col(k_sidebar())
        .width(SIDEBAR_WIDTH)
        .padding_xy(SIDE_PAD, SECTION_GAP)
        .gap(SECTION_GAP)
        .child(top_row(ui, profile, cx))
        .child(address::bar(ui, profile, cx));
    if let Some(pins) = pin_grid(ui, profile, cx) {
        col = col.child(pins);
    }
    col.child(spaces::header(ui, profile, cx))
        .child(tab_list(ui, profile, cx))
        .child(spaces::bottom_row(ui, profile, cx))
}
