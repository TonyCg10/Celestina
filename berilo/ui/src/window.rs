//! The whole window: sidebar (or the compact overlay), the page plate with the profile's line, panels and the dialog.

use berilo_core::{Profile, SidebarMode};
use std::time::Duration;

use celestina_app::{Glide, Key, ViewCx};
use celestina_paint::{Role, Theme};
use celestina_ui::{view, DrawPart, DrawShape, View};

use super::{
    address::{self, AddressPlace},
    compact, profile_ink, rail, resize,
    sidebar::sidebar,
    space_dialog, suggestions, Ui, PROFILE_LINE,
};

/// `page` inside its plate: rounded, with the profile's colour as a line on
/// the edge the sidebar is on.
pub fn page_plate(profile: &Profile, page: View, right: bool, radius: f32) -> View {
    let line = view::draw(
        Key::named("profile-line"),
        vec![DrawPart {
            shape: DrawShape::Plate {
                radius: PROFILE_LINE / 2.0,
            },
            ink: profile_ink(&profile.colour),
        }],
    )
    .width(PROFILE_LINE);
    let mut frame = view::row(Key::named("page-frame"))
        .grow()
        .radius(radius)
        .clip();
    let (first, last) = if right { (page, line) } else { (line, page) };
    frame = frame.child(first).child(last);
    // The plate shrinks with the window instead of holding its page's width.
    frame.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    frame
}

/// The column the window keeps on the left: the full sidebar or the rail.
/// Its width glides over the slow step when the mode changes (at once under reduced
/// motion) and follows the pointer, undelayed, while the handle is dragged.
fn slot(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let time = if ui.resize.is_some() {
        Duration::ZERO
    } else {
        cx.theme.motion.slow_time()
    };
    let width = cx.glide(
        Key::named("sidebar-slot"),
        0,
        ui.sidebar_width(),
        Glide::standard(time),
    );
    let mut content = if ui.mode == SidebarMode::Rail {
        rail::column(ui, profile, cx)
    } else {
        sidebar(ui, profile, cx)
    };
    content.style.flex_shrink = 0.0;
    let mut content = if ui.mode == SidebarMode::Rail {
        // One side of the frame: flush with the window and the top bar.
        content.width(ui.sidebar_width()).fill(Role::Card)
    } else {
        // A plate of the window, off its outer edges as the page's plate is.
        let margin = page_inset(ui, cx.theme);
        let mut plate = content
            .width(ui.sidebar_width() - margin)
            .fill(Role::Card)
            .stroke(Role::HairlineCard)
            .glass_plate()
            .radius(cx.theme.metrics.radius.plate);
        let gap = taffy::LengthPercentageAuto::length(margin);
        (plate.style.margin.top, plate.style.margin.bottom) = (gap, gap);
        if ui.right() {
            plate.style.margin.right = gap;
        } else {
            plate.style.margin.left = gap;
        }
        plate
    };
    if ui.rail_pending() {
        content = content.opacity(resize::PENDING_OPACITY);
    }
    view::row(Key::named("sidebar-slot"))
        .width(width)
        .clip()
        .child(content)
}

/// The gap around the page plate in the window's mode.
pub fn page_inset(ui: &Ui, theme: &Theme) -> f32 {
    if ui.mode == SidebarMode::Compact {
        theme.metrics.window_margin
    } else {
        theme.spacing.sm
    }
}

/// What the window keeps around the page at its sides, above it and under
/// it: the icon column's frame has only its top bar.
pub fn page_margins(ui: &Ui, theme: &Theme) -> (f32, f32, f32) {
    if ui.mode == SidebarMode::Rail {
        (0.0, ui.frame().thickness, 0.0)
    } else {
        let inset = page_inset(ui, theme);
        (inset, inset, inset)
    }
}

/// How far the sidebar's content starts from the window's top and side edges.
pub fn sidebar_origin(ui: &Ui, theme: &Theme) -> f32 {
    if ui.mode == SidebarMode::Compact {
        super::compact::OVERLAY_INSET
    } else {
        page_inset(ui, theme)
    }
}

/// The window's view; `page` is the engine's area and `glance` the card over
/// whatever takes the page's place.
pub fn frame(
    ui: &Ui,
    profile: &Profile,
    page: View,
    glance: Option<View>,
    cx: &ViewCx<'_>,
) -> View {
    let compact = ui.mode == SidebarMode::Compact;
    // A root is laid out at its content's size unless it is given the
    // window's: `grow` means nothing without a parent.
    let mut root = view::row(Key::named("window")).size(cx.size.0, cx.size.1);
    if ui.web.fullscreen.view().is_some() {
        // The page alone, edge to edge: nothing covers it but the notice.
        root = root.child(page);
        if let Some(host) = ui.web.fullscreen.notice(std::time::Instant::now()) {
            root = root.child(crate::web::notice::view(host, cx.size.0, cx.theme));
        }
        return root;
    }
    let column = (!compact).then(|| slot(ui, profile, cx));
    let own = super::settings::page(ui, profile, cx).or_else(|| super::home::page(ui, profile, cx));
    // The engine's page area comes with its own layers sunk; Berilo's pages
    // go through the same here.
    let page = match own {
        Some(own) => {
            let sunk = glance.is_some() || ui.finder_open();
            let at = crate::web::behind::at(sunk, cx);
            crate::web::behind::view(own, at, cx)
        }
        None => page,
    };
    // The glance lies over either, not inside: see `web::stack`.
    let page = crate::web::stack(Key::named("page-stack"))
        .grow()
        .child(crate::web::layer(page))
        .children(glance.map(crate::web::layer))
        .children(super::finder::view(ui, cx).map(crate::web::layer));
    // The page takes what the sidebar leaves and shrinks below its content.
    let plate = if ui.mode == SidebarMode::Rail {
        // The frame reaches the window's corners.
        root = root.radius(cx.theme.metrics.radius.window).clip();
        rail::beside_column(ui, profile, page, cx)
    } else {
        let mut plate = view::col(Key::named("page-plate"))
            .grow()
            .padding(page_inset(ui, cx.theme))
            .child(page_plate(
                profile,
                page,
                ui.right(),
                cx.theme.metrics.radius.plate,
            ));
        plate.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
        plate
    };
    let mut columns = vec![plate];
    if let Some(column) = column {
        columns.insert(usize::from(ui.right()), column);
    }
    root = root.children(columns);
    if compact {
        if let Some(overlay) = compact::overlay(ui, profile, cx) {
            root = root.child(overlay);
            if ui.compact_open {
                let x = compact::OVERLAY_INSET + compact::offset(ui, cx) + ui.width();
                root = root.child(ui.mirrored(resize::handle(ui, resize::Grip::Overlay, x, cx)));
            }
        }
    } else {
        root = root.child(ui.mirrored(resize::handle(
            ui,
            resize::Grip::of_mode(ui.mode),
            resize::handle_x(ui),
            cx,
        )));
    }
    if ui.suggestions_open() {
        let in_page = ui.address.place == AddressPlace::Home;
        let (origin, width) = if in_page {
            super::home::card_at(ui, cx.size.0, cx.theme)
        } else {
            (
                address::card_origin(ui, cx.size.0, cx.theme),
                suggestions::WIDTH,
            )
        };
        let card = suggestions::card(
            ui.address().items(),
            ui.address().selected(),
            origin,
            width,
            cx,
        );
        // Home's card hangs over the page, whose place already counts the side.
        root = root.child(if in_page { card } else { ui.hung(card) });
    }
    if let Some(panel) = super::panels::overlay(ui, cx) {
        root = root.child(ui.hung(panel));
    }
    if ui.panel() == Some(super::safety::Panel::Vault) {
        // Where it lands until the key button has been laid out.
        let at = super::sheets::anchor(ui, cx.size.0, cx.theme);
        if let Some(menu) = ui.web.vault.view(super::safety::k_panel(), at, cx) {
            root = root.child(menu);
        }
    }
    if ui.panel() == Some(super::safety::Panel::Reader) {
        let at = super::sheets::anchor(ui, cx.size.0, cx.theme);
        root = root.child(super::reader::overlay(ui, at, cx));
    }
    if ui.panel() == Some(super::safety::Panel::Shield) {
        let at = super::sheets::anchor(ui, cx.size.0, cx.theme);
        root = root.child(super::shield::overlay(ui, at, cx));
    }
    if let Some(sheet) = super::sheets::overlay(ui, cx) {
        root = root.child(sheet);
    }
    if ui.safety.dim {
        // Over everything, sidebar included: a page cannot draw here.
        root = root.child(
            view::row(Key::named("vault-dim"))
                .fill(Role::Scrim)
                .absolute(0.0, 0.0)
                .width(cx.size.0)
                .height(cx.size.1),
        );
    }
    root
}

/// The dialog to show over the window, if one is open.
pub fn modal(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
    if let Some(sheet) = super::link_sheet::view(ui, cx) {
        return Some(sheet);
    }
    if ui.vault_asking() {
        return ui.web.vault.modal(cx);
    }
    if let Some(card) = ui.web.gallery.view(cx) {
        return Some(card);
    }
    if let Some(card) = ui.web.capture.modal(cx) {
        return Some(card);
    }
    if let Some(card) = &ui.import {
        return Some(super::import::view(card, cx));
    }
    if let Some(sheet) = super::settings::modal(ui, cx) {
        return Some(sheet);
    }
    if let Some(d) = &ui.profile_dialog {
        return Some(super::profile_dialog::view(d, cx));
    }
    ui.dialog.as_ref().map(|d| space_dialog::view(d, cx))
}

/// A page's open list (`<select>`, suggestions, date and color pickers): the
/// engine draws it apart, at `rect` px of the page area, which clips it so
/// that a page never draws over Berilo's own chrome.
pub fn popup_picture(
    id: celestina_paint::PixmapId,
    size: (u32, u32),
    rect: (i32, i32, u32, u32),
) -> View {
    let (x, y, w, h) = rect;
    view::picture(Key::named("page-popup"), id, size, 0.0)
        .size(w as f32, h as f32)
        .absolute(x as f32, y as f32)
}
