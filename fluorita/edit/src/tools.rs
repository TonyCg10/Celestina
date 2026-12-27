//! The tool capsule of the editor: its controls, the swatches, and how a drag
//! with a tool becomes a mark.

use std::time::Duration;

use celestina_app::{controls::Label, Glide, Lit, ViewCx};
use celestina_paint::{Rect, Role};
use celestina_tokens::generated::{border, radius, spacing};
use celestina_ui::{view, DrawPart, DrawShape, Ink as Wash, Key, View};
use fluorita_core::{Annotation, Area, Ink, Point, Redaction, ShapeKind};
use taffy::{AlignItems, LengthPercentage};

use crate::editor_copy as words;

/// The capsule's height, a button's side, and the gap between buttons. Token
/// candidates.
pub const CAPSULE_HEIGHT: f32 = 48.0;
const BUTTON: f32 = 36.0;
const GAP: f32 = 4.0;
/// A swatch's hit box, its disc and its disc when it is the current ink.
const SWATCH_HIT: f32 = 24.0;
const SWATCH_DISC: f32 = 14.0;
const SWATCH_CURRENT: f32 = 20.0;
/// The divider between groups.
const DIVIDER: (f32, f32) = (1.0, 16.0);
/// A highlight is its ink at this share of its alpha.
pub const HIGHLIGHT_ALPHA: f32 = 0.35;
/// The text plate: the scrim at this alpha (255 × 0.65).
const BACKDROP: Ink = Ink::new(0, 0, 0, 166);

/// The tool whose drag makes a mark (or the crop); `None` selects.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Tool {
    None,
    Crop,
    Text,
    Stroke,
    Line,
    Arrow,
    Rectangle,
    Ellipse,
    Highlight,
    Redact,
}

impl Tool {
    /// The tools the capsule offers, in its order.
    pub const ALL: [Tool; 9] = [
        Tool::Crop,
        Tool::Text,
        Tool::Stroke,
        Tool::Line,
        Tool::Arrow,
        Tool::Rectangle,
        Tool::Ellipse,
        Tool::Highlight,
        Tool::Redact,
    ];

    fn icon(self) -> &'static str {
        match self {
            Tool::None => "",
            Tool::Crop => "crop",
            Tool::Text => "type",
            Tool::Stroke => "pencil",
            Tool::Line => "minus",
            Tool::Arrow => "arrow-right",
            Tool::Rectangle => "square",
            Tool::Ellipse => "circle",
            Tool::Highlight => "paintbrush",
            Tool::Redact => "eye-off",
        }
    }

    fn label(self) -> &'static str {
        match self {
            Tool::None => "",
            Tool::Crop => words::CROP,
            Tool::Text => words::TEXT,
            Tool::Stroke => words::STROKE,
            Tool::Line => words::LINE,
            Tool::Arrow => words::ARROW,
            Tool::Rectangle => words::RECTANGLE,
            Tool::Ellipse => words::ELLIPSE,
            Tool::Highlight => words::HIGHLIGHT,
            Tool::Redact => words::REDACT,
        }
    }

    /// Whether its drag is a box (corner to corner).
    pub fn boxed(self) -> bool {
        matches!(
            self,
            Tool::Crop
                | Tool::Text
                | Tool::Rectangle
                | Tool::Ellipse
                | Tool::Highlight
                | Tool::Redact
        )
    }
}

/// One of the six inks: the theme role it shows as, and the bytes saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Swatch {
    pub role: Role,
    pub ink: Ink,
}

/// Danger, warning, success, accent, text and, new, the canvas: the sixth is
/// dark (the Qt build repeated the text colour).
pub const SWATCHES: [Swatch; 6] = [
    Swatch {
        role: Role::Danger,
        ink: Ink::new(0xff, 0x74, 0x6d, 255),
    },
    Swatch {
        role: Role::Warning,
        ink: Ink::new(0xf7, 0xb2, 0x7f, 255),
    },
    Swatch {
        role: Role::Success,
        ink: Ink::new(0x8e, 0xe0, 0xb4, 255),
    },
    Swatch {
        role: Role::Accent,
        ink: Ink::new(0x3e, 0x91, 0xff, 255),
    },
    Swatch {
        role: Role::TextHi,
        ink: Ink::new(0xf7, 0xf8, 0xfc, 255),
    },
    Swatch {
        role: Role::Canvas,
        ink: Ink::new(0x10, 0x11, 0x15, 255),
    },
];

/// A press of the capsule or of the bar and pages around it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    TurnLeft,
    TurnRight,
    FlipHorizontal,
    FlipVertical,
    Tool(Tool),
    Zoom,
    Ink(usize),
    Undo,
    Redo,
    SaveEdited,
    SaveBoth,
    Close,
    /// The text dialog.
    Place,
    CancelText,
    /// The close question.
    Discard,
    /// The saved page.
    KeepEditing,
    CloseSaved,
    /// The close question's way back.
    Stay,
}

impl Control {
    const FIXED: [Control; 17] = [
        Control::TurnLeft,
        Control::TurnRight,
        Control::FlipHorizontal,
        Control::FlipVertical,
        Control::Zoom,
        Control::Undo,
        Control::Redo,
        Control::SaveEdited,
        Control::SaveBoth,
        Control::Close,
        Control::Place,
        Control::CancelText,
        Control::Discard,
        Control::KeepEditing,
        Control::CloseSaved,
        Control::Tool(Tool::None),
        Control::Stay,
    ];

    fn index(self) -> u64 {
        match self {
            Control::Tool(tool) => 100 + tool as u64,
            Control::Ink(at) => 200 + at as u64,
            fixed => Control::FIXED
                .iter()
                .position(|candidate| *candidate == fixed)
                .map_or(0, |at| at as u64),
        }
    }

    pub fn key(self) -> Key {
        Key::indexed("fluorita-edit-control", self.index())
    }
}

/// The control a key names.
pub fn hit(key: Key) -> Option<Control> {
    Control::FIXED
        .into_iter()
        .chain(Tool::ALL.into_iter().map(Control::Tool))
        .chain((0..SWATCHES.len()).map(Control::Ink))
        .find(|control| control.key() == key)
}

/// What the capsule shows of the editor.
#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub tool: Tool,
    pub ink: usize,
    pub zoomed: bool,
    pub enabled: bool,
}

/// The capsule's width: the window's minimum is this plus its margins.
pub fn capsule_width() -> f32 {
    let buttons = 4 + Tool::ALL.len() + 1;
    let groups = 4;
    // style: allow the capsule's own geometry
    let pad = 2.0 * spacing::MD;
    let gaps = (buttons + SWATCHES.len() + groups) as f32 * GAP;
    pad + buttons as f32 * BUTTON
        + SWATCHES.len() as f32 * SWATCH_HIT
        + groups as f32 * DIVIDER.0
        + gaps
}

/// A tool's wash comes and goes over this long, as the kit's do.
const WASH_GLIDE: Duration = Duration::from_millis(100);

fn divider(at: u64) -> View {
    view::col(Key::indexed("fluorita-edit-divider", at))
        .size(DIVIDER.0, DIVIDER.1)
        .fill(Role::Divider)
}

/// A 36 px button with a glyph, lit while `on`; `turn` degrees of the glyph.
fn tool_button(
    control: Control,
    glyph: &'static str,
    turn: f32,
    label: &'static str,
    on: bool,
    enabled: bool,
    cx: &ViewCx<'_>,
) -> View {
    let key = control.key();
    let lit = if enabled { cx.lit(key) } else { Lit::default() };
    let amount = |on: bool| if on { 1.0 } else { 0.0 };
    let glide = Glide::linear(WASH_GLIDE);
    let hover = cx.glide(key, 0, amount(lit.hovered), glide);
    let press = cx.glide(key, 1, amount(lit.pressed), glide);
    let plate = |ink: Wash| DrawPart {
        shape: DrawShape::Plate {
            radius: BUTTON / 2.0,
        },
        ink,
    };
    let washes = if on {
        vec![plate(Wash::of(Role::AccentSoft))]
    } else {
        vec![
            plate(Wash::of(Role::SurfaceHover).alpha(hover * (1.0 - press))),
            plate(Wash::of(Role::ControlPressed).alpha(press)),
        ]
    };
    let mut node = view::draw(key, washes)
        .size(BUTTON, BUTTON)
        .radius(BUTTON / 2.0)
        .ring_outside(border::FOCUS)
        .opacity(if enabled { 1.0 } else { 0.4 })
        .label(Label::new(label).text(enabled))
        .child(
            view::icon(
                Key::indexed("fluorita-edit-glyph", control.index()),
                glyph,
                18.0,
            )
            .tint(if on { Role::AccentLink } else { Role::TextHi })
            .rotate(turn),
        );
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = taffy::JustifyContent::CENTER;
    if enabled {
        node.interactive().focusable()
    } else {
        node.hover_only()
    }
}

fn swatch(at: usize, current: bool, enabled: bool) -> View {
    let control = Control::Ink(at);
    let role = SWATCHES[at].role;
    let disc = if current { SWATCH_CURRENT } else { SWATCH_DISC };
    let inset = (SWATCH_HIT - disc) / 2.0;
    let rect = Rect {
        x: inset,
        y: inset,
        w: disc,
        h: disc,
    };
    let mut parts = vec![DrawPart {
        shape: DrawShape::Fill {
            rect,
            radius: disc / 2.0,
        },
        ink: Wash::of(role),
    }];
    if current {
        parts.push(DrawPart {
            shape: DrawShape::Edge {
                rect,
                radius: disc / 2.0,
                width: 2.0,
            },
            ink: Wash::of(Role::Canvas),
        });
        parts.push(DrawPart {
            shape: DrawShape::Rim {
                radius: SWATCH_HIT / 2.0,
                width: 1.5,
            },
            ink: Wash::of(Role::TextHi),
        });
    }
    let node = view::draw(control.key(), parts)
        .size(SWATCH_HIT, SWATCH_HIT)
        .radius(SWATCH_HIT / 2.0)
        .label(Label::new(words::INK).text(enabled));
    if enabled {
        node.interactive().focusable()
    } else {
        node.hover_only()
    }
}

/// The glass capsule over the bottom of the room, `window` wide.
pub fn capsule(look: Look, window: (f32, f32), cx: &ViewCx<'_>) -> View {
    let on = look.enabled;
    let button = |control, glyph, turn, label: &'static str, lit: bool| {
        tool_button(control, glyph, turn, label, lit, on, cx)
    };
    let mut row = view::row(Key::named("fluorita-edit-capsule"))
        .fill(Role::GlassTint)
        .stroke(Role::HairlineFloating)
        .stroke_width(border::HAIRLINE)
        .radius(radius::PILL)
        .height(CAPSULE_HEIGHT)
        .padding_xy(cx.theme.spacing.md, 0.0)
        .gap(GAP)
        .child(button(
            Control::TurnLeft,
            "rotate-ccw",
            0.0,
            words::TURN_LEFT,
            false,
        ))
        .child(button(
            Control::TurnRight,
            "rotate-cw",
            0.0,
            words::TURN_RIGHT,
            false,
        ))
        .child(button(
            Control::FlipHorizontal,
            "symlink",
            0.0,
            words::FLIP_HORIZONTAL,
            false,
        ))
        .child(button(
            Control::FlipVertical,
            "symlink",
            90.0,
            words::FLIP_VERTICAL,
            false,
        ))
        .child(divider(0));
    for tool in Tool::ALL {
        row = row.child(button(
            Control::Tool(tool),
            tool.icon(),
            0.0,
            tool.label(),
            look.tool == tool,
        ));
    }
    row = row.child(divider(1)).child(button(
        Control::Zoom,
        "zoom-in",
        0.0,
        if look.zoomed {
            words::ZOOM_FIT
        } else {
            words::ZOOM_IN
        },
        look.zoomed,
    ));
    row = row.child(divider(2));
    for at in 0..SWATCHES.len() {
        row = row.child(swatch(at, look.ink == at, on));
    }
    row.style.align_items = AlignItems::CENTER;
    let mut layer = view::col(Key::named("fluorita-edit-capsule-layer"))
        .size(window.0, window.1)
        .absolute(0.0, 0.0)
        .child(row);
    layer.style.align_items = AlignItems::CENTER;
    layer.style.justify_content = taffy::JustifyContent::END;
    layer.style.padding.bottom = LengthPercentage::length(cx.theme.spacing.lg);
    layer
}

/// The stroke width of a mark on a canvas `width` px wide, image px.
pub fn stroke_width(width: u32) -> f32 {
    (width as f32 / 320.0).max(2.0)
}

/// The text size on a canvas `width` px wide, image px.
pub fn text_size(width: u32) -> f32 {
    (width as f32 / 24.0).max(12.0)
}

/// `ink` at the highlight's share of its alpha.
pub fn highlight_ink(ink: Ink) -> Ink {
    let alpha = (f32::from(ink.alpha) * HIGHLIGHT_ALPHA)
        .round()
        .clamp(0.0, 255.0);
    Ink::new(ink.red, ink.green, ink.blue, alpha as u8)
}

/// The plate behind placed text.
pub const fn text_plate() -> Ink {
    BACKDROP
}

/// The box between two corners.
pub fn area_between(a: Point, b: Point) -> Area {
    Area::new(
        Point::new(a.x.min(b.x), a.y.min(b.y)),
        (a.x - b.x).abs(),
        (a.y - b.y).abs(),
    )
}

/// The mark `tool` makes of a drag from `start` to `end` (and the `trail` a
/// stroke followed), on a canvas `canvas_width` px wide; `None` for a tool
/// that makes no mark of it (crop and text ask for more) or a drag with no
/// extent.
pub fn mark_of(
    tool: Tool,
    start: Point,
    end: Point,
    trail: &[Point],
    ink: Ink,
    canvas_width: u32,
) -> Option<Annotation> {
    let width = stroke_width(canvas_width);
    let area = area_between(start, end);
    let boxed = area.width > 0.0 && area.height > 0.0;
    match tool {
        Tool::Rectangle | Tool::Ellipse => boxed.then_some(Annotation::Shape {
            kind: if tool == Tool::Ellipse {
                ShapeKind::Ellipse
            } else {
                ShapeKind::Rectangle
            },
            area,
            width,
            ink,
            fill: None,
        }),
        Tool::Highlight => boxed.then_some(Annotation::Highlight {
            area,
            ink: highlight_ink(ink),
        }),
        Tool::Redact => boxed.then_some(Annotation::Redact {
            area,
            style: Redaction::Solid,
        }),
        Tool::Line | Tool::Arrow => (start != end).then_some(Annotation::Line {
            from: start,
            to: end,
            width,
            ink,
            arrow: tool == Tool::Arrow,
        }),
        Tool::Stroke => (!trail.is_empty()).then(|| Annotation::Stroke {
            points: trail.to_vec(),
            width,
            ink,
        }),
        Tool::None | Tool::Crop | Tool::Text => None,
    }
}

/// The text mark of the words `text` in `area`.
pub fn text_mark(area: Area, text: &str, ink: Ink, canvas_width: u32) -> Annotation {
    Annotation::Text {
        area,
        text: text.to_owned(),
        size: text_size(canvas_width),
        ink,
        backdrop: Some(BACKDROP),
        quarters: 0,
    }
}
