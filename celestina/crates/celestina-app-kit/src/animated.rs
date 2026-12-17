//! Icons that move while something happens: the ringing bell and handset, the
//! equalizer, the pulsing dot (Magnetita's boards `Dispositivos-2` and
//! `Vincular-adb`). Each reads the window's clock only while it moves; under
//! reduced motion, or while idle, it stands still and the window draws no frames for it.
#![forbid(unsafe_code)]

use std::time::Duration;

use celestina_paint::{Role, ShapePath};
use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};

use crate::glyph::{self, outline, rotated, Placing};

/// The clock an animated icon reads: `ViewCx` in `celestina-app`.
pub trait Clocked {
    /// The person asked for reduced motion.
    fn reduced_motion(&self) -> bool;
    /// Where the frame is in a loop of `period`, in 0..1.
    fn phase(&self, period: Duration) -> f32;
}

/// One ring of the bell or the handset: the board's `ring 1.6s`, which swings
/// for its first half and rests for the second.
const RING_PERIOD: Duration = Duration::from_millis(1600);
/// The swing's turning points as `(share of the period, degrees)`.
const RING_KEYS: [(f32, f32); 6] = [
    (0.0, 0.0),
    (0.1, 14.0),
    (0.2, -12.0),
    (0.3, 10.0),
    (0.4, -6.0),
    (0.5, 0.0),
];
/// The handset of Lucide's `phone`, the stroke the call icons share.
const HANDSET: &str = "M13.832 16.568a1 1 0 0 0 1.213-.303l.355-.465A2 2 0 0 1 17 15h3a2 2 0 0 1 2 2v3a2 2 0 0 1-2 2A18 18 0 0 1 2 4a2 2 0 0 1 2-2h3a2 2 0 0 1 2 2v3a2 2 0 0 1-.8 1.6l-.468.351a1 1 0 0 0-.292 1.233 14 14 0 0 0 6.392 6.384";
/// The handset turns about the middle of its grid.
const HANDSET_PIVOT: (f32, f32) = (12.0, 12.0);

/// The equalizer's bars: the board's `eq .9s`, 3 px bars 2 px apart, 4 to 14
/// px high, each starting 0.2 s after the one before it.
const EQ_PERIOD: Duration = Duration::from_millis(900);
const EQ_BARS: usize = 3;
const EQ_BAR_WIDTH: f32 = 3.0;
const EQ_GAP: f32 = 2.0;
const EQ_LOW: f32 = 4.0;
const EQ_HIGH: f32 = 14.0;
const EQ_DELAY: f32 = 0.2 / 0.9;
/// What the bars show under reduced motion while playing.
const EQ_STILL: [f32; EQ_BARS] = [6.0, 14.0, 9.0];

/// The dot's beat: the board's `pulse 1.4s`, from full to this opacity and back.
const PULSE_PERIOD: Duration = Duration::from_millis(1400);
const PULSE_LOW: f32 = 0.35;

/// How far the equalizer's box is: width and height in px.
pub const EQUALIZER_SIZE: (f32, f32) = (
    EQ_BARS as f32 * EQ_BAR_WIDTH + (EQ_BARS - 1) as f32 * EQ_GAP,
    EQ_HIGH,
);

/// The swing angle, degrees, `share` of the way through the period.
fn swing(share: f32) -> f32 {
    RING_KEYS
        .windows(2)
        .find(|pair| share < pair[1].0)
        .map_or(0.0, |pair| {
            let (from, to) = (pair[0], pair[1]);
            from.1 + (to.1 - from.1) * (share - from.0) / (to.0 - from.0)
        })
}

/// `strokes` of a 24 grid glyph turned about `pivot` by the ring's angle.
fn ringing_glyph(
    key: Key,
    strokes: &[&str],
    pivot: (f32, f32),
    size: f32,
    role: Role,
    ringing: bool,
    cx: &impl Clocked,
) -> View {
    let degrees = if ringing && !cx.reduced_motion() {
        swing(cx.phase(RING_PERIOD))
    } else {
        0.0
    };
    let placing = Placing::fitted(size, (0.0, 0.0));
    let parts = strokes
        .iter()
        .map(|data| DrawPart {
            shape: DrawShape::Line {
                path: rotated(
                    &outline(data, placing),
                    placing,
                    pivot,
                    degrees.to_radians(),
                ),
                width: glyph::STROKE * placing.scale,
            },
            ink: Ink::of(role),
        })
        .collect();
    view::draw(key, parts).size(size, size)
}

/// The bell, `size` px square, swinging while `ringing`.
pub fn ringing_bell(key: Key, size: f32, role: Role, ringing: bool, cx: &impl Clocked) -> View {
    ringing_glyph(
        key,
        &glyph::BELL,
        glyph::BELL_PIVOT,
        size,
        role,
        ringing,
        cx,
    )
}

/// The telephone handset, `size` px square, swinging while `ringing`.
pub fn ringing_phone(key: Key, size: f32, role: Role, ringing: bool, cx: &impl Clocked) -> View {
    ringing_glyph(key, &[HANDSET], HANDSET_PIVOT, size, role, ringing, cx)
}

/// The height of bar `bar` at `share` of the period.
fn bar_height(bar: usize, share: f32) -> f32 {
    let at = (share + bar as f32 * EQ_DELAY).fract();
    let rise = 1.0 - (2.0 * at - 1.0).abs();
    EQ_LOW + (EQ_HIGH - EQ_LOW) * rise
}

/// Three bars that rise and fall while `playing`, flat while not;
/// [`EQUALIZER_SIZE`] px.
pub fn equalizer(key: Key, role: Role, playing: bool, cx: &impl Clocked) -> View {
    let heights: [f32; EQ_BARS] = if !playing {
        [EQ_LOW; EQ_BARS]
    } else if cx.reduced_motion() {
        EQ_STILL
    } else {
        let share = cx.phase(EQ_PERIOD);
        std::array::from_fn(|bar| bar_height(bar, share))
    };
    let (width, height) = EQUALIZER_SIZE;
    let parts = heights
        .iter()
        .enumerate()
        .map(|(bar, bar_height)| {
            let x = EQ_BAR_WIDTH / 2.0 + bar as f32 * (EQ_BAR_WIDTH + EQ_GAP);
            // The round caps add half the width at each end.
            let bottom = height - EQ_BAR_WIDTH / 2.0;
            let top = (height - bar_height + EQ_BAR_WIDTH / 2.0).min(bottom);
            let mut path = ShapePath::new();
            path.move_to(x, bottom);
            path.line_to(x, top);
            DrawPart {
                shape: DrawShape::Line {
                    path,
                    width: EQ_BAR_WIDTH,
                },
                ink: Ink::of(role),
            }
        })
        .collect();
    view::draw(key, parts).size(width, height)
}

/// A dot `side` px across in `role` whose opacity beats between full and low.
pub fn pulsing_dot(key: Key, side: f32, role: Role, cx: &impl Clocked) -> View {
    let opacity = if cx.reduced_motion() {
        1.0
    } else {
        let beat = 1.0 - (2.0 * cx.phase(PULSE_PERIOD) - 1.0).abs();
        1.0 - (1.0 - PULSE_LOW) * beat
    };
    view::col(key)
        .size(side, side)
        .radius(side / 2.0)
        .fill(role)
        .opacity(opacity)
}

#[cfg(test)]
mod tests {
    use super::swing;

    #[test]
    fn the_swing_follows_the_boards_keyframes() {
        assert_eq!(swing(0.0), 0.0);
        assert!((swing(0.1) - 14.0).abs() < 1e-3);
        assert!((swing(0.2) + 12.0).abs() < 1e-3);
        assert!((swing(0.15) - 1.0).abs() < 1e-3);
        // The second half of the period rests.
        assert_eq!(swing(0.5), 0.0);
        assert_eq!(swing(0.9), 0.0);
    }
}
