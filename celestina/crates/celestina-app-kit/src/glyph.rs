//! The geometry of the glyphs whose parts move: the Wi-Fi arcs, the
//! Bluetooth rune and its stroke, the speaker with its waves and cross, the
//! microphone, the bell and the check.
//!
//! Each part is the path data of the suite's icon (Lucide, on a 24 unit
//! grid), kept apart so a control can fade, shift and draw it on its own
//! ([`outline`], [`drawn`]); `celestina_ui::DrawShape::Line` strokes the
//! result. Nothing here paints or animates.
#![forbid(unsafe_code)]

use celestina_paint::{Seg, ShapePath};

/// The side of the grid the path data is written on.
pub const GRID: f32 = 24.0;

/// How wide the reference strokes a glyph that stands for a state, in grid
/// units (the approved preview's `stroke-width`; no token names it).
pub const STROKE: f32 = 2.5;

/// The Wi-Fi dot.
pub const WIFI_DOT: &str = "M11.75 20h.5";
/// The Wi-Fi arcs, from the inside out.
pub const WIFI_ARCS: [&str; 3] = [
    "M8.5 16.429a5 5 0 0 1 7 0",
    "M5 12.859a10 10 0 0 1 14 0",
    "M2 8.82a15 15 0 0 1 20 0",
];
/// The Bluetooth rune.
pub const BLUETOOTH: &str = "m7 7 10 10-5 5V2l5 5L7 17";
/// The stroke that crosses a glyph out, drawn from its first point.
pub const SLASH: [(f32, f32); 2] = [(3.0, 3.0), (21.0, 21.0)];
/// The length of [`SLASH`]'s dash in the reference: a little more than the
/// stroke, so it lands just before its travel ends.
pub const SLASH_DASH: f32 = 26.0;
/// The speaker's body.
pub const SPEAKER: &str = "M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z";
/// The speaker's waves, the near one first.
pub const SPEAKER_WAVES: [&str; 2] = ["M16 9a5 5 0 0 1 0 6", "M19.364 18.364a9 9 0 0 0 0-12.728"];
/// The two strokes of the cross of a muted speaker, in the order they are
/// drawn.
pub const SPEAKER_CROSS: [[(f32, f32); 2]; 2] =
    [[(16.0, 9.0), (22.0, 15.0)], [(22.0, 9.0), (16.0, 15.0)]];
/// The length of the dash of each stroke of [`SPEAKER_CROSS`].
pub const SPEAKER_CROSS_DASH: f32 = 9.0;
/// The microphone: its stand, its cradle and its capsule.
pub const MICROPHONE: [&str; 3] = [
    "M12 19v3",
    "M19 10v2a7 7 0 0 1-14 0v-2",
    "M12 2a3 3 0 0 0-3 3v7a3 3 0 0 0 6 0V5a3 3 0 0 0-3-3z",
];
/// The bell: its body and its clapper, both of which tilt together (the
/// approved preview's `.k-bell .bd`).
pub const BELL: [&str; 2] = [
    "M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9",
    "M10.3 21a1.94 1.94 0 0 0 3.4 0",
];
/// The point the bell tilts about, grid units (the preview's
/// `transform-origin: 12px 3px`).
pub const BELL_PIVOT: (f32, f32) = (12.0, 3.0);
/// The check, drawn from its first point.
pub const CHECK: [(f32, f32); 3] = [(20.0, 6.0), (9.0, 17.0), (4.0, 12.0)];
/// The length of [`CHECK`]'s dash.
pub const CHECK_DASH: f32 = 24.0;

/// Where a glyph's grid lands in its node: the px one grid unit takes and
/// the px its origin is moved by.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placing {
    pub scale: f32,
    pub offset: (f32, f32),
}

impl Placing {
    /// The grid fitted in a square of `size` px whose top left corner is at
    /// `origin`.
    pub fn fitted(size: f32, origin: (f32, f32)) -> Placing {
        Placing {
            scale: size / GRID,
            offset: origin,
        }
    }

    /// The same placing moved by `(dx, dy)` grid units, as the reference
    /// shifts a part.
    pub fn shifted(mut self, dx: f32, dy: f32) -> Placing {
        self.offset.0 += dx * self.scale;
        self.offset.1 += dy * self.scale;
        self
    }

    fn at(&self, (x, y): (f32, f32)) -> (f32, f32) {
        (
            self.offset.0 + x * self.scale,
            self.offset.1 + y * self.scale,
        )
    }
}

/// The path of `data` placed by `placing`. `data` is SVG path data limited
/// to what the suite's icons use here: `M L H V C S A Z` in both cases, with
/// circular arcs. What follows a command this does not read is left out
/// (the tests hold every table whole).
pub fn outline(data: &str, placing: Placing) -> ShapePath {
    trace(data, placing).0
}

/// [`outline`], and whether all of `data` was read.
fn trace(data: &str, placing: Placing) -> (ShapePath, bool) {
    let mut path = ShapePath::new();
    let mut reader = Reader::new(data);
    let mut at = (0.0, 0.0);
    let mut start = at;
    let mut command = None;
    // The second control point of the cubic just read, for a smooth one.
    let mut control = None;
    let whole = loop {
        if let Some(letter) = reader.letter() {
            command = Some(letter);
            if matches!(letter, 'Z' | 'z') {
                path.close();
                at = start;
                control = None;
                continue;
            }
        } else if reader.done() {
            break true;
        }
        let Some(letter) = command else { break false };
        let relative = letter.is_ascii_lowercase();
        let base = if relative { at } else { (0.0, 0.0) };
        let reflected = control
            .take()
            .map_or(at, |(x, y)| (2.0 * at.0 - x, 2.0 * at.1 - y));
        match letter.to_ascii_uppercase() {
            'M' | 'L' => {
                let Some((x, y)) = reader.pair() else {
                    break false;
                };
                let to = (base.0 + x, base.1 + y);
                let (px, py) = placing.at(to);
                if letter.eq_ignore_ascii_case(&'M') {
                    path.move_to(px, py);
                    start = to;
                    // Pairs after a move are lines.
                    command = Some(if relative { 'l' } else { 'L' });
                } else {
                    path.line_to(px, py);
                }
                at = to;
            }
            'H' => {
                let Some(x) = reader.number() else {
                    break false;
                };
                at = (base.0 + x, at.1);
                let (px, py) = placing.at(at);
                path.line_to(px, py);
            }
            'V' => {
                let Some(y) = reader.number() else {
                    break false;
                };
                at = (at.0, base.1 + y);
                let (px, py) = placing.at(at);
                path.line_to(px, py);
            }
            'A' => {
                let (Some(r), Some(_ry), Some(_turn)) =
                    (reader.number(), reader.number(), reader.number())
                else {
                    break false;
                };
                let (Some(large), Some(sweep)) = (reader.flag(), reader.flag()) else {
                    break false;
                };
                let Some((x, y)) = reader.pair() else {
                    break false;
                };
                let to = (base.0 + x, base.1 + y);
                arc(&mut path, at, to, r, large, sweep, placing);
                at = to;
            }
            'C' | 'S' => {
                let smooth = letter.eq_ignore_ascii_case(&'S');
                let first = if smooth {
                    Some(reflected)
                } else {
                    reader.pair().map(|(x, y)| (base.0 + x, base.1 + y))
                };
                let (Some(c1), Some(c2), Some(to)) = (
                    first,
                    reader.pair().map(|(x, y)| (base.0 + x, base.1 + y)),
                    reader.pair().map(|(x, y)| (base.0 + x, base.1 + y)),
                ) else {
                    break false;
                };
                path.cubic_to(placing.at(c1), placing.at(c2), placing.at(to));
                control = Some(c2);
                at = to;
            }
            _ => break false,
        }
    };
    (path, whole)
}

/// `path` (already placed by `placing`) turned by `radians` about the grid
/// point `about`, clockwise on screen for a positive angle as CSS's
/// `rotate` turns.
pub fn rotated(path: &ShapePath, placing: Placing, about: (f32, f32), radians: f32) -> ShapePath {
    let (sin, cos) = radians.sin_cos();
    let (cx, cy) = placing.at(about);
    let turn = |(x, y): (f32, f32)| {
        let (dx, dy) = (x - cx, y - cy);
        (cx + dx * cos - dy * sin, cy + dx * sin + dy * cos)
    };
    let mut turned = ShapePath::new();
    for seg in path.segs() {
        match *seg {
            Seg::Move(x, y) => {
                let (x, y) = turn((x, y));
                turned.move_to(x, y);
            }
            Seg::Line(x, y) => {
                let (x, y) = turn((x, y));
                turned.line_to(x, y);
            }
            Seg::Cubic { c1, c2, to } => turned.cubic_to(turn(c1), turn(c2), turn(to)),
            Seg::Close => turned.close(),
        }
    }
    turned
}

/// The first `progress` (0..=1) of a stroke through `points` whose dash is
/// `dash` grid units long, as a dash offset draws it: `dash * progress`
/// units from the first point, never past the last. `None` while nothing is
/// drawn yet.
pub fn drawn(
    points: &[(f32, f32)],
    dash: f32,
    progress: f32,
    placing: Placing,
) -> Option<ShapePath> {
    let mut left = dash * progress;
    if left.is_nan() || left <= 0.0 {
        return None;
    }
    let (first, rest) = points.split_first()?;
    let mut path = ShapePath::new();
    let (x, y) = placing.at(*first);
    path.move_to(x, y);
    let mut from = *first;
    for to in rest {
        let length = (to.0 - from.0).hypot(to.1 - from.1);
        if length > left {
            let t = left / length;
            let (x, y) = placing.at((from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t));
            path.line_to(x, y);
            break;
        }
        let (x, y) = placing.at(*to);
        path.line_to(x, y);
        left -= length;
        from = *to;
    }
    Some(path)
}

/// Appends the circular arc of radius `r` from `from` to `to` (grid units)
/// as cubics of at most a quarter turn, with SVG's `large` and `sweep`
/// flags. A radius too short for the chord grows to half of it, as SVG
/// says; coincident ends add nothing.
fn arc(
    path: &mut ShapePath,
    from: (f32, f32),
    to: (f32, f32),
    r: f32,
    large: bool,
    sweep: bool,
    placing: Placing,
) {
    let (dx, dy) = (to.0 - from.0, to.1 - from.1);
    let chord = dx.hypot(dy);
    if chord <= f32::EPSILON || r.abs() <= f32::EPSILON || !chord.is_finite() {
        return;
    }
    let r = r.abs().max(chord / 2.0);
    // The centre lies on the chord's normal, on the side the flags choose.
    let height = (r * r - chord * chord / 4.0).max(0.0).sqrt();
    let side = if large == sweep { -1.0 } else { 1.0 };
    let centre = (
        (from.0 + to.0) / 2.0 - side * height * dy / chord,
        (from.1 + to.1) / 2.0 + side * height * dx / chord,
    );
    let a0 = (from.1 - centre.1).atan2(from.0 - centre.0);
    let a1 = (to.1 - centre.1).atan2(to.0 - centre.0);
    let turn = std::f32::consts::TAU;
    let mut span = a1 - a0;
    if sweep && span < 0.0 {
        span += turn;
    } else if !sweep && span > 0.0 {
        span -= turn;
    }
    let pieces = (span.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0);
    let step = span / pieces;
    // The control distance of a cubic that follows an arc of `step`.
    let k = 4.0 / 3.0 * (step / 4.0).tan() * r;
    let mut angle = a0;
    for _ in 0..pieces as usize {
        let next = angle + step;
        let (s0, c0) = angle.sin_cos();
        let (s1, c1) = next.sin_cos();
        let p0 = (centre.0 + r * c0, centre.1 + r * s0);
        let p1 = (centre.0 + r * c1, centre.1 + r * s1);
        path.cubic_to(
            placing.at((p0.0 - k * s0, p0.1 + k * c0)),
            placing.at((p1.0 + k * s1, p1.1 - k * c1)),
            placing.at(p1),
        );
        angle = next;
    }
}

/// Reads SVG path data: letters, numbers that may touch (`1.203-.498`,
/// `.705.705`) and one-digit flags.
struct Reader<'a> {
    rest: &'a str,
}

impl<'a> Reader<'a> {
    fn new(data: &'a str) -> Reader<'a> {
        Reader { rest: data }
    }

    fn skip(&mut self) {
        self.rest = self
            .rest
            .trim_start_matches(|c: char| c.is_ascii_whitespace() || c == ',');
    }

    fn done(&mut self) -> bool {
        self.skip();
        self.rest.is_empty()
    }

    /// The command letter next in the data, if one is.
    fn letter(&mut self) -> Option<char> {
        self.skip();
        let letter = self.rest.chars().next().filter(char::is_ascii_alphabetic)?;
        self.rest = &self.rest[letter.len_utf8()..];
        Some(letter)
    }

    fn number(&mut self) -> Option<f32> {
        self.skip();
        let bytes = self.rest.as_bytes();
        let mut end = 0;
        let mut dot = false;
        while let Some(&b) = bytes.get(end) {
            let sign = end == 0 && (b == b'-' || b == b'+');
            let point = b == b'.' && !dot;
            if !(sign || point || b.is_ascii_digit()) {
                break;
            }
            dot |= point;
            end += 1;
        }
        let (number, rest) = self.rest.split_at(end);
        let value = number.parse().ok()?;
        self.rest = rest;
        Some(value)
    }

    fn pair(&mut self) -> Option<(f32, f32)> {
        Some((self.number()?, self.number()?))
    }

    /// An arc flag: one `0` or `1`, which may touch what follows it.
    fn flag(&mut self) -> Option<bool> {
        self.skip();
        let flag = match self.rest.as_bytes().first()? {
            b'0' => false,
            b'1' => true,
            _ => return None,
        };
        self.rest = &self.rest[1..];
        Some(flag)
    }
}

#[cfg(test)]
mod tests {
    use celestina_paint::{Rect, Seg};

    use super::*;

    const UNIT: Placing = Placing {
        scale: 1.0,
        offset: (0.0, 0.0),
    };

    /// The rectangle a path covers, its curves sampled.
    fn bounds(path: &ShapePath) -> Rect {
        let mut points = Vec::new();
        let mut at = (0.0, 0.0);
        for seg in path.segs() {
            match *seg {
                Seg::Move(x, y) | Seg::Line(x, y) => {
                    at = (x, y);
                    points.push(at);
                }
                Seg::Cubic { c1, c2, to } => {
                    for i in 1..=32 {
                        let t = i as f32 / 32.0;
                        let u = 1.0 - t;
                        let mix = |a: f32, b: f32, c: f32, d: f32| {
                            u * u * u * a
                                + 3.0 * u * u * t * b
                                + 3.0 * u * t * t * c
                                + t * t * t * d
                        };
                        points.push((mix(at.0, c1.0, c2.0, to.0), mix(at.1, c1.1, c2.1, to.1)));
                    }
                    at = to;
                }
                Seg::Close => {}
            }
        }
        let fold = |pick: fn(&(f32, f32)) -> f32, by: fn(f32, f32) -> f32, from: f32| {
            points.iter().map(pick).fold(from, by)
        };
        let (x0, y0) = (
            fold(|p| p.0, f32::min, f32::MAX),
            fold(|p| p.1, f32::min, f32::MAX),
        );
        let (x1, y1) = (
            fold(|p| p.0, f32::max, f32::MIN),
            fold(|p| p.1, f32::max, f32::MIN),
        );
        Rect {
            x: x0,
            y: y0,
            w: x1 - x0,
            h: y1 - y0,
        }
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.02
    }

    #[test]
    fn every_table_is_read_whole_and_stays_on_the_grid() {
        let tables = WIFI_ARCS
            .iter()
            .chain(&SPEAKER_WAVES)
            .chain(&MICROPHONE)
            .chain(&BELL)
            .chain([&WIFI_DOT, &BLUETOOTH, &SPEAKER]);
        for data in tables {
            let (path, whole) = trace(data, UNIT);
            assert!(whole, "{data}");
            let b = bounds(&path);
            assert!(
                b.x >= 1.0 && b.y >= 1.0 && b.x + b.w <= 23.0 && b.y + b.h <= 23.0,
                "{data}: {b:?}"
            );
        }
        // The rune: a move and five lines.
        assert_eq!(outline(BLUETOOTH, UNIT).segs().len(), 6);
    }

    #[test]
    fn the_speaker_body_is_closed_and_spans_its_box() {
        let path = outline(SPEAKER, UNIT);
        assert_eq!(path.segs().last(), Some(&Seg::Close));
        let b = bounds(&path);
        assert!(close(b.x, 2.0) && close(b.x + b.w, 11.0), "{b:?}");
        assert!(close(b.y, 4.0) && close(b.y + b.h, 20.0), "{b:?}");
    }

    #[test]
    fn the_widest_wifi_arc_spans_the_glyph_and_bulges_up() {
        let b = bounds(&outline(WIFI_ARCS[2], UNIT));
        assert!(close(b.x, 2.0) && close(b.x + b.w, 22.0), "{b:?}");
        // A chord 20 wide on a circle of radius 15 rises 3.82 above it.
        assert!(close(b.y, 8.82 - 3.82), "{b:?}");
        assert!(close(b.y + b.h, 8.82), "{b:?}");
    }

    #[test]
    fn the_bell_body_is_a_dome_on_a_flat_lip_and_its_clapper_hangs_below() {
        let body = bounds(&outline(BELL[0], UNIT));
        assert!(
            close(body.x, 3.0) && close(body.x + body.w, 21.0),
            "{body:?}"
        );
        assert!(
            close(body.y, 2.0) && close(body.y + body.h, 17.0),
            "{body:?}"
        );
        let clapper = bounds(&outline(BELL[1], UNIT));
        assert!(
            clapper.y >= 21.0 && clapper.y + clapper.h < 23.0,
            "{clapper:?}"
        );
    }

    #[test]
    fn a_path_turned_about_a_point_keeps_it_and_swings_the_rest() {
        let mut line = ShapePath::new();
        line.move_to(12.0, 3.0);
        line.line_to(12.0, 13.0);
        // A quarter turn clockwise on screen takes "down" to "left".
        let turned = rotated(&line, UNIT, (12.0, 3.0), std::f32::consts::FRAC_PI_2);
        let [Seg::Move(x0, y0), Seg::Line(x1, y1)] = turned.segs() else {
            panic!("{:?}", turned.segs());
        };
        assert!(close(*x0, 12.0) && close(*y0, 3.0));
        assert!(close(*x1, 2.0) && close(*y1, 3.0), "{x1} {y1}");
    }

    #[test]
    fn the_far_speaker_wave_turns_the_other_way_round() {
        // Sweep 0 from the lower end to the upper: it bulges to the right.
        let b = bounds(&outline(SPEAKER_WAVES[1], UNIT));
        assert!(close(b.x, 19.364), "{b:?}");
        assert!(close(b.x + b.w, 22.0), "{b:?}");
        assert!(close(b.y, 5.636) && close(b.y + b.h, 18.364), "{b:?}");
    }

    #[test]
    fn the_microphone_capsule_is_six_wide_and_thirteen_tall() {
        let b = bounds(&outline(MICROPHONE[2], UNIT));
        assert!(close(b.x, 9.0) && close(b.w, 6.0), "{b:?}");
        assert!(close(b.y, 2.0) && close(b.h, 13.0), "{b:?}");
    }

    #[test]
    fn a_placing_scales_from_the_origin_and_shifts_in_grid_units() {
        let placing = Placing::fitted(12.0, (10.0, 20.0)).shifted(0.0, 2.0);
        let b = bounds(&outline("M0 0L24 24", placing));
        assert_eq!((b.x, b.y, b.w, b.h), (10.0, 21.0, 12.0, 12.0));
    }

    #[test]
    fn a_stroke_is_drawn_from_its_first_point_as_far_as_its_dash() {
        assert_eq!(drawn(&CHECK, CHECK_DASH, 0.0, UNIT), None);
        assert_eq!(drawn(&CHECK, CHECK_DASH, f32::NAN, UNIT), None);
        // A quarter of the dash is 6 units down the first leg.
        let quarter = drawn(&CHECK, CHECK_DASH, 0.25, UNIT).unwrap_or_default();
        let leg = 6.0 / 2.0_f32.sqrt();
        let b = bounds(&quarter);
        assert!(close(b.x, 20.0 - leg) && close(b.w, leg), "{b:?}");
        assert!(close(b.y, 6.0) && close(b.h, leg), "{b:?}");
        // The whole dash is longer than the stroke: it ends at the last
        // point, both legs whole.
        let whole = drawn(&CHECK, CHECK_DASH, 1.0, UNIT).unwrap_or_default();
        assert_eq!(whole.segs().len(), 3);
        let b = bounds(&whole);
        assert_eq!((b.x, b.y, b.w, b.h), (4.0, 6.0, 16.0, 11.0));
    }

    #[test]
    fn data_this_does_not_read_ends_the_path_there() {
        let (path, whole) = trace("M1 1L2 2Q3 3 4 4L9 9", UNIT);
        assert_eq!((path.segs().len(), whole), (2, false));
        assert!(outline("", UNIT).is_empty());
        assert!(outline("L", UNIT).is_empty());
    }

    #[test]
    fn the_wifi_dot_is_long_enough_to_be_drawn_at_the_smallest_size() {
        let path = outline(WIFI_DOT, Placing::fitted(16.0, (0.0, 0.0)));
        let [Seg::Move(x0, y0), Seg::Line(x1, y1)] = path.segs() else {
            panic!("the dot is one segment: {:?}", path.segs());
        };
        // Well over the painter's 0.01 px tolerance.
        assert!((x1 - x0).hypot(y1 - y0) > 0.1);
    }
}
