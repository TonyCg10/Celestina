//! The whole window: sidebar (or the compact overlay), the page plate with the profile's line, popovers, the undo notice and the dialog.

use berilo_core::{Profile, SidebarMode};
use std::time::Duration;

use celestina_app::{
    controls::{button, icon_button, ButtonKind, Label},
    Glide, Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, DrawPart, DrawShape, View};

use super::{
    address, centred, compact, k_notice, k_notice_close, k_undo, line, profile_ink, profile_menu,
    rail, resize,
    sidebar::{popover_origin, sidebar},
    space_dialog, spaces, suggestions, Popover, Ui, COMPACT_IN, PROFILE_LINE,
};
use crate::copy;

/// Gap around the page plate (preview); token candidate.
pub const PAGE_INSET: f32 = 8.0;
/// The gap in compact mode, where the sidebar does not share the row.
pub const PAGE_INSET_COMPACT: f32 = 12.0;
/// Page plate corner radius (preview); token candidate.
pub const PAGE_RADIUS: f32 = 20.0;

/// `page` inside its plate: rounded, with the profile's colour as a line on
/// the inner left edge.
pub fn page_plate(profile: &Profile, page: View) -> View {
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
        .clip()
        .child(line)
        .child(page);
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
    if !compact {
        root = root.child(slot(ui, profile, cx));
    }
    let page = super::settings::page(ui, profile, cx)
        .or_else(|| super::home::page(ui, profile, cx))
        .unwrap_or(page);
    // The page takes what the sidebar leaves and shrinks below its content.
    let mut plate = view::col(Key::named("page-plate"))
        .grow()
        .padding(inset)
        .child(page_plate(profile, page));
    plate.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    root = root.child(plate);
    if compact {
        if let Some(overlay) = compact::overlay(ui, profile, cx) {
            root = root.child(overlay);
            if ui.compact_open {
                let x = compact::OVERLAY_INSET + compact::offset(ui, cx) + ui.width();
                root = root.child(resize::handle(ui, resize::Grip::Overlay, x, cx));
            }
        }
    } else {
        root = root.child(resize::handle(
            ui,
            resize::Grip::of_mode(ui.mode),
            resize::handle_x(ui),
            cx,
        ));
    }
    if ui.mode == SidebarMode::Rail && ui.address.editing && !ui.address.in_page {
        root = root.child(rail::floating_address(ui, profile, cx));
    }
    match ui.popover {
        Some(Popover::Spaces) => {
            root = root.child(spaces::list_popover(
                ui,
                profile,
                cx,
                popover_origin(ui, profile, true, cx.size.1),
            ));
        }
        Some(Popover::Profiles) => {
            root = root.child(profile_menu::picker(
                ui,
                cx,
                popover_origin(ui, profile, false, cx.size.1),
            ));
        }
        None => {}
    }
    if ui.suggestions_open() {
        let (origin, width) = if ui.address.in_page {
            super::home::card_at(ui, cx.size.0)
        } else {
            (address::card_origin(ui), suggestions::WIDTH)
        };
        root = root.child(suggestions::card(
            ui.address().items(),
            ui.address().selected(),
            origin,
            width,
            cx,
        ));
    }
    if let Some(panel) = super::panels::overlay(ui, cx) {
        root = root.child(panel);
    }
    if let Some(sheet) = super::sheets::overlay(ui, cx) {
        root = root.child(sheet);
    }
    if let (Some(text), None) = (ui.notice(), &ui.slept) {
        root = root.child(notice_card(
            k_notice(),
            k_notice_close(),
            "check",
            text,
            None,
            0.0,
            cx,
        ));
    }
    if let Some(slept) = &ui.slept {
        root = root.child(notice_card(
            k_notice(),
            k_notice_close(),
            "moon",
            &copy::slept_notice(slept.tabs.len()),
            Some(k_undo()),
            0.0,
            cx,
        ));
    }
    if let Some(notice) = super::home::notice(ui, cx) {
        root = root.child(notice);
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

/// A notice's gap to the window's lower right corner, and the rise of the
/// home notice over the sleep notice when both show.
pub const NOTICE_MARGIN: f32 = 20.0;
pub const NOTICE_LIFT: f32 = 56.0;

/// A notice at the lower right, `lift` above its place, on the window's
/// glass: a press anywhere on it or on its close button sends it away, and
/// `undo`, when given, adds the undo button.
pub fn notice_card(
    key: Key,
    close: Key,
    icon: &'static str,
    text: &str,
    undo: Option<Key>,
    lift: f32,
    cx: &ViewCx<'_>,
) -> View {
    let mut card = super::floating_card(centred(view::row(key)))
        .radius(NOTICE_HEIGHT / 2.0)
        .height(NOTICE_HEIGHT)
        .gap(10.0)
        .interactive()
        .fades_in()
        .child(super::glyph(
            Key::named("notice-icon"),
            icon,
            18.0,
            Role::TextHi,
        ))
        .child(line(
            Key::named("notice-text"),
            text,
            320.0,
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextHi,
        ));
    if let Some(undo) = undo {
        card = card.child(button(undo, copy::UNDO, ButtonKind::Normal, true, cx));
    }
    card = card.child(
        icon_button(close, "x", Label::new(copy::NOTICE_CLOSE), true, cx)
            .size(NOTICE_CLOSE, NOTICE_CLOSE)
            .radius(NOTICE_CLOSE / 2.0),
    );
    card.style.padding.left = taffy::LengthPercentage::length(16.0);
    card.style.padding.right = taffy::LengthPercentage::length(8.0);
    card.style.position = taffy::Position::Absolute;
    card.style.inset.right = taffy::LengthPercentageAuto::length(NOTICE_MARGIN);
    card.style.inset.bottom = taffy::LengthPercentageAuto::length(NOTICE_MARGIN + lift);
    card
}

/// The notice capsule's height and its close button's side (preview).
const NOTICE_HEIGHT: f32 = 48.0;
const NOTICE_CLOSE: f32 = 32.0;

/// The dialog to show over the window, if one is open.
pub fn modal(ui: &Ui, cx: &ViewCx<'_>) -> Option<View> {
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
