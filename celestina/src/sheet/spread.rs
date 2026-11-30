//! The macOS-like arrangement of an unfolded workspace's pictures, logical
//! px (CEL-D-027). Pure: windows' sizes in, rects in the card's coordinates
//! out. Each picture keeps its size relative to the others; one row up to 3
//! windows, two up to 6, three beyond; one scale for all, never above
//! [`MAX_SCALE`]; each picture sits up to [`STAGGER`] px off its row's middle
//! by a rule that depends only on its place.

use celestina_paint::Rect;

/// The card's width: the 780 list less 8 px of padding on each side.
pub const CARD_W: f32 = 764.0;
/// The card's height.
pub const CARD_H: f32 = 330.0;
/// Padding inside the card.
pub const PAD: f32 = 18.0;
/// Space between pictures and between lines.
pub const GAP: f32 = 22.0;
/// Room under each line for the title pill.
pub const TITLE_ROOM: f32 = 22.0;
/// The most a picture sits above or below its line's middle.
pub const STAGGER: f32 = 6.0;
/// The largest scale: a picture is never above this share of its window.
pub const MAX_SCALE: f32 = 0.42;
/// The most pictures one card holds.
pub const MAX_PICTURES: usize = 12;
/// The size of a window with no usable size.
pub const UNSIZED: (i32, i32) = (1600, 1000);
/// The largest side taken from a window.
pub const MAX_SIDE: i32 = 8192;

/// One picture's place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Place {
    /// The window's id.
    pub window: u64,
    /// The picture's rect in the card's coordinates; the pill hangs under it.
    pub rect: Rect,
}

/// The arrangement.
#[derive(Clone, Debug, PartialEq)]
pub struct Spread {
    /// The one scale of every picture.
    pub scale: f32,
    /// The places, in the list's window order.
    pub places: Vec<Place>,
}

impl Spread {
    fn empty() -> Self {
        Self {
            scale: 0.0,
            places: Vec::new(),
        }
    }
}

/// How many lines `n` pictures make.
#[must_use]
pub fn lines(n: usize) -> usize {
    match n {
        0 => 0,
        1..=3 => 1,
        4..=6 => 2,
        _ => 3,
    }
}

/// The vertical offset of the picture at `index`: -6, 0 or +6.
#[must_use]
pub fn stagger(index: usize) -> f32 {
    let step = ((index * 37) % 3) as f32 - 1.0;
    step * STAGGER
}

/// A window's usable size: no side below 1 or above [`MAX_SIDE`].
fn usable(size: (i32, i32)) -> (f64, f64) {
    let (w, h) = if size.0 <= 0 || size.1 <= 0 {
        UNSIZED
    } else {
        size
    };
    (
        f64::from(w.clamp(1, MAX_SIDE)),
        f64::from(h.clamp(1, MAX_SIDE)),
    )
}

/// Where the pictures of `windows` (id and size, in the list's window order)
/// go inside a `card` of the given size.
#[must_use]
pub fn spread(windows: &[(u64, (i32, i32))], card: (f32, f32)) -> Spread {
    let n = windows.len().min(MAX_PICTURES);
    if n == 0 || !card.0.is_finite() || !card.1.is_finite() || card.0 <= 0.0 || card.1 <= 0.0 {
        return Spread::empty();
    }
    let sized: Vec<(u64, (f64, f64))> = windows[..n]
        .iter()
        .map(|&(id, s)| (id, usable(s)))
        .collect();
    let line_count = lines(n);
    let per = n.div_ceil(line_count);
    let groups: Vec<&[(u64, (f64, f64))]> = sized.chunks(per).collect();
    let rows = groups.len();

    let (pad, gap, room) = (f64::from(PAD), f64::from(GAP), f64::from(TITLE_ROOM));
    let (cw, ch) = (f64::from(card.0), f64::from(card.1));
    let sum_w = |g: &[(u64, (f64, f64))]| g.iter().map(|x| x.1 .0).sum::<f64>();
    let max_h = |g: &[(u64, (f64, f64))]| g.iter().map(|x| x.1 .1).fold(0.0, f64::max);

    let mut scale = f64::from(MAX_SCALE);
    for g in &groups {
        let k = g.len() as f64;
        scale = scale.min((cw - 2.0 * pad - gap * (k - 1.0)) / sum_w(g));
    }
    let total_h: f64 = groups.iter().map(|g| max_h(g)).sum();
    let rows_f = rows as f64;
    scale = scale.min((ch - 2.0 * pad - rows_f * room - gap * (rows_f - 1.0)) / total_h);
    if !scale.is_finite() || scale <= 0.0 {
        return Spread::empty();
    }

    let block: f64 =
        groups.iter().map(|g| max_h(g) * scale + room).sum::<f64>() + gap * (rows_f - 1.0);
    let mut y = pad + ((ch - 2.0 * pad) - block) / 2.0;
    let mut places = Vec::with_capacity(n);
    let mut index = 0usize;
    for g in &groups {
        let row_w = sum_w(g) * scale + gap * (g.len() as f64 - 1.0);
        let mut x = (cw - row_w) / 2.0;
        let rh = max_h(g) * scale;
        for &(window, (w, h)) in *g {
            let (pw, ph) = (w * scale, h * scale);
            let py = y + (rh - ph) / 2.0 + f64::from(stagger(index));
            places.push(Place {
                window,
                rect: Rect {
                    x: x as f32,
                    y: py as f32,
                    w: pw as f32,
                    h: ph as f32,
                },
            });
            x += pw + gap;
            index += 1;
        }
        y += rh + room + gap;
    }
    Spread {
        scale: scale as f32,
        places,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: (f32, f32) = (CARD_W, CARD_H);

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    fn rect_is(p: &Place, x: f32, y: f32, w: f32, h: f32) -> bool {
        near(p.rect.x, x) && near(p.rect.y, y) && near(p.rect.w, w) && near(p.rect.h, h)
    }

    fn many(n: u64) -> Vec<(u64, (i32, i32))> {
        (1..=n).map(|i| (i, (1600, 1000))).collect()
    }

    #[test]
    fn lines_follow_the_count() {
        let got: Vec<usize> = [0, 1, 3, 4, 6, 7, 12].iter().map(|&n| lines(n)).collect();
        assert_eq!(got, [0, 1, 1, 2, 2, 3, 3]);
    }

    #[test]
    fn the_stagger_depends_only_on_the_place() {
        let got: Vec<f32> = [0, 1, 2, 3, 37].iter().map(|&i| stagger(i)).collect();
        assert_eq!(got, [-6.0, 0.0, 6.0, -6.0, 0.0]);
    }

    #[test]
    fn the_previews_three_windows() {
        let s = spread(
            &[(1, (1420, 1008)), (2, (896, 976)), (3, (1100, 690))],
            CARD,
        );
        assert!(near(s.scale, 0.20023), "{}", s.scale);
        assert!(
            rect_is(&s.places[0], 18.0, 47.08, 284.33, 201.84),
            "{:?}",
            s.places[0]
        );
        assert!(
            rect_is(&s.places[1], 324.33, 56.29, 179.41, 195.43),
            "{:?}",
            s.places[1]
        );
        assert!(
            rect_is(&s.places[2], 525.74, 90.92, 220.26, 138.16),
            "{:?}",
            s.places[2]
        );
    }

    #[test]
    fn one_window_is_capped_by_the_height() {
        let s = spread(&[(1, (1240, 780))], CARD);
        assert!(near(s.scale, 0.34872), "{}", s.scale);
        assert!(
            rect_is(&s.places[0], 165.79, 12.0, 432.41, 272.0),
            "{:?}",
            s.places[0]
        );
    }

    #[test]
    fn a_small_window_stops_at_the_cap() {
        let s = spread(&[(1, (400, 300))], CARD);
        assert!(near(s.scale, 0.42), "{}", s.scale);
        assert!(
            rect_is(&s.places[0], 298.0, 85.0, 168.0, 126.0),
            "{:?}",
            s.places[0]
        );
    }

    #[test]
    fn seven_windows_make_three_lines() {
        let w = [
            (1, (1420, 1008)),
            (2, (896, 976)),
            (3, (1100, 690)),
            (4, (1180, 840)),
            (5, (700, 760)),
            (6, (900, 1100)),
            (7, (1240, 520)),
        ];
        let s = spread(&w, CARD);
        assert!(near(s.scale, 0.07002), "{}", s.scale);
        assert!(
            rect_is(&s.places[0], 240.41, 12.0, 99.42, 70.58),
            "{:?}",
            s.places[0]
        );
        assert!(
            rect_is(&s.places[3], 262.68, 135.68, 82.62, 58.81),
            "{:?}",
            s.places[3]
        );
        assert!(
            rect_is(&s.places[6], 338.59, 247.59, 86.82, 36.41),
            "{:?}",
            s.places[6]
        );
    }

    #[test]
    fn five_windows_make_two_lines_of_three_and_two() {
        let s = spread(&many(5), CARD);
        assert!(near(s.scale, 0.114), "{}", s.scale);
        let ys: Vec<f32> = s.places[..3].iter().map(|p| p.rect.y).collect();
        assert!(
            near(ys[0], 12.0) && near(ys[1], 18.0) && near(ys[2], 24.0),
            "{ys:?}"
        );
        assert!(
            rect_is(&s.places[3], 188.6, 170.0, 182.4, 114.0),
            "{:?}",
            s.places[3]
        );
        assert!(near(s.places[4].rect.x, 393.0), "{:?}", s.places[4]);
    }

    #[test]
    fn at_most_twelve_pictures_in_window_order() {
        let s = spread(&many(13), CARD);
        let ids: Vec<u64> = s.places.iter().map(|p| p.window).collect();
        assert_eq!(ids, (1..=12).collect::<Vec<u64>>());
        assert!(near(s.scale, 0.06133), "{}", s.scale);
        assert!(
            rect_is(&s.places[11], 513.13, 234.67, 98.13, 61.33),
            "{:?}",
            s.places[11]
        );
    }

    #[test]
    fn the_same_windows_always_land_in_the_same_places() {
        let w = [
            (1, (1420, 1008)),
            (2, (896, 976)),
            (3, (1100, 690)),
            (4, (500, 500)),
        ];
        assert_eq!(spread(&w, CARD), spread(&w, CARD));
    }

    #[test]
    fn hostile_sizes_stay_finite_and_inside_the_card() {
        let hostile = [
            (1, (0, 0)),
            (2, (-5, 10)),
            (3, (i32::MAX, 1)),
            (4, (1, i32::MAX)),
        ];
        let mut sets: Vec<Vec<(u64, (i32, i32))>> = vec![hostile.to_vec()];
        sets.extend(hostile.iter().map(|h| vec![*h]));
        for set in &sets {
            let s = spread(set, CARD);
            assert!(s.scale.is_finite() && s.scale > 0.0, "{set:?}");
            assert_eq!(s.places.len(), set.len());
            for p in &s.places {
                let r = p.rect;
                assert!(r.x.is_finite() && r.y.is_finite() && r.w.is_finite() && r.h.is_finite());
                assert!(r.w > 0.0 && r.h > 0.0, "{r:?}");
                assert!(r.x >= 0.0 && r.x + r.w <= CARD_W + 0.001, "{r:?}");
                assert!(r.y >= PAD - STAGGER - 0.001 && r.y + r.h <= CARD_H, "{r:?}");
            }
        }
        assert_eq!(
            spread(&[(1, (0, 0))], CARD).places[0].rect,
            spread(&[(1, UNSIZED)], CARD).places[0].rect
        );
    }

    #[test]
    fn no_windows_or_no_card_is_empty() {
        let none = spread(&[], CARD);
        assert!(none.scale == 0.0 && none.places.is_empty());
        let flat = spread(&[(1, (1600, 1000))], (0.0, -1.0));
        assert!(flat.scale == 0.0 && flat.places.is_empty());
    }
}
