//! The frame of the icon column (D9–D12): the column with profile, pins, tabs and new tab, the top bar with the space selector, navigation, address, downloads and settings, and where cards hang under it.

use berilo_core::{Profile, TabId, TabState};
use celestina_app::{
    controls::{icon_button, spinner_of, Label},
    Key, ViewCx,
};
use celestina_app_pieces::tile_selected;
use celestina_paint::{Role, ShapePath, Weight};
use celestina_tokens::icon;
use celestina_ui::{view, DrawPart, DrawShape, Ink, View};

use crate::web::frame::{self, reshape, wash};

use super::{
    address, centred, dot, glyph, k_back, k_forward, k_header, k_home, k_new_tab, k_pin, k_profile,
    k_reload, k_settings, k_tab, line,
    list::{self, list_row_spec},
    panels, sheets, spaces, suggestions,
    tabs::{row_spec, title_of},
    window, Held, Ui, TAB_GAP,
};
use crate::copy;
use crate::prefs::{BarItem, ColumnItem, ShortcutId};

const BADGE: f32 = 14.0;
/// A sleeping tile's opacity, as a sleeping row's.
const SLEEPING: f32 = 0.55;

/// The gap between the bar's items (preview).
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
        ui.frame().thickness
    }
}

/// The corner of plates, the address field and the frame's curve.
fn corner_radius(ui: &Ui, cx: &ViewCx<'_>) -> f32 {
    ui.frame().radius(cx.theme.metrics.radius.window)
}

/// Where what hangs under the bar starts.
fn under_bar(ui: &Ui) -> f32 {
    ui.frame().thickness + HUNG_GAP
}

/// The bar's room for the address field and how far the items before it
/// reach, from the bar's left edge.
struct Span {
    before: f32,
    room: f32,
}

/// How wide `item` stands in the bar; the address is what takes the rest.
fn width_of(ui: &Ui, item: BarItem) -> f32 {
    match item {
        BarItem::Space => SPACE_WIDTH,
        BarItem::Address => 0.0,
        _ => ui.frame().element,
    }
}

/// What the items before `item` take, each with its gap.
fn ahead_of(ui: &Ui, item: BarItem) -> f32 {
    let order = &ui.settings_values().bar_order;
    let ahead = order.iter().take_while(|i| **i != item);
    ahead.map(|i| width_of(ui, *i) + BAR_GAP).sum()
}

fn span(ui: &Ui, window_w: f32) -> Span {
    let frame = ui.frame();
    let order = &ui.settings_values().bar_order;
    let stop = ui.safety.share_active;
    // Every item, the two fills around the address and the share's stop.
    let children = order.len() + 2 + usize::from(stop);
    let fixed = 2.0 * frame.inset()
        + order.iter().map(|i| width_of(ui, *i)).sum::<f32>()
        + if stop { frame.element } else { 0.0 }
        + (children - 1) as f32 * BAR_GAP;
    Span {
        // The last term is the gap after the fill.
        before: frame.inset() + ahead_of(ui, BarItem::Address) + BAR_GAP,
        room: (window_w - frame.thickness - fixed).max(0.0),
    }
}

/// The address field's left edge (in the window) and width: centred on the
/// bar, so it stands over what the page centres, and moved only as far as the
/// items beside it need.
pub fn address_span(ui: &Ui, window_w: f32) -> (f32, f32) {
    let Span { before, room } = span(ui, window_w);
    let width = room.min(ADDRESS_MAX);
    let bar = (window_w - ui.frame().thickness).max(0.0);
    let x = ((bar - width) / 2.0).clamp(before, before + room - width);
    (bar_left(ui) + x, width)
}

/// `x` moved left as far as a card `width` wide needs to stay in the window.
fn within(x: f32, width: f32, window_w: f32) -> f32 {
    x.min(window_w - width - EDGE).max(EDGE)
}

/// Where the suggestions of the bar's field hang.
pub fn card_origin(ui: &Ui, window_w: f32) -> (f32, f32) {
    let (x, _) = address_span(ui, window_w);
    (within(x, suggestions::WIDTH, window_w), under_bar(ui))
}

/// Where the permission sheets hang, and the vault menu before its key is laid out.
pub fn anchor(ui: &Ui, window_w: f32) -> (f32, f32) {
    let (x, _) = address_span(ui, window_w);
    (within(x, sheets::ANCHOR_WIDTH, window_w), under_bar(ui))
}

/// Where the downloads panel hangs: at the bar's end, or under its button
/// when that stands before the address.
pub fn downloads_origin(ui: &Ui, window_w: f32) -> (f32, f32) {
    let order = &ui.settings_values().bar_order;
    let at = |item| order.iter().position(|i| *i == item);
    let x = if at(BarItem::Downloads) < at(BarItem::Address) {
        bar_left(ui) + ui.frame().inset() + ahead_of(ui, BarItem::Downloads)
    } else {
        let end = bar_left(ui) + window_w - ui.frame().thickness;
        end - panels::DOWNLOADS_WIDTH - EDGE
    };
    (within(x, panels::DOWNLOADS_WIDTH, window_w), under_bar(ui))
}

fn tile(ui: &Ui, key: Key, cx: &ViewCx<'_>) -> View {
    let side = ui.frame().element;
    let mut tile = centred(view::row(key))
        .size(side, side)
        .radius(corner_radius(ui, cx));
    tile.style.justify_content = taffy::JustifyContent::CENTER;
    // What the wash spread over it measures from.
    tile.style.position = taffy::Position::Relative;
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
    let side = ui.frame().element;
    let mut plate = tile(ui, Key::indexed("rail-plate", id.0), cx);
    if ui.active == Some(id) {
        plate = tile_selected(plate, cx.theme);
    } else if lifted {
        plate = plate.fill(Role::RowHover);
    } else {
        plate = plate.child(wash("wash-tile", key, corner_radius(ui, cx), hovered, cx));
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
                .absolute(2.0, side - BADGE - 2.0),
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
            .absolute(side - BADGE - 2.0, side - BADGE - 2.0),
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
            .absolute(side - BADGE - 2.0, side - BADGE - 2.0),
        );
    }
    if tab.state == TabState::Sleeping && ui.active != Some(id) {
        plate = plate.opacity(SLEEPING);
    }
    let spec = if pinned { row_spec() } else { list_row_spec() };
    let mut area = view::pointer_area(key, spec).size(side, side);
    // The preview card takes the label's place while it is on.
    if !ui.settings_values().tab_preview {
        area = area.label(Label::owned(title_of(tab)).beside().label_text(true));
    }
    Some(area.child(plate))
}

/// Divides the column's blocks, as the shell's menus divide theirs.
fn separator(ui: &Ui, name: &'static str) -> View {
    centred(view::row(Key::named(name)))
        .size(ui.frame().element - 8.0, 9.0) // style: allow fixed geometry
        .child(
            view::row(Key::named("rail-line"))
                .height(1.0) // style: allow fixed geometry
                .grow()
                .fill(Role::Divider),
        )
}

fn profile_tile(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let key = k_profile();
    frame::button(key, ui.frame().element, corner_radius(ui, cx), cx)
        .label(Label::owned(profile.name.clone()).beside().label_text(true))
        .child(dot(Key::named("profile-dot"), &profile.colour, 12.0))
}

/// The open tabs, in their scrolling list.
fn tab_list(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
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
            let size = (None, ui.frame().element);
            tabs = tabs.child(list::floating(Held::Tab(id), (0.0, at), size, plate));
        }
    }
    list::viewport(ui, tabs, cx)
}

fn new_tab_tile(ui: &Ui, cx: &ViewCx<'_>) -> View {
    let key = k_new_tab();
    frame::button(key, ui.frame().element, corner_radius(ui, cx), cx)
        .label(beside(copy::NEW_TAB).label_text(true))
        .child(glyph(
            Key::named("rail-new-icon"),
            "plus",
            16.0,
            Role::TextLo,
        ))
}

/// The column: as wide as the bar is thick, every tile the frame's element,
/// its blocks in the chosen order.
pub fn column(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let mut col = centred(view::col(super::k_sidebar()))
        .width(ui.frame().thickness)
        .padding_xy(0.0, ui.frame().inset())
        .gap(TAB_GAP);
    let mut first = true;
    for block in &ui.settings_values().column_order {
        let (line, views) = match block {
            ColumnItem::Profile => (
                Some("rail-line-profile"),
                vec![profile_tile(ui, profile, cx)],
            ),
            ColumnItem::Pinned => (
                Some("rail-line-pinned"),
                profile
                    .pinned
                    .iter()
                    .filter_map(|tab| tab_tile(ui, profile, tab.id, true, false, cx))
                    .collect(),
            ),
            ColumnItem::Tabs => (
                // The empty list keeps its room, without a line over nothing.
                (!ui.shown_tabs(profile).is_empty()).then_some("rail-line-tabs"),
                vec![tab_list(ui, profile, cx)],
            ),
            ColumnItem::NewTab => (None, vec![new_tab_tile(ui, cx)]),
        };
        if views.is_empty() {
            continue;
        }
        if !first {
            col = col.children(line.map(|name| separator(ui, name)));
        }
        first = false;
        col = col.children(views);
    }
    col
}

/// The space's icon and name; it opens what the sidebar's header opens.
fn space_selector(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let (name, icon) = profile
        .space(ui.space)
        .map_or((String::new(), "folder"), |s| {
            (s.name.clone(), spaces::space_icon(&s.icon))
        });
    let (side, radius) = (ui.frame().element, corner_radius(ui, cx));
    let mut plate = centred(view::row(Key::named("frame-space-plate")))
        .size(SPACE_WIDTH, side)
        .radius(radius)
        .padding_xy(cx.theme.spacing.sm, 0.0)
        .gap(cx.theme.spacing.sm)
        .child(wash(
            "wash-space",
            k_header(),
            radius,
            ui.hover == Some(k_header()),
            cx,
        ))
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
    plate.style.position = taffy::Position::Relative;
    let mut area = view::pointer_area(k_header(), spaces::header_spec())
        .size(SPACE_WIDTH, side)
        .label(name)
        .child(plate);
    area.style.flex_shrink = 0.0;
    area
}

/// Reload, whose glyph turns while the reload it asked for runs.
pub(super) fn reload_button(ui: &Ui, cx: &ViewCx<'_>) -> View {
    let key = k_reload();
    let mut button = icon_button(key, "view-refresh", Label::new(copy::RELOAD), true, cx);
    if ui
        .active
        .is_some_and(|tab| ui.web.loading.reloading(tab.0, cx.now))
    {
        button.children = vec![spinner_of(
            Key::named("reload-spin"),
            icon::SM,
            Role::TextHi,
            cx,
        )];
    }
    button
}

/// One item of the bar; the address brings the fills that centre it and the
/// share's stop.
fn bar_item(ui: &Ui, profile: &Profile, item: BarItem, cx: &ViewCx<'_>) -> Vec<View> {
    let (side, radius) = (ui.frame().element, corner_radius(ui, cx));
    let button = |view| reshape(view, side, radius);
    let nav = |key, icon, label, on| button(icon_button(key, icon, label, on, cx));
    match item {
        BarItem::Space => vec![space_selector(ui, profile, cx)],
        BarItem::Back => vec![nav(
            k_back(),
            "chevron-left",
            Label::new(copy::BACK),
            ui.history.0,
        )],
        BarItem::Forward => vec![nav(
            k_forward(),
            "chevron-right",
            Label::new(copy::FORWARD),
            ui.history.1,
        )],
        BarItem::Reload => vec![button(reload_button(ui, cx))],
        BarItem::Home => vec![nav(
            k_home(),
            "go-home",
            ui.with_key(Label::new(copy::HOME_LABEL), ShortcutId::Home),
            true,
        )],
        BarItem::Address => {
            let (x, width) = address_span(ui, cx.size.0);
            let Span { before, room } = span(ui, cx.size.0);
            let lead = x - bar_left(ui) - before;
            let mut field = address::bar_in(ui, profile, cx, width, true).width(width);
            field.style.flex_shrink = 0.0;
            let fill = |name, w: f32| {
                let mut fill = view::row(Key::named(name)).width(w.max(0.0));
                fill.style.flex_shrink = 0.0;
                fill
            };
            let mut views = vec![
                fill("frame-before", lead),
                field,
                fill("frame-after", room - width - lead),
            ];
            views.extend(
                ui.safety
                    .share_active
                    .then(|| button(address::share_stop_button(cx))),
            );
            views
        }
        BarItem::Downloads => vec![button(panels::downloads_button(
            ui,
            false,
            Some((side, radius)),
            cx,
        ))],
        BarItem::Settings => vec![nav(
            k_settings(),
            "settings",
            Label::new(copy::SETTINGS),
            true,
        )],
    }
}

/// The bar that joins the column over the page.
fn top_bar(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let mut bar = centred(view::row(Key::named("frame-bar")))
        .height(ui.frame().thickness)
        .gap(BAR_GAP)
        .fill(Role::Card);
    for item in &ui.settings_values().bar_order {
        bar = bar.children(bar_item(ui, profile, *item, cx));
    }
    let inset = taffy::LengthPercentage::length(ui.frame().inset());
    (bar.style.padding.left, bar.style.padding.right) = (inset, inset);
    bar.style.flex_shrink = 0.0;
    bar
}

/// The concave piece that carries the frame's colour round the page's corner.
fn corner(right: bool, r: f32) -> View {
    // A quarter circle as one cubic.
    const K: f32 = 0.552_284_8;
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
    let (curve, thickness) = (corner_radius(ui, cx), ui.frame().thickness);
    let mut frame = window::page_plate(profile, page, right, curve);
    // The plate is rounded and clipped at all four corners, so it runs past
    // the window by the curve on the three that stay square.
    let out = taffy::LengthPercentageAuto::length(-curve);
    let back = taffy::LengthPercentage::length(curve);
    (frame.style.margin.bottom, frame.style.padding.bottom) = (out, back);
    if right {
        (frame.style.margin.left, frame.style.padding.left) = (out, back);
    } else {
        (frame.style.margin.right, frame.style.padding.right) = (out, back);
    }
    frame.style.min_size.height = taffy::LengthPercentageAuto::length(0.0);
    let at = if right {
        cx.size.0 - thickness - curve
    } else {
        0.0
    };
    let mut beside = view::col(Key::named("page-plate"))
        .grow()
        .child(top_bar(ui, profile, cx))
        .child(frame)
        .child(corner(right, curve).absolute(at, thickness));
    beside.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    beside
}
