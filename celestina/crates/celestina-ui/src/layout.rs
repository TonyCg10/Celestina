//! Layout: taffy over the node tree, text measured through the text system
//! (or any measure, for tests), absolute rects, and the offset animation of
//! nodes a reconciliation moved.
#![forbid(unsafe_code)]

use celestina_paint::{Rect, TextStyle, TextSystem};
use taffy::{AvailableSpace, Size};

use crate::{
    curve::{Motion, ONE_UI},
    tree::{NodeId, Tree},
    view::ViewKind,
};

/// How far, in logical px, a one-line text may pass its box before it is
/// cut: taffy rounds both edges of a box, so a box fitted to its text can
/// come out up to 1 px narrower; never a visible overflow.
const CUT_SLACK: f32 = 1.0;

impl Tree {
    /// Lays every live root out inside `available`, measuring text with
    /// `text` at `dpr`. A no-op while nothing changed since the last
    /// layout; a new `dpr` re-measures every text node.
    pub fn layout(&mut self, available: (f32, f32), text: &mut TextSystem, dpr: f32) {
        let dpr = if dpr.is_finite() && dpr > 0.0 {
            dpr
        } else {
            1.0
        };
        if dpr != self.dpr {
            self.dpr = dpr;
            self.remeasure_text();
        }
        self.shape_fields(text, dpr);
        self.layout_measured(available, |s, style, max_width| {
            text.measure(s, style, max_width, dpr)
        });
        // After the rects: a marquee's cut line follows its box.
        self.shape_marquees(text, dpr);
        self.cut_texts(text, dpr);
        self.prepare_editors(text, dpr);
    }

    /// Cuts with an ellipsis every one-line text laid out narrower than
    /// itself (a flexible label, a name in a fixed cell), so it ends in the
    /// mark instead of running past its box; a text that fits again drops
    /// its cut.
    fn cut_texts(&mut self, text: &mut TextSystem, dpr: f32) {
        for slot in self.slots.iter_mut().flatten() {
            let ViewKind::Text {
                text: line,
                style,
                max_width: None,
            } = &slot.kind
            else {
                continue;
            };
            let width = slot.rect.w;
            if width <= 0.0 || text.measure(line, style, None, dpr).0 <= width + CUT_SLACK {
                slot.cut = None;
                continue;
            }
            if slot.cut.as_ref().is_none_or(|(at, _)| *at != width) {
                let cut = crate::fit_end(line, width, |s| text.measure(s, style, None, dpr).0);
                slot.cut = Some((width, text.layout(&cut, style, None, dpr)));
            }
        }
    }

    /// Lays out the visible lines of every editor for its rect, so a
    /// pointer or a vertical key between two paints finds the rows on
    /// screen. [`Tree::layout`] does it; a host that lays out with a
    /// measure of its own calls it after.
    pub fn prepare_editors(&mut self, text: &mut TextSystem, dpr: f32) {
        for slot in self.slots.iter_mut().flatten() {
            if let (ViewKind::Editor { style, .. }, Some(editor)) = (&slot.kind, &mut slot.editor) {
                editor.prepare(text, (slot.rect.w, slot.rect.h), style, dpr);
            }
        }
    }

    /// [`Tree::layout`] with any text measure: `(text, style, max_width)`
    /// to logical `(width, height)`. Then slides every node whose rect the
    /// last `apply` moved from where it was to where it is, on the One UI
    /// curve over `Normal`, starting at that `apply`'s time.
    pub fn layout_measured(
        &mut self,
        available: (f32, f32),
        mut measure: impl FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32),
    ) {
        if !self.dirty && self.laid_out == Some(available) {
            self.forget_moves();
            return;
        }
        let space = Size {
            width: AvailableSpace::Definite(available.0),
            height: AvailableSpace::Definite(available.1),
        };
        let live_roots: Vec<NodeId> = self
            .roots
            .iter()
            .copied()
            .filter(|&r| self.slot(r).is_some_and(|s| !s.leaving))
            .collect();
        let slider_height = self.slider_metrics.height();
        for root in live_roots {
            let Some(root_taffy) = self.slot(root).map(|s| s.taffy) else {
                continue;
            };
            let Tree { slots, taffy, .. } = self;
            let computed = taffy.compute_layout_with_measure(
                root_taffy,
                space,
                |inputs, _, context, style| {
                    taffy::compute_leaf_layout(
                        inputs,
                        style,
                        |_, _| 0.0,
                        |known, _| {
                            let slot = context
                                .and_then(|id| slots.get(*id))
                                .and_then(Option::as_ref);
                            let (w, h) = match slot.map(|s| &s.kind) {
                                Some(ViewKind::Text {
                                    text,
                                    style,
                                    max_width,
                                }) => measure(text, style, max_width.filter(|w| w.is_finite())),
                                // A field is one line of its style, as wide as
                                // its placeholder unless the view sizes it.
                                Some(ViewKind::Field {
                                    placeholder, style, ..
                                }) => measure(placeholder, style, None),
                                Some(ViewKind::Icon { size, .. }) => (*size, *size),
                                // A slider is as tall as the theme says and
                                // as wide as the view makes it.
                                Some(ViewKind::Slider(_)) => (0.0, slider_height),
                                _ => (0.0, 0.0),
                            };
                            Size {
                                width: known.width.unwrap_or(w),
                                height: known.height.unwrap_or(h),
                            }
                        },
                    )
                },
            );
            self.checked("compute the layout", computed);
        }
        let resized = self.laid_out.is_some_and(|before| before.0 != available.0);
        self.resolve_rects();
        self.start_slides(resized);
        self.dirty = false;
        self.laid_out = Some(available);
    }

    /// Turns taffy's parent-relative layouts into absolute rects. Leaving
    /// subtrees are out of layout and keep the rects they had. Hidden
    /// subtrees keep theirs too but count as not laid out (taffy puts them
    /// at their parent's origin with no size), so revealing one places it
    /// where it belongs instead of sliding it from that corner.
    fn resolve_rects(&mut self) {
        let mut hidden = Vec::new();
        let mut stack: Vec<(NodeId, f32, f32)> =
            self.roots.iter().map(|&r| (r, 0.0, 0.0)).collect();
        while let Some((id, ox, oy)) = stack.pop() {
            let shown = self.slots.get(id).and_then(Option::as_ref).map_or(0, |s| {
                s.children
                    .iter()
                    .filter_map(|&c| self.slots.get(c).and_then(Option::as_ref))
                    .filter(|c| !c.leaving && !c.hidden())
                    .count()
            });
            let Some(slot) = self.slots.get_mut(id).and_then(Option::as_mut) else {
                continue;
            };
            if slot.leaving {
                continue;
            }
            if slot.hidden() {
                hidden.push(id);
                continue;
            }
            let Ok(layout) = self.taffy.layout(slot.taffy) else {
                continue;
            };
            // A parent that grows into the room its siblings leave (a pane beside
            // a dragged splitter) moves its children with it. One whose width
            // an author sets, or follows what it holds, narrows for its
            // children, which slide into the new places.
            let given = self
                .taffy
                .style(slot.taffy)
                .is_ok_and(|st| st.flex_grow > 0.0);
            // A padding that moved with the same outer width moves them too.
            let padding_only = slot.rect.w == layout.size.width;
            slot.prev_w = (slot.laid_out && (given || padding_only) && slot.shown == shown)
                .then_some(slot.inner_w);
            slot.shown = shown;
            slot.rect = Rect {
                x: ox + layout.location.x,
                y: oy + layout.location.y,
                w: layout.size.width,
                h: layout.size.height,
            };
            slot.inner_w =
                (layout.size.width - layout.padding.left - layout.padding.right).max(0.0);
            slot.laid_out = true;
            let (x, y) = (slot.rect.x, slot.rect.y);
            stack.extend(slot.children.iter().map(|&c| (c, x, y)));
        }
        while let Some(id) = hidden.pop() {
            if let Some(slot) = self.slot_mut(id) {
                slot.laid_out = false;
                slot.moved_from = None;
                hidden.extend(slot.children.iter().copied());
            }
        }
    }

    /// Starts the slide of every node the last `apply` moved: its offset
    /// jumps by how far it moved relative to its parent (whose own slide
    /// already carries it), from wherever it is drawn now, and eases back
    /// to 0. A still node, by its view or by [`Tree::slide_with`], starts
    /// none. Reduced motion makes every slide a step.
    ///
    /// A size change is not a move: in a `resized` pass (the room's width
    /// changed; a height that follows the content is no resize) every node jumps, and in any pass a node whose parent's width
    /// (inside its padding) changed jumps, so a widening pane or a dragged splitter does not
    /// slide its contents. A [`View::slides`] node handed to a new parent
    /// still slides from where it was drawn. A height change alone keeps
    /// sliding (a section opening pushes the rows below it).
    fn start_slides(&mut self, resized: bool) {
        let at = self.applied_at;
        let reduced = self.spatial();
        let next = self.slide_next.take();
        // Swapping trees slide only when asked to.
        let all_jump = self.swaps && next.is_none();
        let (normal, easing) = match &next {
            Some(n) => (n.duration, n.easing),
            None => (self.duration(Motion::Normal), ONE_UI.into()),
        };
        let still = next.map(|n| n.still).unwrap_or_default();
        // Where a sliding node that left was: one of the same key entering
        // elsewhere in the same apply slides on from there.
        let handed = std::mem::take(&mut self.handed);
        let mut stack: Vec<(NodeId, (f32, f32), bool, bool)> = self
            .roots
            .iter()
            .map(|&r| (r, (0.0, 0.0), false, false))
            .collect();
        while let Some((id, parent_moved, carried, parent_widened)) = stack.pop() {
            let Some(slot) = self.slots.get_mut(id).and_then(Option::as_mut) else {
                continue;
            };
            if slot.leaving || slot.hidden() {
                // Out of layout: its frozen rects did not move.
                continue;
            }
            let mut jumps = (all_jump && !slot.slides) || slot.still || still.contains(&slot.key);
            let mut old = slot.moved_from.take();
            let mut handed_over = false;
            if slot.slides && old.is_none() {
                old = handed.iter().find(|(k, _)| *k == slot.key).map(|(_, r)| *r);
                if let Some(old) = old {
                    handed_over = true;
                    for (lag, d) in [
                        (&mut slot.lag_w, old.w - slot.rect.w),
                        (&mut slot.lag_h, old.h - slot.rect.h),
                    ] {
                        if d.is_finite() && d != 0.0 {
                            lag.set(d);
                            lag.animate_to(0.0, normal, easing, at, reduced);
                        }
                    }
                }
            }
            // A size change is no move: the node, and what it holds, jump.
            let by_size = (resized || parent_widened) && !handed_over;
            jumps |= by_size;
            // Swapping trees ease no height either: a lagging box is a
            // slide of its bottom edge, and the clip it carries would let
            // its rows draw past the box it shrank into.
            if let Some(old) = old.filter(|_| slot.eases_height && !all_jump) {
                // Only a shrink lags: a node drawn shorter than its
                // layout would leave its new children outside its fill.
                let d = old.h - slot.rect.h;
                if d.is_finite() && d != 0.0 {
                    let from = (slot.lag_h.value(at) + d).max(0.0);
                    slot.lag_h.set(from);
                    slot.lag_h.animate_to(0.0, normal, easing, at, reduced);
                }
            }
            let moved = old.map_or(parent_moved, |old| {
                (old.x - slot.rect.x, old.y - slot.rect.y)
            });
            // A node that jumps carries nothing: its children slide from
            // where they were drawn, measured from its new place.
            let (moved, own) = if slot.carries {
                // It and its subtree jump: a child moved with it is still.
                (moved, (0.0, 0.0))
            } else if jumps {
                // Under a carried scroll, or a size change, the displacement
                // is not a move of this node's own: a sliding node below must
                // not measure it as its own.
                (
                    if carried || by_size {
                        moved
                    } else {
                        (0.0, 0.0)
                    },
                    (0.0, 0.0),
                )
            } else {
                // A handed node under a parent that jumped by size slides
                // from where it was drawn, whatever the parent moved.
                let from = if handed_over && (resized || parent_widened) {
                    (0.0, 0.0)
                } else {
                    parent_moved
                };
                (moved, (moved.0 - from.0, moved.1 - from.1))
            };
            for (axis, d) in [(&mut slot.offset_x, own.0), (&mut slot.offset_y, own.1)] {
                if d != 0.0 && d.is_finite() {
                    let from = axis.value(at) + d;
                    axis.set(from);
                    axis.animate_to(0.0, normal, easing, at, reduced);
                }
            }
            let carried = carried || slot.carries;
            let widened =
                by_size && parent_widened || slot.prev_w.is_some_and(|w| w != slot.inner_w);
            stack.extend(slot.children.iter().map(|&c| (c, moved, carried, widened)));
        }
        self.forget_moves();
    }

    fn forget_moves(&mut self) {
        for slot in self.slots.iter_mut().flatten() {
            slot.moved_from = None;
        }
    }

    /// Shapes the display text of every field whose text, style or device
    /// ratio changed, so a pointer event between two layouts hit-tests the
    /// text on screen.
    fn shape_fields(&mut self, text: &mut TextSystem, dpr: f32) {
        for slot in self.slots.iter_mut().flatten() {
            if let (ViewKind::Field { style, .. }, Some(field)) = (&slot.kind, &mut slot.field) {
                field.shape(text, style, dpr);
            }
        }
    }

    /// Marks every text node for measuring and shaping again.
    pub(crate) fn remeasure_text(&mut self) {
        let mut stale = Vec::new();
        for slot in self.slots.iter_mut().flatten() {
            if matches!(
                slot.kind,
                ViewKind::Text { .. } | ViewKind::Field { .. } | ViewKind::Marquee { .. }
            ) {
                slot.run = None;
                slot.cut = None;
                stale.push(slot.taffy);
            }
        }
        for node in stale {
            let r = self.taffy.mark_dirty(node);
            self.checked("mark text for layout", r);
        }
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        time::{Duration, Instant},
    };

    use celestina_paint::TextStyle;

    use celestina_paint::{PixmapId, Role, Theme};

    use super::*;
    use crate::{
        curve::Easing,
        key::Key,
        testing::{
            body, card, card_with_rows, dur, fake_measure, id, row_key, row_view, AVAILABLE,
        },
        view,
        view::{ShadeAxis, View},
    };

    fn assert_rect(got: Rect, want: (f32, f32, f32, f32)) {
        assert_eq!((got.x, got.y, got.w, got.h), want);
    }

    #[test]
    fn column_of_rows_in_a_padded_card() {
        let (tree, card, rows) = card_with_rows();
        assert_rect(tree.rect(card), (0.0, 0.0, 300.0, 160.0));
        assert_rect(tree.rect(rows[0]), (20.0, 20.0, 260.0, 40.0));
        assert_rect(tree.rect(rows[1]), (20.0, 60.0, 260.0, 40.0));
        assert_rect(tree.rect(rows[2]), (20.0, 100.0, 260.0, 40.0));
    }

    #[test]
    fn nested_rects_are_absolute() {
        let mut tree = Tree::new(false, &Theme::dark());
        let rows = (0..3).map(|i| {
            if i == 1 {
                row_view(i).child(view::col(Key::named("inner")).size(10.0, 10.0))
            } else {
                row_view(i)
            }
        });
        tree.apply(card(rows), Instant::now());
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_rect(
            tree.rect(id(&tree, Key::named("inner"))),
            (20.0, 60.0, 10.0, 10.0),
        );
    }

    #[test]
    fn text_is_measured_and_relaid_out_on_a_text_change() {
        let t0 = Instant::now();
        let label = |s: &str| {
            view::row(Key::named("row")).child(view::text(Key::named("label"), s, body()))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(label("Isla"), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let (row, text) = (id(&tree, Key::named("row")), id(&tree, Key::named("label")));
        assert_rect(tree.rect(text), (0.0, 0.0, 28.0, 16.0));
        assert_rect(tree.rect(row), (0.0, 0.0, 28.0, 16.0));

        tree.apply(label("Espacios"), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.node_by_key(Key::named("label")), Some(text));
        assert_rect(tree.rect(text), (0.0, 0.0, 56.0, 16.0));

        tree.apply(label(""), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_rect(tree.rect(text), (0.0, 0.0, 0.0, 16.0));
    }

    #[test]
    fn the_measure_gets_the_text_s_max_width() {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(
            view::text(Key::named("t"), "abc", body()).max_width(90.0),
            Instant::now(),
        );
        let seen = Cell::new(None);
        tree.layout_measured(AVAILABLE, |s: &str, st: &TextStyle, max: Option<f32>| {
            seen.set(max);
            fake_measure(s, st, max)
        });
        assert_eq!(seen.get(), Some(90.0));
    }

    #[test]
    fn icons_take_their_size() {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(
            view::row(Key::named("r")).child(view::icon(Key::named("i"), "bell", 16.0)),
            Instant::now(),
        );
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_rect(
            tree.rect(id(&tree, Key::named("i"))),
            (0.0, 0.0, 16.0, 16.0),
        );
    }

    #[test]
    fn a_picture_is_a_new_node_kind_that_measures_nothing() {
        let t0 = Instant::now();
        let shown = |id: u32| {
            view::col(Key::named("col"))
                .width(80.0)
                .child(view::picture(
                    Key::named("p"),
                    PixmapId(id),
                    (640, 320),
                    8.0,
                ))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(shown(1), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let picture = id(&tree, Key::named("p"));
        // The pixmap's size gives the node none of its own.
        assert_rect(tree.rect(picture), (0.0, 0.0, 80.0, 0.0));
        tree.apply(shown(2), t0);
        assert!(!tree.dirty, "a changed id asks no relayout");
        assert_eq!(tree.node_by_key(Key::named("p")), Some(picture));
        assert_eq!(
            tree.slot(picture).map(|s| &s.kind),
            Some(&ViewKind::Picture {
                id: PixmapId(2),
                size: (640, 320),
                radius: 8.0
            })
        );
    }

    #[test]
    fn a_shade_measures_nothing_and_takes_its_views_size() {
        let t0 = Instant::now();
        let shaded = |role| {
            view::shade(
                Key::named("s"),
                ShadeAxis::Down,
                vec![(0.0, role, 1.0), (1.0, role, 0.0)],
                8.0,
            )
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(
            view::col(Key::named("col"))
                .width(80.0)
                .child(shaded(Role::MediaScrim)),
            t0,
        );
        tree.layout_measured(AVAILABLE, fake_measure);
        let shade = id(&tree, Key::named("s"));
        assert_rect(tree.rect(shade), (0.0, 0.0, 80.0, 0.0));
        tree.apply(
            view::col(Key::named("col"))
                .width(80.0)
                .child(shaded(Role::Accent)),
            t0,
        );
        assert!(!tree.dirty, "other stops ask no relayout");
        tree.apply(
            view::col(Key::named("col"))
                .width(80.0)
                .child(shaded(Role::Accent).size(40.0, 24.0)),
            t0,
        );
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.node_by_key(Key::named("s")), Some(shade));
        assert_rect(tree.rect(shade), (0.0, 0.0, 40.0, 24.0));
    }

    #[test]
    fn layout_is_cached_until_dirty() {
        let t0 = Instant::now();
        let calls = Cell::new(0);
        let counting = |s: &str, st: &TextStyle, m: Option<f32>| {
            calls.set(calls.get() + 1);
            fake_measure(s, st, m)
        };
        let with_text = |s: &str| {
            card((0..3).map(|i| {
                if i == 0 {
                    row_view(i).child(view::text(Key::named("x"), s, body()))
                } else {
                    row_view(i)
                }
            }))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(with_text("x"), t0);
        tree.layout_measured(AVAILABLE, counting);
        let after_first = calls.get();
        assert!(after_first > 0);
        tree.layout_measured(AVAILABLE, counting);
        assert_eq!(calls.get(), after_first, "a clean tree must not re-measure");
        tree.apply(with_text("xy"), t0);
        tree.layout_measured(AVAILABLE, counting);
        assert!(calls.get() > after_first);
    }

    #[test]
    fn a_new_available_size_relayouts_a_clean_tree() {
        let mut tree = Tree::new(false, &Theme::dark());
        let mut root = view::col(Key::named("root"));
        root.style.size.width = taffy::prelude::percent(1.0);
        tree.apply(root, Instant::now());
        let root = id(&tree, Key::named("root"));
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.rect(root).w, 760.0);
        tree.layout_measured((400.0, 400.0), fake_measure);
        assert_eq!(tree.rect(root).w, 400.0);
    }

    #[test]
    fn a_style_change_relayouts() {
        let (mut tree, card_id, rows) = card_with_rows();
        let t0 = Instant::now();
        tree.apply(
            card((0..3).map(|i| {
                if i == 2 {
                    row_view(i).height(80.0)
                } else {
                    row_view(i)
                }
            })),
            t0,
        );
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_rect(tree.rect(rows[2]), (20.0, 100.0, 260.0, 80.0));
        assert_rect(tree.rect(card_id), (0.0, 0.0, 300.0, 200.0));
    }

    #[test]
    fn a_removed_child_leaves_the_layout_at_once() {
        let (mut tree, card_id, rows) = card_with_rows();
        let t0 = Instant::now();
        tree.apply(card([row_view(0), row_view(2)]), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        // The leaving row keeps its last rect while it fades.
        assert_rect(tree.rect(rows[1]), (20.0, 60.0, 260.0, 40.0));
        assert_rect(tree.rect(rows[2]), (20.0, 60.0, 260.0, 40.0));
        assert_rect(tree.rect(card_id), (0.0, 0.0, 300.0, 120.0));
    }

    #[test]
    fn a_box_that_eases_its_height_is_drawn_from_its_old_height() {
        // A list card loses a row: drawn at its old height, it shrinks with
        // the rows that slide up instead of cutting the last one at once.
        let t0 = Instant::now();
        let shrink = |eases: bool| {
            let card_of = |rows: Vec<View>| {
                let c = card(rows);
                if eases {
                    c.eases_height()
                } else {
                    c
                }
            };
            let mut tree = Tree::new(false, &Theme::dark());
            tree.apply(card_of((0..3).map(row_view).collect()), t0);
            tree.layout_measured(AVAILABLE, fake_measure);
            tree.apply(card_of(vec![row_view(0), row_view(2)]), t0);
            tree.layout_measured(AVAILABLE, fake_measure);
            tree
        };
        let normal = dur(Motion::Normal);
        let tree = shrink(true);
        let card_id = id(&tree, Key::named("card"));
        assert_eq!(tree.rect(card_id).h, 120.0);
        assert_eq!(tree.painted_rect(card_id, t0).h, 160.0);
        let half = tree.painted_rect(card_id, t0 + normal / 2).h;
        assert!(half > 120.0 && half < 160.0, "{half}");
        assert_eq!(tree.painted_rect(card_id, t0 + normal).h, 120.0);
        // The row below slides up on the same clock.
        let row = id(&tree, row_key(2));
        assert_eq!(
            tree.painted_rect(row, t0 + normal / 2).y + 40.0 + 20.0,
            half
        );
        assert!(tree.is_animating(t0 + normal / 2));
        // Without it the card is drawn at its new height at once.
        let plain = shrink(false);
        assert_eq!(
            plain.painted_rect(id(&plain, Key::named("card")), t0).h,
            120.0
        );
        // Growing back, it is drawn at its new height at once.
        let mut tree = tree;
        tree.apply(card((0..3).map(row_view)).eases_height(), t0 + normal);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.painted_rect(card_id, t0 + normal).h, 160.0);
    }

    #[test]
    fn a_swapping_tree_draws_a_shrunk_box_at_its_new_height_at_once() {
        // A scroll area whose viewport shrinks would otherwise clip at its
        // old height and let its rows draw past the card it now ends in.
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(card((0..3).map(row_view)).eases_height(), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(card(vec![row_view(0), row_view(2)]).eases_height(), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let card_id = id(&tree, Key::named("card"));
        assert_eq!(tree.painted_rect(card_id, t0).h, 120.0);
    }

    #[test]
    fn a_child_moving_with_its_parent_does_not_slide_twice() {
        let t0 = Instant::now();
        let with_inner = |order: [u64; 3]| {
            card(order.map(|i| {
                if i == 1 {
                    row_view(i).child(view::col(Key::named("inner")).size(10.0, 10.0))
                } else {
                    row_view(i)
                }
            }))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(with_inner([0, 1, 2]), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(with_inner([0, 2, 1]), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let row = id(&tree, row_key(1));
        let inner = id(&tree, Key::named("inner"));
        assert_eq!(tree.offset(row, t0), (0.0, -40.0));
        assert_eq!(tree.offset(inner, t0), (0.0, 0.0));
    }

    #[test]
    fn a_swapping_tree_fades_and_blurs_instead_of_sliding() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(card([0, 1, 2].map(row_view)), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        // Row 1 leaves, row 3 enters: row 2 takes row 1's place at once.
        tree.apply(card([0, 2, 3].map(row_view)), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let fades = |key| {
            let slot = tree.slot(tree.node_by_key(key).unwrap()).unwrap();
            (slot.opacity, slot.blur)
        };
        assert_eq!(tree.offset(id(&tree, row_key(2)), t0), (0.0, 0.0));
        let (alpha, blur) = fades(row_key(1));
        assert_eq!((alpha.value(t0), blur.value(t0)), (1.0, 0.0));
        assert_eq!((alpha.value(ms(72)), blur.value(ms(72))), (0.0, 8.0));
        let (alpha, blur) = fades(row_key(3));
        assert_eq!((alpha.value(ms(48)), blur.value(ms(48))), (0.0, 8.0));
        assert_eq!((alpha.value(ms(240)), blur.value(ms(240))), (1.0, 0.0));
    }

    #[test]
    fn a_row_back_before_it_left_sharpens_again() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(card([0, 1].map(row_view)), t0);
        tree.apply(card([0].map(row_view)), t0);
        tree.apply(card([0, 1].map(row_view)), ms(40));
        let slot = tree.slot(id(&tree, row_key(1))).unwrap();
        assert!(!slot.leaving);
        assert_eq!(slot.blur.value(ms(400)), 0.0);
        assert_eq!(slot.opacity.value(ms(400)), 1.0);
    }

    #[test]
    fn a_tree_that_fades_in_first_opens_fading() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.fade_in_first();
        tree.apply(card([0].map(row_view)), t0);
        let root = tree
            .slot(tree.node_by_key(Key::named("card")).unwrap())
            .unwrap();
        assert_eq!((root.opacity.value(t0), root.blur.value(t0)), (0.0, 8.0));
        assert!(tree.is_animating(t0));
    }

    #[test]
    fn a_swapping_tree_shows_what_enters_beside_nothing_leaving_at_once() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(card([0].map(row_view)), t0);
        tree.apply(card([0, 1].map(row_view)), t0);
        let added = tree.slot(id(&tree, row_key(1))).unwrap();
        assert_eq!((added.opacity.value(t0), added.blur.value(t0)), (1.0, 0.0));
        tree.apply(card([0, 2].map(row_view)), t0);
        let swapped = tree.slot(id(&tree, row_key(2))).unwrap();
        assert_eq!(swapped.opacity.value(t0), 0.0);
    }

    #[test]
    fn a_view_that_fades_in_fades_with_nothing_leaving() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(card([0].map(row_view)), t0);
        tree.apply(card([0, 1].map(|i| row_view(i).fades_in())), t0);
        let card = tree.slot(id(&tree, row_key(1))).unwrap();
        assert_eq!((card.opacity.value(t0), card.blur.value(t0)), (0.0, 8.0));
    }

    #[test]
    fn a_view_that_fades_in_leaves_fading_and_blurring() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(card([0, 1].map(|i| row_view(i).fades_in())), t0);
        tree.apply(card([0].map(|i| row_view(i).fades_in())), ms(300));
        let gone = tree.slot(id(&tree, row_key(1))).unwrap();
        assert!(gone.leaving);
        let (alpha, blur) = (gone.opacity, gone.blur);
        assert_eq!((alpha.value(ms(300)), blur.value(ms(300))), (1.0, 0.0));
        assert_eq!((alpha.value(ms(336)), blur.value(ms(336))), (0.5, 4.0));
        assert_eq!((alpha.value(ms(372)), blur.value(ms(372))), (0.0, 8.0));
    }

    #[test]
    fn a_node_that_slides_slides_on_a_swapping_tree() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let marker = |y: f32, slides: bool| {
            let m = view::col(Key::named("marker"))
                .size(10.0, 10.0)
                .absolute(0.0, y);
            card([0].map(row_view)).child(if slides { m.slides() } else { m })
        };
        for (reduced, slides) in [(false, true), (false, false), (true, true)] {
            let mut tree = Tree::new(reduced, &Theme::dark());
            tree.swap_by_fading();
            tree.apply(marker(0.0, slides), t0);
            tree.layout_measured(AVAILABLE, fake_measure);
            tree.apply(marker(40.0, slides), t0);
            tree.layout_measured(AVAILABLE, fake_measure);
            let node = id(&tree, Key::named("marker"));
            let start = tree.offset(node, t0).1;
            if slides && !reduced {
                assert_eq!(start, -40.0);
                let half = tree.offset(node, ms(100)).1;
                assert!(half > -40.0 && half < 0.0, "{half}");
                assert_eq!(tree.offset(node, ms(200)).1, 0.0);
            } else {
                assert_eq!(start, 0.0, "reduced {reduced}, slides {slides}");
            }
        }
    }

    #[test]
    fn a_sliding_node_handed_to_another_parent_slides_on_from_it() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let plate = || {
            let mut p = view::col(Key::named("plate"))
                .absolute(0.0, 0.0)
                .slides()
                .at_once();
            p.style.inset.right = taffy::LengthPercentageAuto::length(0.0);
            p.style.inset.bottom = taffy::LengthPercentageAuto::length(0.0);
            p
        };
        let chosen = |at: u64| {
            card((0..2).map(|i| {
                let mut row = row_view(i);
                row.style.position = taffy::Position::Relative;
                if i == at {
                    row.child(plate())
                } else {
                    row
                }
            }))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(chosen(0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(chosen(1), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let node = id(&tree, Key::named("plate"));
        let slot = tree.slot(node).unwrap();
        assert!(!slot.leaving);
        assert_eq!(slot.opacity.value(t0), 1.0, "it does not fade in");
        assert_eq!(tree.offset(node, t0), (0.0, -40.0));
        assert_eq!(tree.offset(node, ms(200)), (0.0, 0.0));
        // A later layout with no apply starts nothing again.
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.offset(node, ms(200)), (0.0, 0.0));
    }

    #[test]
    fn a_blur_now_is_held_and_no_swap_moves_it() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(card([0].map(row_view)), t0);
        tree.apply(card([0].map(|i| row_view(i).blur_now(3.0))), t0);
        let blur = |tree: &Tree, key| tree.slot(id(tree, key)).unwrap().blur;
        assert_eq!(blur(&tree, row_key(0)).value(t0), 3.0);
        // Swapped in beside one leaving: it fades but does not sharpen.
        tree.apply(card([1].map(|i| row_view(i).blur_now(0.0))), ms(10));
        let entering = tree.slot(id(&tree, row_key(1))).unwrap();
        assert_eq!(entering.opacity.value(ms(10)), 0.0);
        assert_eq!(entering.blur.value(ms(10)), 0.0);
        // The one with a held blur leaves without blurring further.
        let gone = tree.slot(id(&tree, row_key(0))).unwrap();
        assert!(gone.leaving);
        assert_eq!(gone.blur.value(ms(80)), 3.0);
    }

    #[test]
    fn an_opacity_now_is_reached_at_once() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(card([0].map(row_view)), t0);
        tree.apply(card([0].map(|i| row_view(i).opacity_now(0.25))), t0);
        let row = tree.slot(id(&tree, row_key(0))).unwrap();
        assert_eq!(row.opacity.value(t0), 0.25);
        assert!(!row.opacity.is_animating(t0));
        // A plain opacity still fades.
        tree.apply(card([0].map(|i| row_view(i).opacity(1.0))), t0);
        let row = tree.slot(id(&tree, row_key(0))).unwrap();
        assert_eq!(row.opacity.value(t0), 0.25);
        assert!(row.opacity.is_animating(t0));
    }

    #[test]
    fn a_resize_without_apply_does_not_slide() {
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(
            view::col(Key::named("root")).size(100.0, 100.0).child(
                view::col(Key::named("a"))
                    .absolute(10.0, 10.0)
                    .size(5.0, 5.0),
            ),
            t0,
        );
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.layout_measured((300.0, 300.0), fake_measure);
        assert_eq!(tree.offset(id(&tree, Key::named("a")), t0), (0.0, 0.0));
    }

    /// A root filling the window with a row of two growing children.
    fn growing_pair() -> View {
        let mut root = view::row(Key::named("root"))
            .child(view::col(Key::named("a")).grow().height(20.0))
            .child(view::col(Key::named("b")).grow().height(20.0));
        root.style.size.width = taffy::style::Dimension::percent(1.0);
        root
    }

    #[test]
    fn a_resize_with_apply_does_not_slide() {
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(growing_pair(), t0);
        tree.layout_measured((300.0, 300.0), fake_measure);
        tree.apply(growing_pair(), t0);
        tree.layout_measured((500.0, 300.0), fake_measure);
        for key in ["a", "b"] {
            let node = id(&tree, Key::named(key));
            assert_eq!(tree.offset(node, t0), (0.0, 0.0), "{key}");
        }
        assert_eq!(tree.rect(id(&tree, Key::named("b"))).x, 250.0);
    }

    #[test]
    fn a_parent_widening_does_not_slide_its_children() {
        // A splitter drags: the pane beside it grows from 200 to 320.
        let layout = |side: f32| {
            view::row(Key::named("root"))
                .size(520.0, 40.0)
                .child(view::col(Key::named("side")).width(side).height(20.0))
                .child(
                    view::row(Key::named("pane"))
                        .grow()
                        .height(20.0)
                        .child(view::col(Key::named("a")).grow().height(20.0))
                        .child(view::col(Key::named("b")).grow().height(20.0)),
                )
        };
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(layout(320.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(layout(200.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        for key in ["a", "b"] {
            let node = id(&tree, Key::named(key));
            assert_eq!(tree.offset(node, t0), (0.0, 0.0), "{key}");
        }
        assert_eq!(tree.rect(id(&tree, Key::named("b"))).x, 200.0 + 160.0);
    }

    #[test]
    fn a_parent_padding_change_does_not_slide_its_children() {
        let bar = |pad: f32| {
            let mut row = view::row(Key::named("bar")).width(300.0).height(20.0);
            row.style.padding.right = taffy::LengthPercentage::length(pad);
            row.child(view::col(Key::named("a")).grow().height(20.0))
                .child(view::col(Key::named("b")).width(30.0).height(20.0))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(bar(16.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(bar(22.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let b = id(&tree, Key::named("b"));
        assert_eq!(tree.rect(b).x, 300.0 - 22.0 - 30.0);
        assert_eq!(tree.offset(b, t0), (0.0, 0.0));
    }

    #[test]
    fn visible_rect_is_cut_to_the_clipping_ancestors() {
        let root = || {
            view::col(Key::named("clip"))
                .size(100.0, 50.0)
                .clip()
                .child(
                    view::col(Key::named("inner")).size(150.0, 20.0).child(
                        view::col(Key::named("far"))
                            .size(10.0, 10.0)
                            .absolute(120.0, 0.0),
                    ),
                )
        };
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(root(), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let inner = id(&tree, Key::named("inner"));
        let far = id(&tree, Key::named("far"));
        let cut = tree.visible_rect(inner, t0).expect("it shows");
        assert_eq!((cut.w, cut.h), (100.0, 20.0));
        assert_eq!(tree.visible_rect(far, t0), None);
        assert!(tree.clips(id(&tree, Key::named("clip"))));
        assert!(!tree.clips(inner));
        assert!(!tree.paints(inner));
    }

    #[test]
    fn a_widening_pane_moves_a_stretched_card_and_its_rows_together() {
        let layout = |side: f32| {
            view::row(Key::named("root"))
                .size(520.0, 80.0)
                .child(view::col(Key::named("side")).width(side).height(20.0))
                .child(
                    view::col(Key::named("pane")).grow().child(
                        view::col(Key::named("card")).child(
                            view::row(Key::named("line"))
                                .height(20.0)
                                .child(view::col(Key::named("a")).grow().height(20.0))
                                .child(view::col(Key::named("btn")).size(30.0, 20.0)),
                        ),
                    ),
                )
        };
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(layout(320.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(layout(200.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        for key in ["card", "line", "a", "btn"] {
            let node = id(&tree, Key::named(key));
            assert_eq!(tree.offset(node, t0), (0.0, 0.0), "{key}");
        }
    }

    #[test]
    fn a_height_that_follows_the_content_still_slides_the_rows_below() {
        let card = |first: f32| {
            view::col(Key::named("card"))
                .width(300.0)
                .child(view::row(row_key(0)).height(first))
                .child(view::row(row_key(1)).height(40.0))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(card(40.0), t0);
        tree.layout_measured((400.0, 120.0), fake_measure);
        tree.apply(card(80.0), t0);
        tree.layout_measured((400.0, 160.0), fake_measure);
        let below = id(&tree, row_key(1));
        assert_eq!(tree.offset(below, t0), (0.0, -40.0));
    }

    #[test]
    fn height_growth_still_slides_the_rows_below() {
        let card = |first: f32| {
            view::col(Key::named("card"))
                .width(300.0)
                .child(view::row(row_key(0)).height(first))
                .child(view::row(row_key(1)).height(40.0))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(card(40.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(card(80.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let below = id(&tree, row_key(1));
        assert_eq!(tree.offset(below, t0), (0.0, -40.0));
        assert_eq!(tree.offset(below, t0 + dur(Motion::Normal)), (0.0, 0.0));
    }

    #[test]
    fn handed_plate_still_slides_in_a_resize_pass() {
        let plate = Key::named("plate");
        let strip = |at: u64, w: f32| {
            let seg = |i: u64| {
                let seg = view::row(row_key(i)).grow().height(20.0);
                if i == at {
                    seg.child(view::col(plate).slides().height(20.0).width(10.0))
                } else {
                    seg
                }
            };
            view::row(Key::named("root"))
                .width(w)
                .child(seg(0))
                .child(seg(1))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        let t0 = Instant::now();
        tree.apply(strip(0, 300.0), t0);
        tree.layout_measured((300.0, 300.0), fake_measure);
        tree.apply(strip(1, 300.0), t0);
        tree.layout_measured((400.0, 300.0), fake_measure);
        assert_ne!(tree.offset(id(&tree, plate), t0), (0.0, 0.0));
    }

    #[test]
    fn revealing_or_hiding_a_subtree_does_not_slide() {
        let t0 = Instant::now();
        // The last row, so hiding it moves no sibling.
        let with_last = |hidden: bool| {
            card((0..3).map(|i| {
                if i == 2 {
                    row_view(i)
                        .child(view::col(Key::named("inner")).size(10.0, 10.0))
                        .hidden(hidden)
                } else {
                    row_view(i)
                }
            }))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(with_last(false), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(with_last(true), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert!(!tree.is_animating(t0), "hiding animates");
        tree.apply(with_last(false), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let (row, inner) = (id(&tree, row_key(2)), id(&tree, Key::named("inner")));
        assert_rect(tree.rect(row), (20.0, 100.0, 260.0, 40.0));
        assert_eq!(tree.offset(row, t0), (0.0, 0.0));
        assert_eq!(tree.offset(inner, t0), (0.0, 0.0));
        assert!(!tree.is_animating(t0), "revealing slides");

        // Hidden from the start, then revealed.
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(with_last(true), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(with_last(false), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.offset(id(&tree, row_key(2)), t0), (0.0, 0.0));
        assert!(!tree.is_animating(t0));
    }

    /// A capsule of three 30 px pieces (10 px padding, 8 px gap) at `x`,
    /// the one `hide` hidden, as wide as what it holds.
    fn capsule(hide: Option<u64>, x: f32) -> View {
        let shown = if hide.is_some() { 2.0 } else { 3.0 };
        let w = 20.0 + 30.0 * shown + 8.0 * (shown - 1.0);
        view::row(Key::named("root")).size(760.0, 560.0).child(
            view::row(Key::named("cap"))
                .absolute(x, 8.0)
                .width(w)
                .height(40.0)
                .padding_xy(10.0, 0.0)
                .gap(8.0)
                .children((0..3).map(|i| {
                    view::row(row_key(i))
                        .size(30.0, 40.0)
                        .hidden(hide == Some(i))
                })),
        )
    }

    #[test]
    fn slide_with_runs_the_next_slides_on_its_own_curve_once() {
        let t0 = Instant::now();
        let spring = Duration::from_millis(350);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(capsule(None, 100.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.slide_with(spring, Easing::OutBack(1.15), &[]);
        tree.apply(capsule(Some(1), 100.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let last = id(&tree, row_key(2));
        // The piece after the hidden one moves 38 px left (width and gap).
        assert_eq!(tree.offset(last, t0), (38.0, 0.0));
        let half = t0 + spring / 2;
        let k = Easing::OutBack(1.15).eval(0.5);
        let (x, _) = tree.offset(last, half);
        assert!((x - 38.0 * (1.0 - k)).abs() < 0.01, "{x} vs {k}");
        assert!(tree.is_animating(t0 + Duration::from_millis(349)));
        assert!(!tree.is_animating(t0 + spring));
        // The override was taken: the next slide is the usual one.
        let t1 = t0 + spring;
        tree.apply(capsule(None, 100.0), t1);
        tree.layout_measured(AVAILABLE, fake_measure);
        let normal = Motion::Normal.duration(&Theme::dark().motion);
        assert!(tree.is_animating(t1 + normal - Duration::from_millis(1)));
        assert!(!tree.is_animating(t1 + normal));
    }

    #[test]
    fn a_still_node_jumps_and_its_children_slide_from_where_they_were() {
        let t0 = Instant::now();
        let spring = Duration::from_millis(350);
        let cap = Key::named("cap");
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(capsule(None, 100.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        // The capsule narrows and moves right (an end capsule): it jumps.
        tree.slide_with(spring, Easing::OutBack(1.15), &[cap]);
        tree.apply(capsule(Some(0), 138.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.offset(id(&tree, cap), t0), (0.0, 0.0));
        // Piece 1 was at 118 and is at 148 + 10 - 38 + ... : it is drawn
        // where it was.
        let moved = id(&tree, row_key(1));
        let rect = tree.rect(moved);
        assert_eq!(rect.x + tree.offset(moved, t0).0, 100.0 + 10.0 + 38.0);
        // Without `still` the capsule would slide too.
        let mut plain = Tree::new(false, &Theme::dark());
        plain.apply(capsule(None, 100.0), t0);
        plain.layout_measured(AVAILABLE, fake_measure);
        plain.apply(capsule(Some(0), 138.0), t0);
        plain.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(plain.offset(id(&plain, cap), t0), (-38.0, 0.0));
    }

    #[test]
    fn a_still_node_jumps_instead_of_sliding() {
        let (moving, fixed) = (Key::named("moving"), Key::named("fixed"));
        // Two 4 px bars standing on the floor of a 20 px column, `h` tall.
        let bars = |h: f32| {
            let bar = |key| view::col(key).absolute(0.0, 20.0 - h).size(4.0, h);
            view::col(Key::named("root"))
                .size(10.0, 20.0)
                .child(bar(moving))
                .child(bar(fixed).still())
        };
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_secs(1);
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(bars(2.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(bars(16.0), t1);
        tree.layout_measured(AVAILABLE, fake_measure);
        let (moving, fixed) = (id(&tree, moving), id(&tree, fixed));
        assert_eq!(tree.painted_rect(fixed, t1), tree.rect(fixed));
        // The control: without `still` the bar starts from where it was.
        assert_eq!(tree.painted_rect(moving, t1).y, 18.0);
    }

    #[test]
    fn a_carrying_node_jumps_with_everything_inside_it() {
        let (content, row) = (Key::named("content"), Key::named("row"));
        // A scroll's content at `offset`, a row inside it.
        let scrolled = |offset: f32, carries: bool| {
            let column = view::col(content)
                .absolute(0.0, -offset)
                .child(view::col(row).size(10.0, 20.0));
            let column = if carries {
                column.carries()
            } else {
                column.still()
            };
            view::col(Key::named("root"))
                .size(10.0, 100.0)
                .child(column)
        };
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_millis(16);
        for carries in [true, false] {
            let mut tree = Tree::new(false, &Theme::dark());
            tree.apply(scrolled(0.0, carries), t0);
            tree.layout_measured(AVAILABLE, fake_measure);
            tree.apply(scrolled(60.0, carries), t1);
            tree.layout_measured(AVAILABLE, fake_measure);
            let row = id(&tree, row);
            let drawn = tree.painted_rect(row, t1).y;
            if carries {
                assert_eq!(drawn, tree.rect(row).y, "the row moved with its content");
            } else {
                // The control: under a plain still node the row lags behind.
                assert_eq!(drawn, 0.0);
            }
        }
    }

    #[test]
    fn a_sliding_node_under_a_carried_scroll_stays_in_place() {
        let (content, boxed, marker) = (Key::named("content"), Key::named("box"), Key::named("m"));
        let scrolled = |offset: f32| {
            view::col(Key::named("root")).size(10.0, 100.0).child(
                view::col(content).absolute(0.0, -offset).carries().child(
                    view::col(boxed).child(view::col(marker).size(10.0, 10.0).slides().at_once()),
                ),
            )
        };
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.swap_by_fading();
        tree.apply(scrolled(0.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.apply(scrolled(60.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.offset(id(&tree, marker), t0), (0.0, 0.0));
    }

    #[test]
    fn reduced_motion_makes_a_slide_with_a_step() {
        let t0 = Instant::now();
        let mut tree = Tree::new(true, &Theme::dark());
        tree.apply(capsule(None, 100.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.slide_with(Duration::from_millis(350), Easing::OutBack(1.15), &[]);
        tree.apply(capsule(Some(1), 100.0), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.offset(id(&tree, row_key(2)), t0), (0.0, 0.0));
        assert!(!tree.is_animating(t0));
    }
}
