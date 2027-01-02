//! Painting a menu's loose pieces: the white on their glass, their content,
//! the fill of a level and the ink of bare text.

use std::time::Instant;

use celestina_paint::{Color, Painter, Rect, Role};
use celestina_ui::{focus_ring, Key, NodeId, Tile, Tree, FOCUS_WIDTH};

use super::Piece;
use crate::{
    sheet::{ink::MenuInk, tile, SheetBody},
    shelf::body::{self, Face},
};

/// The white on a piece's glass, and what the pointer adds to it.
const FILL: f32 = 0.04;
const HOVER_FILL: f32 = 0.05;
/// The progress a piece's content starts to show at: its glass comes first.
const CONTENT_FROM: f32 = 2.0 / 7.0;
/// The room past bare text its shadow is drawn in.
const BARE_SHADOW: f32 = 8.0;
/// The radius of the focus ring around a level's glyph.
const GLYPH_RING: f32 = 14.0;
/// The hover from which a bubble draws its name.
const NAME_FROM: f32 = 0.02;

/// The opacity of the content of a piece whose progress is `shown`.
fn content(shown: f32) -> f32 {
    ((shown - CONTENT_FROM) / (1.0 - CONTENT_FROM)).clamp(0.0, 1.0)
}

/// Paints `body` as its `pieces`, the first ones over the ones that come out
/// after them.
pub(in crate::sheet) fn paint_menu(
    painter: &mut Painter,
    body: &mut SheetBody,
    ink: &MenuInk,
    pieces: &[Piece],
    now: Instant,
) {
    for p in pieces.iter().rev() {
        if let (Some(face), Some(tree)) = (p.face, body.tree_mut()) {
            paint_window(painter, tree, p, face, ink, now);
        } else if p.tile.is_none() {
            paint_row(painter, p, &mut |painter| body.paint_row(painter, p, now));
        } else if let Some(tree) = body.tree_mut() {
            paint_tile(painter, tree, p, ink, now);
        }
    }
}

/// A minimized window: its picture, or a box of glass while it has none, and
/// its title straight on the background.
fn paint_window(
    painter: &mut Painter,
    tree: &mut Tree,
    p: &Piece,
    face: Face,
    ink: &MenuInk,
    now: Instant,
) {
    let Some(id) = p.id else {
        return;
    };
    let on_face = Piece {
        rect: face.rect,
        seen: face.rect,
        radius: face.radius,
        ..*p
    };
    if !face.opaque {
        fill(painter, &on_face);
    }
    if let Some(part) = tree.child_keyed(id, body::face_key()) {
        paint_content(painter, tree, p, part, now);
    }
    if let Some(part) = tree.child_keyed(id, body::caption_key()) {
        let at = tree.rect(part);
        let resting = Rect {
            x: at.x + p.dx,
            y: at.y + p.dy,
            ..at
        };
        if let Some(over) = ink.over(resting) {
            on_background(painter, over, |painter| {
                place(painter, p);
                tree.paint_piece(painter, now, part, false);
            });
        }
    }
    ring(painter, &on_face);
}

/// Runs `draw` with the ink of what lies straight on the background.
fn on_background(painter: &mut Painter, over: Option<Color>, draw: impl FnOnce(&mut Painter)) {
    painter.recolor(over);
    painter.set_bare(true);
    painter.push_state();
    // Dark ink over a light background casts no shadow.
    painter.set_ink(over.is_none());
    draw(painter);
    painter.pop_state();
    painter.recolor(None);
    painter.set_bare(false);
}

/// An unmarked row: what `draw` paints, in the body's coordinates, seen
/// through the row's glass.
pub(crate) fn paint_row(painter: &mut Painter, p: &Piece, draw: &mut dyn FnMut(&mut Painter)) {
    fill(painter, p);
    painter.push_clip(p.seen, p.seen_radius());
    painter.push_state();
    painter.translate(
        p.rect.x + (p.shift - p.home.x) * p.scale,
        p.rect.y - p.home.y * p.scale,
    );
    painter.scale(p.scale, p.scale);
    painter.opacity(content(p.shown));
    draw(painter);
    painter.pop_state();
    painter.pop_clip();
    ring(painter, p);
}

/// The focus ring on the glass that shows, at its corner, over its clip.
fn ring(painter: &mut Painter, p: &Piece) {
    let ink = painter.color(Role::FocusRing);
    stroke_ring(painter, p, p.seen_radius(), ink);
    // The ring's white is lost on a level's fill: there it takes the colour
    // of the face that reads over it.
    if let Some(Tile::Level {
        percent,
        muted: false,
        ..
    }) = p.tile
    {
        let ink = painter.color(tile::OVER_FILL);
        painter.push_clip(filled(p, percent), 0.0);
        stroke_ring(painter, p, p.seen_radius(), ink);
        painter.pop_clip();
    }
}

fn stroke_ring(painter: &mut Painter, p: &Piece, radius: f32, ink: Color) {
    if !p.ringed {
        return;
    }
    let (rect, radius) = focus_ring(p.seen, radius);
    let ink = ink.with_alpha(ink.3 * content(p.shown));
    painter.stroke_rounded(rect, radius, FOCUS_WIDTH, ink);
}

/// The part of a level's piece filled at `percent`.
fn filled(p: &Piece, percent: u8) -> Rect {
    let h = p.rect.h * f32::from(percent.min(100)) / 100.0;
    Rect {
        y: p.rect.y + p.rect.h - h,
        h,
        ..p.rect
    }
}

/// Paints one marked tile of `tree`. Bare text takes its colour from `ink`
/// and is not drawn until that is known.
pub(crate) fn paint_tile(
    painter: &mut Painter,
    tree: &mut Tree,
    p: &Piece,
    ink: &MenuInk,
    now: Instant,
) {
    let (Some(id), Some(tile)) = (p.id, p.tile) else {
        return;
    };
    if tile == Tile::Bare {
        paint_bare(painter, tree, p, id, ink, now);
        return;
    }
    fill(painter, p);
    painter.push_clip(p.seen, p.seen_radius());
    if let Tile::Level {
        percent,
        mute,
        muted,
        ..
    } = tile
    {
        paint_level(painter, tree, p, id, (percent, muted), now);
        glyph_ring(painter, tree, p, mute, (percent, muted));
    } else {
        paint_content(painter, tree, p, id, now);
    }
    painter.pop_clip();
    ring(painter, p);
}

/// The focus ring of a level's mute, around the glyph that stands for it.
fn glyph_ring(
    painter: &mut Painter,
    tree: &Tree,
    p: &Piece,
    mute: Key,
    (percent, muted): (u8, bool),
) {
    let lit = tree.highlight();
    if !lit.ring_shown || lit.focused.map(|n| tree.key_of(n)) != Some(mute) {
        return;
    }
    let middle = p.rect.y + p.rect.h - tile::LEVEL_GLYPH_AT * p.scale;
    let half = GLYPH_RING * p.scale;
    let over = !muted && filled(p, percent).y < middle;
    let ink = painter.color(if over {
        tile::OVER_FILL
    } else {
        Role::FocusRing
    });
    let around = Rect {
        x: p.rect.x + p.rect.w / 2.0 - half,
        y: middle - half,
        w: 2.0 * half,
        h: 2.0 * half,
    };
    let ink = ink.with_alpha(ink.3 * content(p.shown));
    painter.stroke_rounded(around, half, FOCUS_WIDTH, ink);
}

/// The piece's white over the compositor's glass; with no blur behind it, the
/// opaque fallback of every glass.
fn fill(painter: &mut Painter, p: &Piece) {
    if let Some(solid) = painter.glass_fallback() {
        let solid = solid.with_alpha(solid.3 * p.shown);
        painter.fill_rounded(p.seen, p.seen_radius(), solid);
    }
    let white = painter.color(Role::TextHi);
    let alpha = (FILL + HOVER_FILL * p.hover) * p.shown;
    painter.fill_rounded(p.seen, p.seen_radius(), white.with_alpha(alpha));
}

fn paint_bare(
    painter: &mut Painter,
    tree: &mut Tree,
    p: &Piece,
    id: NodeId,
    ink: &MenuInk,
    now: Instant,
) {
    let resting = Rect {
        x: p.home.x + p.dx,
        y: p.home.y + p.dy,
        ..p.home
    };
    let Some(over) = ink.over(resting) else {
        return;
    };
    on_background(painter, over, |painter| {
        if p.is_cut() {
            painter.push_clip(bare_window(p), 0.0);
        }
        place(painter, p);
        tree.paint_piece(painter, now, id, false);
        if p.is_cut() {
            painter.pop_clip();
        }
    });
    let ink = over.unwrap_or_else(|| painter.color(Role::FocusRing));
    stroke_ring(painter, p, p.seen.h / 2.0, ink);
}

/// The clip of cut bare text: its cut edges, and room for its shadow past
/// the others.
fn bare_window(p: &Piece) -> Rect {
    let top = if p.seen.y > p.rect.y {
        p.seen.y
    } else {
        p.rect.y - BARE_SHADOW
    };
    let (end, full) = (p.seen.y + p.seen.h, p.rect.y + p.rect.h);
    let bottom = if end < full { end } else { full + BARE_SHADOW };
    Rect {
        x: p.seen.x - BARE_SHADOW,
        y: top,
        w: p.seen.w + 2.0 * BARE_SHADOW,
        h: bottom - top,
    }
}

/// Moves the tree under the piece: a piece widened by a name keeps the node's
/// right end and middle on its own.
fn place(painter: &mut Painter, p: &Piece) {
    painter.translate(
        p.rect.x + p.rect.w - p.scale * (p.home.x + p.home.w),
        p.rect.y + p.rect.h / 2.0 - p.scale * (p.home.y + p.home.h / 2.0),
    );
    painter.scale(p.scale, p.scale);
    painter.opacity(content(p.shown));
}

fn paint_content(painter: &mut Painter, tree: &mut Tree, p: &Piece, id: NodeId, now: Instant) {
    let named = p.tile == Some(Tile::Bubble) && p.hover > NAME_FROM;
    painter.push_state();
    place(painter, p);
    tree.paint_piece(painter, now, id, named);
    painter.pop_state();
}

/// A standing level: its light face, then the fill up to `percent` with the
/// face that reads over it.
fn paint_level(
    painter: &mut Painter,
    tree: &mut Tree,
    p: &Piece,
    id: NodeId,
    (percent, muted): (u8, bool),
    now: Instant,
) {
    let light = tree.child_keyed(id, Key::named(tile::LIGHT_FACE));
    let (ink, over) = if muted {
        (Role::SliderFillMuted, light)
    } else {
        let dark = tree.child_keyed(id, Key::named(tile::DARK_FACE));
        (Role::Accent, dark)
    };
    if let Some(face) = light {
        paint_content(painter, tree, p, face, now);
    }
    let full = filled(p, percent);
    let ink = painter.color(ink);
    painter.fill_rounded(full, 0.0, ink.with_alpha(ink.3 * p.shown));
    painter.push_clip(full, 0.0);
    if let Some(face) = over {
        paint_content(painter, tree, p, face, now);
    }
    painter.pop_clip();
}
