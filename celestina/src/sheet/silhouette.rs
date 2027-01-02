//! The blur and input regions of the shell's rounded shapes (bar, Island, launcher, overview,
//! level display, notices, keymap, menus). Input covers every painted pixel (spec §6.1); glass
//! stays inside the edge, because past it the shape's own shadow turns it into a dark line.

use celestina_paint::{silhouette_slices, silhouette_slices_within, Rect};

use crate::island::state::SILHOUETTE_STEP;

/// The tallest blur band: 1 px keeps the inner stairs of a corner under a pixel tall, where
/// the input region's 2 px bands (design §5.2) would show as teeth on a light backdrop.
const BLUR_STEP: f32 = 1.0;

/// The rounded shapes the compositor draws as glass on one surface (its
/// `SHAPE_MAX`); what it gets past them is drawn as bare bands.
pub const SHAPE_MAX: usize = 32;

/// A painted rounded rect: its rect and its corner radius.
pub type Shape = (Rect, f32);

/// The bands covering every shape: each capsule of a zone, and the Island
/// (the capsule closed, the page open or mid-growth), in the order given.
/// An empty rect contributes nothing.
#[must_use]
pub fn union(shapes: &[Shape]) -> Vec<Rect> {
    shapes
        .iter()
        .flat_map(|&(rect, radius)| silhouette_slices(rect, radius, SILHOUETTE_STEP))
        .collect()
}

/// The blur bands of the shapes: the mirror of [`union`] that stays inside each rounded
/// corner, so the compositor's blur never shows as a step outside the painted rim (the
/// liquid on a light backdrop). Pixels on the rim itself go without blur.
#[must_use]
pub fn blur(shapes: &[Shape]) -> Vec<Rect> {
    shapes
        .iter()
        .flat_map(|&(rect, radius)| silhouette_slices_within(rect, radius, BLUR_STEP))
        .collect()
}

/// The first [`SHAPE_MAX`] of `shapes` that cover something: the caller
/// gives them the most important first, so what is dropped never moves what
/// is already on the screen.
#[must_use]
pub fn capped(shapes: impl IntoIterator<Item = Shape>) -> Vec<Shape> {
    let covering = shapes.into_iter().filter(|(r, _)| r.w > 0.0 && r.h > 0.0);
    covering.take(SHAPE_MAX).collect()
}

/// The input region of a surface `surface` big: the union of the silhouettes
/// at rest, the whole surface while a page is open (a click outside closes
/// it, ADR 0007).
#[must_use]
pub fn input_region(shapes: &[Shape], page_open: bool, surface: (f32, f32)) -> Vec<Rect> {
    if page_open {
        vec![Rect::whole(surface)]
    } else {
        union(shapes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    /// Whether any band covers the pixel centre `(x + 0.5, y + 0.5)`.
    fn covered(bands: &[Rect], x: i32, y: i32) -> bool {
        bands
            .iter()
            .any(|b| b.contains(x as f32 + 0.5, y as f32 + 0.5))
    }

    /// Whether the pixel centre lies inside the rounded rect.
    fn painted(shape: Shape, x: i32, y: i32) -> bool {
        let (rect, radius) = shape;
        let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
        if !rect.contains(px, py) {
            return false;
        }
        let rad = radius.min(rect.w / 2.0).min(rect.h / 2.0);
        let cx = px.clamp(rect.x + rad, rect.x + rect.w - rad);
        let cy = py.clamp(rect.y + rad, rect.y + rect.h - rad);
        (px - cx).powi(2) + (py - cy).powi(2) <= rad * rad
    }

    #[test]
    fn past_the_compositors_limit_the_last_shapes_are_dropped() {
        let row = |i: usize| (r(0.0, 40.0 * i as f32, 100.0, 36.0), 10.0);
        let empty = (r(0.0, 0.0, 0.0, 36.0), 0.0);
        let many = std::iter::once(empty).chain((0..40).map(row));
        let kept = capped(many);
        assert_eq!(kept.len(), SHAPE_MAX);
        assert_eq!(kept, (0..SHAPE_MAX).map(row).collect::<Vec<_>>());
    }

    fn check(shapes: &[Shape], size: (i32, i32)) {
        let bands = union(shapes);
        for y in 0..size.1 {
            for x in 0..size.0 {
                let inside = shapes.iter().any(|&s| painted(s, x, y));
                // The slicing overshoots by at most one band, outward.
                if inside {
                    assert!(covered(&bands, x, y), "painted ({x},{y}) has no region");
                }
                if covered(&bands, x, y) {
                    let near = shapes.iter().any(|&(rect, _)| {
                        let grown = Rect {
                            x: rect.x - SILHOUETTE_STEP,
                            y: rect.y - SILHOUETTE_STEP,
                            w: rect.w + 2.0 * SILHOUETTE_STEP,
                            h: rect.h + 2.0 * SILHOUETTE_STEP,
                        };
                        grown.contains(x as f32 + 0.5, y as f32 + 0.5)
                    });
                    assert!(near, "region over ({x},{y}) far from any capsule");
                }
            }
        }
    }

    #[test]
    fn the_union_covers_every_painted_capsule_and_the_closed_island() {
        let shapes = [
            (r(16.0, 8.0, 120.0, 40.0), 20.0),
            (r(300.0, 8.0, 140.0, 40.0), 20.0),
            (r(600.0, 8.0, 90.0, 40.0), 20.0),
        ];
        check(&shapes, (720, 60));
        // Between two capsules there is no region at all.
        let bands = union(&shapes);
        assert!(!covered(&bands, 200, 28));
        assert!(!covered(&bands, 550, 28));
    }

    #[test]
    fn the_union_follows_an_open_island() {
        let shapes = [
            (r(16.0, 8.0, 120.0, 40.0), 20.0),
            (r(150.0, 8.0, 420.0, 300.0), 20.0),
            (r(700.0, 8.0, 90.0, 40.0), 20.0),
        ];
        check(&shapes, (820, 320));
    }

    #[test]
    fn the_corners_of_a_capsule_are_not_in_its_region() {
        let bands = union(&[(r(10.0, 8.0, 100.0, 40.0), 20.0)]);
        assert!(!covered(&bands, 10, 8));
        assert!(covered(&bands, 60, 28));
    }

    #[test]
    fn an_empty_rect_contributes_nothing() {
        assert!(union(&[(r(0.0, 0.0, 0.0, 40.0), 20.0)]).is_empty());
        assert!(union(&[]).is_empty());
    }

    #[test]
    fn a_page_open_takes_the_whole_surface_and_rest_takes_the_union() {
        let shapes = [(r(16.0, 8.0, 120.0, 40.0), 20.0)];
        let surface = (1920.0, 560.0);
        assert_eq!(input_region(&shapes, true, surface), [Rect::whole(surface)]);
        assert_eq!(input_region(&shapes, false, surface), union(&shapes));
        assert!(input_region(&[], false, surface).is_empty());
    }

    #[test]
    fn the_blur_never_leaves_the_painted_capsule() {
        let shapes = [
            (r(16.0, 8.0, 120.0, 40.0), 20.0),
            (r(300.0, 8.0, 90.0, 40.0), 20.0),
        ];
        let bands = blur(&shapes);
        assert!(!bands.is_empty());
        for y in 0..60 {
            for x in 0..420 {
                if covered(&bands, x, y) {
                    assert!(
                        shapes.iter().any(|&s| painted(s, x, y)),
                        "blur over ({x},{y}) outside the capsules"
                    );
                }
            }
        }
    }
}
