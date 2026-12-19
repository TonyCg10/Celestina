//! The marks of a composition: the one walk that draws them (the window's
//! overlay and the saved raster both run it), their boxes, picking and moving.

use celestina_paint::{Rect, Role, ShapePath, KAPPA};
use celestina_ui::{DrawPart, DrawShape, Ink as Wash};
use fluorita_core::{Annotation, Area, Composition, Ink, ObjectId, Point, ShapeKind};

/// What a redaction leaves in the saved picture: opaque, whatever was there.
pub const REDACTION: Ink = Ink::new(0, 0, 0, 255);
/// An arrow head is at least this long, and four widths for a thick line.
const HEAD_MIN: f32 = 8.0;
const HEAD_WIDTHS: f32 = 4.0;
/// How far the head's wings spread from the line, radians.
const HEAD_SPREAD: f32 = 0.5;
/// A pick lands within this many view px of a thin mark. Token candidate.
const PICK_SLOP: f32 = 6.0;
/// A freehand stroke of one point is drawn as a dot this long.
const DOT: f32 = 0.01;

/// Where image pixels land in the view: `origin` is the image's top left,
/// `scale` view px per image px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageToView {
    pub origin: (f32, f32),
    pub scale: f32,
}

impl ImageToView {
    /// Image px as they are: what the raster draws with.
    pub const IDENTITY: ImageToView = ImageToView {
        origin: (0.0, 0.0),
        scale: 1.0,
    };

    pub fn point(self, p: Point) -> (f32, f32) {
        (
            self.origin.0 + p.x * self.scale,
            self.origin.1 + p.y * self.scale,
        )
    }

    pub fn rect(self, area: Area) -> Rect {
        let (x, y) = self.point(area.origin);
        Rect {
            x,
            y,
            w: area.width * self.scale,
            h: area.height * self.scale,
        }
    }

    /// The image point under view point `at`.
    pub fn back(self, at: (f32, f32)) -> Point {
        let scale = if self.scale > 0.0 { self.scale } else { 1.0 };
        Point::new(
            (at.0 - self.origin.0) / scale,
            (at.1 - self.origin.1) / scale,
        )
    }
}

/// What a mark is drawn on: the painter's own calls, or a list of them.
pub trait Surface {
    fn fill_rect(&mut self, rect: Rect, ink: Ink);
    fn fill_path(&mut self, path: &ShapePath, ink: Ink);
    fn stroke_path(&mut self, path: &ShapePath, width: f32, ink: Ink);
    /// Hides `rect`: the raster blacks it, the window shows a plate.
    fn redact(&mut self, rect: Rect);
    /// `words` wrapped in `rect` at `size` px, from its top left, the whole
    /// turned `quarters` clockwise about the centre of `rect`.
    fn text(&mut self, words: &str, rect: Rect, size: f32, ink: Ink, quarters: u8);
}

/// Draws the composition's objects in order, image px mapped by `to_view`.
pub fn draw_composition(
    surface: &mut dyn Surface,
    composition: &Composition,
    to_view: ImageToView,
) {
    draw_marks(surface, composition.objects.iter(), to_view);
}

/// The walk itself, over any marks (the window draws the one being moved
/// from where the pointer holds it).
pub fn draw_marks<'a>(
    surface: &mut dyn Surface,
    marks: impl IntoIterator<Item = &'a Annotation>,
    to_view: ImageToView,
) {
    for mark in marks {
        draw_mark(surface, mark, to_view);
    }
}

fn draw_mark(surface: &mut dyn Surface, mark: &Annotation, to_view: ImageToView) {
    match mark {
        Annotation::Text {
            area,
            text,
            size,
            ink,
            backdrop,
            quarters,
        } => {
            // The box is axis-aligned in the canvas; the turns it gathered
            // from rotating the canvas apply about its centre, so the word
            // reads as it did when written. The words lay out in the box
            // turned back: swapped sides for an odd count.
            let rect = to_view.rect(*area);
            if let Some(plate) = backdrop {
                surface.fill_rect(rect, *plate);
            }
            let (w, h) = if quarters % 2 == 1 {
                (rect.h, rect.w)
            } else {
                (rect.w, rect.h)
            };
            let local = Rect {
                x: rect.x + (rect.w - w) / 2.0,
                y: rect.y + (rect.h - h) / 2.0,
                w,
                h,
            };
            surface.text(text, local, size * to_view.scale, *ink, quarters % 4);
        }
        Annotation::Stroke { points, width, ink } => {
            let mut path = ShapePath::new();
            for (index, point) in points.iter().enumerate() {
                let (x, y) = to_view.point(*point);
                if index == 0 {
                    path.move_to(x, y);
                } else {
                    path.line_to(x, y);
                }
            }
            if let [only] = points.as_slice() {
                let (x, y) = to_view.point(*only);
                path.line_to(x + DOT, y);
            }
            surface.stroke_path(&path, width * to_view.scale, *ink);
        }
        Annotation::Line {
            from,
            to,
            width,
            ink,
            arrow,
        } => {
            let (x1, y1) = to_view.point(*from);
            let (x2, y2) = to_view.point(*to);
            let mut path = ShapePath::new();
            path.move_to(x1, y1);
            path.line_to(x2, y2);
            surface.stroke_path(&path, width * to_view.scale, *ink);
            if *arrow {
                let head = (HEAD_MIN).max(width * HEAD_WIDTHS) * to_view.scale;
                let angle = (y2 - y1).atan2(x2 - x1);
                let wing = |turn: f32| {
                    (
                        x2 - head * (angle + turn).cos(),
                        y2 - head * (angle + turn).sin(),
                    )
                };
                let (a, b) = (wing(-HEAD_SPREAD), wing(HEAD_SPREAD));
                let mut wings = ShapePath::new();
                wings.move_to(x2, y2);
                wings.line_to(a.0, a.1);
                wings.line_to(b.0, b.1);
                wings.close();
                surface.fill_path(&wings, *ink);
            }
        }
        Annotation::Shape {
            kind,
            area,
            width,
            ink,
            fill,
        } => {
            let rect = to_view.rect(*area);
            let outline = match kind {
                ShapeKind::Rectangle => ShapePath::rounded(rect, 0.0),
                ShapeKind::Ellipse => ellipse(rect),
            };
            if let Some(fill) = fill {
                surface.fill_path(&outline, *fill);
            }
            surface.stroke_path(&outline, width * to_view.scale, *ink);
        }
        Annotation::Highlight { area, ink } => surface.fill_rect(to_view.rect(*area), *ink),
        Annotation::Redact { area, .. } => {
            // Outwards to whole image pixels: a pixel a redaction only
            // touches is covered whole.
            let x0 = area.origin.x.floor();
            let y0 = area.origin.y.floor();
            let x1 = (area.origin.x + area.width).ceil();
            let y1 = (area.origin.y + area.height).ceil();
            let covered = Area::new(Point::new(x0, y0), x1 - x0, y1 - y0);
            surface.redact(to_view.rect(covered));
        }
    }
}

/// An ellipse in `rect`: four cubics, clockwise.
fn ellipse(rect: Rect) -> ShapePath {
    let (rx, ry) = (rect.w / 2.0, rect.h / 2.0);
    let (cx, cy) = (rect.x + rx, rect.y + ry);
    let (kx, ky) = (rx * KAPPA, ry * KAPPA);
    let mut path = ShapePath::new();
    path.move_to(cx + rx, cy);
    path.cubic_to((cx + rx, cy + ky), (cx + kx, cy + ry), (cx, cy + ry));
    path.cubic_to((cx - kx, cy + ry), (cx - rx, cy + ky), (cx - rx, cy));
    path.cubic_to((cx - rx, cy - ky), (cx - kx, cy - ry), (cx, cy - ry));
    path.cubic_to((cx + kx, cy - ry), (cx + rx, cy - ky), (cx + rx, cy));
    path.close();
    path
}

/// The swatches' inks as theme roles, so the window shows a mark in the
/// colour the theme gives it (the saved file keeps the ink's own bytes).
pub fn wash_of(ink: Ink) -> Wash {
    let (role, _) = role_of(ink);
    Wash::of(role).alpha(f32::from(ink.alpha) / 255.0)
}

/// The nearest of the swatch roles to `ink`, and its distance.
pub fn role_of(ink: Ink) -> (Role, u32) {
    super::tools::SWATCHES
        .iter()
        .map(|swatch| {
            let d = |a: u8, b: u8| u32::from(a.abs_diff(b)).pow(2);
            let far = d(swatch.ink.red, ink.red)
                + d(swatch.ink.green, ink.green)
                + d(swatch.ink.blue, ink.blue);
            (swatch.role, far)
        })
        .min_by_key(|(_, far)| *far)
        .unwrap_or((Role::TextHi, 0))
}

/// What the window draws of marks: shapes as parts, words as boxes, the
/// redactions as plates.
#[derive(Debug, Default, PartialEq)]
pub struct Overlay {
    pub parts: Vec<DrawPart>,
    pub words: Vec<Words>,
}

/// One text mark on the overlay.
#[derive(Clone, Debug, PartialEq)]
pub struct Words {
    pub quarters: u8,
    pub text: String,
    pub rect: Rect,
    pub size: f32,
    pub role: Role,
    pub alpha: f32,
}

impl Surface for Overlay {
    fn fill_rect(&mut self, rect: Rect, ink: Ink) {
        self.parts.push(DrawPart {
            shape: DrawShape::Fill { rect, radius: 0.0 },
            ink: wash_of(ink),
        });
    }

    fn fill_path(&mut self, path: &ShapePath, ink: Ink) {
        self.parts.push(DrawPart {
            shape: DrawShape::Area { path: path.clone() },
            ink: wash_of(ink),
        });
    }

    fn stroke_path(&mut self, path: &ShapePath, width: f32, ink: Ink) {
        self.parts.push(DrawPart {
            shape: DrawShape::Line {
                path: path.clone(),
                width,
            },
            ink: wash_of(ink),
        });
    }

    fn redact(&mut self, rect: Rect) {
        self.parts.push(DrawPart {
            shape: DrawShape::Fill { rect, radius: 0.0 },
            ink: Wash::of(Role::DividerStrong),
        });
    }

    fn text(&mut self, words: &str, rect: Rect, size: f32, ink: Ink, quarters: u8) {
        let (role, _) = role_of(ink);
        self.words.push(Words {
            quarters,
            text: words.to_owned(),
            rect,
            size,
            role,
            alpha: f32::from(ink.alpha) / 255.0,
        });
    }
}

/// The marks' box in image px, widened for what has width.
pub fn bounds(mark: &Annotation) -> Area {
    match mark {
        Annotation::Text { area, .. }
        | Annotation::Shape { area, .. }
        | Annotation::Highlight { area, .. }
        | Annotation::Redact { area, .. } => *area,
        Annotation::Line {
            from, to, width, ..
        } => around(&[*from, *to], *width),
        Annotation::Stroke { points, width, .. } => around(points, *width),
    }
}

fn around(points: &[Point], width: f32) -> Area {
    let first = points.first().copied().unwrap_or(Point::new(0.0, 0.0));
    let (mut x0, mut y0, mut x1, mut y1) = (first.x, first.y, first.x, first.y);
    for p in points {
        x0 = x0.min(p.x);
        y0 = y0.min(p.y);
        x1 = x1.max(p.x);
        y1 = y1.max(p.y);
    }
    let half = width / 2.0;
    Area::new(
        Point::new(x0 - half, y0 - half),
        x1 - x0 + width,
        y1 - y0 + width,
    )
}

/// The topmost mark under `at` (image px); a thin mark is hit within a few
/// view px (`scale` view px per image px).
pub fn pick(marks: &[(ObjectId, Annotation)], at: Point, scale: f32) -> Option<ObjectId> {
    let slop = PICK_SLOP / scale.max(f32::EPSILON);
    marks.iter().rev().find_map(|(id, mark)| {
        let b = bounds(mark);
        let (w, h) = (b.width.max(slop), b.height.max(slop));
        let (x, y) = (
            b.origin.x - (w - b.width) / 2.0,
            b.origin.y - (h - b.height) / 2.0,
        );
        (at.x >= x && at.x <= x + w && at.y >= y && at.y <= y + h).then_some(*id)
    })
}

/// `mark` moved by (`dx`, `dy`) image px.
pub fn shifted(mark: &Annotation, dx: f32, dy: f32) -> Annotation {
    let mut moved = mark.clone();
    match &mut moved {
        Annotation::Text { area, .. }
        | Annotation::Shape { area, .. }
        | Annotation::Highlight { area, .. }
        | Annotation::Redact { area, .. } => {
            area.origin = Point::new(area.origin.x + dx, area.origin.y + dy);
        }
        Annotation::Line { from, to, .. } => {
            *from = Point::new(from.x + dx, from.y + dy);
            *to = Point::new(to.x + dx, to.y + dy);
        }
        Annotation::Stroke { points, .. } => {
            for point in points.iter_mut() {
                *point = Point::new(point.x + dx, point.y + dy);
            }
        }
    }
    moved
}

/// The handle after `current` in drawing order, or before it, wrapping; the
/// first (or last) when nothing is selected, and none for no marks.
pub fn step_selection(
    marks: &[(ObjectId, Annotation)],
    current: Option<ObjectId>,
    forward: bool,
) -> Option<ObjectId> {
    let last = marks.len().checked_sub(1)?;
    let at = current.and_then(|id| marks.iter().position(|(mark, _)| *mark == id));
    let next = match at {
        None if forward => 0,
        None => last,
        Some(index) if forward => (index + 1) % marks.len(),
        Some(0) => last,
        Some(index) => index - 1,
    };
    marks.get(next).map(|(id, _)| *id)
}
