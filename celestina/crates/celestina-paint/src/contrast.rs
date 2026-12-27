//! WCAG contrast and the accent's derived states: hover, press, readable
//! tones and the ink that sits on a fill.
#![forbid(unsafe_code)]

pub(crate) const WHITE: [u8; 3] = [255, 255, 255];
const BLACK: [u8; 3] = [0, 0, 0];
/// The share of the way to the target one step adds.
const STEP: f32 = 0.02;
const STEPS: u8 = 50;

fn luminance(c: [u8; 3]) -> f32 {
    let linear = |v: u8| {
        let v = f32::from(v) / 255.0;
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * linear(c[0]) + 0.7152 * linear(c[1]) + 0.0722 * linear(c[2])
}

/// The WCAG ratio of two opaque colours, at least 1.
pub(crate) fn ratio(a: [u8; 3], b: [u8; 3]) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `a` mixed `t` of the way to `b`.
pub(crate) fn mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let channel = |a: u8, b: u8| {
        let v = f32::from(a) + (f32::from(b) - f32::from(a)) * t.clamp(0.0, 1.0);
        v.round() as u8
    };
    [
        channel(a[0], b[0]),
        channel(a[1], b[1]),
        channel(a[2], b[2]),
    ]
}

/// The first step from `from` toward `to` that `ok` accepts.
fn step(from: [u8; 3], to: [u8; 3], ok: impl Fn([u8; 3]) -> bool) -> Option<[u8; 3]> {
    (0..=STEPS)
        .map(|i| mix(from, to, STEP * f32::from(i)))
        .find(|c| ok(*c))
}

/// `from` mixed toward white until it reaches `floor` over `ground`.
pub(crate) fn readable(from: [u8; 3], ground: [u8; 3], floor: f32) -> [u8; 3] {
    step(from, WHITE, |c| ratio(c, ground) >= floor).unwrap_or(WHITE)
}

/// The hover and press fills of `rest` under `ink`: hover moves away from the
/// ink, or toward it when that end is too near to be seen; press the opposite
/// way, or further the same way. Each is at least `floor` from `rest`.
pub(crate) fn states(rest: [u8; 3], ink: [u8; 3], floor: f32) -> ([u8; 3], [u8; 3]) {
    let (away, toward) = if luminance(ink) < luminance(rest) {
        (WHITE, BLACK)
    } else {
        (BLACK, WHITE)
    };
    let (end, back) = if ratio(rest, away) >= floor {
        (away, toward)
    } else {
        (toward, away)
    };
    let seen = |target: f32| move |c: [u8; 3]| ratio(c, rest) >= target;
    let hover = step(rest, end, seen(floor)).unwrap_or(end);
    let pressed = step(rest, back, seen(floor))
        .unwrap_or_else(|| step(rest, end, seen(floor * floor)).unwrap_or(end));
    (hover, pressed)
}
