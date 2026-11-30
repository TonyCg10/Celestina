//! The concave scale in the screen's bottom-left vertex: its shape, its hit
//! test and the bands that cover a shape for a surface's regions.
//!
//! Everything is in logical px of a surface whose left edge is the screen's;
//! **C**, the screen's bottom-left vertex, is (0, `bottom`).

use celestina_paint::{slices_of_path, Rect, ShapePath, KAPPA};

/// The side of the square the rest scale is cut from.
pub const REST: f32 = 48.0;
/// The height of a region's band.
pub const SLICE: f32 = 2.0;

/// A shape this small or smaller is not drawn: its sides would be the
/// zero-length segments the renderer's anti-alias fringe spikes at.
const MIN_SHAPE: f32 = 0.3;

/// From C along the bottom edge to `size`, along one cubic to the point `size`
/// up the left edge, and back to C. Empty for a size that is not finite or too
/// small to draw, and for a `bottom` that is not finite.
///
/// One contour, counter-clockwise on screen, the order the renderer takes as
/// solid and so leaves as it is; [`ShapePath`]'s clockwise sub-paths it turns
/// round, and [`ShapePath::contains`] reads each sub-path on its own.
fn corner_shape(size: f32, bottom: f32, c1: (f32, f32), c2: (f32, f32)) -> ShapePath {
    let mut path = ShapePath::new();
    if !size.is_finite() || size <= MIN_SHAPE || !bottom.is_finite() {
        return path;
    }
    path.move_to(0.0, bottom);
    path.line_to(size, bottom);
    path.cubic_to(c1, c2, (0.0, bottom - size));
    path.close();
    path
}

/// The rest scale: the part of the square of `side` at C that lies outside the
/// circle of radius `side` centred on the square's inner corner. Empty for a
/// side that is not finite or too small to draw, and for a `bottom` that is not
/// finite; one contour, counter-clockwise on screen.
#[must_use]
pub fn concave_scale(side: f32, bottom: f32) -> ShapePath {
    let handle = KAPPA * side;
    corner_shape(
        side,
        bottom,
        (side - handle, bottom),
        (0.0, bottom - side + handle),
    )
}

/// Whether the point is inside the rest scale, its edges included, so that the
/// screen's very vertex is.
#[must_use]
pub fn in_scale(x: f32, y: f32, bottom: f32) -> bool {
    let top = bottom - REST;
    (0.0..=REST).contains(&x) && (top..=bottom).contains(&y) && (x - REST).hypot(y - top) >= REST
}

/// The bands, [`SLICE`] px tall, that cover `path`, cut to `bounds` (width,
/// height): the bands are rounded outward, past the screen's edges.
#[must_use]
pub fn regions(path: &ShapePath, bounds: (f32, f32)) -> Vec<Rect> {
    slices_of_path(path, SLICE)
        .into_iter()
        .filter_map(|band| {
            let (x, y) = (band.x.max(0.0), band.y.max(0.0));
            let w = (band.x + band.w).min(bounds.0) - x;
            let h = (band.y + band.h).min(bounds.1) - y;
            (w > 0.0 && h > 0.0).then_some(Rect { x, y, w, h })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bottom of the preview's output.
    const BOTTOM: f32 = 960.0;

    #[test]
    fn the_scale_tapers_to_the_edges() {
        assert!(in_scale(1.0, 959.0, BOTTOM));
        assert!(in_scale(10.0, 950.0, BOTTOM));
        assert!(in_scale(0.0, BOTTOM, BOTTOM), "the screen's vertex");
        assert!(!in_scale(30.0, 930.0, BOTTOM), "inside the circle");
        assert!(!in_scale(49.0, 959.0, BOTTOM));
        assert!(!in_scale(-1.0, 959.0, BOTTOM));
        assert!(!in_scale(1.0, 911.0, BOTTOM));
    }

    #[test]
    fn the_shape_is_the_concave_scale() {
        let scale = concave_scale(REST, BOTTOM);
        for (x, y) in [(1.0, 959.0), (10.0, 950.0), (30.0, 930.0), (49.0, 959.0)] {
            assert_eq!(scale.contains(x, y), in_scale(x, y, BOTTOM), "{x},{y}");
        }
    }

    #[test]
    fn regions_cover_the_scale() {
        let bands = regions(&concave_scale(REST, BOTTOM), (250.0, BOTTOM));
        assert!(!bands.is_empty());
        assert!(
            bands
                .iter()
                .all(|r| r.x >= 0.0 && r.x + r.w <= 49.0 && r.y >= 911.0 && r.y + r.h <= BOTTOM),
            "{bands:?}"
        );
        assert!(bands.iter().any(|r| r.contains(0.5, 959.5)));
    }

    #[test]
    fn non_finite_input_is_safe() {
        assert!(!in_scale(f32::NAN, 959.0, BOTTOM));
        assert!(!in_scale(1.0, f32::NAN, BOTTOM));
        assert!(!in_scale(1.0, 959.0, f32::NAN));
        for size in [f32::NAN, f32::INFINITY, 0.0, -4.0] {
            assert!(concave_scale(size, BOTTOM).is_empty(), "scale {size}");
        }
        for bottom in [f32::NAN, f32::INFINITY] {
            assert!(concave_scale(REST, bottom).is_empty(), "bottom {bottom}");
        }
        assert!(regions(&ShapePath::new(), (250.0, BOTTOM)).is_empty());
    }
}
