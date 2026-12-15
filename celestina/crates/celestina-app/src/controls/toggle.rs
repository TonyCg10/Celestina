//! The icon toggle and the check capsule (identity direction §5.5, the
//! preview's `.ig` and `.tk`). Both draw their own plate and glyph, so the
//! parts of the glyph move as the preview's do: the Wi-Fi arcs rise from
//! the inside out, the Bluetooth rune dims and is struck through, the bell
//! tips, dims and is struck, the speaker folds its waves and is crossed
//! out, the microphone dims and is struck, and the check draws itself. The
//! glyph and the capsule's mark are also offered alone
//! ([`icon_toggle_glyph`], [`icon_toggle_glyph_in`], [`check_capsule_mark`]),
//! with no plate, input or focus, for a row or a bar piece that owns those.
//!
//! The choreography's values that have no token are named here, copied
//! from the approved preview (`2026-12-10-cuprita-preview-artefactos`,
//! `src/style.css`; the speaker's and the microphone's from the shell's,
//! `docs/superpowers/specs/2026-12-11-shell-controls-preview/index.html`,
//! `.k-vol` and `.k-mic`); each is a token candidate.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_paint::Role;
use celestina_tokens::generated::{border, control, icon, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, Motion, View};

use super::{amount, state_amounts, Label, SLOT_OWN};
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
/// How far the bell tips as it turns on, degrees, counter-clockwise on
/// screen (the preview's `.k-bell.on .bd` `rotate(-10deg)`).
const BELL_TILT_DEGREES: f32 = 10.0;
/// How long the bell takes to tip, on the standard curve (the preview's
/// `.bd` transform transition).
const BELL_TILT: Duration = Duration::from_millis(300);
/// The bell's opacity while it is on (the preview's `.k-bell.on .bd`).
const BELL_ON_OPACITY: f32 = 0.5;
/// How long the bell's strike waits after it starts to tip, as it turns
/// on (the preview's `.k-bell.on .dr` `transition-delay`).
const BELL_STRIKE_DELAY: Duration = Duration::from_millis(100);
/// How long the slash takes to be drawn or taken back, on the standard
/// curve (the preview's `.dr` dash-offset transition).
const SLASH_DRAW: Duration = Duration::from_millis(300);
/// How long a speaker wave takes to fade, linear (the shell preview's `.wv`
/// opacity transition).
const WAVE_FADE: Duration = Duration::from_millis(180);
/// How long a speaker wave takes to move, on the standard curve (the shell
/// preview's `.wv` transform transition).
const WAVE_MOVE: Duration = Duration::from_millis(300);
/// How far a speaker wave moves left as the speaker is muted, grid units
/// (the shell preview's `.k-vol.on .wv` `translateX(-5px)` in the glyph's
/// viewBox).
const WAVE_SHIFT: f32 = 5.0;
/// How long the near wave waits as the speaker is muted (the shell
/// preview's `.k-vol.on .w1` delay, .07 s); the far one goes at once.
const NEAR_WAVE_MUTE_DELAY: Duration = Duration::from_millis(70);
/// How long the far wave waits as the speaker is unmuted (the shell
/// preview's `.k-vol:not(.on) .w2` delay, .08 s); the near one goes at once.
const FAR_WAVE_UNMUTE_DELAY: Duration = Duration::from_millis(80);
/// How long a stroke of the speaker's cross takes to be drawn or taken
/// back, on the standard curve (the shell preview's `.x` dash-offset
/// transition).
const CROSS_DRAW: Duration = Duration::from_millis(220);
/// How long each stroke of the cross waits as the speaker is muted (the
/// shell preview's `.k-vol.on .x2` delay, .1 s, and none for `.x1`); taken
/// back, both go at once.
const CROSS_MUTE_DELAYS: [Duration; 2] = [Duration::ZERO, Duration::from_millis(100)];
/// How long the microphone takes to dim or light, linear (the shell
/// preview's `.bd` opacity transition).
const MIC_FADE: Duration = Duration::from_millis(200);
/// The microphone's opacity while it is muted (the shell preview's
/// `.k-mic.on .bd`).
const MIC_MUTED_OPACITY: f32 = 0.5;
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
const SLOT_TILT: u8 = SLOT_OWN + 9;
/// Two slots each, the near wave first; then the cross's two strokes.
const SLOT_WAVE_FADE: u8 = SLOT_OWN + 10;
const SLOT_WAVE_SHIFT: u8 = SLOT_OWN + 12;
const SLOT_CROSS: u8 = SLOT_OWN + 14;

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
    /// The bell; on (quiet) tips it, dims it and strikes it through.
    Bell,
    /// The speaker; on (muted) fades its waves as they move left and draws
    /// a cross stroke by stroke.
    Speaker,
    /// The microphone; on (muted) dims it and strikes it through.
    Microphone,
}

/// The colour a glyph's strokes take.
#[derive(Clone, Copy)]
enum Tint {
    /// Text while off, the link accent while on, gliding between them: the
    /// icon toggle's own.
    Toggle,
    /// One role whatever the state, for an owner that colours the glyph.
    Fixed(Role),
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

/// The strokes of `glyph` where `placing` puts its grid in its node, in
/// `tint`, and how far the pointer is over `lit` and holds it down. The one
/// body of [`icon_toggle`], [`icon_toggle_glyph`] and [`icon_toggle_glyph_in`].
fn glyph_parts(
    lit: Lit,
    key: Key,
    glyph: ToggleGlyph,
    on: bool,
    placing: Placing,
    tint: Tint,
    cx: &ViewCx<'_>,
) -> (Vec<DrawPart>, (f32, f32)) {
    let amounts = state_amounts(cx, key, 0, lit);
    let ink = match tint {
        Tint::Toggle => {
            let normal = Motion::Normal.duration(&cx.theme.motion);
            let colour = cx.glide(key, SLOT_COLOUR, amount(on), Glide::linear(normal));
            Ink::mixed(Role::TextHi, Role::AccentLink, colour)
        }
        Tint::Fixed(role) => Ink::of(role),
    };
    let width = glyph::STROKE * placing.scale;
    let line = |path, ink| DrawPart {
        shape: DrawShape::Line { path, width },
        ink,
    };
    let mut parts = Vec::new();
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
        ToggleGlyph::Bell => {
            let dim = cx.glide(
                key,
                SLOT_RUNE,
                if on { BELL_ON_OPACITY } else { 1.0 },
                Glide::linear(RUNE_FADE),
            );
            let tilt = cx.glide(key, SLOT_TILT, amount(on), Glide::standard(BELL_TILT));
            let turn = -BELL_TILT_DEGREES.to_radians() * tilt;
            for data in glyph::BELL {
                let body = glyph::outline(data, placing);
                let body = glyph::rotated(&body, placing, glyph::BELL_PIVOT, turn);
                parts.push(line(body, ink.alpha(dim)));
            }
            // The strike waits for the tip as it is drawn; taken back it
            // goes at once.
            let delay = if on {
                BELL_STRIKE_DELAY
            } else {
                Duration::ZERO
            };
            let strike = cx.glide(
                key,
                SLOT_SLASH,
                amount(on),
                Glide::standard(SLASH_DRAW).after(delay),
            );
            if let Some(path) = glyph::drawn(&glyph::SLASH, glyph::SLASH_DASH, strike, placing) {
                parts.push(line(path, ink));
            }
        }
        ToggleGlyph::Speaker => {
            parts.push(line(glyph::outline(glyph::SPEAKER, placing), ink));
            for (i, data) in (0u8..).zip(glyph::SPEAKER_WAVES) {
                // Muting, the near wave waits; unmuting, the far one does.
                let delay = match (on, i) {
                    (true, 0) => NEAR_WAVE_MUTE_DELAY,
                    (false, 1) => FAR_WAVE_UNMUTE_DELAY,
                    _ => Duration::ZERO,
                };
                let fade = cx.glide(
                    key,
                    SLOT_WAVE_FADE + i,
                    amount(!on),
                    Glide::linear(WAVE_FADE).after(delay),
                );
                let shift = cx.glide(
                    key,
                    SLOT_WAVE_SHIFT + i,
                    if on { -WAVE_SHIFT } else { 0.0 },
                    Glide::standard(WAVE_MOVE).after(delay),
                );
                let path = glyph::outline(data, placing.shifted(shift, 0.0));
                parts.push(line(path, ink.alpha(fade)));
            }
            for (i, (stroke, delay)) in
                (0u8..).zip(glyph::SPEAKER_CROSS.iter().zip(CROSS_MUTE_DELAYS))
            {
                let delay = if on { delay } else { Duration::ZERO };
                let drawn = cx.glide(
                    key,
                    SLOT_CROSS + i,
                    amount(on),
                    Glide::standard(CROSS_DRAW).after(delay),
                );
                if let Some(path) = glyph::drawn(stroke, glyph::SPEAKER_CROSS_DASH, drawn, placing)
                {
                    parts.push(line(path, ink));
                }
            }
        }
        ToggleGlyph::Microphone => {
            let body = cx.glide(
                key,
                SLOT_RUNE,
                if on { MIC_MUTED_OPACITY } else { 1.0 },
                Glide::linear(MIC_FADE),
            );
            for data in glyph::MICROPHONE {
                parts.push(line(glyph::outline(data, placing), ink.alpha(body)));
            }
            let slash = cx.glide(key, SLOT_SLASH, amount(on), Glide::standard(SLASH_DRAW));
            if let Some(path) = glyph::drawn(&glyph::SLASH, glyph::SLASH_DASH, slash, placing) {
                parts.push(line(path, ink));
            }
        }
    }
    (parts, amounts)
}

/// A bare 34 px icon whose glyph changes with motion; off is read from the
/// glyph. `label` names it; disabled, it answers the pointer for its label
/// alone.
pub fn icon_toggle(
    key: Key,
    glyph: ToggleGlyph,
    label: Label,
    on: bool,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let side = control::ICON_TOGGLE_SIZE;
    let size = icon::MD;
    let inset = (side - size) / 2.0;
    let (strokes, (hover, press)) = glyph_parts(
        lit(key, enabled, cx),
        key,
        glyph,
        on,
        Placing::fitted(size, (inset, inset)),
        Tint::Toggle,
        cx,
    );
    // No plate at rest: the hover plate comes with the pointer and stays
    // while the toggle is held down, as the preview's does.
    let mut parts = vec![DrawPart {
        shape: DrawShape::Plate {
            radius: ICON_TOGGLE_RADIUS,
        },
        ink: Ink::of(Role::SurfaceHover).alpha(hover.max(press)),
    }];
    parts.extend(strokes);
    let node = finish(
        view::draw(key, parts)
            .size(side, side)
            .label(label.text(enabled)),
        ICON_TOGGLE_RADIUS,
        enabled,
    );
    if enabled {
        node
    } else {
        node.hover_only()
    }
}

/// The glyph of an icon toggle and its motion alone: `size` px square (20,
/// `icon::MD`, in a row; 18, `icon::SM`, in a bar piece), with no plate, no
/// input and no focus, for a row or a piece that owns them. `key` is the
/// glyph's own node and holds its gliding values. The glyph shows no hover or
/// press of its own (the preview's plate under it is the owner's), so it reads
/// no pointer state and a pointer over it moves no frame.
pub fn icon_toggle_glyph(
    key: Key,
    glyph: ToggleGlyph,
    on: bool,
    size: f32,
    cx: &ViewCx<'_>,
) -> View {
    bare_glyph(key, glyph, on, size, Tint::Toggle, cx)
}

/// [`icon_toggle_glyph`] in one fixed ink, `role`, whatever its state: for an
/// owner that colours the glyph itself (a bar piece in text, faint text or
/// the accent). The parts move as the toggle's do; only the colour never
/// glides between text and the link accent.
pub fn icon_toggle_glyph_in(
    key: Key,
    glyph: ToggleGlyph,
    on: bool,
    size: f32,
    role: Role,
    cx: &ViewCx<'_>,
) -> View {
    bare_glyph(key, glyph, on, size, Tint::Fixed(role), cx)
}

/// The one body of [`icon_toggle_glyph`] and [`icon_toggle_glyph_in`].
fn bare_glyph(
    key: Key,
    glyph: ToggleGlyph,
    on: bool,
    size: f32,
    tint: Tint,
    cx: &ViewCx<'_>,
) -> View {
    let (parts, _) = glyph_parts(
        Lit::default(),
        key,
        glyph,
        on,
        Placing::fitted(size, (0.0, 0.0)),
        tint,
        cx,
    );
    view::draw(key, parts).size(size, size)
}

/// The toggle with no icon of its own: a 44 × 28 capsule that fills and draws a check.
pub fn check_capsule(key: Key, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View {
    let round = control::CHECK_CAPSULE_HEIGHT / 2.0;
    finish(
        capsule_view(lit(key, enabled, cx), key, on, cx),
        round,
        enabled,
    )
}

/// The capsule and its check alone: no input and no focus, for a row that
/// owns them. Disabled it shows at the disabled opacity with no hover. `key`
/// holds its gliding values; hover and press are read from `lit_of`.
pub fn check_capsule_mark(lit_of: Key, key: Key, on: bool, enabled: bool, cx: &ViewCx<'_>) -> View {
    let round = control::CHECK_CAPSULE_HEIGHT / 2.0;
    let capsule = capsule_view(lit(lit_of, enabled, cx), key, on, cx).radius(round);
    if enabled {
        capsule
    } else {
        capsule.opacity(opacity::DISABLED)
    }
}

/// The capsule `lit` shows: the one body of [`check_capsule`] and
/// [`check_capsule_mark`].
fn capsule_view(lit: Lit, key: Key, on: bool, cx: &ViewCx<'_>) -> View {
    let (w, h) = (control::CHECK_CAPSULE_WIDTH, control::CHECK_CAPSULE_HEIGHT);
    let round = h / 2.0;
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
    view::draw(key, parts).size(w, h)
}

#[cfg(test)]
mod tests;
