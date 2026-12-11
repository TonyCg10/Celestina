//! The icon toggle and the check capsule (identity direction §5.5, the
//! preview's `.ig` and `.tk`). Both draw their own plate and glyph, so the
//! parts of the glyph move as the preview's do: the Wi-Fi arcs rise from
//! the inside out, the Bluetooth rune dims and is struck through, and the
//! check draws itself.
//!
//! The choreography's values that have no token are named here, copied
//! from the approved preview (`2026-12-10-cuprita-preview-artefactos`,
//! `src/style.css`); each is a token candidate.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_paint::Role;
use celestina_tokens::generated::{border, control, icon, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, Motion, View};

use super::{amount, state_amounts, SLOT_OWN};
use crate::glyph::{self, Placing};
use crate::{Glide, Lit, ViewCx};

/// The corner of the icon toggle's plate under the pointer, px (the
/// preview's `.ig` `border-radius`).
const ICON_TOGGLE_RADIUS: f32 = 10.0;
/// How long a Wi-Fi arc takes to fade, linear (the preview's `.ar`
/// opacity transition).
const ARC_FADE: Duration = Duration::from_millis(180);
/// How long a Wi-Fi arc takes to rise or fall, on the standard curve (the
/// preview's `.ar` transform transition).
const ARC_SHIFT: Duration = Duration::from_millis(300);
/// The wait of each Wi-Fi arc after the one inside it as the glyph turns
/// on: the middle arc starts this late, the outer one twice as late (the
/// preview's `.a2` and `.a3` delays, .08 s and .16 s). Turning off they
/// fall together.
const ARC_STAGGER: Duration = Duration::from_millis(80);
/// A Wi-Fi arc's opacity while the glyph is off (the preview's
/// `.k-wifi[aria-checked=false] .ar`).
const ARC_OFF_OPACITY: f32 = 0.2;
/// How far a Wi-Fi arc sits lower while the glyph is off, grid units (the
/// same rule's `translateY(2px)` in the glyph's viewBox).
const ARC_DROP: f32 = 2.0;
/// How long the Bluetooth rune takes to dim or light, linear (the
/// preview's `.bd` opacity transition).
const RUNE_FADE: Duration = Duration::from_millis(200);
/// The Bluetooth rune's opacity while it is off (the preview's
/// `.k-bt[aria-checked=false] .bd`).
const RUNE_OFF_OPACITY: f32 = 0.5;
/// How long the slash takes to be drawn or taken back, on the standard
/// curve (the preview's `.dr` dash-offset transition).
const SLASH_DRAW: Duration = Duration::from_millis(300);
/// The side of the check capsule's check, px (the preview's `.tk svg`).
const CHECK_SIZE: f32 = 16.0;
/// The width of the check's stroke, grid units (the preview's `.tk svg`
/// `stroke-width`).
const CHECK_STROKE: f32 = 3.0;
/// How long the check takes to draw itself as the capsule turns on, on the
/// standard curve (the preview's `ig-d24` animation under `.go`); it is
/// taken back over the normal step at constant speed.
const CHECK_DRAW: Duration = Duration::from_millis(320);

/// The gliding values of the icon toggle, after the state's.
const SLOT_COLOUR: u8 = SLOT_OWN;
const SLOT_RUNE: u8 = SLOT_OWN + 1;
const SLOT_SLASH: u8 = SLOT_OWN + 2;
/// Three slots each, from the inside out.
const SLOT_ARC_FADE: u8 = SLOT_OWN + 3;
const SLOT_ARC_SHIFT: u8 = SLOT_OWN + 6;

/// The gliding values of the check capsule, after the state's.
const SLOT_FILL: u8 = SLOT_OWN;
const SLOT_FILL_HOVER: u8 = SLOT_OWN + 1;
const SLOT_EDGE: u8 = SLOT_OWN + 2;
const SLOT_CHECK: u8 = SLOT_OWN + 3;

/// The glyphs the preview's screens use; a new one arrives with its consumer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToggleGlyph {
    /// The dot and three arcs; off dims and lowers the arcs.
    Wifi,
    /// The rune; off dims it and strikes it through.
    Bluetooth,
}

/// The control's state, none while it is disabled.
fn lit(key: Key, enabled: bool, cx: &ViewCx<'_>) -> Lit {
    if enabled {
        cx.lit(key)
    } else {
        Lit::default()
    }
}

/// The control as the tree takes it: ringed outside, dimmed while
/// disabled, and interactive and focusable while enabled.
fn finish(node: View, radius: f32, enabled: bool) -> View {
    let node = node
        .radius(radius)
        .ring_outside(border::FOCUS)
        .opacity(if enabled { 1.0 } else { opacity::DISABLED });
    if enabled {
        node.interactive().focusable()
    } else {
        node
    }
}

/// A bare 34 px icon whose glyph changes with motion; off is read from the glyph.
pub fn icon_toggle(key: Key, glyph: ToggleGlyph, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View {
    let side = control::ICON_TOGGLE_SIZE;
    let (hover, press) = state_amounts(cx, key, 0, lit(key, enabled, cx));
    let normal = Motion::Normal.duration(&cx.theme.motion);
    let colour = cx.glide(key, SLOT_COLOUR, amount(on), Glide::linear(normal));
    let ink = Ink::mixed(Role::TextHi, Role::AccentLink, colour);
    let size = icon::MD;
    let inset = (side - size) / 2.0;
    let placing = Placing::fitted(size, (inset, inset));
    let width = glyph::STROKE * placing.scale;
    let line = |path, ink| DrawPart {
        shape: DrawShape::Line { path, width },
        ink,
    };
    // No plate at rest: the hover plate comes with the pointer and stays
    // while the toggle is held down, as the preview's does.
    let mut parts = vec![DrawPart {
        shape: DrawShape::Plate {
            radius: ICON_TOGGLE_RADIUS,
        },
        ink: Ink::of(Role::SurfaceHover).alpha(hover.max(press)),
    }];
    match glyph {
        ToggleGlyph::Wifi => {
            parts.push(line(glyph::outline(glyph::WIFI_DOT, placing), ink));
            for (i, data) in (0u8..).zip(glyph::WIFI_ARCS) {
                // Turning on, each arc waits for the one inside it.
                let delay = if on {
                    ARC_STAGGER * u32::from(i)
                } else {
                    Duration::ZERO
                };
                let fade = cx.glide(
                    key,
                    SLOT_ARC_FADE + i,
                    if on { 1.0 } else { ARC_OFF_OPACITY },
                    Glide::linear(ARC_FADE).after(delay),
                );
                let drop = cx.glide(
                    key,
                    SLOT_ARC_SHIFT + i,
                    if on { 0.0 } else { ARC_DROP },
                    Glide::standard(ARC_SHIFT).after(delay),
                );
                let path = glyph::outline(data, placing.shifted(0.0, drop));
                parts.push(line(path, ink.alpha(fade)));
            }
        }
        ToggleGlyph::Bluetooth => {
            let rune = cx.glide(
                key,
                SLOT_RUNE,
                if on { 1.0 } else { RUNE_OFF_OPACITY },
                Glide::linear(RUNE_FADE),
            );
            parts.push(line(
                glyph::outline(glyph::BLUETOOTH, placing),
                ink.alpha(rune),
            ));
            let slash = cx.glide(key, SLOT_SLASH, amount(!on), Glide::standard(SLASH_DRAW));
            if let Some(path) = glyph::drawn(&glyph::SLASH, glyph::SLASH_DASH, slash, placing) {
                parts.push(line(path, ink));
            }
        }
    }
    finish(
        view::draw(key, parts).size(side, side),
        ICON_TOGGLE_RADIUS,
        enabled,
    )
}

/// The toggle with no icon of its own: a 44 × 28 capsule that fills and draws a check.
pub fn check_capsule(key: Key, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View {
    let (w, h) = (control::CHECK_CAPSULE_WIDTH, control::CHECK_CAPSULE_HEIGHT);
    let round = h / 2.0;
    let lit = lit(key, enabled, cx);
    let fast = Glide::linear(Motion::Fast.duration(&cx.theme.motion));
    let normal = Glide::linear(Motion::Normal.duration(&cx.theme.motion));
    // The fill changes over the normal step, the hairline over the fast
    // one, as the preview's `background` and `box-shadow` transitions do.
    // Held down, the capsule keeps its hover colours.
    let (edge_hover, _) = state_amounts(cx, key, 0, lit);
    let fill_hover = cx.glide(key, SLOT_FILL_HOVER, amount(lit.hovered), normal);
    let fill = cx.glide(key, SLOT_FILL, amount(on), normal);
    let edge = cx.glide(key, SLOT_EDGE, amount(!on), fast);
    let check = cx.glide(
        key,
        SLOT_CHECK,
        amount(on),
        if on {
            Glide::standard(CHECK_DRAW)
        } else {
            normal
        },
    );
    let mut parts = vec![
        DrawPart {
            shape: DrawShape::Plate { radius: round },
            ink: Ink::mixed(Role::ControlFill, Role::ControlHover, fill_hover),
        },
        DrawPart {
            shape: DrawShape::Plate { radius: round },
            ink: Ink::mixed(Role::Accent, Role::AccentHover, fill_hover).alpha(fill),
        },
        // The strong hairline, which stays while the capsule is held down.
        DrawPart {
            shape: DrawShape::Rim {
                radius: round,
                width: border::HAIRLINE,
            },
            ink: Ink::mixed(
                Role::HairlineControlStrong,
                Role::HairlineControlStrongHover,
                edge_hover,
            )
            .alpha(edge),
        },
    ];
    let placing = Placing::fitted(CHECK_SIZE, ((w - CHECK_SIZE) / 2.0, (h - CHECK_SIZE) / 2.0));
    if let Some(path) = glyph::drawn(&glyph::CHECK, glyph::CHECK_DASH, check, placing) {
        parts.push(DrawPart {
            shape: DrawShape::Line {
                path,
                width: CHECK_STROKE * placing.scale,
            },
            ink: Ink::of(Role::AccentInk),
        });
    }
    finish(view::draw(key, parts).size(w, h), round, enabled)
}

#[cfg(test)]
mod tests;
