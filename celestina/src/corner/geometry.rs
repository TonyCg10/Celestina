//! The corner's pure geometry: the rest scale and the open quarter disc, the
//! slots along the arc, the plates' rects and the bands of the regions.
//!
//! Everything is in logical px of the corner's surface, whose origin is its
//! top-left; **C**, the screen's bottom-left vertex, is (0, [`SIDE`]).

use celestina_paint::{slices_of_path, Rect, ShapePath, KAPPA};

/// The side of the corner's surface.
pub const SIDE: f32 = 220.0;
/// The side of the square the rest scale is cut from.
pub const REST: f32 = 48.0;
/// The radius of the open quarter disc.
pub const OPEN_RADIUS: f32 = 156.0;
/// The radius of the arc the plates sit on.
pub const ARC_RADIUS: f32 = 120.0;
/// The distance from C past which the open corner closes.
pub const CLOSE_RADIUS: f32 = 176.0;
/// The height of a region's band.
pub const BAND: f32 = 2.0;

/// A shape this small or smaller is not drawn: its sides would be the
/// zero-length segments the renderer's anti-alias fringe spikes at.
const MIN_SHAPE: f32 = 0.3;

/// The slots' angles, from slot −3 to slot 3, in degrees from the bottom edge
/// towards the left one.
const ANGLES: [f32; 7] = [-6.0, 10.0, 26.0, 45.0, 64.0, 80.0, 96.0];
/// The offset of the last slot, a hidden parking slot, on either side.
const LAST_SLOT: f32 = 3.0;
/// The diameter of a side plate, and what the main one adds to it.
const PLATE: (f32, f32) = (28.0, 12.0);
/// The side of a side plate's icon, and what the main one adds to it.
const ICON: (f32, f32) = (20.0, 8.0);

/// Distance from C of a point in surface coordinates.
#[must_use]
pub fn distance(x: f32, y: f32) -> f32 {
    x.hypot(y - SIDE)
}

/// The quarter disc of `radius` around C; empty for a radius that is not
/// finite or too small to draw.
///
/// One contour, counter-clockwise on screen, the order the renderer takes as
/// solid and so leaves as it is; [`ShapePath`]'s clockwise sub-paths it turns
/// round, and [`ShapePath::contains`] reads each sub-path on its own.
#[must_use]
pub fn quarter_disc(radius: f32) -> ShapePath {
    let handle = KAPPA * radius;
    corner_shape(radius, (radius, SIDE - handle), (handle, SIDE - radius))
}

/// The rest scale: the part of the square of `side` at C that lies outside the
/// circle of radius `side` centred on the square's inner corner. Empty for a
/// side that is not finite or too small to draw; the order of its contour is
/// [`quarter_disc`]'s.
#[must_use]
pub fn concave_scale(side: f32) -> ShapePath {
    let handle = KAPPA * side;
    corner_shape(side, (side - handle, SIDE), (0.0, SIDE - side + handle))
}

/// From C along the bottom edge to `size`, along one cubic to the point `size`
/// up the left edge, and back to C.
fn corner_shape(size: f32, c1: (f32, f32), c2: (f32, f32)) -> ShapePath {
    let mut path = ShapePath::new();
    if !size.is_finite() || size <= MIN_SHAPE {
        return path;
    }
    path.move_to(0.0, SIDE);
    path.line_to(size, SIDE);
    path.cubic_to(c1, c2, (0.0, SIDE - size));
    path.close();
    path
}

/// A place on the arc, or between two of them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    /// Degrees from the bottom edge towards the left one.
    pub angle: f32,
    /// The plate's diameter.
    pub plate: f32,
    /// The icon's side.
    pub icon: f32,
    /// The plate's opacity: 0 in a parking slot.
    pub alpha: f32,
}

/// The slot at fractional offset `k` from the main one, clamped to −3..=3. A
/// non-finite `k` is the hidden slot 3.
#[must_use]
pub fn slot(k: f32) -> Slot {
    let k = if k.is_finite() {
        k.clamp(-LAST_SLOT, LAST_SLOT)
    } else {
        LAST_SLOT
    };
    let position = k + LAST_SLOT;
    // The table's segment that holds `position`; the last one ends at its end.
    let from = (position.floor() as usize).min(ANGLES.len() - 2);
    let along = position - from as f32;
    let main = (1.0 - k.abs()).max(0.0);
    Slot {
        angle: ANGLES[from] + (ANGLES[from + 1] - ANGLES[from]) * along,
        plate: PLATE.0 + PLATE.1 * main,
        icon: ICON.0 + ICON.1 * main,
        alpha: (LAST_SLOT - k.abs()).clamp(0.0, 1.0),
    }
}

/// The plate's square, centred on the arc, for `slot`.
#[must_use]
pub fn plate_rect(slot: &Slot) -> Rect {
    on_arc(slot.angle, slot.plate)
}

/// The icon's square, centred as the plate's is.
#[must_use]
pub fn icon_rect(slot: &Slot) -> Rect {
    on_arc(slot.angle, slot.icon)
}

/// The square of `side` centred on the arc at `angle` degrees.
fn on_arc(angle: f32, side: f32) -> Rect {
    let (sin, cos) = angle.to_radians().sin_cos();
    Rect {
        x: ARC_RADIUS * cos - side / 2.0,
        y: SIDE - ARC_RADIUS * sin - side / 2.0,
        w: side,
        h: side,
    }
}

/// Whether the point is inside the rest scale, its edges included, so that the
/// screen's very vertex is.
#[must_use]
pub fn in_scale(x: f32, y: f32) -> bool {
    let top = SIDE - REST;
    (0.0..=REST).contains(&x) && (top..=SIDE).contains(&y) && (x - REST).hypot(y - top) >= REST
}

/// The bands, [`BAND`] px tall, that cover `path`, cut to the surface: the
/// bands are rounded outward, past the screen's edges.
#[must_use]
pub fn regions(path: &ShapePath) -> Vec<Rect> {
    slices_of_path(path, BAND)
        .into_iter()
        .filter_map(|band| {
            let (x, y) = (band.x.max(0.0), band.y.max(0.0));
            let w = (band.x + band.w).min(SIDE) - x;
            let h = (band.y + band.h).min(SIDE) - y;
            (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h })
        })
        .collect()
}

/// `rect` of the surface in the output's coordinates: the surface sits on the
/// bottom-left of an output `output_height` px tall.
#[must_use]
pub fn output_local(rect: Rect, output_height: f32) -> Rect {
    Rect {
        y: rect.y + output_height - SIDE,
        ..rect
    }
}

#[cfg(test)]
mod tests {
    use std::cmp::Ordering;

    use super::*;

    fn near(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    fn near_rect(rect: Rect, expected: (f32, f32, f32, f32)) -> bool {
        near(rect.x, expected.0, 0.2)
            && near(rect.y, expected.1, 0.2)
            && near(rect.w, expected.2, 0.2)
            && near(rect.h, expected.3, 0.2)
    }

    /// Whether every rect lies inside `x0..=x1` by `y0..=y1`.
    fn all_inside(rects: &[Rect], (x0, x1): (f32, f32), (y0, y1): (f32, f32)) -> bool {
        rects
            .iter()
            .all(|r| r.x >= x0 && r.x + r.w <= x1 && r.y >= y0 && r.y + r.h <= y1)
    }

    #[test]
    fn slots_match_the_approved_table() {
        let table = [
            (-2.0, 10.0, 28.0, 20.0),
            (-1.0, 26.0, 28.0, 20.0),
            (0.0, 45.0, 40.0, 28.0),
            (1.0, 64.0, 28.0, 20.0),
            (2.0, 80.0, 28.0, 20.0),
        ];
        for (k, angle, plate, icon) in table {
            let s = slot(k);
            assert_eq!(
                (s.angle, s.plate, s.icon, s.alpha),
                (angle, plate, icon, 1.0),
                "slot {k}"
            );
        }
        for (k, angle) in [(-3.0, -6.0), (3.0, 96.0)] {
            let s = slot(k);
            assert_eq!((s.angle, s.alpha), (angle, 0.0), "slot {k}");
            assert_eq!(slot(k * 4.0), s, "past slot {k}");
        }
    }

    #[test]
    fn the_main_plate_is_the_forks_anchor() {
        let rect = plate_rect(&slot(0.0));
        assert!(near_rect(rect, (64.85, 115.15, 40.0, 40.0)), "{rect:?}");
        let local = output_local(rect, 1440.0);
        assert!(near(local.y, 1335.15, 0.2), "{local:?}");
        assert_eq!((local.x, local.w, local.h), (rect.x, rect.w, rect.h));
    }

    #[test]
    fn an_icon_is_centred_on_its_plate() {
        for k in [-2.0, -0.5, 0.0, 1.0] {
            let s = slot(k);
            let (plate, icon) = (plate_rect(&s), icon_rect(&s));
            assert_eq!((icon.w, icon.h), (s.icon, s.icon), "slot {k}");
            assert!(near(icon.x + icon.w / 2.0, plate.x + plate.w / 2.0, 0.001));
            assert!(near(icon.y + icon.h / 2.0, plate.y + plate.h / 2.0, 0.001));
            let centre = distance(plate.x + plate.w / 2.0, plate.y + plate.h / 2.0);
            assert!(near(centre, ARC_RADIUS, 0.001), "slot {k}: {centre}");
        }
    }

    #[test]
    fn a_half_way_slot_is_between_its_neighbours() {
        let s = slot(0.5);
        assert_eq!((s.angle, s.plate, s.icon, s.alpha), (54.5, 34.0, 24.0, 1.0));
        assert_eq!(slot(2.5).alpha, 0.5);
        assert_eq!(slot(-2.5).angle, 2.0);
    }

    #[test]
    fn the_scale_tapers_to_the_edges() {
        assert!(in_scale(1.0, 219.0));
        assert!(in_scale(10.0, 210.0));
        assert!(in_scale(0.0, SIDE), "the screen's vertex");
        assert!(!in_scale(30.0, 190.0), "inside the circle");
        assert!(!in_scale(49.0, 219.0));
        assert!(!in_scale(-1.0, 219.0));
        assert!(!in_scale(1.0, 171.0));
    }

    #[test]
    fn the_shapes_are_the_quarter_disc_and_the_concave_scale() {
        let disc = quarter_disc(OPEN_RADIUS);
        assert!(disc.contains(1.0, 219.0));
        // On the diagonal, just inside and just outside the radius.
        assert!(disc.contains(109.0, SIDE - 109.0));
        assert!(!disc.contains(112.0, SIDE - 112.0));
        let scale = concave_scale(REST);
        for (x, y) in [(1.0, 219.0), (10.0, 210.0), (30.0, 190.0), (49.0, 219.0)] {
            assert_eq!(scale.contains(x, y), in_scale(x, y), "{x},{y}");
        }
    }

    #[test]
    fn regions_cover_the_shapes() {
        let disc = regions(&quarter_disc(OPEN_RADIUS));
        assert!(!disc.is_empty());
        assert!(all_inside(&disc, (0.0, 157.0), (63.0, SIDE)), "{disc:?}");
        let bottom = disc.iter().fold(0.0_f32, |m, r| m.max(r.y + r.h));
        let reach = disc
            .iter()
            .filter(|r| r.y + r.h == bottom)
            .fold(0.0_f32, |m, r| m.max(r.x + r.w));
        assert_eq!(bottom, SIDE);
        assert!(reach >= 155.0, "{reach}");

        let scale = regions(&concave_scale(REST));
        assert!(!scale.is_empty());
        assert!(
            all_inside(&scale, (0.0, 49.0), (SIDE - 49.0, SIDE)),
            "{scale:?}"
        );
        assert!(scale.iter().any(|r| r.contains(0.5, 219.5)));
    }

    #[test]
    fn non_finite_input_is_safe() {
        for k in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert_eq!(slot(k), slot(3.0), "{k}");
            assert_eq!(slot(k).alpha, 0.0, "{k}");
        }
        for d in [distance(f32::NAN, 0.0), distance(0.0, f32::NAN)] {
            for radius in [REST, OPEN_RADIUS, CLOSE_RADIUS, f32::INFINITY] {
                assert_ne!(d.partial_cmp(&radius), Some(Ordering::Less));
            }
        }
        assert!(!in_scale(f32::NAN, 219.0));
        assert!(!in_scale(1.0, f32::NAN));
        for size in [f32::NAN, f32::INFINITY, 0.0, -4.0] {
            assert!(quarter_disc(size).is_empty(), "disc {size}");
            assert!(concave_scale(size).is_empty(), "scale {size}");
        }
        assert!(regions(&ShapePath::new()).is_empty());
    }
}
