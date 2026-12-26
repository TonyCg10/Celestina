//! The whole window: sidebar (or the compact overlay), the page plate with the profile's line, panels and the dialog.

use berilo_core::{Profile, SidebarMode};
use std::time::Duration;

use celestina_app::{Glide, Key, ViewCx};
use celestina_paint::Role;
use celestina_ui::{view, DrawPart, DrawShape, View};

use super::{
    address, compact, profile_ink, rail, resize, sidebar::sidebar, space_dialog, suggestions, Ui,
    COMPACT_IN, PROFILE_LINE,
};

/// Gap around the page plate (preview); token candidate.
pub const PAGE_INSET: f32 = 8.0;
/// The gap in compact mode, where the sidebar does not share the row.
pub const PAGE_INSET_COMPACT: f32 = 12.0;
/// Page plate corner radius (preview); token candidate.
pub const PAGE_RADIUS: f32 = 20.0;

/// `page` inside its plate: rounded, with the profile's colour as a line on
/// the edge the sidebar is on.
pub fn page_plate(profile: &Profile, page: View, right: bool) -> View {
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
        .radius(PAGE_RADIUS)
        .clip();
    let (first, last) = if right { (page, line) } else { (line, page) };
    frame = frame.child(first).child(last);
    // The plate shrinks with the window instead of holding its page's width.
    frame.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    frame
}

/// The column the window keeps on the left: the full sidebar or the rail.
/// Its width glides when the mode changes (250 ms, at once under reduced
/// motion) and follows the pointer, undelayed, while the handle is dragged.
fn slot(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> View {
    let time = if ui.resize.is_some() {
        Duration::ZERO
    } else {
        COMPACT_IN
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
    if ui.rail_pending() {
        content = content.opacity(resize::PENDING_OPACITY);
    }
    view::row(Key::named("sidebar-slot"))
        .width(width)
        .clip()
        .child(content)
}

/// The gap around the page plate in the window's mode.
pub fn page_inset(ui: &Ui) -> f32 {
    if ui.mode == SidebarMode::Compact {
        PAGE_INSET_COMPACT
    } else {
        PAGE_INSET
    }
}

/// The window's view; `page` is the engine's area.
pub fn frame(ui: &Ui, profile: &Profile, page: View, cx: &ViewCx<'_>) -> View {
    let compact = ui.mode == SidebarMode::Compact;
    let inset = page_inset(ui);
    // A root is laid out at its content's size unless it is given the
    // window's: `grow` means nothing without a parent.
    let mut root = view::row(Key::named("window")).size(cx.size.0, cx.size.1);
    let column = (!compact).then(|| slot(ui, profile, cx));
    let page = super::settings::page(ui, profile, cx)
        .or_else(|| super::home::page(ui, profile, cx))
        .unwrap_or(page);
    // The page takes what the sidebar leaves and shrinks below its content.
    let mut plate = view::col(Key::named("page-plate"))
        .grow()
        .padding(inset)
        .child(page_plate(profile, page, ui.right()));
    plate.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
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
    if ui.mode == SidebarMode::Rail && ui.address.editing && !ui.address.in_page {
        root = root.child(ui.mirrored(rail::floating_address(ui, profile, cx)));
    }
    if ui.suggestions_open() {
        let (origin, width) = if ui.address.in_page {
            super::home::card_at(ui, cx.size.0)
        } else {
            (address::card_origin(ui), suggestions::WIDTH)
        };
        let card = suggestions::card(
            ui.address().items(),
            ui.address().selected(),
            origin,
            width,
            cx,
        );
        // Home's card hangs over the page, whose place already counts the side.
        root = root.child(if ui.address.in_page {
            card
        } else {
            ui.mirrored(card)
        });
    }
    if let Some(panel) = super::panels::overlay(ui, cx) {
        root = root.child(ui.mirrored(panel));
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
