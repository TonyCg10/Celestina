//! Where a pointer over a menu's loose pieces is for the body that laid them
//! out, and which gaps between them take nothing.

use celestina_ui::{Key, Tile, Tree};
use celestina_wayland::InputEvent;

use super::Piece;
use crate::sheet::tile::LEVEL_MUTE_REACH;

/// The reach of bare text past its rect: it makes a low header easy to hit.
pub(in crate::sheet) const BARE_REACH: f32 = 2.0;
/// This near a piece the pointer is between pieces, not outside the menu.
const NEAR: f32 = 9.0;
/// How far inside a node's edges a point on its piece is kept.
const EDGE: f32 = 0.5;

/// What the pointer is on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Aim {
    /// A piece: the point in the body's coordinates.
    At(f32, f32),
    /// Between two pieces: on nothing, but on the menu.
    Between,
    /// Off every piece.
    Outside,
}

fn within(p: &Piece, (x, y): (f32, f32), margin: f32) -> bool {
    let r = p.seen;
    x >= r.x - margin && x <= r.x + r.w + margin && y >= r.y - margin && y <= r.y + r.h + margin
}

/// Aims `ev`'s pointer, at `at` on the surface, over `pieces`. `held` is the
/// slider or the mute of the level a press took: every move is its own until
/// the release. `pressed` says that the body holds a press: one that began off
/// the levels does not turn into theirs on the way.
pub(crate) fn aim(
    pieces: &[Piece],
    tree: &Tree,
    at: (f32, f32),
    held: &mut Option<Key>,
    pressed: bool,
    ev: &InputEvent,
) -> Aim {
    if let Some(key) = *held {
        if matches!(ev, InputEvent::PointerRelease { .. }) {
            *held = None;
        }
        for p in pieces {
            match p.tile {
                Some(Tile::Level { slider, .. }) if slider == key => {
                    return along_slider(p, tree, slider, at.1);
                }
                Some(Tile::Level { mute, .. }) if mute == key => {
                    let on = within(p, at, 0.0) && on_glyph(p, at.1);
                    return on_mute(tree, mute).filter(|_| on).unwrap_or(Aim::Between);
                }
                _ => {}
            }
        }
    }
    let bare = |p: &&Piece| p.tile == Some(Tile::Bare);
    let hit = pieces
        .iter()
        .find(|p| !bare(p) && within(p, at, 0.0))
        .or_else(|| pieces.iter().find(|p| bare(p) && within(p, at, BARE_REACH)));
    let Some(p) = hit else {
        let near = pieces.iter().any(|p| !bare(&p) && within(p, at, NEAR));
        return if near { Aim::Between } else { Aim::Outside };
    };
    if let Some(Tile::Level { slider, mute, .. }) = p.tile {
        if pressed {
            return Aim::Between;
        }
        let glyph = on_mute(tree, mute).filter(|_| on_glyph(p, at.1));
        if matches!(ev, InputEvent::PointerPress { .. }) {
            *held = Some(if glyph.is_some() { mute } else { slider });
        }
        return glyph.unwrap_or_else(|| along_slider(p, tree, slider, at.1));
    }
    in_body(p, at)
}

/// Whether the height `y` of a standing level is on its glyph.
fn on_glyph(p: &Piece, y: f32) -> bool {
    p.rect.y + p.rect.h - y < LEVEL_MUTE_REACH * p.scale
}

/// The middle of the mute toggle keyed `mute`, if the level has one.
fn on_mute(tree: &Tree, mute: Key) -> Option<Aim> {
    let r = tree.rect(tree.node_by_key(mute)?);
    Some(Aim::At(r.x + r.w / 2.0, r.y + r.h / 2.0))
}

/// The point of the body painted at `(x, y)` of the piece `p`, kept inside
/// the node: a bubble's open name and a header's reach are the node too.
fn in_body(p: &Piece, (x, y): (f32, f32)) -> Aim {
    let (r, home) = (p.rect, p.home);
    let bx = home.x + home.w - (r.x + r.w - x) / p.scale;
    let by = home.y + home.h / 2.0 + (y - r.y - r.h / 2.0) / p.scale;
    let inside = |v: f32, from: f32, size: f32| v.min(from + size - EDGE).max(from + EDGE);
    // Only what shows of a cut piece answers.
    let k = if r.h > 0.0 { home.h / r.h } else { 1.0 };
    let (top, shown) = (home.y + (p.seen.y - r.y) * k, p.seen.h * k);
    Aim::At(inside(bx, home.x, home.w) - p.shift, inside(by, top, shown))
}

/// The point of the lying slider keyed `slider` for the height `y` of its
/// standing level, bottom to top.
fn along_slider(p: &Piece, tree: &Tree, slider: Key, y: f32) -> Aim {
    let r = tree.node_by_key(slider).map_or(p.home, |id| tree.rect(id));
    let t = ((p.rect.y + p.rect.h - y) / p.rect.h).clamp(0.0, 1.0);
    let along = (t * r.w).min(r.w - EDGE).max(EDGE);
    Aim::At(r.x + along, r.y + r.h / 2.0)
}
