//! The crop being dragged: the dimmed outside, the dashed frame and its
//! corner marks, and the size it will leave.

use celestina_paint::{Rect, Role, ShapePath};
use celestina_ui::{DrawPart, DrawShape, Ink as Wash};

/// How dark the outside of the crop goes. Token candidate.
pub const DIM: f32 = 0.45;
/// The corner marks' arm, px. Token candidate.
const CORNER: f32 = 12.0;
const CORNER_WIDTH: f32 = 3.0;
const FRAME_WIDTH: f32 = 1.5;
/// The dashes of the frame: drawn, then left. Token candidates.
const DASH: (f32, f32) = (6.0, 4.0);

/// The parts of the crop `frame` inside `picture` (both view px).
pub fn overlay(frame: Rect, picture: Rect) -> Vec<DrawPart> {
    let dim = |rect: Rect| DrawPart {
        shape: DrawShape::Fill { rect, radius: 0.0 },
        ink: Wash::of(Role::Canvas).alpha(DIM),
    };
    let (x1, y1) = (frame.x + frame.w, frame.y + frame.h);
    let (px1, py1) = (picture.x + picture.w, picture.y + picture.h);
    let band = |x: f32, y: f32, w: f32, h: f32| Rect {
        x,
        y,
        w: w.max(0.0),
        h: h.max(0.0),
    };
    let mut parts = vec![
        dim(band(picture.x, picture.y, picture.w, frame.y - picture.y)),
        dim(band(picture.x, y1, picture.w, py1 - y1)),
        dim(band(picture.x, frame.y, frame.x - picture.x, frame.h)),
        dim(band(x1, frame.y, px1 - x1, frame.h)),
    ];
    parts.push(DrawPart {
        shape: DrawShape::Line {
            path: dashed(frame),
            width: FRAME_WIDTH,
        },
        ink: Wash::of(Role::TextHi),
    });
    parts.push(DrawPart {
        shape: DrawShape::Line {
            path: corners(frame),
            width: CORNER_WIDTH,
        },
        ink: Wash::of(Role::TextHi),
    });
    parts
}

/// The frame's four sides as dashes.
fn dashed(frame: Rect) -> ShapePath {
    let mut path = ShapePath::new();
    let (x1, y1) = (frame.x + frame.w, frame.y + frame.h);
    for (from, to) in [
        ((frame.x, frame.y), (x1, frame.y)),
        ((x1, frame.y), (x1, y1)),
        ((x1, y1), (frame.x, y1)),
        ((frame.x, y1), (frame.x, frame.y)),
    ] {
        let (dx, dy) = (to.0 - from.0, to.1 - from.1);
        let length = dx.hypot(dy);
        if length <= 0.0 {
            continue;
        }
        let (ux, uy) = (dx / length, dy / length);
        let mut at = 0.0;
        while at < length {
            let end = (at + DASH.0).min(length);
            path.move_to(from.0 + ux * at, from.1 + uy * at);
            path.line_to(from.0 + ux * end, from.1 + uy * end);
            at += DASH.0 + DASH.1;
        }
    }
    path
}

/// An L at each corner, its arms inside the frame.
fn corners(frame: Rect) -> ShapePath {
    let mut path = ShapePath::new();
    let arm = CORNER.min(frame.w / 2.0).min(frame.h / 2.0).max(0.0);
    let (x1, y1) = (frame.x + frame.w, frame.y + frame.h);
    for ((cx, cy), (sx, sy)) in [
        ((frame.x, frame.y), (1.0, 1.0)),
        ((x1, frame.y), (-1.0, 1.0)),
        ((x1, y1), (-1.0, -1.0)),
        ((frame.x, y1), (1.0, -1.0)),
    ] {
        path.move_to(cx + sx * arm, cy);
        path.line_to(cx, cy);
        path.line_to(cx, cy + sy * arm);
    }
    path
}
