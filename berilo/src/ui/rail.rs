//! The frame of the icon column (D9–D12): the 64 px column with profile, pins, tabs and new tab, the top bar with the space selector, navigation, address, downloads and settings, and where cards hang under it.

use berilo_core::{Profile, TabId, TabState};
use celestina_app::{
    controls::{icon_button, Label},
    Key, ViewCx,
};
use celestina_app_pieces::tile_selected;
use celestina_paint::{Role, ShapePath, Weight};
use celestina_tokens::control;
use celestina_ui::{view, DrawPart, DrawShape, Ink, View};

use super::{
    address, centred, dot, glyph, k_back, k_forward, k_header, k_home, k_new_tab, k_pin, k_profile,
    k_reload, k_settings, k_tab, line,
    list::{self, list_row_spec},
    panels, sheets, spaces, suggestions,
    tabs::{row_spec, title_of},
    window, Held, Ui, ADDRESS_HEIGHT, RAIL_TILE, RAIL_WIDTH, TAB_GAP, TAB_RADIUS, TAB_ROW,
};
use crate::copy;
use crate::prefs::ShortcutId;

const PAD_Y: f32 = 8.0;
const PROFILE_TILE: f32 = 40.0;
const BADGE: f32 = 14.0;
/// A sleeping tile's opacity, as a sleeping row's.
const SLEEPING: f32 = 0.55;

/// The top bar is as thick as the column.
pub const BAR_HEIGHT: f32 = RAIL_WIDTH;
/// The inner curve where the page starts.
pub const FRAME_CURVE: f32 = 16.0;
/// The bar's padding at its two ends and the gap between its items (preview).
const BAR_START: f32 = 6.0;
const BAR_END: f32 = 10.0;
const BAR_GAP: f32 = 2.0;
/// The space selector has one width, so what hangs under the bar is placed
/// without a layout pass.
const SPACE_WIDTH: f32 = 140.0;
const SPACE_ICON: f32 = 18.0;
const ADDRESS_MAX: f32 = 520.0;
/// Below the bar and off the window's edge.
const HUNG_GAP: f32 = 4.0;
const EDGE: f32 = 8.0;

/// Where the bar starts in a window: after the column, or at the window's
/// edge when the column is on the right.
fn bar_left(ui: &Ui) -> f32 {
    if ui.right() {
        0.0
    } else {
        RAIL_WIDTH
    }
}

/// The address field's left edge (in the window) and width: centred between
/// home and downloads.
pub fn address_span(ui: &Ui, window_w: f32) -> (f32, f32) {
    let button = control::ICON_BUTTON_SIZE;
    let stop = ui.safety.share_active;
    // Selector, four buttons, two fills, the address, downloads, settings.
    let items = 10.0 + f32::from(u8::from(stop));
    let fixed = BAR_START
        + BAR_END
        + SPACE_WIDTH
        + 6.0 * button
        + if stop { address::BUTTON } else { 0.0 }
        + (items - 1.0) * BAR_GAP;
    let room = (window_w - RAIL_WIDTH - fixed).max(0.0);
    let width = room.min(ADDRESS_MAX);
    let before = BAR_START + SPACE_WIDTH + 4.0 * button + 6.0 * BAR_GAP;
    (bar_left(ui) + before + (room - width) / 2.0, width)
}

/// `x` moved left as far as a card `width` wide needs to stay in the window.
fn within(x: f32, width: f32, window_w: f32) -> f32 {
    x.min(window_w - width - EDGE).max(EDGE)
}

/// Where the suggestions of the bar's field hang.
pub fn card_origin(ui: &Ui, window_w: f32) -> (f32, f32) {
    let (x, _) = address_span(ui, window_w);
    (
        within(x, suggestions::WIDTH, window_w),
        BAR_HEIGHT + HUNG_GAP,
    )
}

/// Where the vault panel and the permission sheets hang.
pub fn anchor(ui: &Ui, window_w: f32) -> (f32, f32) {
    let (x, _) = address_span(ui, window_w);
    (
        within(x, sheets::ANCHOR_WIDTH, window_w),
        BAR_HEIGHT + HUNG_GAP,
    )
}

/// Where the downloads panel hangs: under its button, at the bar's end.
pub fn downloads_origin(ui: &Ui, window_w: f32) -> (f32, f32) {
    let end = bar_left(ui) + window_w - RAIL_WIDTH;
    (
        within(
            end - panels::DOWNLOADS_WIDTH - EDGE,
            panels::DOWNLOADS_WIDTH,
            window_w,
        ),
        BAR_HEIGHT + HUNG_GAP,
    )
}

fn tile(key: Key, height: f32) -> View {
    let mut tile = centred(view::row(key))
        .size(RAIL_TILE, height)
        .radius(TAB_RADIUS);
    tile.style.justify_content = taffy::JustifyContent::CENTER;
    tile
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
    let hovered = ui.hover == Some(key);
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

/// The column: 64 px wide, the tiles 44 px.
pub fn column(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let mut col = centred(view::col(super::k_sidebar()))
        .width(RAIL_WIDTH)
        .padding_xy(0.0, PAD_Y)
        .gap(TAB_GAP)
        .child(profile_tile(profile));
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
    col.child(list::viewport(ui, tabs, cx)).child(new_tab)
}

/// The space's icon and name; it opens what the sidebar's header opens.
fn space_selector(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let (name, icon) = profile
        .space(ui.space)
        .map_or((String::new(), "folder"), |s| {
            (s.name.clone(), spaces::space_icon(&s.icon))
        });
    let mut plate = centred(view::row(Key::named("frame-space-plate")))
        .size(SPACE_WIDTH, ADDRESS_HEIGHT)
        .radius(cx.theme.radius_button)
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .gap(cx.theme.spacing.sm)
        .child(glyph(
            Key::named("frame-space-icon"),
            icon,
            SPACE_ICON,
            Role::TextHi,
        ))
        .child(line(
            Key::named("frame-space-name"),
            &name,
            SPACE_WIDTH - 3.0 * cx.theme.spacing.sm - SPACE_ICON,
            cx.theme.type_scale.row_secondary,
            Weight::Semibold,
            Role::TextHi,
        ));
    if ui.hover == Some(k_header()) {
        plate = plate.fill(Role::RowHover);
    }
    let mut area = view::pointer_area(k_header(), spaces::header_spec())
        .size(SPACE_WIDTH, ADDRESS_HEIGHT)
        .label(name)
        .child(plate);
    area.style.flex_shrink = 0.0;
    area
}

/// The bar that joins the column over the page.
fn top_bar(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let (_, width) = address_span(ui, cx.size.0);
    let mut field = address::bar_in(ui, profile, cx, width, true).width(width);
    field.style.flex_shrink = 0.0;
    let fill = |name| view::row(Key::named(name)).grow();
    let mut bar = centred(view::row(Key::named("frame-bar")))
        .height(BAR_HEIGHT)
        .gap(BAR_GAP)
        .fill(Role::Card)
        .child(space_selector(ui, profile, cx))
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
            ui.with_key(Label::new(copy::HOME_LABEL), ShortcutId::Home),
            true,
            cx,
        ))
        .child(fill("frame-before"))
        .child(field)
        .child(fill("frame-after"))
        .children(
            ui.safety
                .share_active
                .then(|| address::share_stop_button(cx)),
        )
        .child(panels::downloads_button(ui, false, cx))
        .child(icon_button(
            k_settings(),
            "settings",
            Label::new(copy::SETTINGS),
            true,
            cx,
        ));
    bar.style.padding.left = taffy::LengthPercentage::length(BAR_START);
    bar.style.padding.right = taffy::LengthPercentage::length(BAR_END);
    bar.style.flex_shrink = 0.0;
    bar
}

/// The concave piece that carries the frame's colour round the page's corner.
fn corner(right: bool) -> View {
    // A quarter circle as one cubic.
    const K: f32 = 0.552_284_8;
    let r = FRAME_CURVE;
    let x = |x: f32| if right { r - x } else { x };
    let mut path = ShapePath::new();
    path.move_to(x(0.0), 0.0);
    path.line_to(x(r), 0.0);
    path.cubic_to(
        (x(r * (1.0 - K)), 0.0),
        (x(0.0), r * (1.0 - K)),
        (x(0.0), r),
    );
    path.close();
    view::draw(
        Key::named("frame-corner"),
        vec![DrawPart {
            shape: DrawShape::Area { path },
            ink: Ink::of(Role::Card),
        }],
    )
    .size(r, r)
}

/// What stands beside the column: the bar and the page under it, flush with
/// the window's edges, curved only where the two bars meet.
pub fn beside_column(ui: &Ui, profile: &Profile, page: View, cx: &ViewCx<'_>) -> View {
    let right = ui.right();
    let mut frame = window::page_plate(profile, page, right, FRAME_CURVE);
    // The plate is rounded and clipped at all four corners, so it runs past
    // the window by the curve on the three that stay square.
    let out = taffy::LengthPercentageAuto::length(-FRAME_CURVE);
    let back = taffy::LengthPercentage::length(FRAME_CURVE);
    (frame.style.margin.bottom, frame.style.padding.bottom) = (out, back);
    if right {
        (frame.style.margin.left, frame.style.padding.left) = (out, back);
    } else {
        (frame.style.margin.right, frame.style.padding.right) = (out, back);
    }
    frame.style.min_size.height = taffy::LengthPercentageAuto::length(0.0);
    let at = if right {
        cx.size.0 - RAIL_WIDTH - FRAME_CURVE
    } else {
        0.0
    };
    let mut beside = view::col(Key::named("page-plate"))
        .grow()
        .child(top_bar(ui, profile, cx))
        .child(frame)
        .child(corner(right).absolute(at, BAR_HEIGHT));
    beside.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    beside
}
