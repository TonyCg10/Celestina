//! The connecting motion of the bar: the Wi-Fi dot and arcs lighting from the
//! inside out, and the pulse of a glyph or word while something connects or
//! searches. Under reduced motion all of it stands lit and asks for no frame.

use std::time::Duration;

use celestina_app::ViewCx;
use celestina_app_kit::{animated::Clocked, glyph};
use celestina_paint::Role;
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};

/// One turn of the motion.
pub const PERIOD: Duration = Duration::from_millis(1200);
/// How long each part waits for the one inside it, as a share of [`PERIOD`].
const STAGGER: f32 = 0.2 / 1.2;
/// The turn as `(share of the period, opacity)` (the approved preview's).
const KEYS: [(f32, f32); 5] = [
    (0.0, 0.25),
    (0.2, 1.0),
    (0.55, 1.0),
    (0.85, 0.25),
    (1.0, 0.25),
];

/// The value at `t` (0..1) between the `(t, value)` marks of a motion, the
/// last mark's past the end.
#[must_use]
pub fn keyframes(marks: &[(f32, f32)], t: f32) -> f32 {
    marks
        .windows(2)
        .find(|pair| t <= pair[1].0)
        .map_or(marks[marks.len() - 1].1, |pair| {
            let ((from, a), (to, b)) = (pair[0], pair[1]);
            a + (b - a) * (t - from) / (to - from)
        })
}

/// The opacity at `phase` (0..1) of the turn.
#[must_use]
pub fn level(phase: f32) -> f32 {
    keyframes(&KEYS, phase.rem_euclid(1.0))
}

/// The opacity now of a whole glyph or word that pulses; asks for the next
/// frame, except under reduced motion, where it is lit.
#[must_use]
pub fn pulse(cx: &ViewCx<'_>) -> f32 {
    if cx.reduced_motion() {
        1.0
    } else {
        level(cx.phase(PERIOD))
    }
}

/// The Wi-Fi glyph `size` wide in `role`, its dot and arcs lighting in turn.
#[must_use]
pub fn wifi(key: Key, size: f32, role: Role, cx: &ViewCx<'_>) -> View {
    let still = cx.reduced_motion();
    let phase = if still { 0.0 } else { cx.phase(PERIOD) };
    let placing = glyph::Placing::fitted(size, (0.0, 0.0));
    let width = glyph::STROKE * placing.scale;
    let parts = std::iter::once(glyph::WIFI_DOT)
        .chain(glyph::WIFI_ARCS)
        .zip(0u8..)
        .map(|(data, part)| DrawPart {
            shape: DrawShape::Line {
                path: glyph::outline(data, placing),
                width,
            },
            ink: Ink::of(role).alpha(if still {
                1.0
            } else {
                level(phase - f32::from(part) * STAGGER)
            }),
        });
    view::draw(key, parts.collect()).size(size, size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_turn_rises_holds_and_falls() {
        let close = |phase, want: f32| assert!((level(phase) - want).abs() < 1e-6, "{phase}");
        close(0.0, 0.25);
        close(0.1, 0.625);
        close(0.2, 1.0);
        close(0.55, 1.0);
        close(0.7, 0.625);
        close(0.9, 0.25);
        close(1.0, 0.25);
        close(-0.9, 0.625);
    }

    #[test]
    fn each_part_follows_the_one_inside_it() {
        assert!(level(0.3) > level(0.3 - 2.0 * STAGGER));
    }
}
