//! Appearances for annotations other programs left without one, and the
//! highlight group fix, for the copy Calcita draws ([`super::view`]).

use lopdf::{Dictionary, Document, Object, ObjectId};

use super::appearance::{
    components, free_text_ap, highlight_ap, ink_ap, number, Appearance, Resources,
};
use super::form::{fields_of, text_field_ap, Fill};
use super::model::{Annotation, Kind, Point, Quad, Rect, Rgb};
use super::read::{
    annotation, color_of, ink_width, name, number as number_of, numbers, outline_order,
    page_annotations, page_box, pages, resolve, resolve_dictionary, Location,
};

/// Name of the opacity graphics state in a synthesised appearance.
pub(super) const OPACITY_RESOURCE: &str = "CalcitaOpacity";

/// The annotation flags that hide it (ISO 32000-1, table 165).
const NOT_SHOWN: i64 = (1 << 1) | (1 << 5);

/// Bezier constant for a quarter circle.
const KAPPA: f64 = 0.552_284_75;

/// A synthesised appearance: its box and content, and what its resources hold.
pub(super) struct Drawing {
    pub(super) bbox: Rect,
    pub(super) content: Vec<u8>,
    pub(super) font: bool,
    /// Draws under the multiply blend mode ([`super::appearance::MULTIPLY_RESOURCE`]).
    pub(super) multiply: bool,
    /// `/CA`, 0..=1.
    pub(super) opacity: f64,
}

impl Drawing {
    fn from(appearance: Appearance, opacity: f64) -> Self {
        Self {
            bbox: appearance.bbox,
            content: appearance.content,
            font: appearance.resources == Resources::Helvetica,
            multiply: appearance.resources == Resources::Multiply,
            opacity,
        }
    }
}

/// One change the view copy makes.
pub(super) enum Job {
    /// An annotation without a normal appearance gets this one.
    Annotation(Location, Drawing),
    /// A text widget without an appearance gets this one.
    Widget(ObjectId, Drawing),
    /// The form XObject loses its `/Group`.
    Ungroup(ObjectId),
}

/// Every change the view copy of `document` needs.
pub(super) fn jobs(document: &Document) -> Vec<Job> {
    let mut jobs = Vec::new();
    for (page_index, page) in pages(document) {
        let view = page_box(document, page);
        for (index, object, dictionary) in page_annotations(document, page) {
            if flags(document, dictionary) & NOT_SHOWN != 0 {
                continue;
            }
            let Some(found) = annotation(document, page_index, index, object, dictionary) else {
                continue;
            };
            if let Some(appearance) = normal(document, dictionary) {
                if let (Kind::Highlight { .. }, Some(id)) = (&found.kind, appearance) {
                    if multiplies(document, id) {
                        jobs.push(Job::Ungroup(id));
                    }
                }
                continue;
            }
            let place = Location {
                page,
                index,
                object,
            };
            if let Some(drawing) = synthesise(document, dictionary, &found, view) {
                jobs.push(Job::Annotation(place, drawing));
            }
        }
    }
    for field in fields_of(document) {
        let (Fill::Text(format), Some(text)) = (&field.fill, &field.value) else {
            continue;
        };
        for widget in field.widgets.iter().filter(|widget| widget.shown) {
            let Some(id) = widget.object else { continue };
            let bare = document
                .get_dictionary(id)
                .is_ok_and(|dictionary| normal(document, dictionary).is_none());
            if !bare {
                continue;
            }
            if let Ok(appearance) = text_field_ap(widget, format, text) {
                jobs.push(Job::Widget(id, Drawing::from(appearance, 1.0)));
            }
        }
    }
    jobs
}

fn flags(document: &Document, dictionary: &Dictionary) -> i64 {
    dictionary
        .get(b"F")
        .ok()
        .and_then(|flags| resolve(document, flags).as_i64().ok())
        .unwrap_or(0)
}

/// `Some(None)` when `/AP /N` names a state dictionary, `Some(Some(id))`
/// when it is a stream object, `None` when there is no normal appearance.
fn normal(document: &Document, dictionary: &Dictionary) -> Option<Option<ObjectId>> {
    let appearances = resolve_dictionary(document, dictionary.get(b"AP").ok()?)?;
    let normal = appearances.get(b"N").ok()?;
    match document.dereference(normal).ok()? {
        (id, Object::Stream(_)) => Some(id),
        (_, Object::Dictionary(_)) => Some(None),
        _ => None,
    }
}

/// Whether the form XObject `id` has a `/Group` and sets `/BM /Multiply` in
/// a graphics state of its own resources.
fn multiplies(document: &Document, id: ObjectId) -> bool {
    let Ok(stream) = document.get_object(id).and_then(Object::as_stream) else {
        return false;
    };
    if !stream.dict.has(b"Group") {
        return false;
    }
    let states = stream
        .dict
        .get(b"Resources")
        .ok()
        .and_then(|resources| resolve_dictionary(document, resources))
        .and_then(|resources| resources.get(b"ExtGState").ok())
        .and_then(|states| resolve_dictionary(document, states));
    states.is_some_and(|states| {
        states.iter().any(|(_, state)| {
            resolve_dictionary(document, state)
                .and_then(|state| name(document, state, b"BM"))
                .as_deref()
                == Some("Multiply")
        })
    })
}

fn opacity(document: &Document, dictionary: &Dictionary) -> f64 {
    dictionary
        .get(b"CA")
        .ok()
        .and_then(|opacity| number_of(document, opacity))
        .filter(|opacity| opacity.is_finite())
        .map_or(1.0, |opacity| opacity.clamp(0.0, 1.0))
}

fn synthesise(
    document: &Document,
    dictionary: &Dictionary,
    found: &Annotation,
    page: super::coords::PageBox,
) -> Option<Drawing> {
    let opacity = opacity(document, dictionary);
    let rect = found.rect;
    let with_opacity = |mut content: String| {
        if opacity < 1.0 {
            content.insert_str(0, &format!("/{OPACITY_RESOURCE} gs "));
        }
        Drawing {
            bbox: rect,
            content: content.into_bytes(),
            font: false,
            multiply: false,
            opacity,
        }
    };
    match &found.kind {
        Kind::Highlight { quads } => {
            let quads = quads_or_rect(quads, rect);
            Some(Drawing::from(
                highlight_ap(rect, &quads, found.color),
                opacity,
            ))
        }
        Kind::Ink { strokes, width } => {
            let appearance = ink_ap(rect, strokes, *width, found.color);
            Some(with_opacity(String::from_utf8(appearance.content).ok()?))
        }
        Kind::Text {
            contents, size_pt, ..
        } => free_text_ap(page, rect, contents, *size_pt, found.color)
            .ok()
            .map(|mut appearance| {
                // The text bytes are not always UTF-8, so prefix as bytes.
                if opacity < 1.0 {
                    let select = format!("/{OPACITY_RESOURCE} gs ");
                    appearance.content.splice(0..0, select.into_bytes());
                }
                Drawing::from(appearance, opacity)
            }),
        Kind::Other { subtype } => match subtype.as_str() {
            "Underline" | "StrikeOut" => {
                let quads = quad_points(document, dictionary);
                Some(with_opacity(lines(
                    subtype == "StrikeOut",
                    &quads_or_rect(&quads, rect),
                    found.color,
                )))
            }
            "Square" | "Circle" => {
                shape(document, dictionary, subtype == "Circle", rect, found.color)
                    .map(with_opacity)
            }
            "Text" => {
                let color = dictionary
                    .get(b"C")
                    .ok()
                    .and_then(|color| color_of(&numbers(document, color)))
                    .unwrap_or(Rgb::YELLOW);
                Some(with_opacity(note(rect, color)))
            }
            _ => None,
        },
    }
}

fn quad_points(document: &Document, dictionary: &Dictionary) -> Vec<Quad> {
    dictionary
        .get(b"QuadPoints")
        .map(|quads| numbers(document, quads))
        .unwrap_or_default()
        .chunks_exact(8)
        .map(|corners| {
            let point = |index: usize| Point {
                x: corners[index * 2],
                y: corners[index * 2 + 1],
            };
            Quad {
                points: outline_order([point(0), point(1), point(2), point(3)]),
            }
        })
        .collect()
}

/// `quads`, or the annotation's own rectangle as one when it has none.
fn quads_or_rect(quads: &[Quad], rect: Rect) -> Vec<Quad> {
    if !quads.is_empty() {
        return quads.to_vec();
    }
    let corner = |x: f64, y: f64| Point { x, y };
    vec![Quad {
        points: [
            corner(rect.x0, rect.y1),
            corner(rect.x1, rect.y1),
            corner(rect.x0, rect.y0),
            corner(rect.x1, rect.y0),
        ],
    }]
}

/// An underline along each quad's bottom edge, or a strike-out through its
/// middle, one point wide.
fn lines(strike: bool, quads: &[Quad], color: Rgb) -> String {
    let mut content = format!("q {} RG 1 w", components(color));
    for quad in quads {
        let [upper_left, upper_right, lower_left, lower_right] = quad.points;
        let (from, to) = if strike {
            (
                middle(upper_left, lower_left),
                middle(upper_right, lower_right),
            )
        } else {
            (lower_left, lower_right)
        };
        content.push_str(&format!(
            " {} {} m {} {} l S",
            number(from.x),
            number(from.y),
            number(to.x),
            number(to.y)
        ));
    }
    content.push_str(" Q");
    content
}

fn middle(a: Point, b: Point) -> Point {
    Point {
        x: (a.x + b.x) / 2.0,
        y: (a.y + b.y) / 2.0,
    }
}

/// A square or circle: `/C` stroke, `/IC` fill, `/BS` width and dash.
fn shape(
    document: &Document,
    dictionary: &Dictionary,
    circle: bool,
    rect: Rect,
    stroke: Rgb,
) -> Option<String> {
    let width = ink_width(document, dictionary);
    let fill = dictionary
        .get(b"IC")
        .ok()
        .and_then(|color| color_of(&numbers(document, color)));
    let stroked = width > 0.0;
    if !stroked && fill.is_none() {
        return None;
    }
    let mut content = String::from("q");
    if let Some(fill) = fill {
        content.push_str(&format!(" {} rg", components(fill)));
    }
    if stroked {
        content.push_str(&format!(" {} RG {} w", components(stroke), number(width)));
        let style = dictionary
            .get(b"BS")
            .ok()
            .and_then(|style| resolve_dictionary(document, style));
        let dashed = style
            .and_then(|style| name(document, style, b"S"))
            .as_deref()
            == Some("D");
        if dashed {
            let dash = style
                .and_then(|style| style.get(b"D").ok())
                .map(|dash| numbers(document, dash))
                .filter(|dash| !dash.is_empty() && dash.iter().all(|value| *value >= 0.0))
                .unwrap_or_else(|| vec![3.0]);
            let dash: Vec<String> = dash.into_iter().map(number).collect();
            content.push_str(&format!(" [{}] 0 d", dash.join(" ")));
        }
    }
    let inset = if stroked { width / 2.0 } else { 0.0 };
    let (x0, y0, x1, y1) = (
        rect.x0 + inset,
        rect.y0 + inset,
        rect.x1 - inset,
        rect.y1 - inset,
    );
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    if circle {
        let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
        let (rx, ry) = ((x1 - x0) / 2.0, (y1 - y0) / 2.0);
        let (kx, ky) = (rx * KAPPA, ry * KAPPA);
        let n = number;
        content.push_str(&format!(
            " {} {} m {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c {} {} {} {} {} {} c h",
            n(x1), n(cy),
            n(x1), n(cy + ky), n(cx + kx), n(y1), n(cx), n(y1),
            n(cx - kx), n(y1), n(x0), n(cy + ky), n(x0), n(cy),
            n(x0), n(cy - ky), n(cx - kx), n(y0), n(cx), n(y0),
            n(cx + kx), n(y0), n(x1), n(cy - ky), n(x1), n(cy),
        ));
    } else {
        content.push_str(&format!(
            " {} {} {} {} re",
            number(x0),
            number(y0),
            number(x1 - x0),
            number(y1 - y0)
        ));
    }
    content.push_str(match (fill.is_some(), stroked) {
        (true, true) => " B Q",
        (true, false) => " f Q",
        _ => " S Q",
    });
    Some(content)
}

/// The note glyph: a sheet in `color` with three text lines, in `rect`.
fn note(rect: Rect, color: Rgb) -> String {
    let (w, h) = (rect.width(), rect.height());
    let at = |fx: f64, fy: f64| (number(rect.x0 + w * fx), number(rect.y0 + h * fy));
    let (x, y) = at(0.1, 0.1);
    let mut content = format!(
        "q {} rg 0 G 1 w {x} {y} {} {} re B",
        components(color),
        number(w * 0.8),
        number(h * 0.8)
    );
    for fy in [0.7, 0.5, 0.3] {
        let (from_x, line_y) = at(0.25, fy);
        let (to_x, _) = at(0.75, fy);
        content.push_str(&format!(" {from_x} {line_y} m {to_x} {line_y} l S"));
    }
    content.push_str(" Q");
    content
}
