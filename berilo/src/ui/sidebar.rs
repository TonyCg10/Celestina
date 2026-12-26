//! The sidebar column: profile chip and navigation, address slot, pins, the space's tabs and the bottom row.

use berilo_core::Profile;
use celestina_app::{
    controls::{icon_button, Label},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    address, centred, dot, glyph, k_back, k_forward, k_home, k_new_tab, k_profile, k_reload,
    k_sidebar, line, list, pins::pin_grid, spaces, tabs::tab_row, text_style, Held, Ui, SIDE_PAD,
    TAB_GAP, TAB_RADIUS, TOP_ROW,
};
use crate::copy;

pub const SECTION_GAP: f32 = 8.0;
/// The profile name's room: what the chip leaves beside four 32 px buttons in the 264 px row.
const NAME_ROOM: f32 = 78.0;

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
            NAME_ROOM,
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
    centred(view::row(Key::named("top-row")))
        .height(TOP_ROW)
        .child(chip)
        .child(view::row(Key::named("top-fill")).grow())
        .child(icon_button(
            k_back(),
            "chevron-left",
            Label::new(copy::BACK),
            ui.history.0,
            cx,
        ))
        .child(icon_button(
            k_forward(),
            "chevron-right",
            Label::new(copy::FORWARD),
            ui.history.1,
            cx,
        ))
        .child(icon_button(
            k_reload(),
            "view-refresh",
            Label::new(copy::RELOAD),
            true,
            cx,
        ))
        .child(icon_button(
            k_home(),
            "go-home",
            Label::new(copy::HOME_LABEL),
            true,
            cx,
        ))
}

fn tab_list(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let ids = ui.shown_tabs(profile);
    let mut rows = view::col(Key::named("tabs")).gap(TAB_GAP);
    if ids.is_empty() {
        return rows.grow().child(empty_space(ui, profile, cx));
    }
    let mut dragged = None;
    for (i, id) in ids.into_iter().enumerate() {
        let held = Held::Tab(id);
        let lift = list::lifted(ui, held, i, cx);
        if let Some(row) = tab_row(ui, profile, id, false, cx) {
            let by = list::gap_shift(ui, held, i, cx);
            rows = rows.child(list::displaced(row, (0.0, by), lift.is_some()));
        }
        dragged = dragged.or(lift.map(|at| (id, at)));
    }
    rows = rows.child(
        centred(view::row(k_new_tab()))
            .height(ui.tab_row_height())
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
    );
    // Last, so it is painted over the slots.
    if let Some((id, at)) = dragged {
        let plate = tab_row(ui, profile, id, true, cx).and_then(|mut row| row.children.pop());
        if let Some(plate) = plate {
            let size = (None, ui.tab_row_height());
            rows = rows.child(list::floating(Held::Tab(id), (0.0, at), size, plate));
        }
    }
    list::viewport(ui, rows, cx)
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
        ui.inner_width() - 40.0,
        cx.theme.type_scale.caption,
        Weight::Regular,
        Role::TextLo,
    ))
}

/// The column, as wide as the sidebar. It is the compact overlay's content too.
pub fn sidebar(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let mut col = view::col(k_sidebar())
        .width(ui.width())
        .padding_xy(SIDE_PAD, SECTION_GAP)
        .gap(SECTION_GAP)
        .child(top_row(ui, profile, cx))
        .child(address::bar(ui, profile, cx));
    // Only the bottom row sits in the rounded window corner: it alone moves
    // in from the left, so the top row keeps its full width. A square window
    // keeps the plain padding.
    let mut bottom = spaces::bottom_row(ui, profile, cx);
    let radius = cx.theme.material.radius_window;
    if radius > 0.0 {
        let inset = celestina_app_kit::size::corner_inset(radius);
        let corner = taffy::LengthPercentage::length((inset - SIDE_PAD).max(0.0));
        if ui.right() {
            bottom.style.padding.right = corner;
        } else {
            bottom.style.padding.left = corner;
        }
        col.style.padding.bottom = taffy::LengthPercentage::length(inset.max(SECTION_GAP));
    }
    if let Some(pins) = pin_grid(ui, profile, cx) {
        col = col.child(pins);
    }
    col.child(spaces::header(ui, profile, cx))
        .child(tab_list(ui, profile, cx))
        .child(bottom)
}
