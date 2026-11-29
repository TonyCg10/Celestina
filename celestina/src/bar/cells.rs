//! The hit cells of a zone capsule (CEL-D-020): the part of the capsule each
//! piece answers the pointer in. A cell is as tall as the capsule and reaches
//! to the middle of the space between its pill and each neighbour's; the
//! first and the last also take the capsule's end padding. Cells touch, so no
//! pixel of a capsule that has one is dead. A cell is only hit: what is
//! painted, and what a menu is placed by, is the pill.

use celestina_paint::Rect;

/// One cell per pill of `capsule`, in order, left to right. A cell is the
/// capsule's height; it starts where the one before ends (the first at the
/// capsule's left edge) and ends at the middle of the space to the next pill
/// (the last at the capsule's right edge). Pills that slide over each other
/// still give ordered cells inside the capsule, some of no width. A pill that
/// is not finite gets an empty cell and no part in its neighbours' middles; a
/// capsule that is not finite gives every pill an empty cell at the origin.
/// Every number returned is finite.
#[must_use]
pub fn cells(capsule: Rect, pills: &[Rect]) -> Vec<Rect> {
    if !finite(capsule) {
        let none = Rect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
        };
        return vec![none; pills.len()];
    }
    let right = capsule.x + capsule.w.max(0.0);
    // Where the cells so far end.
    let mut edge = capsule.x;
    pills
        .iter()
        .enumerate()
        .map(|(i, &pill)| {
            let end = if finite(pill) {
                pills[i + 1..]
                    .iter()
                    .find(|&&next| finite(next))
                    .map_or(right, |next| {
                        // Halves first: the sum of two edges could overflow.
                        ((pill.x + pill.w) / 2.0 + next.x / 2.0)
                            .max(edge)
                            .min(right)
                    })
            } else {
                edge
            };
            let cell = Rect {
                x: edge,
                y: capsule.y,
                w: end - edge,
                h: capsule.h,
            };
            edge = end;
            cell
        })
        .collect()
}

/// Whether every number of `rect`, its far edges included, is finite.
fn finite(rect: Rect) -> bool {
    [
        rect.x,
        rect.y,
        rect.w,
        rect.h,
        rect.x + rect.w,
        rect.y + rect.h,
    ]
    .iter()
    .all(|v| v.is_finite())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn capsule(w: f32) -> Rect {
        r(1000.0, 8.0, w, 40.0)
    }

    /// Pills of `widths`, each `gaps` after the one before, the first 16 px
    /// into [`capsule`], 32 px tall.
    fn row(widths: &[f32], gaps: &[f32]) -> Vec<Rect> {
        let mut x = 1016.0;
        widths
            .iter()
            .enumerate()
            .map(|(i, &w)| {
                x += if i == 0 { 0.0 } else { gaps[i - 1] };
                let pill = r(x, 12.0, w, 32.0);
                x += w;
                pill
            })
            .collect()
    }

    fn finite(c: &Rect) -> bool {
        [c.x, c.y, c.w, c.h].iter().all(|v| v.is_finite())
    }

    #[test]
    fn lone_icons_get_36_px_cells_and_the_ends_take_the_padding() {
        let pills = row(&[28.0, 28.0, 28.0], &[8.0, 8.0]);
        assert_eq!(
            cells(capsule(132.0), &pills),
            [
                r(1000.0, 8.0, 48.0, 40.0),
                r(1048.0, 8.0, 36.0, 40.0),
                r(1084.0, 8.0, 48.0, 40.0),
            ]
        );
    }

    #[test]
    fn cells_touch_and_cover_the_capsule() {
        for (width, pills) in [
            (132.0, row(&[28.0, 28.0, 28.0], &[8.0, 8.0])),
            (204.0, row(&[28.0, 60.0, 32.0, 32.0], &[8.0, 8.0, 4.0])),
        ] {
            let capsule = capsule(width);
            let got = cells(capsule, &pills);
            assert_eq!(got.len(), pills.len());
            assert_eq!(got[0].x, capsule.x);
            let last = got[got.len() - 1];
            assert_eq!(last.x + last.w, capsule.x + capsule.w);
            for pair in got.windows(2) {
                assert_eq!(pair[0].x + pair[0].w, pair[1].x, "{got:?}");
            }
            assert!(got.iter().all(|c| (c.y, c.h) == (8.0, 40.0)), "{got:?}");
        }
    }

    #[test]
    fn a_wide_piece_gets_4_px_on_each_side() {
        let got = cells(capsule(164.0), &row(&[28.0, 60.0, 28.0], &[8.0, 8.0]));
        assert_eq!((got[1].x, got[1].w), (1048.0, 68.0));
    }

    #[test]
    fn tray_icons_4_px_apart_get_36_px_cells() {
        let got = cells(capsule(136.0), &row(&[32.0, 32.0, 32.0], &[4.0, 4.0]));
        assert_eq!((got[1].x, got[1].w), (1050.0, 36.0));
    }

    #[test]
    fn one_piece_takes_the_whole_capsule() {
        assert_eq!(
            cells(capsule(60.0), &row(&[28.0], &[])),
            [r(1000.0, 8.0, 60.0, 40.0)]
        );
    }

    #[test]
    fn overlapping_pills_still_give_ordered_finite_cells() {
        // The second slides over the first, the third past both, the last out
        // of the capsule.
        let pills = [
            r(1040.0, 12.0, 28.0, 32.0),
            r(1030.0, 12.0, 28.0, 32.0),
            r(900.0, 12.0, 28.0, 32.0),
            r(1300.0, 12.0, 28.0, 32.0),
        ];
        let capsule = capsule(132.0);
        let got = cells(capsule, &pills);
        assert!(got.iter().all(|c| finite(c) && c.w >= 0.0), "{got:?}");
        assert!(got.windows(2).all(|p| p[1].x >= p[0].x), "{got:?}");
        assert!(got
            .iter()
            .all(|c| c.x >= capsule.x && c.x + c.w <= capsule.x + capsule.w));
        // Together they still cover the capsule.
        for x in 1000..1132 {
            let x = x as f32 + 0.5;
            assert!(got.iter().any(|c| c.contains(x, 28.0)), "dead at {x}");
        }
    }

    #[test]
    fn non_finite_input_never_panics() {
        let mut pills = row(&[28.0, 28.0, 28.0], &[8.0, 8.0]);
        pills[1].x = f32::NAN;
        let got = cells(capsule(132.0), &pills);
        assert_eq!(got[1].w, 0.0);
        // The other two meet at the middle of the space between their pills.
        assert_eq!((got[0].x, got[0].w), (1000.0, 66.0));
        assert_eq!((got[2].x, got[2].w), (1066.0, 66.0));
        assert_eq!(got[1].x, 1066.0, "at the previous cell's right edge");
        assert!(got.iter().all(finite));
        // A non-finite pill at an end takes nothing from its neighbour.
        for end in [0, 2] {
            let mut pills = row(&[28.0, 28.0, 28.0], &[8.0, 8.0]);
            pills[end].w = f32::INFINITY;
            let got = cells(capsule(132.0), &pills);
            assert_eq!(got[end].w, 0.0);
            assert_eq!(got.iter().map(|c| c.w).sum::<f32>(), 132.0, "{got:?}");
            assert!(got.iter().all(finite));
        }
        let pills = row(&[28.0, 28.0], &[8.0]);
        for capsule in [
            r(f32::NAN, 8.0, 132.0, 40.0),
            r(1000.0, f32::NAN, 132.0, 40.0),
            r(1000.0, 8.0, f32::INFINITY, 40.0),
            r(1000.0, 8.0, 132.0, f32::NAN),
            r(f32::MAX, 8.0, f32::MAX, 40.0),
        ] {
            let got = cells(capsule, &pills);
            assert_eq!(got.len(), 2);
            assert!(got.iter().all(|c| finite(c) && c.w == 0.0), "{got:?}");
        }
        // A capsule of negative width, and finite numbers at the limits.
        for (capsule, pills) in [
            (r(1000.0, 8.0, -5.0, 40.0), pills.clone()),
            (
                r(0.0, 0.0, f32::MAX, 40.0),
                vec![
                    r(f32::MAX / 2.0, 0.0, f32::MAX / 4.0, 32.0),
                    r(f32::MAX * 0.9, 0.0, 1.0, 32.0),
                ],
            ),
        ] {
            let got = cells(capsule, &pills);
            assert!(got.iter().all(|c| finite(c) && c.w >= 0.0), "{got:?}");
        }
        assert!(cells(capsule(132.0), &[]).is_empty());
    }
}
