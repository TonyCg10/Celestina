//! Compact mode: the sidebar hidden, shown over the page when the pointer touches the left edge.

use berilo_core::Profile;
use std::time::Duration;

use celestina_app::{Glide, Key, ViewCx};
use celestina_ui::{view, View};

use super::{floating_card, sidebar::sidebar, Ui};

pub const OVERLAY_INSET: f32 = 8.0;

/// How long the slide takes: the set delay coming in.
pub fn slide_time(ui: &Ui, exit: Duration) -> Duration {
    if ui.compact_open {
        Duration::from_millis(ui.settings.values.compact_delay.number())
    } else {
        exit
    }
}

/// How far the overlay is from fully shown, in px (0 shown, the sidebar's
/// width plus its inset hidden). It slides in over the set delay and out
/// over the exit step; with reduced motion it only appears and fades.
pub fn offset(ui: &Ui, cx: &ViewCx<'_>) -> f32 {
    let hidden = ui.width() + OVERLAY_INSET;
    let target = if ui.compact_open { 0.0 } else { -hidden };
    let time = slide_time(ui, cx.theme.motion.exit_time());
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
    if !ui.compact_open && off <= -(ui.width() + OVERLAY_INSET) + 0.5 {
        return None;
    }
    if cx.reduced_motion && !ui.compact_open {
        return None;
    }
    let height = (cx.size.1 - 2.0 * OVERLAY_INSET).max(0.0);
    let mut plate = floating_card(view::col(Key::named("compact-overlay")), cx)
        .size(ui.width(), height)
        .hover_only()
        .absolute(OVERLAY_INSET + off, OVERLAY_INSET)
        .child(sidebar(ui, profile, cx));
    plate = ui.mirrored(plate);
    if cx.reduced_motion {
        plate = plate.fades_in();
    }
    Some(plate)
}
