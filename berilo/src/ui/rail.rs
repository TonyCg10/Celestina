//! The 64 px icon column (D9–D12): profile, navigation, address button, pins, tabs, spaces, downloads and settings, and the address card that floats beside it.

use berilo_core::{Profile, TabId, TabState};
use celestina_app::{
    controls::{icon_button, Label},
    Key, ViewCx,
};
use celestina_app_pieces::tile_selected;
use celestina_paint::{Role, Theme};
use celestina_ui::{view, View};

use super::{
    address, centred, dot, floating_card, glyph, k_back, k_close, k_header, k_home, k_new_tab,
    k_pin, k_profile, k_reload, k_settings, k_tab,
    list::{self, list_row_spec},
    panels, spaces,
    tabs::{row_spec, title_of},
    Held, Ui, ADDRESS_HEIGHT, ADDRESS_RADIUS, HANDLE_WIDTH, ICON_SIZE, POPOVER_PAD, RAIL_TILE,
    RAIL_WIDTH, SPACE_CHIP, TAB_GAP, TAB_RADIUS, TAB_ROW,
};
use crate::copy;
use crate::prefs::ShortcutId;

/// The column's padding: 10 px at the sides turns 64 into the 44 px tiles.
const SIDE: f32 = (RAIL_WIDTH - RAIL_TILE) / 2.0;
const PAD_Y: f32 = 8.0;
const PROFILE_TILE: f32 = 40.0;
/// The floating address card's width and top, and the closing × of a tab tile.
pub const FLOAT_WIDTH: f32 = 520.0;
const FLOAT_TOP: f32 = PAD_Y + PROFILE_TILE + 4.0;
const CLOSE: f32 = 18.0;
const BADGE: f32 = 14.0;
/// A sleeping tile's opacity, as a sleeping row's.
const SLEEPING: f32 = 0.55;

/// Where the floating address card sits: beside the column, past the handle.
pub fn float_origin(ui: &Ui, theme: &Theme) -> (f32, f32) {
    // The column is a plate off the window's top; its side edge is the rail's.
    let top = super::window::sidebar_origin(ui, theme);
    (RAIL_WIDTH + HANDLE_WIDTH, top + FLOAT_TOP)
}

/// Where the suggestions of the floating address hang.
pub fn card_origin(ui: &Ui, theme: &Theme) -> (f32, f32) {
    let (x, y) = float_origin(ui, theme);
    (x, y + 2.0 * POPOVER_PAD + ADDRESS_HEIGHT + 4.0)
}

/// Where the shield, vault and permission panels hang beside the rail.
pub fn anchor(ui: &Ui, theme: &Theme) -> (f32, f32) {
    let top = super::window::sidebar_origin(ui, theme);
    (RAIL_WIDTH + 8.0, top + FLOAT_TOP)
}

fn tile(key: Key, height: f32) -> View {
    let mut tile = centred(view::row(key))
        .size(RAIL_TILE, height)
        .radius(TAB_RADIUS);
    tile.style.justify_content = taffy::JustifyContent::CENTER;
    tile
}

fn slot(name: &'static str, height: f32, button: View) -> View {
    let mut slot = centred(view::row(Key::named(name))).size(RAIL_TILE, height);
    slot.style.justify_content = taffy::JustifyContent::CENTER;
    slot.child(button)
}

fn beside(name: &'static str) -> Label {
    Label::new(name).beside()
}

fn tab_tile(
    ui: &Ui,
    profile: &Profile,
    id: TabId,
    pinned: bool,
    lifted: bool,
    cx: &ViewCx<'_>,
) -> Option<View> {
    let tab = profile.tab(id)?;
    let key = if pinned { k_pin(id) } else { k_tab(id) };
    let hovered = ui.hover == Some(key) || ui.hover == Some(k_close(id));
    let height = if pinned {
        ui.pin_height()
    } else {
        ui.tab_row_height()
    };
    let mut plate = tile(Key::indexed("rail-plate", id.0), height);
    if ui.active == Some(id) {
        plate = tile_selected(plate, cx.theme);
    } else if hovered || lifted {
        plate = plate.fill(Role::RowHover);
    }
    plate = plate.child(super::favicons::tab_icon(
        ui,
        Key::named("rail-tab-icon"),
        tab,
        super::favicons::TILE_FAVICON,
    ));
    if let Some(icon) = ui.live_icon(id) {
        plate = plate.child(
            glyph(Key::indexed("rail-live", id.0), icon, BADGE, Role::Accent)
                .absolute(2.0, height - BADGE - 2.0),
        );
    }
    if ui.is_waiting(id) {
        plate = plate.child(
            glyph(
                Key::indexed("rail-waiting", id.0),
                "info",
                BADGE,
                Role::Accent,
            )
            .absolute(2.0, 2.0),
        );
    }
    if tab.audio {
        plate = plate.child(
            glyph(
                Key::indexed("rail-audio", id.0),
                "music",
                BADGE,
                Role::Accent,
            )
            .absolute(RAIL_TILE - BADGE - 2.0, height - BADGE - 2.0),
        );
    }
    if tab.state == TabState::Crashed {
        plate = plate.child(
            glyph(
                Key::indexed("rail-crashed", id.0),
                "circle-alert",
                BADGE,
                Role::Danger,
            )
            .absolute(RAIL_TILE - BADGE - 2.0, height - BADGE - 2.0),
        );
    }
    if tab.state == TabState::Sleeping && ui.active != Some(id) {
        plate = plate.opacity(SLEEPING);
    }
    if hovered && !pinned && !lifted {
        plate = plate.child(
            icon_button(
                k_close(id),
                "x",
                Label::new(copy::CLOSE_TAB).beside(),
                true,
                cx,
            )
            .size(CLOSE, CLOSE)
            .absolute(RAIL_TILE - CLOSE, 0.0),
        );
    }
    let spec = if pinned { row_spec() } else { list_row_spec() };
    Some(
        view::pointer_area(key, spec)
            .size(RAIL_TILE, height)
            .label(Label::owned(title_of(tab)).beside().label_text(true))
            .child(plate),
    )
}

fn divider() -> View {
    view::row(Key::named("rail-divider"))
        .size(RAIL_TILE - 20.0, 1.0) // style: allow fixed geometry
        .fill(Role::Divider)
}

fn profile_tile(profile: &Profile) -> View {
    tile(k_profile(), PROFILE_TILE)
        .interactive()
        .focusable()
        .label(Label::owned(profile.name.clone()).beside().label_text(true))
        .child(dot(Key::named("profile-dot"), &profile.colour, 12.0))
}

fn address_tile(ui: &Ui, profile: &Profile) -> View {
    let label = Label::owned(
        address::site_name(ui, profile).unwrap_or_else(|| copy::SEARCH_PLACEHOLDER.to_owned()),
    );
    tile(address::k_address(), ADDRESS_HEIGHT)
        .radius(ADDRESS_RADIUS)
        .fill(Role::ControlFill)
        .interactive()
        .focusable()
        .label(
            ui.with_key(label, ShortcutId::FocusAddress)
                .beside()
                .label_text(true),
        )
        .child(glyph(
            Key::named("address-lead"),
            address::lead_glyph(ui, profile),
            18.0,
            Role::TextLo,
        ))
}

fn space_tile(ui: &Ui, profile: &Profile) -> View {
    let (name, icon) = profile
        .space(ui.space)
        .map_or((String::new(), "folder"), |s| {
            (s.name.clone(), spaces::space_icon(&s.icon))
        });
    let height = SPACE_CHIP + 12.0;
    let plate = tile(Key::named("rail-space-plate"), height).child(glyph(
        Key::named("rail-space-icon"),
        icon,
        ICON_SIZE,
        Role::TextHi,
    ));
    view::pointer_area(k_header(), spaces::header_spec())
        .size(RAIL_TILE, height)
        .label(Label::owned(name).beside().label_text(true))
        .child(plate)
}

/// The column: 64 px wide, the tiles 44 px.
pub fn column(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let mut col = centred(view::col(super::k_sidebar()))
        .width(RAIL_WIDTH)
        .padding_xy(SIDE, PAD_Y)
        .gap(TAB_GAP)
        .child(profile_tile(profile))
        .child(slot(
            "rail-back",
            TAB_ROW,
            icon_button(
                k_back(),
                "chevron-left",
                beside(copy::BACK),
                ui.history.0,
                cx,
            ),
        ))
        .child(slot(
            "rail-reload",
            TAB_ROW,
            icon_button(k_reload(), "view-refresh", beside(copy::RELOAD), true, cx),
        ))
        .child(slot(
            "rail-home",
            TAB_ROW,
            icon_button(
                k_home(),
                "go-home",
                ui.with_key(beside(copy::HOME_LABEL), ShortcutId::Home),
                true,
                cx,
            ),
        ))
        .child(address_tile(ui, profile))
        .children(
            ui.safety
                .share_active
                .then(|| slot("rail-share-stop", TAB_ROW, address::share_stop_button(cx))),
        )
        .child(slot("rail-shield", TAB_ROW, address::shield_button(cx)));
    for tab in &profile.pinned {
        col = col.children(tab_tile(ui, profile, tab.id, true, false, cx));
    }
    col = col.child(divider());
    let mut tabs = centred(view::col(Key::named("rail-tabs"))).gap(TAB_GAP);
    let mut dragged = None;
    for (i, id) in ui.shown_tabs(profile).into_iter().enumerate() {
        let held = Held::Tab(id);
        let lift = list::lifted(ui, held, i, cx);
        if let Some(tile) = tab_tile(ui, profile, id, false, false, cx) {
            let by = list::gap_shift(ui, held, i, cx);
            tabs = tabs.child(list::displaced(tile, (0.0, by), lift.is_some()));
        }
        dragged = dragged.or(lift.map(|at| (id, at)));
    }
    if let Some((id, at)) = dragged {
        let plate =
            tab_tile(ui, profile, id, false, true, cx).and_then(|mut tile| tile.children.pop());
        if let Some(plate) = plate {
            let size = (None, TAB_ROW);
            tabs = tabs.child(list::floating(Held::Tab(id), (0.0, at), size, plate));
        }
    }
    let new_tab = tile(k_new_tab(), TAB_ROW)
        .interactive()
        .focusable()
        .label(beside(copy::NEW_TAB).label_text(true))
        .child(glyph(
            Key::named("rail-new-icon"),
            "plus",
            16.0,
            Role::TextLo,
        ));
    col.child(list::viewport(ui, tabs, cx))
        .child(new_tab)
        .child(space_tile(ui, profile))
        .child(slot(
            "rail-downloads",
            TAB_ROW,
            panels::downloads_button(ui, true, cx),
        ))
        .child(slot(
            "rail-settings",
            TAB_ROW,
            icon_button(k_settings(), "settings", beside(copy::SETTINGS), true, cx),
        ))
}

/// The address field as a card beside the column (D11), with the key and
/// the shield; its suggestions hang under it.
pub fn floating_address(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let (x, y) = float_origin(ui, cx.theme);
    floating_card(view::col(Key::named("rail-address")), cx)
        .padding(cx.theme.metrics.plate_padding)
        .width(FLOAT_WIDTH)
        .fades_in()
        .absolute(x, y)
        .child(address::bar_in(
            ui,
            profile,
            cx,
            FLOAT_WIDTH - 2.0 * cx.theme.metrics.plate_padding,
            true,
        ))
}
