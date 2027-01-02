//! The loose glass pieces of a menu: the rect of every marked tile and unmarked
//! row, and the hover and press lift of each tile.
#![forbid(unsafe_code)]

use std::{collections::HashMap, time::Instant};

use celestina_paint::{Painter, Rect};
use celestina_tokens::generated::motion as motion_tokens;

use crate::{
    anim::Animated,
    curve::LINEAR,
    key::Key,
    paint::translated,
    tree::{NodeId, Scope, Slot, Tree},
    view::{Tile, ViewKind},
};

/// The key of the node holding a bubble's name, hidden until the bubble is hovered.
pub const BUBBLE_WRAP: &str = "bubble-wrap";
/// The key of the name's text, a child of the [`BUBBLE_WRAP`] node.
pub const BUBBLE_NAME: &str = "bubble-name";

/// Content this thin (a separator) is no piece.
const MIN_INK_H: f32 = 3.0;
/// Overlap between two rows that still counts as stacked: layout rounding.
const STACK_SLACK: f32 = 1.0;
/// A table (a calendar's weeks) has at least this many rows of this many cells.
const TABLE_ROWS: usize = 3;
const TABLE_CELLS: usize = 5;

/// One glass piece of a menu.
#[derive(Clone, Copy, Debug)]
pub struct PieceOut {
    pub id: NodeId,
    /// Where the piece is painted, slides included.
    pub rect: Rect,
    /// The bounds of what the node paints, as laid out.
    pub ink: Rect,
    /// What the clipping ancestors of the node show of it, top and bottom;
    /// `None` with none. The piece itself is not cut here.
    pub view: Option<(f32, f32)>,
    /// `None` for an unmarked row.
    pub tile: Option<Tile>,
    /// The eased hover, 0 to 1; `press` likewise.
    pub hover: f32,
    pub press: f32,
    /// The natural width of what a bubble writes beside itself, its name
    /// first; 0 without one.
    pub name_w: f32,
    /// The keyboard's focus is here, its ring shown: whoever paints the
    /// piece draws the ring on its glass, and the tree draws none.
    pub ringed: bool,
}

/// The eased hover and press of one marked tile.
pub(crate) struct TileLift {
    key: Key,
    hover: Animated,
    press: Animated,
    /// Asked for by the current [`Tree::pieces`]; the others are dropped.
    seen: bool,
}

impl TileLift {
    fn new(key: Key) -> TileLift {
        TileLift {
            key,
            hover: Animated::new(0.0),
            press: Animated::new(0.0),
            seen: false,
        }
    }

    pub(crate) fn is_animating(&self, now: Instant) -> bool {
        self.hover.is_animating(now) || self.press.is_animating(now)
    }

    pub(crate) fn settle(&mut self) {
        self.hover.settle();
        self.press.settle();
    }
}

/// The lifts by node; behind a cell because the hosts ask for pieces through `&Tree`.
pub(crate) type TileLifts = HashMap<NodeId, TileLift>;

/// A node that becomes a piece: its layout rect and what it paints.
struct Found {
    id: NodeId,
    rect: Rect,
    ink: Rect,
}

fn smoothstep(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn shown(slot: &Slot) -> bool {
    !slot.hidden() && !slot.leaving
}

impl Tree {
    /// The pieces of a menu at `now`, in paint order: its marked tiles and,
    /// between them, its other rows. Also retargets the tiles' lifts.
    pub fn pieces(&self, now: Instant) -> Vec<PieceOut> {
        let holds_tile = self.tile_holders();
        let mut found = Vec::new();
        for &root in &self.roots {
            self.pieces_of(root, &holds_tile, &mut found);
        }
        let mut lifts = self.tile_lifts.borrow_mut();
        let focused = self.highlight.focused.filter(|_| self.highlight.ring_shown);
        let out: Vec<PieceOut> = found
            .into_iter()
            .filter_map(|f| {
                let slot = self.slot(f.id)?;
                // As painted: a sliding row carries its glass.
                let rect = translated(f.rect, self.slide_of(f.id, now));
                let mut piece = PieceOut {
                    id: f.id,
                    rect,
                    ink: f.ink,
                    view: self.shown_span(f.id, now),
                    tile: slot.tile,
                    hover: 0.0,
                    press: 0.0,
                    name_w: 0.0,
                    // A level's focus is on the slider inside it; its mute has its own ring.
                    ringed: self.rings(f.id, slot.key)
                        || matches!(slot.tile, Some(Tile::Level { mute, .. }) if focused
                            .is_some_and(|n| self.is_within(n, f.id) && self.key_of(n) != mute)),
                };
                if slot.tile.is_some() {
                    let lift = lifts.entry(f.id).or_insert_with(|| TileLift::new(slot.key));
                    // A node id is reused once its node is gone.
                    if lift.key != slot.key {
                        *lift = TileLift::new(slot.key);
                    }
                    (piece.hover, piece.press) = self.lift_tile(f.id, slot, lift, now);
                    piece.name_w = self.name_width(f.id);
                }
                Some(piece)
            })
            .collect();
        lifts.retain(|_, l| std::mem::take(&mut l.seen));
        *self.pieced.borrow_mut() = out.iter().map(|p| p.id).collect();
        out
    }

    /// The top and bottom of what every clipping ancestor of `id` shows.
    fn shown_span(&self, id: NodeId, now: Instant) -> Option<(f32, f32)> {
        let mut span: Option<(f32, f32)> = None;
        let mut at = self.slot(id)?.parent;
        while let Some(up) = at {
            let slot = self.slot(up)?;
            if slot.clip {
                let top = slot.rect.y + self.slide_of(up, now).1;
                let bottom = top + slot.rect.h;
                span = Some(span.map_or((top, bottom), |(a, b)| (a.max(top), b.min(bottom))));
            }
            at = slot.parent;
        }
        span
    }

    /// Whether a marked tile's hover or press still eases.
    pub fn tiles_moving(&self, now: Instant) -> bool {
        let lifts = self.tile_lifts.borrow();
        lifts.values().any(|l| l.is_animating(now))
    }

    /// The child of `id` keyed `key`, unless it is leaving.
    pub fn child_keyed(&self, id: NodeId, key: Key) -> Option<NodeId> {
        let children = &self.slot(id)?.children;
        children
            .iter()
            .copied()
            .find(|&c| self.slot(c).is_some_and(|s| s.key == key && !s.leaving))
    }

    /// Paints one piece's subtree; a bubble's name only when `named`.
    pub fn paint_piece(&mut self, painter: &mut Painter, now: Instant, id: NodeId, named: bool) {
        let wrap = [Key::named(BUBBLE_WRAP)];
        let hidden: &[Key] = if named { &[] } else { &wrap };
        self.paint_scoped(painter, now, Scope::Only(id), hidden);
    }

    /// Retargets the lift of the tile `id` to the highlight and reads it.
    fn lift_tile(&self, id: NodeId, slot: &Slot, lift: &mut TileLift, now: Instant) -> (f32, f32) {
        // A level answers the pointer through its slider.
        let answers = slot.interactive || matches!(slot.tile, Some(Tile::Level { .. }));
        let under = |lit: Option<NodeId>| {
            if answers && lit.is_some_and(|n| self.is_within(n, id)) {
                1.0
            } else {
                0.0
            }
        };
        // A bubble shows its name to the keyboard as to the pointer.
        let named = slot.tile == Some(Tile::Bubble) && self.rings(id, slot.key);
        let (ease, reduced) = (
            self.ladder().ms(motion_tokens::TILE_LIFT_MS),
            self.spatial(),
        );
        let h = self.highlight;
        lift.hover.animate_to(
            if named { 1.0 } else { under(h.hovered) },
            ease,
            LINEAR,
            now,
            reduced,
        );
        lift.press
            .animate_to(under(h.pressed), ease, LINEAR, now, reduced);
        lift.seen = true;
        (
            smoothstep(lift.hover.value(now)),
            smoothstep(lift.press.value(now)),
        )
    }

    fn name_width(&self, id: NodeId) -> f32 {
        let Some(name) = self
            .child_keyed(id, Key::named(BUBBLE_WRAP))
            .and_then(|wrap| self.child_keyed(wrap, Key::named(BUBBLE_NAME)))
            .and_then(|name| self.slot(name))
        else {
            return 0.0;
        };
        // What follows the name (its key letter) reaches past its end.
        let wrap = name.parent.and_then(|wrap| self.slot(wrap));
        let end = wrap
            .into_iter()
            .flat_map(|wrap| self.shown_kids(wrap))
            .map(|kid| self.rect(kid).x + self.rect(kid).w)
            .fold(name.rect.x + name.rect.w, f32::max);
        name.text.widest().unwrap_or(name.rect.w) + end - (name.rect.x + name.rect.w)
    }

    /// By node id: whether the node is a marked tile or has one below it.
    fn tile_holders(&self) -> Vec<bool> {
        let mut holds = vec![false; self.slots.len()];
        for (id, slot) in self.slots.iter().enumerate() {
            if slot.as_ref().is_none_or(|s| s.tile.is_none()) {
                continue;
            }
            let mut at = Some(id);
            while let Some(n) = at.filter(|&n| !holds[n]) {
                holds[n] = true;
                at = self.slot(n).and_then(|s| s.parent);
            }
        }
        holds
    }

    fn shown_kids<'a>(&'a self, slot: &'a Slot) -> impl Iterator<Item = NodeId> + 'a {
        slot.children.iter().copied().filter(|&c| {
            self.slot(c)
                .is_some_and(|s| shown(s) && s.rect.w > 0.0 && s.rect.h > 0.0)
        })
    }

    fn pieces_of(&self, id: NodeId, holds_tile: &[bool], out: &mut Vec<Found>) {
        let Some(slot) = self.slot(id).filter(|s| shown(s)) else {
            return;
        };
        let rect = slot.rect;
        if slot.tile.is_some() {
            if rect.w > 0.0 && rect.h > 0.0 {
                out.push(Found {
                    id,
                    rect,
                    ink: rect,
                });
            }
        } else if holds_tile[id] || self.splits(slot) {
            for kid in self.shown_kids(slot) {
                self.pieces_of(kid, holds_tile, out);
            }
        } else if let Some(ink) = self.inked(id).filter(|c| c.h > MIN_INK_H) {
            out.push(Found { id, rect, ink });
        }
    }

    /// Whether an unmarked node is a mere stack, each child a piece of its own.
    fn splits(&self, slot: &Slot) -> bool {
        let filled = matches!(&slot.kind, ViewKind::Box { fill: Some(_), .. });
        if slot.interactive || filled || self.is_table(slot) || !self.is_stack(slot) {
            return false;
        }
        self.shown_kids(slot).nth(1).is_some()
            || self
                .shown_kids(slot)
                .any(|c| self.slot(c).is_some_and(|s| !s.children.is_empty()))
    }

    fn is_stack(&self, slot: &Slot) -> bool {
        let mut floor = f32::NEG_INFINITY;
        self.shown_kids(slot).all(|c| {
            let r = self.rect(c);
            let below = floor <= r.y + STACK_SLACK;
            floor = r.y + r.h;
            below
        })
    }

    fn is_table(&self, slot: &Slot) -> bool {
        let rows = self
            .shown_kids(slot)
            .filter(|&c| self.slot(c).is_some_and(|s| self.is_table_row(s)));
        rows.count() >= TABLE_ROWS
    }

    fn is_table_row(&self, slot: &Slot) -> bool {
        let mut cells = self.shown_kids(slot).map(|c| self.rect(c).y);
        let Some(top) = cells.next() else {
            return false;
        };
        let mut n = 1;
        cells.all(|y| {
            n += 1;
            y == top
        }) && n >= TABLE_CELLS
    }

    /// The bounds of what the subtree of `id` paints: text at its own width,
    /// nothing for a box with neither fill nor stroke.
    fn inked(&self, id: NodeId) -> Option<Rect> {
        let slot = self.slot(id)?;
        let r = slot.rect;
        let own = match &slot.kind {
            ViewKind::Box {
                fill: None,
                stroke: None,
                ..
            } => None,
            ViewKind::Text { .. } => Some(Rect {
                w: slot.text.widest().map_or(r.w, |w| w.min(r.w)),
                ..r
            }),
            _ => Some(r),
        };
        let kids = self.shown_kids(slot).filter_map(|c| self.inked(c));
        own.into_iter().chain(kids).reduce(Rect::union)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_paint::{Role, Theme};
    use taffy::Display;

    use super::*;
    use crate::{
        testing::{body, fake_measure, id, row_key, AVAILABLE},
        view::{self, View},
    };

    const PLAIN: Tile = Tile::Plain { radius: 10.0 };

    fn key(name: &str) -> Key {
        Key::named(name)
    }

    fn row(i: u64) -> View {
        view::row(row_key(i)).height(40.0)
    }

    fn inked_row(i: u64) -> View {
        row(i).child(view::text(Key::indexed("text", i), "words", body()))
    }

    fn menu(children: impl IntoIterator<Item = View>) -> View {
        view::col(key("menu")).width(300.0).children(children)
    }

    fn put(tree: &mut Tree, view: View, now: Instant) {
        tree.apply(view, now);
        tree.layout_measured(AVAILABLE, fake_measure);
    }

    fn tree_of(view: View) -> Tree {
        let mut tree = Tree::new(false, &Theme::dark());
        put(&mut tree, view, Instant::now());
        tree
    }

    fn ids(tree: &Tree, now: Instant) -> Vec<NodeId> {
        tree.pieces(now).iter().map(|p| p.id).collect()
    }

    fn rows(tree: &Tree, of: &[u64]) -> Vec<NodeId> {
        of.iter().map(|&i| id(tree, row_key(i))).collect()
    }

    fn lift_ease() -> Duration {
        Theme::dark().motion.ms(motion_tokens::TILE_LIFT_MS)
    }

    #[test]
    fn marked_tiles_come_out_as_laid_out_and_in_order() {
        let tree = tree_of(menu([row(0).tile(PLAIN), row(1).tile(Tile::Bare)]));
        let pieces = tree.pieces(Instant::now());
        assert_eq!(ids(&tree, Instant::now()), rows(&tree, &[0, 1]));
        assert_eq!(pieces[0].rect, tree.rect(pieces[0].id));
        assert_eq!(pieces[1].rect, tree.rect(pieces[1].id));
        assert_eq!(pieces[0].tile, Some(PLAIN));
        assert_eq!(pieces[1].tile, Some(Tile::Bare));
    }

    #[test]
    fn without_marks_stacked_rows_split() {
        let tree = tree_of(menu([inked_row(0), inked_row(1)]));
        let pieces = tree.pieces(Instant::now());
        assert_eq!(pieces.len(), 2);
        assert!(pieces.iter().all(|p| p.tile.is_none()));
    }

    #[test]
    fn without_marks_a_table_is_one_piece() {
        let week =
            |i: u64| {
                row(i).children((0..5).map(|d| {
                    view::text(Key::indexed("day", i * 5 + d), "1", body()).size(20.0, 20.0)
                }))
            };
        let tree = tree_of(menu((0..3).map(week)));
        assert_eq!(ids(&tree, Instant::now()), [id(&tree, key("menu"))]);
    }

    #[test]
    fn without_marks_an_interactive_or_filled_box_is_one_piece() {
        for whole in [
            menu([inked_row(0), inked_row(1)]).interactive(),
            menu([inked_row(0), inked_row(1)]).fill(Role::ControlHover),
        ] {
            let tree = tree_of(whole);
            assert_eq!(ids(&tree, Instant::now()), [id(&tree, key("menu"))]);
        }
    }

    #[test]
    fn hidden_and_leaving_nodes_give_no_piece() {
        let mut hidden = row(1).tile(PLAIN);
        hidden.style.display = Display::None;
        let mut tree = tree_of(menu([row(0).tile(PLAIN), hidden, row(2).tile(PLAIN)]));
        let now = Instant::now();
        assert_eq!(ids(&tree, now), rows(&tree, &[0, 2]));
        put(&mut tree, menu([row(0).tile(PLAIN)]), now);
        assert_eq!(ids(&tree, now), rows(&tree, &[0]));
    }

    #[test]
    fn a_slide_moves_the_piece() {
        let mut tree = tree_of(menu([row(0).tile(PLAIN), row(1).tile(PLAIN)]));
        let was = tree.rect(id(&tree, row_key(1)));
        let t = Instant::now();
        put(&mut tree, menu([row(1).tile(PLAIN)]), t);
        assert_eq!(tree.pieces(t)[0].rect, was);
        let settled = t + Duration::from_secs(1);
        assert_eq!(tree.pieces(settled)[0].rect.y, was.y - was.h);
    }

    #[test]
    fn hover_on_a_descendant_lights_the_tile_and_eases_out() {
        let mut tree = tree_of(menu([inked_row(0).interactive().tile(PLAIN)]));
        let t = Instant::now();
        tree.highlight.hovered = Some(id(&tree, Key::indexed("text", 0)));
        assert_eq!(tree.pieces(t)[0].hover, 0.0);
        assert!(tree.tiles_moving(t));
        let half = tree.pieces(t + lift_ease() / 2)[0].hover;
        assert!(half > 0.0 && half < 1.0, "{half}");
        let end = t + lift_ease();
        assert_eq!(tree.pieces(end)[0].hover, 1.0);
        assert_eq!(tree.pieces(end)[0].press, 0.0);
        assert!(!tree.tiles_moving(end));
    }

    #[test]
    fn reduced_motion_lifts_in_one_step() {
        let mut tree = tree_of(menu([row(0).interactive().tile(PLAIN)]));
        tree.set_reduced_motion(true);
        tree.highlight.hovered = Some(id(&tree, row_key(0)));
        let t = Instant::now();
        assert_eq!(tree.pieces(t)[0].hover, 1.0);
        assert!(!tree.tiles_moving(t));
    }

    #[test]
    fn the_lift_of_a_removed_tile_is_forgotten() {
        let mut tree = tree_of(menu([
            row(0).interactive().tile(PLAIN),
            row(1).interactive().tile(PLAIN),
        ]));
        let t = Instant::now();
        tree.highlight.hovered = Some(id(&tree, row_key(1)));
        tree.pieces(t);
        put(&mut tree, menu([row(0).interactive().tile(PLAIN)]), t);
        tree.pieces(t);
        assert_eq!(tree.tile_lifts.borrow().len(), 1);
        assert!(!tree.tiles_moving(t));
    }

    #[test]
    fn the_keyboard_focus_rings_the_piece_and_names_a_bubble() {
        let mut tree = tree_of(menu([row(0).interactive().focusable().tile(Tile::Bubble)]));
        tree.set_reduced_motion(true);
        let node = id(&tree, row_key(0));
        let t = Instant::now();
        tree.highlight.focused = Some(node);
        let quiet = tree.pieces(t)[0];
        assert_eq!((quiet.ringed, quiet.hover), (false, 0.0), "no ring yet");
        tree.highlight.ring_shown = true;
        let shown = tree.pieces(t)[0];
        assert_eq!((shown.ringed, shown.hover), (true, 1.0));
        assert!(tree.pieced.borrow().contains(&node), "the tree draws none");
    }

    #[test]
    fn a_level_is_ringed_by_the_focus_inside_it() {
        let slider = row(1).interactive().focusable();
        let level = Tile::Level {
            percent: 50,
            slider: row_key(1),
            mute: row_key(2),
            muted: false,
        };
        let mute = row(2).interactive().focusable();
        let mut tree = tree_of(menu([row(0).child(slider).child(mute).tile(level)]));
        tree.highlight.ring_shown = true;
        for (focused, ringed) in [(1, true), (2, false)] {
            tree.highlight.focused = Some(id(&tree, row_key(focused)));
            assert_eq!(tree.pieces(Instant::now())[0].ringed, ringed, "{focused}");
        }
    }

    #[test]
    fn a_bubble_answers_the_natural_width_of_its_name() {
        let wrap = view::row(key(BUBBLE_WRAP)).width(300.0).child(view::text(
            key(BUBBLE_NAME),
            "Wi-Fi",
            body(),
        ));
        let tree = tree_of(menu([row(0).child(wrap).tile(Tile::Bubble)]));
        assert_eq!(tree.pieces(Instant::now())[0].name_w, 35.0);
    }
}
