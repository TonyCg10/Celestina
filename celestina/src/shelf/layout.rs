//! The shelf's layout: where each thumbnail of the column goes, and how it
//! shrinks, fades and blurs away from the centre. The numbers are the approved
//! preview's.
//!
//! Everything is in logical px of the output.

use celestina_paint::Rect;

/// The box (width, height) a window's picture is fitted into.
pub const BOX: (f32, f32) = (160.0, 108.0);
/// The space under a full-size thumbnail; a smaller one's shrinks with it.
pub const GAP: f32 = 18.0;
/// The distance of the column from the left edge.
pub const X0: f32 = 20.0;
/// The thumbnails of a long list drawn at full size, around the centre.
pub const FULL: usize = 5;
/// The least side of a fitted picture.
pub const MIN_SIDE: f32 = 16.0;

/// What a thumbnail is at a distance from the centre.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fall {
    /// The factor of the fitted size, and of the gap under it.
    pub size: f32,
    pub opacity: f32,
    /// The blur's radius.
    pub blur: f32,
}

/// The falloff: up to each distance from the centre, in places of the list,
/// what a thumbnail is.
const FALLOFF: [(f32, Fall); 3] = [
    (
        2.0,
        Fall {
            size: 1.0,
            opacity: 1.0,
            blur: 0.0,
        },
    ),
    (
        3.0,
        Fall {
            size: 0.7,
            opacity: 0.6,
            blur: 1.5,
        },
    ),
    (
        4.0,
        Fall {
            size: 0.45,
            opacity: 0.25,
            blur: 4.0,
        },
    ),
];

/// `None` past distance 4 and for a distance that is not finite.
#[must_use]
pub fn fall(distance: f32) -> Option<Fall> {
    if !distance.is_finite() {
        return None;
    }
    FALLOFF
        .iter()
        .find(|(reach, _)| distance <= *reach)
        .map(|&(_, fall)| fall)
}

/// The size of a window of `proportion` (width, height) fitted into [`BOX`],
/// each side rounded half up and at least [`MIN_SIDE`]; [`BOX`] itself for a
/// proportion with a side that is not finite or not above 0.
#[must_use]
pub fn fit(proportion: (f32, f32)) -> (f32, f32) {
    let (w, h) = proportion;
    if ![w, h].iter().all(|side| side.is_finite() && *side > 0.0) {
        return BOX;
    }
    // In f64, as the preview computes: no ratio of two f32 sides overflows it.
    let (w, h) = (f64::from(w), f64::from(h));
    let scale = (f64::from(BOX.0) / w).min(f64::from(BOX.1) / h);
    let side = |length: f64| ((length * scale + 0.5).floor() as f32).max(MIN_SIDE);
    (side(w), side(h))
}

/// How many wheel steps a list of `n` windows scrolls: `n - 5`, or 0.
#[must_use]
pub fn max_scroll(n: usize) -> usize {
    n.saturating_sub(FULL)
}

/// The centre's index: the middle of the list with five windows or fewer, else
/// the third from the top, one further per step of `scroll`.
#[must_use]
pub fn centre(n: usize, scroll: usize) -> f32 {
    if n <= FULL {
        (n as f32 - 1.0) / 2.0
    } else {
        scroll.saturating_add(FULL / 2) as f32
    }
}

/// Which thumbnail an entry is, by its window's id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    /// A listed window.
    Window(u64),
    /// The place kept for a window on its way in.
    Gap(u64),
}

/// What a thumbnail shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    /// The window's picture.
    Picture,
    /// The plain box of a window with no picture.
    Box,
    /// The empty place of a window on its way in.
    Gap,
}

/// One place of the column to lay out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Entry {
    pub key: Key,
    /// The window's (width, height), as [`fit`] takes it.
    pub proportion: (f32, f32),
    pub face: Face,
}

/// A drawn thumbnail and where it goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slot {
    pub key: Key,
    pub face: Face,
    /// The flat, unturned box.
    pub rect: Rect,
    pub fall: Fall,
}

/// Where every drawn thumbnail goes. `entries` is newest first, a gap first of
/// all. `scroll` is clamped to [`max_scroll`] and counts as 0 while an entry is
/// a gap.
///
/// The column is centred on the middle of the height of `output` (width,
/// height) below `bar_top`; a height or a `bar_top` that is not finite gives
/// no slots.
#[must_use]
pub fn slots(entries: &[Entry], scroll: usize, output: (f32, f32), bar_top: f32) -> Vec<Slot> {
    let height = output.1;
    if !height.is_finite() || !bar_top.is_finite() {
        return Vec::new();
    }
    let n = entries.len();
    let scroll = if entries.iter().any(|entry| matches!(entry.key, Key::Gap(_))) {
        0
    } else {
        scroll.min(max_scroll(n))
    };
    let centre = centre(n, scroll);
    let mut slots: Vec<Slot> = entries
        .iter()
        .enumerate()
        .filter_map(|(index, entry)| {
            let fall = fall((index as f32 - centre).abs())?;
            let (w, h) = fit(entry.proportion);
            Some(Slot {
                key: entry.key,
                face: entry.face,
                // Its y comes once the column's height is known.
                rect: Rect {
                    x: X0,
                    y: 0.0,
                    w: round_half_up(w * fall.size),
                    h: round_half_up(h * fall.size),
                },
                fall,
            })
        })
        .collect();
    // What a slot takes of the column: itself and the gap under it, the last
    // one's included.
    let advance = |slot: &Slot| slot.rect.h + GAP * slot.fall.size;
    let total: f32 = slots.iter().map(advance).sum();
    // The running y is not rounded; each slot's own is.
    let mut y = round_half_up((height + bar_top) / 2.0 - total / 2.0);
    for slot in &mut slots {
        slot.rect.y = round_half_up(y);
        y += advance(slot);
    }
    slots
}

/// `value` to the nearest whole px, a half upwards, as the preview rounds.
fn round_half_up(value: f32) -> f32 {
    (value + 0.5).floor()
}

#[cfg(test)]
mod tests {
    use super::*;

    const LW: (f32, f32) = (1100.0, 888.0);
    const VS: (f32, f32) = (840.0, 888.0);
    const ST: (f32, f32) = (1280.0, 800.0);
    const SL: (f32, f32) = (560.0, 888.0);
    const SI: (f32, f32) = (840.0, 520.0);
    const BO: (f32, f32) = (700.0, 600.0);
    const KI: (f32, f32) = (426.0, 888.0);

    const OUTPUT: (f32, f32) = (1100.0, 960.0);
    const BAR: f32 = 40.0;

    const FULL_SIZE: Fall = Fall {
        size: 1.0,
        opacity: 1.0,
        blur: 0.0,
    };
    const NEAR: Fall = Fall {
        size: 0.7,
        opacity: 0.6,
        blur: 1.5,
    };
    const FAR: Fall = Fall {
        size: 0.45,
        opacity: 0.25,
        blur: 4.0,
    };

    /// The first `n` windows of the preview's list, newest first.
    fn list(n: usize) -> Vec<Entry> {
        [LW, VS, ST, SL, SI, BO, LW, SI, VS]
            .into_iter()
            .take(n)
            .zip(0..)
            .map(|(proportion, id)| Entry {
                key: Key::Window(id),
                proportion,
                face: Face::Picture,
            })
            .collect()
    }

    /// [`list`] under the gap of a dragged window of proportion [`KI`].
    fn under_a_gap(n: usize) -> Vec<Entry> {
        let gap = Entry {
            key: Key::Gap(99),
            proportion: KI,
            face: Face::Gap,
        };
        std::iter::once(gap).chain(list(n)).collect()
    }

    fn laid(entries: &[Entry], scroll: usize) -> Vec<Slot> {
        slots(entries, scroll, OUTPUT, BAR)
    }

    fn ys(slots: &[Slot]) -> Vec<f32> {
        slots.iter().map(|s| s.rect.y).collect()
    }

    fn sizes(slots: &[Slot]) -> Vec<(f32, f32)> {
        slots.iter().map(|s| (s.rect.w, s.rect.h)).collect()
    }

    fn rects(slots: &[Slot]) -> Vec<(f32, f32, f32, f32)> {
        slots
            .iter()
            .map(|s| (s.rect.x, s.rect.y, s.rect.w, s.rect.h))
            .collect()
    }

    fn keys(slots: &[Slot]) -> Vec<Key> {
        slots.iter().map(|s| s.key).collect()
    }

    #[test]
    fn fit_keeps_the_proportion_inside_160_by_108() {
        for (proportion, size) in [
            (LW, (134.0, 108.0)),
            (VS, (102.0, 108.0)),
            (ST, (160.0, 100.0)),
            (SL, (68.0, 108.0)),
            (SI, (160.0, 99.0)),
            (BO, (126.0, 108.0)),
            (KI, (52.0, 108.0)),
        ] {
            assert_eq!(fit(proportion), size, "{proportion:?}");
        }
    }

    #[test]
    fn the_falloff_table() {
        for d in [0.0, 1.5, 2.0] {
            assert_eq!(fall(d), Some(FULL_SIZE), "{d}");
        }
        for d in [2.5, 3.0] {
            assert_eq!(fall(d), Some(NEAR), "{d}");
        }
        for d in [3.5, 4.0] {
            assert_eq!(fall(d), Some(FAR), "{d}");
        }
        for d in [4.01, 9.0, f32::NAN] {
            assert_eq!(fall(d), None, "{d}");
        }
    }

    #[test]
    fn the_centre_is_the_middle_up_to_five_then_the_third_from_the_top() {
        assert_eq!(centre(1, 0), 0.0);
        assert_eq!(centre(2, 0), 0.5);
        assert_eq!(centre(5, 0), 2.0);
        assert_eq!(centre(6, 0), 2.0);
        assert_eq!(centre(9, 4), 6.0);
        assert_eq!(max_scroll(5), 0);
        assert_eq!(max_scroll(6), 1);
        assert_eq!(max_scroll(9), 4);
        assert_eq!(max_scroll(0), 0);
    }

    #[test]
    fn nothing_is_laid_out_for_an_empty_list() {
        assert!(laid(&[], 0).is_empty());
        assert!(laid(&[], 7).is_empty());
    }

    #[test]
    fn one_window_sits_in_the_middle_below_the_bar() {
        let one = laid(&list(1), 0);
        assert_eq!(rects(&one), [(20.0, 437.0, 134.0, 108.0)]);
        assert_eq!(one[0].fall, FULL_SIZE);
        assert_eq!((one[0].key, one[0].face), (Key::Window(0), Face::Picture));
        let lower = slots(&list(1), 0, OUTPUT, 48.0);
        assert_eq!(ys(&lower), [441.0]);
    }

    #[test]
    fn three_windows() {
        let three = laid(&list(3), 0);
        assert_eq!(ys(&three), [315.0, 441.0, 567.0]);
        assert_eq!(
            sizes(&three),
            [(134.0, 108.0), (102.0, 108.0), (160.0, 100.0)]
        );
    }

    #[test]
    fn five_windows_are_all_full_size() {
        let five = laid(&list(5), 0);
        assert_eq!(ys(&five), [194.0, 320.0, 446.0, 564.0, 690.0]);
        assert_eq!(
            sizes(&five),
            [
                (134.0, 108.0),
                (102.0, 108.0),
                (160.0, 100.0),
                (68.0, 108.0),
                (160.0, 99.0)
            ]
        );
        assert!(five.iter().all(|s| s.fall == FULL_SIZE));
    }

    #[test]
    fn the_sixth_window_shrinks_blurs_and_fades() {
        let top = laid(&list(6), 0);
        assert_eq!(ys(&top), [149.0, 275.0, 401.0, 519.0, 645.0, 762.0]);
        assert_eq!(rects(&top)[5], (20.0, 762.0, 88.0, 76.0));
        assert_eq!(top[5].fall, NEAR);

        let down = laid(&list(6), 1);
        assert_eq!(ys(&down), [149.0, 238.0, 364.0, 482.0, 608.0, 725.0]);
        assert_eq!(sizes(&down)[0], (94.0, 76.0));
        assert_eq!(down[0].fall, NEAR);
        assert_eq!(down[5].fall, FULL_SIZE);
    }

    #[test]
    fn nine_windows_draw_seven_from_the_top() {
        let top = laid(&list(9), 0);
        assert_eq!(
            keys(&top),
            (0..7).map(Key::Window).collect::<Vec<_>>(),
            "windows 7 and 8 are not drawn"
        );
        assert_eq!(ys(&top), [121.0, 247.0, 373.0, 491.0, 617.0, 734.0, 823.0]);
        assert_eq!(sizes(&top)[5], (88.0, 76.0));
        assert_eq!(top[5].fall, NEAR);
        assert_eq!(rects(&top)[6], (20.0, 823.0, 60.0, 49.0));
        assert_eq!(top[6].fall, FAR);
    }

    #[test]
    fn nine_windows_scrolled_to_the_middle_draw_all_nine() {
        let all = laid(&list(9), 2);
        assert_eq!(
            ys(&all),
            [51.0, 108.0, 197.0, 315.0, 441.0, 558.0, 684.0, 810.0, 891.0]
        );
        assert_eq!(
            sizes(&all),
            [
                (60.0, 49.0),
                (71.0, 76.0),
                (160.0, 100.0),
                (68.0, 108.0),
                (160.0, 99.0),
                (126.0, 108.0),
                (134.0, 108.0),
                (112.0, 69.0),
                (46.0, 49.0)
            ]
        );
        let factors: Vec<f32> = all.iter().map(|s| s.fall.size).collect();
        assert_eq!(factors, [0.45, 0.7, 1.0, 1.0, 1.0, 1.0, 1.0, 0.7, 0.45]);
    }

    #[test]
    fn a_long_list_draws_at_most_nine() {
        let long: Vec<Entry> = (0..70)
            .map(|id| Entry {
                key: Key::Window(id),
                proportion: LW,
                face: Face::Box,
            })
            .collect();
        for scroll in 0..=65 {
            let drawn = laid(&long, scroll).len();
            assert!(drawn <= 9, "scroll {scroll}: {drawn}");
        }
    }

    #[test]
    fn a_scroll_past_the_end_is_clamped() {
        assert_eq!(laid(&list(9), 99), laid(&list(9), 4));
    }

    #[test]
    fn a_gap_sits_on_top_and_forgets_the_scroll() {
        let few = laid(&under_a_gap(3), 0);
        assert_eq!(
            rects(&few),
            [
                (20.0, 252.0, 52.0, 108.0),
                (20.0, 378.0, 134.0, 108.0),
                (20.0, 504.0, 102.0, 108.0),
                (20.0, 630.0, 160.0, 100.0)
            ]
        );
        assert_eq!((few[0].key, few[0].face), (Key::Gap(99), Face::Gap));

        let many = laid(&under_a_gap(5), 3);
        assert_eq!(ys(&many), [148.0, 274.0, 400.0, 526.0, 644.0, 770.0]);
        assert_eq!(sizes(&many)[5], (112.0, 69.0));
        assert_eq!(many[5].fall, NEAR);
    }

    #[test]
    fn a_sliver_of_a_window_still_gets_a_box() {
        assert_eq!(fit((8000.0, 10.0)), (160.0, 16.0));
        assert_eq!(fit((10.0, 8000.0)), (16.0, 108.0));
        assert_eq!(fit((1.0, 1.0)), (108.0, 108.0));
    }

    #[test]
    fn hostile_proportions_are_safe() {
        for proportion in [
            (0.0, 5.0),
            (-3.0, 4.0),
            (f32::NAN, 1.0),
            (f32::INFINITY, 1.0),
        ] {
            assert_eq!(fit(proportion), BOX, "{proportion:?}");
        }
        assert!(slots(&list(3), 0, (1100.0, f32::NAN), BAR).is_empty());
        assert!(slots(&list(3), 0, OUTPUT, f32::NAN).is_empty());
        assert_eq!(slots(&list(3), 0, (1100.0, 10.0), BAR).len(), 3);
    }
}
