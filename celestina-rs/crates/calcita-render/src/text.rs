//! A page's text layer from hayro's glyph runs: characters with boxes in the
//! displayed page's points, lines in reading order, selection and copy.

use std::cmp::Reverse;
use std::ops::Range;
use std::panic::{catch_unwind, AssertUnwindSafe};

use calcita_core::annot::coords::{to_view, PageBox, Rotation};
use calcita_core::annot::{Point, Rect};
use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    interpret_page, BlendMode, ClipPath, Context, Device, DrawMode, DrawProps, Image,
    ImageDrawProps, InterpreterCache, InterpreterSettings, SoftMask,
};
use hayro::hayro_syntax::page::{Page, Rotation as PageRotation};
use hayro::kurbo::{self, Affine, BezPath};

/// Glyph space is 1000 units per em; a glyph's box spans this much below
/// and above its baseline whatever the font's own metrics say.
const DESCENT: f64 = -200.0;
const ASCENT: f64 = 800.0;
const EM: f64 = 1000.0;
/// Advance assumed when the font gives none.
const DEFAULT_ADVANCE: f64 = 500.0;
/// A hostile page cannot make the layer grow past this many glyphs.
const MAX_GLYPHS: usize = 200_000;
/// Baselines closer than this many ems are one line (sub- and superscripts).
const SAME_LINE: f64 = 0.5;
/// A gap wider than this many ems between two glyphs is a word space.
const WORD_GAP: f64 = 0.18;
/// The same glyph again within this many ems is fake bold, drawn twice.
const DUPLICATE: f64 = 0.1;
/// Lines whose baselines step at most this many ems are one paragraph.
const NORMAL_LEADING: f64 = 1.4;
const UNMAPPED: char = '\u{FFFD}';

/// One character in reading order; a ligature's letters share its glyph's box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Char {
    pub ch: char,
    /// Displayed page points: top-left origin, the page's rotation applied.
    pub rect: Rect,
    /// Index into [`PageText::lines`].
    pub line: u32,
}

/// The text of one page. `lines` are consecutive ranges of `chars` that
/// together cover them all, in reading order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageText {
    pub chars: Vec<Char>,
    pub lines: Vec<Range<usize>>,
    frames: Vec<LineFrame>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct LineFrame {
    dir: Dir,
    /// The baseline in the direction's frame (see [`Dir::frame`]).
    baseline: f64,
    em: f64,
}

/// Which way a line's text runs on the displayed page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Dir {
    Right,
    Down,
    Left,
    Up,
}

impl Dir {
    fn of(dx: f64, dy: f64) -> Self {
        if dx.abs() >= dy.abs() {
            if dx >= 0.0 {
                Self::Right
            } else {
                Self::Left
            }
        } else if dy > 0.0 {
            Self::Down
        } else {
            Self::Up
        }
    }

    /// A displayed point turned so that this direction's text runs along +x
    /// and its lines follow each other along +y.
    fn frame(self, p: Point) -> (f64, f64) {
        match self {
            Self::Right => (p.x, p.y),
            Self::Down => (p.y, -p.x),
            Self::Left => (-p.x, -p.y),
            Self::Up => (-p.y, p.x),
        }
    }

    /// A displayed rectangle in the frame: `(along, across)` extents.
    fn span(self, rect: &Rect) -> ((f64, f64), (f64, f64)) {
        let a = self.frame(Point {
            x: rect.x0,
            y: rect.y0,
        });
        let b = self.frame(Point {
            x: rect.x1,
            y: rect.y1,
        });
        ((a.0.min(b.0), a.0.max(b.0)), (a.1.min(b.1), a.1.max(b.1)))
    }

    /// The box of the space between `before` and `after` on one line.
    fn gap(self, before: &Rect, after: &Rect) -> Rect {
        let (top, bottom) = (before.y0.min(after.y0), before.y1.max(after.y1));
        let (left, right) = (before.x0.min(after.x0), before.x1.max(after.x1));
        match self {
            Self::Right => Rect::new(before.x1, top, after.x0, bottom),
            Self::Left => Rect::new(after.x1, top, before.x0, bottom),
            Self::Down => Rect::new(left, before.y1, right, after.y0),
            Self::Up => Rect::new(left, after.y1, right, before.y0),
        }
    }
}

/// One glyph as drawn, before lines are formed.
struct Placed {
    text: Vec<char>,
    rect: Rect,
    dir: Dir,
    start: f64,
    end: f64,
    baseline: f64,
    em: f64,
}

struct Collector {
    page: PageBox,
    glyphs: Vec<Placed>,
}

impl Collector {
    fn place(&mut self, transform: Affine, glyph: &Glyph<'_>) {
        if self.glyphs.len() >= MAX_GLYPHS {
            return;
        }
        let text = glyph_text(glyph);
        if text.is_empty() {
            return;
        }
        let advance = match glyph {
            Glyph::Outline(outline) => outline.advance_width(),
            Glyph::Type3(type3) => type3.advance_width(),
        }
        .map(f64::from)
        .filter(|width| width.is_finite() && *width >= 0.0)
        .unwrap_or(DEFAULT_ADVANCE);
        let page = self.page;
        let view = |x: f64, y: f64| {
            let p = transform * kurbo::Point::new(x, y);
            to_view(page, Point { x: p.x, y: p.y })
        };
        let origin = view(0.0, 0.0);
        let top = view(0.0, EM);
        let up = (top.x - origin.x, top.y - origin.y);
        let em = up.0.hypot(up.1);
        if !(em.is_finite() && em > 1e-3) {
            return;
        }
        // Text runs a quarter turn clockwise from the glyph's up (y grows down).
        let dir = Dir::of(-up.1, up.0);
        let corners = [
            view(0.0, DESCENT),
            view(advance, DESCENT),
            view(advance, ASCENT),
            view(0.0, ASCENT),
        ];
        let rect = corners.iter().skip(1).fold(
            Rect::new(corners[0].x, corners[0].y, corners[0].x, corners[0].y),
            |rect, p| {
                Rect::new(
                    rect.x0.min(p.x),
                    rect.y0.min(p.y),
                    rect.x1.max(p.x),
                    rect.y1.max(p.y),
                )
            },
        );
        let (start, baseline) = dir.frame(origin);
        let (end, _) = dir.frame(view(advance, 0.0));
        if ![rect.x0, rect.y0, rect.x1, rect.y1, start, end, baseline]
            .iter()
            .all(|v| v.is_finite())
        {
            return;
        }
        self.glyphs.push(Placed {
            text,
            rect,
            dir,
            start: start.min(end),
            end: start.max(end),
            baseline,
            em,
        });
    }
}

/// The glyph's characters: its Unicode mapping with ligatures spelt out, or
/// its character code when the font maps nothing.
fn glyph_text(glyph: &Glyph<'_>) -> Vec<char> {
    let mut out = Vec::new();
    match glyph.as_unicode() {
        Some(BfString::Char(ch)) => push_expanded(ch, &mut out),
        Some(BfString::String(text)) => text.chars().for_each(|ch| push_expanded(ch, &mut out)),
        None => out.push(
            char::from_u32(glyph.char_code())
                .filter(|ch| !ch.is_control())
                .unwrap_or(UNMAPPED),
        ),
    }
    out
}

fn push_expanded(ch: char, out: &mut Vec<char>) {
    let letters = match ch {
        '\u{FB00}' => "ff",
        '\u{FB01}' => "fi",
        '\u{FB02}' => "fl",
        '\u{FB03}' => "ffi",
        '\u{FB04}' => "ffl",
        '\u{FB05}' | '\u{FB06}' => "st",
        ch if ch.is_control() => {
            if ch.is_whitespace() {
                out.push(' ');
            }
            return;
        }
        ch => {
            out.push(ch);
            return;
        }
    };
    out.extend(letters.chars());
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(
        &mut self,
        _: f32,
        _: Option<SoftMask<'a>>,
        _: BlendMode,
        _: bool,
        _: bool,
    ) {
    }
    // Invisible text (a scan's OCR layer) is text too, so the mode is ignored.
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        for glyph in run.glyphs() {
            self.place(props.transform * glyph.transform(), glyph);
        }
    }
    fn draw_image(&mut self, _: Image<'a, '_>, _: ImageDrawProps<'a>) {}
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}
}

/// The page as `annot::coords` names it: the box hayro draws, its rotation.
pub(crate) fn page_box(page: &Page<'_>) -> PageBox {
    let crop = page.intersected_crop_box();
    let (w, h) = page.base_dimensions();
    PageBox {
        x0: crop.x0,
        y0: crop.y0,
        w: f64::from(w),
        h: f64::from(h),
        rotate: match page.rotation() {
            PageRotation::None => Rotation::R0,
            PageRotation::Horizontal => Rotation::R90,
            PageRotation::Flipped => Rotation::R180,
            PageRotation::FlippedHorizontal => Rotation::R270,
        },
    }
}

/// Reads the page's content stream (not its annotations); a page the
/// interpreter gives up on has no text.
pub(crate) fn extract(page: &Page<'_>, settings: InterpreterSettings) -> PageText {
    let collected = catch_unwind(AssertUnwindSafe(|| {
        let cache = InterpreterCache::new();
        let crop = page.intersected_crop_box();
        let mut context = Context::new(
            Affine::IDENTITY,
            kurbo::Rect::new(crop.x0, crop.y0, crop.x1, crop.y1),
            &cache,
            page.xref(),
            settings,
        );
        let mut collector = Collector {
            page: page_box(page),
            glyphs: Vec::new(),
        };
        interpret_page(page, &mut context, &mut collector);
        collector.glyphs
    }));
    collected.map(layout).unwrap_or_default()
}

/// Lines by baseline, the most common direction first, each read along its
/// direction; word spaces the PDF left out are added as characters.
fn layout(mut glyphs: Vec<Placed>) -> PageText {
    let mut counts = [0_usize; 4];
    for glyph in &glyphs {
        counts[glyph.dir as usize] += glyph.text.len();
    }
    let rank = |dir: Dir| (Reverse(counts[dir as usize]), dir);
    glyphs.sort_by(|a, b| {
        rank(a.dir)
            .cmp(&rank(b.dir))
            .then(a.baseline.total_cmp(&b.baseline))
    });

    let mut lines: Vec<(LineFrame, Vec<Placed>)> = Vec::new();
    for glyph in glyphs {
        match lines.last_mut() {
            Some((frame, members))
                if frame.dir == glyph.dir
                    && (glyph.baseline - frame.baseline).abs()
                        <= SAME_LINE * frame.em.max(glyph.em) =>
            {
                frame.em = frame.em.max(glyph.em);
                members.push(glyph);
            }
            _ => lines.push((
                LineFrame {
                    dir: glyph.dir,
                    baseline: glyph.baseline,
                    em: glyph.em,
                },
                vec![glyph],
            )),
        }
    }

    let mut text = PageText::default();
    for (frame, mut members) in lines {
        let Ok(line) = u32::try_from(text.lines.len()) else {
            break;
        };
        members.sort_by(|a, b| a.start.total_cmp(&b.start));
        let first = text.chars.len();
        let mut previous: Option<&Placed> = None;
        for glyph in &members {
            if let Some(before) = previous {
                let near = DUPLICATE * frame.em;
                if before.text == glyph.text
                    && (glyph.start - before.start).abs() < near
                    && (glyph.baseline - before.baseline).abs() < near
                {
                    continue;
                }
                let spaced = before.text.last().is_some_and(|ch| ch.is_whitespace())
                    || glyph.text.first().is_some_and(|ch| ch.is_whitespace());
                if !spaced && glyph.start - before.end > WORD_GAP * before.em.min(glyph.em) {
                    text.chars.push(Char {
                        ch: ' ',
                        rect: frame.dir.gap(&before.rect, &glyph.rect),
                        line,
                    });
                }
            }
            text.chars.extend(glyph.text.iter().map(|&ch| Char {
                ch,
                rect: glyph.rect,
                line,
            }));
            previous = Some(glyph);
        }
        text.lines.push(first..text.chars.len());
        text.frames.push(frame);
    }
    text
}

fn contains(rect: &Rect, p: Point) -> bool {
    rect.x0 <= p.x && p.x <= rect.x1 && rect.y0 <= p.y && p.y <= rect.y1
}

/// How far `v` lies outside `[lo, hi]`.
fn outside(v: f64, (lo, hi): (f64, f64)) -> f64 {
    (lo - v).max(v - hi).max(0.0)
}

fn is_word(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

impl PageText {
    /// The characters between the carets nearest `from` and `to`, in
    /// reading order whichever comes first.
    pub fn select(&self, from: Point, to: Point) -> Range<usize> {
        let (a, b) = (self.caret(from), self.caret(to));
        a.min(b)..a.max(b)
    }

    /// The word under `point` (or the one non-word character there).
    pub fn word_at(&self, point: Point) -> Option<Range<usize>> {
        let hit = self.chars.iter().position(|c| contains(&c.rect, point))?;
        let line = self.lines.get(self.chars[hit].line as usize)?.clone();
        if !is_word(self.chars[hit].ch) {
            return Some(hit..hit + 1);
        }
        let mut start = hit;
        while start > line.start && is_word(self.chars[start - 1].ch) {
            start -= 1;
        }
        let mut end = hit + 1;
        while end < line.end && is_word(self.chars[end].ch) {
            end += 1;
        }
        Some(start..end)
    }

    /// The line whose box holds `point`.
    pub fn line_at(&self, point: Point) -> Option<Range<usize>> {
        self.lines
            .iter()
            .find(|line| self.union(line).is_some_and(|rect| contains(&rect, point)))
            .cloned()
    }

    /// One box per line the range touches, in reading order.
    pub fn rects(&self, range: Range<usize>) -> Vec<Rect> {
        let range = self.clamp(range);
        self.lines
            .iter()
            .filter_map(|line| self.union(&(line.start.max(range.start)..line.end.min(range.end))))
            .collect()
    }

    /// The range's text: lines joined by `"\n"`, or by a space where the next
    /// line follows at a normal leading (one paragraph wrapped).
    pub fn text(&self, range: Range<usize>) -> String {
        let range = self.clamp(range);
        let mut out = String::new();
        let mut previous: Option<usize> = None;
        for (index, line) in self.lines.iter().enumerate() {
            let (start, end) = (line.start.max(range.start), line.end.min(range.end));
            if start >= end {
                continue;
            }
            if let Some(before) = previous {
                if !self.wraps(before, index) {
                    out.push('\n');
                } else if !out.ends_with(char::is_whitespace) {
                    out.push(' ');
                }
            }
            out.extend(self.chars[start..end].iter().map(|c| c.ch));
            previous = Some(index);
        }
        out
    }

    fn wraps(&self, before: usize, after: usize) -> bool {
        match (self.frames.get(before), self.frames.get(after)) {
            (Some(a), Some(b)) => {
                let step = b.baseline - a.baseline;
                a.dir == b.dir && step > 0.0 && step <= NORMAL_LEADING * a.em.max(b.em)
            }
            _ => false,
        }
    }

    fn clamp(&self, range: Range<usize>) -> Range<usize> {
        let end = range.end.min(self.chars.len());
        range.start.min(end)..end
    }

    fn union(&self, range: &Range<usize>) -> Option<Rect> {
        let mut rects = self.chars.get(range.clone())?.iter().map(|c| c.rect);
        let first = rects.next()?;
        Some(rects.fold(first, |a, b| {
            Rect::new(
                a.x0.min(b.x0),
                a.y0.min(b.y0),
                a.x1.max(b.x1),
                a.y1.max(b.y1),
            )
        }))
    }

    /// The character boundary nearest `point`: on the line nearest it
    /// across, then before the first character whose middle lies past it.
    fn caret(&self, point: Point) -> usize {
        let nearest = self
            .lines
            .iter()
            .zip(&self.frames)
            .filter_map(|(line, frame)| {
                let (along, across) = frame.dir.span(&self.union(line)?);
                let (pa, pc) = frame.dir.frame(point);
                Some(((outside(pc, across), outside(pa, along)), line, frame.dir))
            })
            .min_by(|a, b| a.0 .0.total_cmp(&b.0 .0).then(a.0 .1.total_cmp(&b.0 .1)));
        let Some((_, line, dir)) = nearest else {
            return 0;
        };
        let (along, _) = dir.frame(point);
        line.clone()
            .find(|&i| {
                let ((a0, a1), _) = dir.span(&self.chars[i].rect);
                along < (a0 + a1) / 2.0
            })
            .unwrap_or(line.end)
    }
}
