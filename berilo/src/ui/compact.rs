//! Compact mode: the sidebar hidden, shown over the page when the pointer touches the left edge.

use berilo_core::Profile;
use celestina_app::{Glide, Key, ViewCx};
use celestina_paint::Role;
use celestina_ui::{view, View};

use super::{sidebar::sidebar, Ui, COMPACT_IN, COMPACT_OUT, SIDEBAR_WIDTH};

const OVERLAY_INSET: f32 = 8.0;

/// How far the overlay is from fully shown, in px (0 shown, the sidebar's
/// width plus its inset hidden). It slides in over 250 ms and out over
/// 150 ms; with reduced motion it only appears and fades.
pub fn offset(ui: &Ui, cx: &ViewCx<'_>) -> f32 {
    let hidden = SIDEBAR_WIDTH + OVERLAY_INSET;
    let target = if ui.compact_open { 0.0 } else { -hidden };
    let time = if ui.compact_open {
        COMPACT_IN
    } else {
        COMPACT_OUT
    };
    cx.glide(
        Key::named("compact-slide"),
        0,
        target,
        Glide::standard(time),
    )
}

/// The overlay, or `None` while it is hidden and has finished leaving.
pub fn overlay(ui: &Ui, profile: &Profile, cx: &ViewCx<'_>) -> Option<View> {
    let off = offset(ui, cx);
    if !ui.compact_open && off <= -(SIDEBAR_WIDTH + OVERLAY_INSET) + 0.5 {
        return None;
    }
    if cx.reduced_motion && !ui.compact_open {
        return None;
    }
    let height = (cx.size.1 - 2.0 * OVERLAY_INSET).max(0.0);
    let mut plate = view::col(Key::named("compact-overlay"))
        .fill(Role::Card)
        .glass_plate()
        .radius(super::POPOVER_RADIUS)
        .size(SIDEBAR_WIDTH, height)
        .hover_only()
        .absolute(OVERLAY_INSET + off, OVERLAY_INSET)
        .child(sidebar(ui, profile, cx));
    if cx.reduced_motion {
        plate = plate.fades_in();
    }
    Some(plate)
}
