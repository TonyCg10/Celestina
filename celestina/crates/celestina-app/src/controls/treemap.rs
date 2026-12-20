//! The treemap (unit USAGE of the Hematita plan; design §5.4): a folder drawn
//! as rectangles whose areas are its children's sizes, in the look of
//! `CelestinaTreemap.qml`. The product lays the tiles out (0..1 of the map;
//! `hematita-core::usage::layout::squarify`) and owns every meaning beyond
//! navigation; this control draws them and reports clicks.
//!
//! The map is one Tab stop: only the cursor's tile (the first tile when there is none) takes the focus, so the
//! tree's own focus ring is the cursor ring, and the keys of the focused tile
//! reach the product keyed by that tile. The product walks the cursor and
//! moves the focus with `AppCx::focus`.
#![forbid(unsafe_code)]

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{border, opacity, spacing};
use celestina_ui::{fit_end, view, DrawPart, DrawShape, Ink, Key, View};

use super::field::part;
use crate::{Rect, ViewCx};

#[cfg(test)]
mod tests;

/// What colour a tile or a bar takes: the usage palette's rank colours and a
/// neutral one for what has no rank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Blue,
    Violet,
    Cyan,
    Green,
    Amber,
    Coral,
    Neutral,
}

impl Tone {
    /// The rank colours in the usage palette's order.
    pub const PALETTE: [Tone; 6] = [
        Tone::Blue,
        Tone::Violet,
        Tone::Cyan,
        Tone::Green,
        Tone::Amber,
        Tone::Coral,
    ];

    /// The role this tone paints with.
    pub fn role(self) -> Role {
        match self {
            Tone::Blue => Role::GlyphAccentBlue,
            Tone::Violet => Role::GlyphAccentViolet,
            Tone::Cyan => Role::GlyphAccentCyan,
            Tone::Green => Role::GlyphAccentGreen,
            Tone::Amber => Role::GlyphAccentAmber,
            Tone::Coral => Role::GlyphAccentCoral,
            Tone::Neutral => Role::TextLo,
        }
    }
}

/// One rectangle of the map.
#[derive(Clone, Debug, PartialEq)]
pub struct Tile {
    /// The product's identity for it (a node id); the click reports it.
    pub key: Key,
    /// Where it lies, each side 0..1 of the map.
    pub rect: Rect,
    pub label: String,
    /// The size's text, for the product's own use (a status line, a tooltip);
    /// the control does not draw it.
    pub size: String,
    pub tone: Tone,
    /// Drawn selected, with an accent hairline.
    pub marked: bool,
    /// Drawn at the unavailable opacity.
    pub dimmed: bool,
    /// The merged rest of a folder: a plain plate that takes no pointer.
    pub remainder: bool,
}

/// How wide a char of the text is taken to be, in type sizes, when a text is
/// cut to fit: the proportional sans averages about 0.55 and tabular digits
/// 0.6, and a view has no text measure. A wide run (capitals) may still
/// overflow by a little; the owner's box clips nothing.
const CHAR_EM: f32 = 0.62;

/// `text` cut with an ellipsis to fit `room` px at type size `size`.
pub(super) fn cut(text: &str, room: f32, size: f32) -> String {
    fit_end(text, room, |shown| {
        shown.chars().count() as f32 * size * CHAR_EM
    })
}

/// The map's panel padding and the gap between tiles, px.
const GAP: f32 = spacing::SM;
/// A label shows when its tile is wider than this many type sizes and taller
/// than two (the reference's rule).
const LABEL_WIDE: f32 = 4.0;
const LABEL_TALL: f32 = 2.0;

/// The tiles of a map `size` (width, height) px outer, the tile at index
/// `cursor` being the one the keyboard is on.
///
/// The panel is a plate at the theme's plate radius and the tiles that radius minus
/// the gap, `spacing::SM` inside it (concentric corners). The tiles span the field plus one gap and
/// each gives the gap back on its right and bottom, so the outer ones meet
/// the field's edges and the inner ones stand a gap apart. A tile too small
/// for its label draws none. A tile's fill is its tone at the `usageTile`
/// opacity; the cursor's tile and the marked ones sit on the selected fill,
/// and a marked one has an accent hairline.
pub fn treemap(
    key: Key,
    tiles: &[Tile],
    cursor: Option<usize>,
    size: (f32, f32),
    cx: &ViewCx<'_>,
) -> View {
    let field = ((size.0 - 2.0 * GAP).max(0.0), (size.1 - 2.0 * GAP).max(0.0));
    // The map's one Tab stop: the cursor's tile, or the first tile that can
    // take it when the cursor is off or on the remainder.
    let stop = cursor
        .filter(|&i| tiles.get(i).is_some_and(|t| !t.remainder))
        .or_else(|| tiles.iter().position(|t| !t.remainder));
    let mut inner = view::col(part(key, "field")).size(field.0, field.1);
    for (i, tile) in tiles.iter().enumerate() {
        inner = inner.child(tile_view(
            tile,
            cursor == Some(i),
            stop == Some(i),
            field,
            cx,
        ));
    }
    view::col(key)
        .fill(Role::Card)
        .glass_plate()
        .radius(cx.theme.radius_lg)
        .padding(GAP)
        .size(size.0, size.1)
        .child(inner)
}

fn tile_view(tile: &Tile, current: bool, stop: bool, field: (f32, f32), cx: &ViewCx<'_>) -> View {
    let span = (field.0 + GAP, field.1 + GAP);
    let r = tile.rect;
    let place = |v: f32| if v.is_finite() { v.max(0.0) } else { 0.0 };
    let at = (place(r.x) * span.0, place(r.y) * span.1);
    let (w, h) = ((r.w * span.0 - GAP).max(0.0), (r.h * span.1 - GAP).max(0.0));
    let round = (cx.theme.radius_lg - GAP).max(0.0);
    let lit = if tile.remainder {
        crate::Lit::default()
    } else {
        cx.lit(tile.key)
    };
    let whole = |ink: Ink| DrawPart {
        shape: DrawShape::Plate { radius: round },
        ink,
    };
    let mut parts = vec![if tile.remainder {
        whole(Ink::of(Role::ControlFill))
    } else {
        whole(Ink::of(tile.tone.role()).alpha(opacity::USAGE_TILE))
    }];
    if tile.marked || current {
        parts.push(whole(Ink::of(Role::SurfaceSelected)));
    }
    if lit.pressed {
        parts.push(whole(Ink::of(Role::RowPressed)));
    } else if lit.hovered {
        parts.push(whole(Ink::of(Role::RowHover)));
    }
    if tile.marked {
        parts.push(DrawPart {
            shape: DrawShape::Rim {
                radius: round,
                width: border::HAIRLINE,
            },
            ink: Ink::of(Role::Accent),
        });
    }
    let mut node = view::draw(tile.key, parts)
        .size(w, h)
        .radius(round)
        .ring_outside(border::FOCUS)
        .absolute(at.0, at.1);
    if tile.dimmed {
        node = node.opacity(opacity::UNAVAILABLE_CONTENT);
    }
    if !tile.remainder {
        node = node.interactive();
        if stop {
            node = node.focusable();
        }
    }
    let type_size = cx.theme.type_scale.caption;
    if w > type_size * LABEL_WIDE && h > type_size * LABEL_TALL {
        let style = TextStyle {
            size: type_size,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextHi,
        };
        let label = cut(&tile.label, w - 2.0 * spacing::SM, type_size);
        node = node.child(
            view::text(part(tile.key, "label"), &label, style).absolute(spacing::SM, spacing::XS),
        );
    }
    node
}
