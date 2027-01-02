//! The loose glass pieces of a capsule menu: where each lies during the
//! entrance, at rest and during the close, and the glass shapes they report.

mod aim;
mod paint;

use std::time::Instant;

use celestina_paint::Rect;
use celestina_ui::{NodeId, PieceOut, Tile, Tree};

pub(crate) use aim::{aim, Aim};
pub(super) use paint::paint_menu;
pub(crate) use paint::{paint_row, paint_tile};

use super::{
    body::{card_rows, BodyRow},
    motion::{lerp, SheetMotion},
    SheetBody,
};
use crate::{shelf::body::Face, tray::card::CardSlot};

/// The least way a piece is out of the pill: at 0 it would have no size.
const MIN_LEAD: f32 = 0.05;
/// A piece that shows less than this is not there.
const MIN_SHOWN: f32 = 0.01;
/// A piece's size when its turn starts, as a share of the first one's.
const TURN_SCALE: f32 = 0.6;
/// How much a tile grows under the pointer and shrinks under a press.
const HOVER_GROWTH: f32 = 0.03;
const PRESS_SHRINK: f32 = 0.05;
/// The room after a bubble's name, inside its glass.
const NAME_ROOM: f32 = 6.0;
/// How near a bubble's open name comes to bare text before the text gives
/// way, and how much of its opacity it loses then.
const NAME_REACH: f32 = 14.0;
const BARE_YIELD: f32 = 0.28;
/// The least of a piece a scrolled body still shows at its edge.
const MIN_CUT: f32 = 6.0;
/// How far past an edge a node may lie and still be whole: layout rounding.
const CUT_SLACK: f32 = 0.5;

/// Among marked tiles, an unmarked row taller than this stands off its
/// neighbours by the gap; the largest corner of its tile.
const GAPPED_ROW_H: f32 = 30.0;
const TILE_GAP: f32 = 2.0;
const TILE_ROW_RADIUS: f32 = 18.0;
/// In a menu with no marked tile, an unmarked row's glass: the space it leaves over and under the row, and
/// the least height it keeps around the row's content.
const ROW_GAP: f32 = 3.0;
const ROW_INK_ROOM: f32 = 10.0;
const ROW_RADIUS: f32 = 20.0;
/// An unmarked row this tall whose content fills it but for the slack is a
/// card, drawn as it is.
const CARD_MIN_H: f32 = 60.0;
const CARD_SLACK: f32 = 8.0;
const CARD_RADIUS: f32 = 14.0;
/// How far left of its place a card under the middle of the screen lies.
const CARD_PULL: f32 = 14.0;
/// How far inside a minimized window's picture its shape lies.
const UNDER_PICTURE: f32 = 1.0;
/// The shares of the surface's width past which a menu lines its cards up
/// with its left or its right end.
const LEFT_SIDE: f32 = 0.4;
const RIGHT_SIDE: f32 = 0.6;

/// One row or marked tile of a menu, drawn as a glass piece of its own.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Piece {
    /// Where it is painted now, in the surface's coordinates.
    pub rect: Rect,
    pub radius: f32,
    /// From `home` to the surface, once the entrance is over.
    pub dx: f32,
    pub dy: f32,
    /// How far an unmarked row's content is moved inside `home`.
    pub shift: f32,
    pub shown: f32,
    pub id: Option<NodeId>,
    /// `None` for a row of a menu with no marked tile.
    pub tile: Option<Tile>,
    /// Where the body laid it out, in the body's coordinates.
    pub home: Rect,
    pub scale: f32,
    pub hover: f32,
    /// Whether the focus ring is drawn on this glass.
    pub ringed: bool,
    /// The part of `rect` a scrolled body shows: all of it unless an edge
    /// cuts the piece. Its glass, its clip and the pointer follow this.
    pub seen: Rect,
    /// The node's own rect, which says whether an edge cuts it.
    node: Rect,
    /// What the node's clipping ancestors show, top and bottom.
    view: Option<(f32, f32)>,
    /// A minimized window's picture, where it is painted now: the one part of
    /// the piece the compositor hears of.
    pub face: Option<Face>,
}

impl Piece {
    /// The corner radius of the part that shows.
    pub fn seen_radius(&self) -> f32 {
        self.radius.min(self.seen.h / 2.0)
    }

    /// Whether a clipping body holds its node.
    pub fn in_body(&self) -> bool {
        self.view.is_some()
    }

    /// Whether a scrolled body's edge cuts it.
    pub fn is_cut(&self) -> bool {
        self.seen != self.rect
    }
}

/// The one rule of a scrolled body, for every piece of every menu: one that
/// crosses the edge of what shows (`view`, top and bottom, in the body's
/// coordinates) is cut there, and one that shows less than [`MIN_CUT`] is
/// gone (`false`). It is judged where the piece rests, so it holds while the
/// piece is still on its way there.
fn cut(p: &mut Piece, (top, bottom): (f32, f32)) -> bool {
    p.seen = p.rect;
    if p.node.y >= top - CUT_SLACK && p.node.y + p.node.h <= bottom + CUT_SLACK {
        return true;
    }
    let from = p.home.y.max(top);
    let to = (p.home.y + p.home.h).min(bottom);
    if to - from < MIN_CUT {
        return false;
    }
    let k = p.rect.h / p.home.h;
    p.seen.y = p.rect.y + (from - p.home.y) * k;
    p.seen.h = (to - from) * k;
    true
}

/// Cuts `pieces` to what their clipping ancestors and `window` show.
pub(crate) fn cut_to_view(pieces: &mut Vec<Piece>, (top, bottom): (f32, f32)) {
    pieces.retain_mut(|p| {
        let (a, b) = p.view.unwrap_or((f32::NEG_INFINITY, f32::INFINITY));
        cut(p, (a.max(top), b.min(bottom)))
    });
}

/// Where a menu's window rests and what its pieces come out of.
#[derive(Clone, Copy, Debug)]
pub(super) struct Place {
    pub window: Rect,
    pub scroll: f32,
    pub pill: Rect,
    /// The surface's width.
    pub surface_w: f32,
}

/// The way out of `from`. Every piece is placed by the first one's progress,
/// `lead`, and is no larger than it is near, so none runs into another.
#[derive(Clone, Copy)]
struct Flight {
    from: (f32, f32),
    lead: f32,
}

impl Flight {
    fn new(from: (f32, f32), first: f32) -> Flight {
        Flight {
            from,
            lead: first.clamp(0.0, 1.0).max(MIN_LEAD),
        }
    }

    /// The scale of a piece whose own progress is `shown`.
    fn scale(&self, shown: f32) -> f32 {
        self.lead * lerp(TURN_SCALE, 1.0, (shown / self.lead).min(1.0))
    }

    /// The rect `size` big around where a piece resting on `centre` is now.
    fn rect(&self, centre: (f32, f32), (w, h): (f32, f32)) -> Rect {
        Rect {
            x: lerp(self.from.0, centre.0, self.lead) - w / 2.0,
            y: lerp(self.from.1, centre.1, self.lead) - h / 2.0,
            w,
            h,
        }
    }
}

fn centre(r: Rect) -> (f32, f32) {
    (r.x + r.w / 2.0, r.y + r.h / 2.0)
}

/// Whether two rects share a height.
fn beside(a: Rect, b: Rect) -> bool {
    a.y < b.y + b.h && b.y < a.y + a.h
}

/// How much wider than its bubble `p` is now, its name showing.
fn name_width(p: &PieceOut) -> f32 {
    if p.tile == Some(Tile::Bubble) {
        p.hover * (p.name_w + NAME_ROOM)
    } else {
        0.0
    }
}

/// The marked tiles among `rows`, laid out at `offset` from the surface's
/// origin and coming out of `from`: `shown(i)` is the progress of row `i`.
pub(crate) fn tiles(
    rows: &[PieceOut],
    offset: (f32, f32),
    from: (f32, f32),
    shown: &dyn Fn(usize) -> f32,
) -> Vec<Piece> {
    let flight = Flight::new(from, shown(0));
    rows.iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let tile = p.tile?;
            let s = shown(i).clamp(0.0, 1.0);
            let piece = if tile == Tile::Bare {
                bare(p, rows, offset, flight, s)
            } else {
                glass(p, tile, rows, offset, flight, s)
            };
            (piece.shown > MIN_SHOWN).then_some(piece)
        })
        .collect()
}

/// Text on the background: it keeps the first piece's scale and gives way to
/// a bubble's name that reaches it.
fn bare(p: &PieceOut, rows: &[PieceOut], offset: (f32, f32), flight: Flight, shown: f32) -> Piece {
    let r = p.rect;
    let covered = rows
        .iter()
        .filter(|q| q.tile == Some(Tile::Bubble) && beside(q.rect, r))
        .filter(|q| q.rect.x > r.x && q.rect.x - q.name_w - NAME_REACH < r.x + r.w)
        .map(|q| q.hover)
        .fold(0.0, f32::max);
    let (cx, cy) = centre(r);
    let size = (r.w * flight.lead, r.h * flight.lead);
    Piece {
        rect: flight.rect((cx + offset.0, cy + offset.1), size),
        radius: 0.0,
        dx: offset.0,
        dy: offset.1,
        shift: 0.0,
        shown: shown * (1.0 - BARE_YIELD * (2.0 * covered).min(1.0)),
        id: Some(p.id),
        tile: p.tile,
        home: r,
        scale: flight.lead,
        ringed: p.ringed,
        hover: 0.0,
        seen: flight.rect((cx + offset.0, cy + offset.1), size),
        node: r,
        view: p.view,
        face: None,
    }
}

/// A tile, a bubble or a level: its glass with the pointer's lift, a bubble
/// opened to its left by its name.
fn glass(
    p: &PieceOut,
    tile: Tile,
    rows: &[PieceOut],
    offset: (f32, f32),
    flight: Flight,
    shown: f32,
) -> Piece {
    let r = p.rect;
    let name = name_width(p);
    // A bubble that shows its name pushes the ones to its left.
    let push: f32 = rows
        .iter()
        .filter(|q| q.tile.is_some() && q.rect.x >= r.x + r.w && beside(q.rect, r))
        .map(name_width)
        .sum();
    let level = matches!(tile, Tile::Level { .. });
    let grow = if level || name > 0.0 {
        1.0
    } else {
        1.0 + HOVER_GROWTH * p.hover
    };
    let press = if level {
        1.0
    } else {
        1.0 - PRESS_SHRINK * p.press
    };
    let scale = flight.scale(shown) * grow * press;
    let (w, h) = ((r.w + name) * scale, r.h * scale);
    let (cx, cy) = centre(r);
    let at = (cx - name / 2.0 - push + offset.0, cy + offset.1);
    let radius = match tile {
        Tile::Plain { radius } => radius * scale,
        Tile::Bubble => h / 2.0,
        Tile::Level { .. } => w / 2.0,
        Tile::Bare => 0.0,
    };
    let rect = flight.rect(at, (w, h));
    Piece {
        rect,
        seen: rect,
        node: r,
        view: p.view,
        face: None,
        radius: radius.min(h / 2.0),
        dx: offset.0,
        dy: offset.1,
        shift: 0.0,
        shown,
        id: Some(p.id),
        tile: Some(tile),
        home: r,
        scale,
        hover: p.hover,
        ringed: p.ringed,
    }
}

/// The rect of an unmarked row among marked tiles, off its neighbours.
pub(crate) fn beside_tiles(r: Rect) -> Rect {
    let gap = if r.h > GAPPED_ROW_H { TILE_GAP } else { 0.0 };
    Rect {
        y: r.y + gap,
        h: r.h - 2.0 * gap,
        ..r
    }
}

/// Makes the unmarked rows of a menu with marked tiles plain tiles.
pub(crate) fn mark_rows(pieces: &mut [PieceOut]) {
    if pieces.iter().all(|p| p.tile.is_none()) {
        return;
    }
    for p in pieces.iter_mut().filter(|p| p.tile.is_none()) {
        p.rect = beside_tiles(p.rect);
        p.tile = Some(Tile::Plain {
            radius: (p.rect.h / 2.0).min(TILE_ROW_RADIUS),
        });
    }
}

/// Whether `tree` has text written straight on the background.
pub(crate) fn has_bare(tree: &Tree, now: Instant) -> bool {
    let pieces = tree.pieces(now);
    pieces.iter().any(|p| p.tile == Some(Tile::Bare))
}

/// The pieces of `body` at `now`: its marked tiles, or its rows when it marks
/// none. A piece a scroll's edge crosses is cut there, and nothing is
/// left once the close has ended. Under reduced motion every piece fades
/// where it lies.
pub(super) fn menu_pieces(
    body: &SheetBody,
    motion: &SheetMotion,
    place: &Place,
    now: Instant,
) -> Vec<Piece> {
    if motion.closed(now) {
        return Vec::new();
    }
    let mut marked = body.tree().map_or_else(Vec::new, |tree| tree.pieces(now));
    // A headed body mixes a header of tiles with plain rows under it.
    let headed = body.headed();
    let head: Vec<PieceOut> = if headed {
        marked
            .iter()
            .filter(|p| p.tile.is_some())
            .copied()
            .collect()
    } else {
        Vec::new()
    };
    let marks = !headed && marked.iter().any(|p| p.tile.is_some());
    if marks {
        mark_rows(&mut marked);
    }
    let rows = if marks { Vec::new() } else { body.rows(now) };
    let n = marked.len().max(head.len() + rows.len());
    let shown = |i: usize| motion.piece_at(i, n, now);
    let offset = (place.window.x, place.window.y - place.scroll);
    let mut from = centre(place.pill);
    let mut out = if marks {
        tiles(&marked, offset, from, &shown)
    } else {
        tiles(&head, offset, from, &|i| motion.head_at(i, n, now))
    };
    let (fade, mut first) = (motion.pieces_fade(now), head.len());
    out.iter_mut().for_each(|p| {
        p.shown *= if headed { motion.head_fade(now) } else { fade };
    });
    if !marks {
        // Rows that were awaited come out of the header that was there.
        if let Some(top) = out.first().filter(|_| motion.restarted()) {
            (from, first) = (centre(top.rect), 0);
        }
        let flight = Flight::new(from, shown(first));
        let side = Side::of(place);
        out.extend(rows.iter().enumerate().map(|(i, r)| {
            let card = is_card(&r.out);
            let home = row_home(r, card, side);
            let shown = shown(first + i).clamp(0.0, 1.0);
            let mut piece = row(&r.out, card, home, offset, flight, shown);
            piece.shown *= fade;
            piece
        }));
    }
    if let SheetBody::Kept(kept) = body {
        for p in &mut out {
            p.face = p.id.and_then(|id| kept.face_of(id)).map(|f| f.on(p));
        }
    }
    out.retain(|p| p.shown > MIN_SHOWN);
    cut_to_view(&mut out, window_view(place, body.size().1));
    out
}

/// What the menu's window shows of a body `content_h` tall, top and bottom:
/// only an edge with something past it cuts.
fn window_view(place: &Place, content_h: f32) -> (f32, f32) {
    let top = if place.scroll > 0.0 {
        place.scroll
    } else {
        f32::NEG_INFINITY
    };
    let past = content_h - place.scroll > place.window.h + CUT_SLACK;
    let bottom = if past {
        place.scroll + place.window.h
    } else {
        f32::INFINITY
    };
    (top, bottom)
}

/// The end of the menu its cards line up with.
#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Middle,
    Right,
}

impl Side {
    fn of(place: &Place) -> Side {
        let middle = place.window.x + place.window.w / 2.0;
        if middle > place.surface_w * RIGHT_SIDE {
            Side::Right
        } else if middle < place.surface_w * LEFT_SIDE {
            Side::Left
        } else {
            Side::Middle
        }
    }
}

/// Whether an unmarked row's content is a card of its own.
fn is_card(p: &PieceOut) -> bool {
    p.rect.h > CARD_MIN_H && p.ink.h > p.rect.h - CARD_SLACK
}

/// The glass of an unmarked row at rest, in the body's coordinates: its whole
/// span for a row, what it draws for a card.
fn row_home(row: &BodyRow, card: bool, side: Side) -> Rect {
    let (p, (left, w)) = (&row.out, row.span);
    if card {
        let x = match side {
            Side::Right => w - p.ink.w,
            Side::Left => 0.0,
            Side::Middle => (p.ink.x - CARD_PULL).clamp(0.0, (w - p.ink.w).max(0.0)),
        };
        return Rect { x, ..p.ink };
    }
    let h = (p.rect.h - 2.0 * ROW_GAP).max(p.ink.h + ROW_INK_ROOM);
    Rect {
        x: left,
        y: p.ink.y + p.ink.h / 2.0 - h / 2.0,
        w,
        h,
    }
}

/// An unmarked row, coming out as the tiles do.
fn row(
    p: &PieceOut,
    card: bool,
    home: Rect,
    offset: (f32, f32),
    flight: Flight,
    shown: f32,
) -> Piece {
    let scale = flight.scale(shown);
    let (cx, cy) = centre(home);
    let rect = flight.rect(
        (cx + offset.0, cy + offset.1),
        (home.w * scale, home.h * scale),
    );
    let radius = if card { CARD_RADIUS } else { ROW_RADIUS };
    Piece {
        rect,
        radius: (radius * scale).min(rect.h / 2.0),
        dx: offset.0,
        dy: offset.1,
        shift: if card { home.x - p.ink.x } else { 0.0 },
        shown,
        id: Some(p.id),
        tile: None,
        home,
        scale,
        hover: 0.0,
        ringed: p.ringed,
        seen: rect,
        node: p.rect,
        view: p.view,
        face: None,
    }
}

/// The rows of an app's menu open in `card`, whose box `tree` laid out, as
/// pieces at rest in that tree's coordinates.
pub(crate) fn card_pieces(card: &CardSlot, tree: &Tree, now: Instant) -> Vec<Piece> {
    let rows = card_rows(card, tree, now);
    let flight = Flight::new((0.0, 0.0), 1.0);
    let mut out: Vec<Piece> = rows
        .iter()
        .map(|r| {
            let card = is_card(&r.out);
            let home = row_home(r, card, Side::Middle);
            row(&r.out, card, home, (0.0, 0.0), flight, 1.0)
        })
        .collect();
    cut_to_view(&mut out, (f32::NEG_INFINITY, f32::INFINITY));
    out
}

impl Face {
    /// The face as `p`, its piece, is painted now.
    fn on(self, p: &Piece) -> Face {
        Face {
            rect: Rect {
                x: p.rect.x + self.rect.x * p.scale,
                y: p.rect.y + self.rect.y * p.scale,
                w: self.rect.w * p.scale,
                h: self.rect.h * p.scale,
            },
            radius: self.radius * p.scale,
            ..self
        }
    }

    /// The shape the compositor hears of. Under a picture it stays inside
    /// it, so no rim of its glass shows: it is there for the halo, which the
    /// compositor draws around the shapes.
    fn shape(&self) -> (Rect, f32) {
        let inset = if self.opaque { UNDER_PICTURE } else { 0.0 };
        let rect = Rect {
            x: self.rect.x + inset,
            y: self.rect.y + inset,
            w: (self.rect.w - 2.0 * inset).max(0.0),
            h: (self.rect.h - 2.0 * inset).max(0.0),
        };
        (rect, (self.radius - inset).max(0.0))
    }
}

/// Puts the pieces at the ends of a menu first: they give the halo its size,
/// and past the compositor's limit the shapes are dropped from the end.
pub(super) fn outermost_first(pieces: &mut [Piece]) {
    let ends = |of: &dyn Fn(Rect) -> (f32, f32)| {
        let spans = pieces.iter().map(|p| of(p.rect));
        spans.fold((f32::MAX, f32::MIN), |(a, b), (from, to)| {
            (a.min(from), b.max(to))
        })
    };
    let (across, down) = (ends(&|r| (r.x, r.x + r.w)), ends(&|r| (r.y, r.y + r.h)));
    // 0 in the middle, 1 at an end.
    let out =
        |at: f32, (from, to): (f32, f32)| (2.0 * (at - from) / (to - from).max(1.0) - 1.0).abs();
    let far = |p: &Piece| {
        let (x, y) = centre(p.rect);
        out(x, across) + out(y, down)
    };
    pieces.sort_by(|a, b| far(b).total_cmp(&far(a)));
}

/// The glass the compositor draws for `pieces`: all but the bare text, and
/// of a minimized window its picture alone.
pub(super) fn glass_shapes(pieces: &[Piece]) -> impl Iterator<Item = (Rect, f32)> + '_ {
    let glass = pieces.iter().filter(|p| p.tile != Some(Tile::Bare));
    glass.map(|p| {
        p.face
            .map_or((p.seen, p.seen_radius()), |face| face.shape())
    })
}

#[cfg(test)]
mod tests;
