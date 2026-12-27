//! The slider (identity direction §5.5, the preview's `.sx`): the fill is
//! the handle. A capsule 28 px tall that grows to 34 under the pointer or
//! while dragged, filled in the accent (white 30 % while muted) up to the level,
//! with a knob at the fill's right end that shows with the pointer, an
//! optional mark, and an optional glyph inside the left end of the fill that
//! can be the mute toggle.
//!
//! Input is the window host's (`ViewCx::slides`): the node keyed `key`
//! takes the press, the drag and the keys, and its whole width is the whole
//! range. That node draws nothing: the capsule beside it is drawn by a node
//! of its own under it, so the tree's press recoil, which sinks the pressed
//! node and what it holds, leaves the capsule still, as the preview's does.
//! The glyph, when it is the mute toggle, is a button laid over the left
//! end; it wins the pointer there, so a click on it moves no level.
//!
//! The choreography's values that have no token are named here, copied
//! from the approved preview (`2026-12-10-cuprita-preview-artefactos`,
//! `src/style.css` and `src/app.js`); each is a token candidate.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_paint::{Rect, Role};
use celestina_tokens::generated::{border, control, opacity};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, Motion, View};
use taffy::{Dimension, LengthPercentageAuto, Position};

use super::field::part;
use super::{amount, SLOT_OWN};
use crate::glyph::{self, Placing};
use crate::{Glide, Lit, ViewCx};

/// The least width of the slider, px (the preview's `.sx` `min-width`).
const SLIDER_MIN_WIDTH: f32 = 80.0;
/// The knob's scale while it is hidden (the preview's `.k` `scale(.6)`).
const KNOB_REST_SCALE: f32 = 0.6;
/// How far the mark stays from the capsule's top and bottom edges, px (the
/// preview's `.tick` `top:6px;bottom:6px`; no spacing token is 6).
const MARK_INSET: f32 = 6.0;
/// The side of the box the glyph sits in, px (the preview's `.ig.in`
/// `width`/`height`).
const GLYPH_BOX: f32 = 26.0;
/// How far the glyph's box sits from the capsule's left end, px (the
/// preview's `.ig.in` `left:1px`).
const GLYPH_INSET: f32 = 1.0;
/// The side of the glyph itself, px (the preview's `.ig.in svg`).
const GLYPH_SIZE: f32 = 16.0;
/// How long a speaker wave takes to fade, linear (the preview's `.wv`
/// opacity transition).
const WAVE_FADE: Duration = Duration::from_millis(180);
/// How long a speaker wave takes to move, on the standard curve (the
/// preview's `.wv` transform transition).
const WAVE_MOVE: Duration = Duration::from_millis(300);
/// How far a muted speaker's waves move left, grid units (the preview's
/// `.k-vol.mut .wv` `translateX(-5px)` in the glyph's viewBox).
const WAVE_SHIFT: f32 = 5.0;
/// The near wave's wait as the speaker is muted (the preview's
/// `.k-vol.mut .w1` delay).
const NEAR_WAVE_MUTE_DELAY: Duration = Duration::from_millis(60);
/// The far wave's wait as the speaker is unmuted (the preview's
/// `.k-vol:not(.mut) .w2` delay).
const FAR_WAVE_UNMUTE_DELAY: Duration = Duration::from_millis(80);
/// How long a stroke of the speaker's cross or the microphone's slash
/// takes to be drawn or taken back, on the standard curve (the preview's
/// `.dr` dash-offset transition).
const STROKE_DRAW: Duration = Duration::from_millis(300);
/// The wait of each stroke of the speaker's cross as it is muted (the
/// preview's `.k-vol.mut .d1` and `.d2` delays); unmuted, both go back at
/// once.
const CROSS_DELAYS: [Duration; 2] = [Duration::from_millis(120), Duration::from_millis(200)];
/// How long the microphone's body takes to dim or light, linear (the
/// preview's `.bd` opacity transition).
const BODY_FADE: Duration = Duration::from_millis(200);
/// The microphone's body opacity while muted (the preview's
/// `.k-mic.mut .bd`).
const BODY_MUTED_OPACITY: f32 = 0.5;

/// The gliding values of the slider, after the state's.
const SLOT_ACTIVE: u8 = SLOT_OWN;
const SLOT_GROW: u8 = SLOT_OWN + 1;
/// The gliding values of the glyph, keyed by its own key. Two slots each,
/// near wave or first stroke first.
const SLOT_WAVE_FADE: u8 = SLOT_OWN;
const SLOT_WAVE_SHIFT: u8 = SLOT_OWN + 2;
const SLOT_CROSS: u8 = SLOT_OWN + 4;
const SLOT_BODY: u8 = SLOT_OWN + 6;
const SLOT_SLASH: u8 = SLOT_OWN + 7;

/// What a slider shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SliderSpec {
    pub level: u8,
    pub max: u8,
    /// A thin mark inside the capsule (volume's 100 % of 150 %).
    pub mark: Option<u8>,
    /// The glyph inside the left end of the fill.
    pub glyph: Option<SliderGlyph>,
    /// `Some` makes the glyph the mute toggle; `Some(true)` dims the fill.
    pub muted: Option<bool>,
}

/// The glyphs a slider shows; each moves its parts as it is muted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SliderGlyph {
    /// The speaker: muted, its waves fade and move left and a cross is
    /// drawn stroke by stroke.
    Volume,
    /// The microphone: muted, it dims and is struck through.
    Microphone,
}

/// The key of the glyph of the slider keyed `key`: its mute toggle.
pub fn slider_mute_key(key: &Key) -> Key {
    part(*key, "mute")
}

/// The key of the node that draws the capsule.
fn capsule_key(key: Key) -> Key {
    part(key, "capsule")
}

fn mix(from: f32, to: f32, by: f32) -> f32 {
    from + (to - from) * by
}

/// `view` out of the flow, at `top` px from its parent's top and across
/// its parent's whole width.
fn across(mut view: View, top: f32) -> View {
    let zero = LengthPercentageAuto::length(0.0);
    view.style.position = Position::Absolute;
    view.style.inset.left = zero;
    view.style.inset.right = zero;
    view.style.inset.top = LengthPercentageAuto::length(top);
    view
}

/// `view` out of the flow from its parent's top to its bottom, `inset` px
/// from each, starting at `share` (0..=1) of the parent's width.
fn standing(mut view: View, share: f32, inset: f32) -> View {
    view.style.position = Position::Absolute;
    view.style.inset.left = LengthPercentageAuto::percent(share);
    view.style.inset.top = LengthPercentageAuto::length(inset);
    view.style.inset.bottom = LengthPercentageAuto::length(inset);
    view
}

/// Emits `UiEvent::SliderChanged(key, level)`, and `UiEvent::Click(slider_mute_key(&key))` for the glyph.
///
/// The level is the app's: a press, a drag and the keys ask for one and
/// the next view shows the level the app keeps. A muted slider keeps its
/// level and still takes one. Disabled, it takes no pointer and no focus,
/// glyph included, and shows at the style's disabled opacity.
pub fn slider(key: Key, spec: &SliderSpec, enabled: bool, cx: &ViewCx<'_>) -> View {
    let mute = slider_mute_key(&key);
    let toggles = enabled && spec.glyph.is_some() && spec.muted.is_some();
    let lit = if enabled { cx.lit(key) } else { Lit::default() };
    let over_glyph = toggles && cx.lit(mute).hovered;
    let active = lit.hovered || over_glyph;
    let fast = Motion::Fast.duration(&cx.theme.motion);
    // Colours and the knob's opacity change at constant speed, the height
    // and the knob's scale on the standard curve, all over the fast step.
    let shown = cx.glide(key, SLOT_ACTIVE, amount(active), Glide::linear(fast));
    let grown = cx.glide(key, SLOT_GROW, amount(active), Glide::standard(fast));
    let node_height = control::SLIDER_HEIGHT_HOVER;
    let height = mix(control::SLIDER_HEIGHT, node_height, grown);
    let round = height / 2.0;
    let top = (node_height - height) / 2.0;

    let share = if spec.max == 0 {
        0.0
    } else {
        f32::from(spec.level.min(spec.max)) / f32::from(spec.max)
    };
    let (fill_role, knob_role) = if spec.muted == Some(true) {
        (Role::SliderFillMuted, Role::TextHi)
    } else {
        (Role::Accent, Role::SliderKnob)
    };
    let side = height * mix(KNOB_REST_SCALE, 1.0, grown);
    let inside = (height - side) / 2.0;
    let mut knob = view::draw(
        part(key, "knob"),
        vec![DrawPart {
            shape: DrawShape::Fill {
                rect: Rect {
                    x: inside,
                    y: inside,
                    w: side,
                    h: side,
                },
                radius: side / 2.0,
            },
            ink: Ink::of(knob_role).alpha(shown),
        }],
    )
    .size(height, height)
    .still();
    knob.style.position = Position::Absolute;
    knob.style.inset.right = LengthPercentageAuto::length(0.0);
    knob.style.inset.top = LengthPercentageAuto::length(0.0);
    let mut fill = standing(
        view::draw(
            part(key, "fill"),
            vec![DrawPart {
                shape: DrawShape::Plate { radius: round },
                ink: Ink::of(fill_role),
            }],
        ),
        0.0,
        0.0,
    )
    .still()
    .child(knob);
    fill.style.size.width = Dimension::percent(share);
    fill.style.min_size.width = LengthPercentageAuto::length(control::SLIDER_FILL_MIN);

    let capsule = view::draw(
        capsule_key(key),
        vec![
            DrawPart {
                shape: DrawShape::Plate { radius: round },
                ink: Ink::mixed(Role::ControlFill, Role::ControlHover, shown),
            },
            // The strong hairline, which stays while the slider is held.
            DrawPart {
                shape: DrawShape::Rim {
                    radius: round,
                    width: border::HAIRLINE,
                },
                ink: Ink::mixed(
                    Role::HairlineControlStrong,
                    Role::HairlineControlStrongHover,
                    shown,
                ),
            },
        ],
    );
    // What the capsule holds is cut to its shape, as the preview's is: the
    // knob is wider than the narrowest fill. A drawing does not clip, so a
    // box over it does.
    let mut inside = standing(view::row(part(key, "inside")), 0.0, 0.0)
        .radius(round)
        .clip()
        .still();
    inside.style.inset.right = LengthPercentageAuto::length(0.0);
    if let (Some(mark), true) = (spec.mark, spec.max > 0) {
        let at = f32::from(mark.min(spec.max)) / f32::from(spec.max);
        let line = view::draw(
            part(key, "mark"),
            vec![DrawPart {
                shape: DrawShape::Plate { radius: 0.0 },
                ink: Ink::of(Role::DividerStrong),
            }],
        )
        .width(border::HAIRLINE)
        .still();
        inside = inside.child(standing(line, at, MARK_INSET));
    }
    let capsule = across(capsule.child(inside.child(fill)), top)
        .height(height)
        .still();

    let mut hit = across(view::draw(key, Vec::new()), top)
        .height(height)
        .radius(round)
        .ring_outside(border::FOCUS)
        .still();
    if enabled {
        cx.slides(key, spec.level, spec.max);
        hit = hit.interactive().focusable();
    }

    let mut node = view::row(part(key, "slider"))
        .height(node_height)
        .grow()
        .opacity(if enabled { 1.0 } else { opacity::DISABLED })
        .child(capsule)
        .child(hit);
    node.style.position = Position::Relative;
    node.style.min_size.width = LengthPercentageAuto::length(SLIDER_MIN_WIDTH);
    if let Some(kind) = spec.glyph {
        let muted = spec.muted == Some(true);
        let mut glyph = view::draw(mute, glyph_parts(mute, kind, muted, cx))
            .size(GLYPH_BOX, GLYPH_BOX)
            .radius(GLYPH_BOX / 2.0)
            .ring_outside(border::FOCUS)
            .absolute(GLYPH_INSET, (node_height - GLYPH_BOX) / 2.0)
            .still();
        if toggles {
            glyph = glyph.interactive().focusable();
        }
        node = node.child(glyph);
    }
    node
}

/// The strokes of the glyph keyed `key`, in the accent's ink, or in the text's
/// on the muted fill:
/// the body first, then the parts that move.
fn glyph_parts(key: Key, kind: SliderGlyph, muted: bool, cx: &ViewCx<'_>) -> Vec<DrawPart> {
    let inset = (GLYPH_BOX - GLYPH_SIZE) / 2.0;
    let placing = Placing::fitted(GLYPH_SIZE, (inset, inset));
    let width = glyph::STROKE * placing.scale;
    let ink = Ink::of(if muted { Role::TextHi } else { Role::AccentInk });
    let line = |path, ink| DrawPart {
        shape: DrawShape::Line { path, width },
        ink,
    };
    let mut parts = Vec::new();
    match kind {
        SliderGlyph::Volume => {
            parts.push(line(glyph::outline(glyph::SPEAKER, placing), ink));
            for (i, data) in (0u8..).zip(glyph::SPEAKER_WAVES) {
                // Muting, the near wave waits; unmuting, the far one does.
                let delay = match (muted, i) {
                    (true, 0) => NEAR_WAVE_MUTE_DELAY,
                    (false, 1) => FAR_WAVE_UNMUTE_DELAY,
                    _ => Duration::ZERO,
                };
                let fade = cx.glide(
                    key,
                    SLOT_WAVE_FADE + i,
                    amount(!muted),
                    Glide::linear(WAVE_FADE).after(delay),
                );
                let shift = cx.glide(
                    key,
                    SLOT_WAVE_SHIFT + i,
                    if muted { -WAVE_SHIFT } else { 0.0 },
                    Glide::standard(WAVE_MOVE).after(delay),
                );
                parts.push(line(
                    glyph::outline(data, placing.shifted(shift, 0.0)),
                    ink.alpha(fade),
                ));
            }
            for (i, (stroke, delay)) in (0u8..).zip(glyph::SPEAKER_CROSS.iter().zip(CROSS_DELAYS)) {
                let delay = if muted { delay } else { Duration::ZERO };
                let drawn = cx.glide(
                    key,
                    SLOT_CROSS + i,
                    amount(muted),
                    Glide::standard(STROKE_DRAW).after(delay),
                );
                if let Some(path) = glyph::drawn(stroke, glyph::SPEAKER_CROSS_DASH, drawn, placing)
                {
                    parts.push(line(path, ink));
                }
            }
        }
        SliderGlyph::Microphone => {
            let body = cx.glide(
                key,
                SLOT_BODY,
                if muted { BODY_MUTED_OPACITY } else { 1.0 },
                Glide::linear(BODY_FADE),
            );
            for data in glyph::MICROPHONE {
                parts.push(line(glyph::outline(data, placing), ink.alpha(body)));
            }
            let slash = cx.glide(key, SLOT_SLASH, amount(muted), Glide::standard(STROKE_DRAW));
            if let Some(path) = glyph::drawn(&glyph::SLASH, glyph::SLASH_DASH, slash, placing) {
                parts.push(line(path, ink));
            }
        }
    }
    parts
}

#[cfg(test)]
mod tests;
