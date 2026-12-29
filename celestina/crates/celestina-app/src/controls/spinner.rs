//! The busy spinner: the suite's refresh glyph, turning.
#![forbid(unsafe_code)]

use celestina_paint::{Role, Seg, ShapePath};
use celestina_tokens::{icon, motion};
use std::time::Duration;

use celestina_ui::{view, DrawPart, DrawShape, Ink, Key, View};

use crate::glyph::{outline, Placing, STROKE};
use crate::ViewCx;

#[cfg(test)]
mod tests;

/// The refresh glyph's four strokes, in the suite's icon (Lucide's
/// `refresh-cw`) on its 24 unit grid.
const STROKES: [&str; 4] = [
    "M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8",
    "M21 3v5h-5",
    "M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16",
    "M8 16H3v5",
];

/// `path` turned `degrees` clockwise about `(cx, cy)`.
fn turned(path: &ShapePath, degrees: f32, (cx, cy): (f32, f32)) -> ShapePath {
    let (sin, cos) = degrees.to_radians().sin_cos();
    let at = |(x, y): (f32, f32)| {
        let (dx, dy) = (x - cx, y - cy);
        (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
    };
    let mut out = ShapePath::new();
    for seg in path.segs() {
        match *seg {
            Seg::Move(x, y) => {
                let (x, y) = at((x, y));
                out.move_to(x, y);
            }
            Seg::Line(x, y) => {
                let (x, y) = at((x, y));
                out.line_to(x, y);
            }
            Seg::Cubic { c1, c2, to } => out.cubic_to(at(c1), at(c2), at(to)),
            Seg::Close => out.close(),
        }
    }
    out
}

/// A busy mark the size of an icon: the refresh glyph, which turns half a
/// turn every `motion.spinnerPeriod`, whatever the animation speed, for as
/// long as the view shows it (the glyph looks the same after half a turn,
/// as the reference's spin ends there and starts again). The window draws
/// frames while it shows; under reduced motion it stands still. It takes no
/// pointer and no focus.
///
/// The turn is drawn from the glyph's own strokes rather than by the tree's
/// rotation, which runs each change on a spring and would wind back at the
/// end of every turn.
pub fn spinner(key: Key, cx: &ViewCx<'_>) -> View {
    spinner_of(key, icon::MD, Role::TextLo, cx)
}

/// The spinner at another size and tint, for a button whose own glyph turns
/// while its work runs.
pub fn spinner_of(key: Key, size: f32, role: Role, cx: &ViewCx<'_>) -> View {
    let step = Duration::from_millis(u64::from(motion::SPINNER_PERIOD_MS));
    let degrees = cx.phase(step) * 180.0;
    let centre = (size / 2.0, size / 2.0);
    let placing = Placing::fitted(size, (0.0, 0.0));
    let parts = STROKES.iter().map(|data| DrawPart {
        shape: DrawShape::Line {
            path: turned(&outline(data, placing), degrees, centre),
            width: STROKE * placing.scale,
        },
        ink: Ink::of(role),
    });
    view::draw(key, parts.collect()).size(size, size)
}
