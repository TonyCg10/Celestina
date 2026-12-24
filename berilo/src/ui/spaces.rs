//! Spaces: the header over the tabs, the bottom row of chips with "+N", the full list popover and the context menu of a space.

use berilo_core::{Profile, SpaceId, TabState};
use celestina_app::{
    controls::{icon_button, Label},
    Key, MenuIcon, MenuItem, MenuItemKind, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    centred, glyph, k_add_space, k_chip, k_header, k_new_space_row, k_overflow, k_popover, k_row,
    k_row_edit, k_row_sleep, k_settings, k_sleep_space, line, tabs::known_icon, tabs::row_spec,
    text_style, MenuAction, Ui, BOTTOM_ROW, POPOVER_PAD, POPOVER_RADIUS, POPOVER_ROW,
    POPOVER_WIDTH, SPACE_CHIP, SPACE_HEADER,
};
use crate::copy;

pub(super) fn space_icon(icon: &str) -> &'static str {
    known_icon(icon)
}

/// Name of the space with its icon, the chevron that opens the list and the
/// "put the space to sleep" button.
pub fn header(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let (name, icon) = profile
        .space(ui.space)
        .map_or((String::new(), "folder"), |s| {
            (s.name.clone(), space_icon(&s.icon))
        });
    let who = centred(view::row(k_header()))
        .grow()
        .height(SPACE_HEADER)
        .radius(10.0)
        .padding_xy(8.0, 0.0)
        .gap(8.0)
        .interactive()
        .focusable()
        .child(glyph(Key::named("space-icon"), icon, 18.0, Role::TextLo))
        .child(line(
            Key::named("space-name"),
            &name,
            150.0,
            cx.theme.type_scale.row_secondary,
            Weight::Semibold,
            Role::TextHi,
        ))
        .child(glyph(
            Key::named("space-chevron"),
            "chevron-down",
            14.0,
            Role::TextFaint,
        ));
    centred(view::row(Key::named("space-header-row")))
        .height(SPACE_HEADER)
        .child(who)
        .child(
            icon_button(
                k_sleep_space(),
                "moon",
                Label::new(copy::SLEEP_SPACE),
                true,
                cx,
            )
            .size(SPACE_HEADER, SPACE_HEADER),
        )
}

fn chip(ui: &Ui, profile: &Profile, id: SpaceId) -> Option<View> {
    let space = profile.space(id)?;
    let key = k_chip(id);
    let plate = if id == ui.space {
        Some(Role::AccentSoft)
    } else if ui.hover == Some(key) {
        Some(Role::RowHover)
    } else {
        None
    };
    let mut body = centred(view::row(Key::indexed("chip-plate", id.0)))
        .grow()
        .radius(SPACE_CHIP / 2.0);
    body.style.justify_content = taffy::JustifyContent::CENTER;
    if let Some(role) = plate {
        body = body.fill(role);
    }
    body = body.child(glyph(
        Key::named("chip-icon"),
        space_icon(&space.icon),
        16.0,
        Role::TextHi,
    ));
    Some(
        view::pointer_area(key, row_spec())
            .size(SPACE_CHIP, SPACE_CHIP)
            .child(body),
    )
}

/// The bottom row: the first spaces and the active one, "+N" for the rest,
/// then downloads and settings. The downloads button is only the slot.
pub fn bottom_row(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let (_, hidden) = ui.bottom_row(profile);
    let mut row = centred(view::row(Key::named("bottom-row")))
        .height(BOTTOM_ROW)
        .gap(super::CHIP_GAP);
    for id in ui.shown_chips(profile) {
        if let Some(c) = chip(ui, profile, id) {
            row = row.child(c);
        }
    }
    row = if hidden > 0 {
        row.child(overflow_chip(hidden, cx))
    } else {
        let mut add = centred(view::row(k_add_space()))
            .size(SPACE_CHIP, SPACE_CHIP)
            .radius(SPACE_CHIP / 2.0)
            .interactive()
            .focusable()
            .label(copy::NEW_SPACE)
            .child(glyph(Key::named("add-icon"), "plus", 16.0, Role::TextLo));
        add.style.justify_content = taffy::JustifyContent::CENTER;
        row.child(add)
    };
    row.child(view::row(Key::named("bottom-fill")).grow())
        .child(super::panels::downloads_button(ui, false, cx))
        .child(icon_button(
            k_settings(),
            "settings",
            Label::new(copy::SETTINGS),
            true,
            cx,
        ))
}

/// The "+N" chip: how many spaces are not in the row.
pub fn overflow_chip(hidden: usize, cx: &ViewCx<'_>) -> View {
    let mut chip = centred(view::row(k_overflow()))
        .height(SPACE_CHIP)
        .radius(SPACE_CHIP / 2.0)
        .padding_xy(8.0, 0.0)
        .fill(Role::ControlFill)
        .interactive()
        .focusable();
    chip.style.justify_content = taffy::JustifyContent::CENTER;
    chip.child(view::text(
        Key::named("overflow-text"),
        &format!("+{hidden}"),
        text_style(cx.theme.type_scale.caption, Weight::Semibold, Role::TextLo),
    ))
}

/// The full list: name, tabs and how many sleep, the actions on the row under
/// the pointer, and "Nuevo espacio".
pub fn list_popover(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>, at: (f32, f32)) -> View {
    let mut card = super::floating_card(view::col(k_popover()))
        .radius(POPOVER_RADIUS)
        .padding(POPOVER_PAD)
        .width(POPOVER_WIDTH)
        .fades_in()
        .absolute(at.0, at.1);
    for space in &profile.spaces {
        let asleep = space
            .tabs
            .iter()
            .filter(|t| t.state == TabState::Sleeping)
            .count();
        let current = space.id == ui.space;
        let hovered = ui.hover == Some(k_row(space.id));
        let mut row = centred(view::row(k_row(space.id)))
            .height(POPOVER_ROW)
            .radius(10.0)
            .padding_xy(10.0, 0.0)
            .gap(10.0)
            .interactive()
            .focusable()
            .child(glyph(
                Key::named("row-icon"),
                space_icon(&space.icon),
                20.0,
                Role::TextHi,
            ))
            .child(
                view::col(Key::named("row-text"))
                    .grow()
                    .child(line(
                        Key::named("row-name"),
                        &space.name,
                        170.0,
                        cx.theme.type_scale.row_secondary,
                        Weight::Regular,
                        Role::TextHi,
                    ))
                    .child(line(
                        Key::named("row-sub"),
                        &copy::space_summary(space.tabs.len(), asleep),
                        170.0,
                        cx.theme.type_scale.caption,
                        Weight::Regular,
                        Role::TextFaint,
                    )),
            );
        if hovered {
            row = row
                .child(icon_button(
                    k_row_edit(space.id),
                    "pencil",
                    Label::new(copy::SPACE_EDIT),
                    true,
                    cx,
                ))
                .child(icon_button(
                    k_row_sleep(space.id),
                    "moon",
                    Label::new(copy::SPACE_SLEEP),
                    true,
                    cx,
                ));
        } else if current {
            row = row.child(glyph(Key::named("row-check"), "check", 16.0, Role::Accent));
        }
        card = card.child(row);
    }
    card.child(
        centred(view::row(k_new_space_row()))
            .height(POPOVER_ROW)
            .radius(10.0)
            .padding_xy(10.0, 0.0)
            .gap(10.0)
            .interactive()
            .focusable()
            .child(glyph(Key::named("new-icon"), "plus", 20.0, Role::TextHi))
            .child(view::text(
                Key::named("new-text"),
                copy::NEW_SPACE,
                text_style(
                    cx.theme.type_scale.row_secondary,
                    Weight::Regular,
                    Role::TextHi,
                ),
            )),
    )
}

fn entry(label: &str, icon: &'static str, kind: MenuItemKind) -> MenuItem {
    MenuItem {
        label: label.to_owned(),
        kind,
        icon: Some(MenuIcon::Semantic(icon)),
        ..MenuItem::default()
    }
}

/// The menu of a space chip: sleep, edit, delete.
pub fn space_menu(profile: &Profile, id: SpaceId) -> (Vec<MenuItem>, Vec<Option<MenuAction>>) {
    let mut delete = entry(
        copy::MENU_DELETE_SPACE,
        "user-trash",
        MenuItemKind::Destructive,
    );
    delete.enabled = profile.spaces.len() > 1;
    (
        vec![
            entry(copy::SPACE_SLEEP, "moon", MenuItemKind::Action),
            entry(copy::SPACE_EDIT, "pencil", MenuItemKind::Action),
            delete,
        ],
        vec![
            Some(MenuAction::SleepSpace(id)),
            Some(MenuAction::EditSpace(id)),
            Some(MenuAction::DeleteSpace(id)),
        ],
    )
}
