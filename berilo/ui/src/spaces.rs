//! Spaces: the header over the tabs, the bottom row of chips with "+N", the list menu and the context menu of a space.

use berilo_core::{Profile, SpaceId};
use celestina_app::{
    controls::{icon_button, Label},
    Key, MenuItem, MenuItemKind, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, ButtonMask, PointerSpec, View};

use super::{
    centred, glyph, k_add_space, k_chip, k_header, k_overflow, k_settings, k_sleep_space, line,
    list,
    tabs::{item, known_icon, row_spec, Menu},
    text_style, Held, MenuAction, Ui, BOTTOM_ROW, SPACE_CHIP, SPACE_HEADER,
};
use crate::copy;
use crate::prefs::ShortcutId;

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
    let mut who = centred(view::row(Key::named("space-header-plate")))
        .grow()
        .height(SPACE_HEADER)
        .radius(cx.theme.radius_button)
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .gap(cx.theme.spacing.sm)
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
    if ui.hover == Some(k_header()) {
        who = who.fill(Role::RowHover);
    }
    centred(view::row(Key::named("space-header-row")))
        .height(SPACE_HEADER)
        .child(
            view::pointer_area(k_header(), header_spec())
                .grow()
                .height(SPACE_HEADER)
                .child(who),
        )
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

/// The header and the rail's space tile: left opens the list, right the
/// space's menu; Enter opens the list.
pub(super) fn header_spec() -> PointerSpec {
    PointerSpec {
        buttons: ButtonMask::LEFT | ButtonMask::RIGHT,
        focusable: true,
        ..PointerSpec::default()
    }
}

fn chip(ui: &Ui, profile: &Profile, id: SpaceId) -> Option<View> {
    let space = profile.space(id)?;
    let key = k_chip(id);
    let plate = if id == ui.space {
        Some(Role::SelectedWash)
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
    // Their own row: the dragged chip is placed from its left edge.
    let mut chips = view::row(Key::named("chips")).gap(super::CHIP_GAP);
    chips.style.position = taffy::Position::Relative;
    let mut dragged = None;
    for (i, id) in ui.shown_chips(profile).into_iter().enumerate() {
        let held = Held::Chip(id);
        let lift = list::lifted(ui, held, i, cx);
        if let Some(c) = chip(ui, profile, id) {
            let by = list::gap_shift(ui, held, i, cx);
            chips = chips.child(list::displaced(c, (by, 0.0), lift.is_some()));
        }
        dragged = dragged.or(lift.map(|at| (id, at)));
    }
    if let Some((id, at)) = dragged {
        if let Some(body) = chip(ui, profile, id).and_then(|mut c| c.children.pop()) {
            let size = (Some(SPACE_CHIP), SPACE_CHIP);
            chips = chips.child(list::floating(Held::Chip(id), (at, 0.0), size, body));
        }
    }
    // In the odd density or text size the constant misses, the chips are cut,
    // never the buttons.
    chips.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    row = row.child(chips.clip());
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
    let label = Label::new(copy::SETTINGS);
    let mut settings = icon_button(k_settings(), "settings", label, true, cx);
    let mut downloads = super::panels::downloads_button(ui, false, None, cx);
    (settings.style.flex_shrink, downloads.style.flex_shrink) = (0.0, 0.0);
    row.child(view::row(Key::named("bottom-fill")).grow())
        .child(downloads)
        .child(settings)
}

/// The "+N" chip: how many spaces are not in the row.
pub fn overflow_chip(hidden: usize, cx: &ViewCx<'_>) -> View {
    let mut chip = centred(view::row(k_overflow()))
        .height(SPACE_CHIP)
        .radius(SPACE_CHIP / 2.0)
        .padding_xy(cx.theme.spacing.sm, 0.0)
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

/// The list behind the header and "+N": every space to switch to, a new one,
/// and the dialog of any of them.
pub fn list_menu(ui: &Ui, profile: &Profile) -> Menu {
    let mut menu = Menu::new();
    for space in &profile.spaces {
        let mut row = item(&space.name, space_icon(&space.icon));
        row.kind = MenuItemKind::Choice {
            current: space.id == ui.space,
        };
        menu.push(row, MenuAction::SwitchSpace(space.id));
    }
    menu.inert(MenuItem::separator());
    let mut new = item(copy::NEW_SPACE, "plus");
    new.key = ui.key_label(ShortcutId::NewSpace);
    menu.push(new, MenuAction::NewSpace);
    menu.inert(MenuItem::separator());
    menu.submenu(
        item(copy::SPACE_EDIT_ANY, "pencil"),
        profile
            .spaces
            .iter()
            .map(|s| {
                (
                    item(&s.name, space_icon(&s.icon)),
                    MenuAction::EditSpace(s.id),
                )
            })
            .collect(),
    );
    menu
}

/// The menu of one space: edit, sleep, delete.
pub fn space_menu(profile: &Profile, id: SpaceId) -> Menu {
    let mut menu = Menu::new();
    menu.push(item(copy::SPACE_EDIT, "pencil"), MenuAction::EditSpace(id));
    menu.push(item(copy::SPACE_SLEEP, "moon"), MenuAction::SleepSpace(id));
    menu.inert(MenuItem::separator());
    let mut delete = item(copy::MENU_DELETE_SPACE, "user-trash");
    delete.kind = MenuItemKind::Destructive;
    delete.enabled = profile.spaces.len() > 1;
    menu.push(delete, MenuAction::DeleteSpace(id));
    menu
}
