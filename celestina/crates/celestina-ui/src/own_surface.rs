//! Nodes painted on a surface of their own ([`crate::View::own_surface`]): which there are, where,
//! and what of the tree a host paints there instead of in the window (a floating panel's popup).
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::{Painter, Rect};

use crate::{
    tree::{NodeId, Scope, Tree},
    view::ViewKind,
};

/// A node the view gave a surface of its own, as it is at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OwnSurface {
    pub id: NodeId,
    /// What its surface has to hold, logical px of the tree: where it is
    /// painted and where it settles, grown to whole px.
    pub bounds: Rect,
    /// Where it is painted.
    pub card: Rect,
    /// The radius of its corners.
    pub radius: f32,
    /// Its opacity, its ancestors' included.
    pub opacity: f32,
    /// It, or what holds it, went from the view and fades out.
    pub leaving: bool,
}

/// `a` and `b` in one rect whose sides are whole px.
fn holding(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a.x.min(b.x).floor(), a.y.min(b.y).floor());
    let right = (a.x + a.w).max(b.x + b.w).ceil();
    let bottom = (a.y + a.h).max(b.y + b.h).ceil();
    Rect {
        x,
        y,
        w: right - x,
        h: bottom - y,
    }
}

impl Tree {
    /// The shown nodes with a surface of their own at `now`, in paint order,
    /// the ones fading out included. One inside another belongs to the outer
    /// one's surface and is not listed; an empty one is left out.
    #[must_use]
    pub fn own_surfaces(&self, now: Instant) -> Vec<OwnSurface> {
        let mut out = Vec::new();
        let mut stack: Vec<NodeId> = self.roots.iter().rev().copied().collect();
        while let Some(id) = stack.pop() {
            let Some(slot) = self.slot(id).filter(|s| !s.hidden()) else {
                continue;
            };
            if slot.leaving && !slot.opacity.is_animating(now) {
                continue;
            }
            if slot.own_surface {
                out.extend(self.own_surface(id, now));
            } else {
                stack.extend(slot.children.iter().rev());
            }
        }
        out
    }

    /// The node `id` as a surface of its own at `now`; `None` for a stale id
    /// and for a node with no extent.
    #[must_use]
    pub fn own_surface(&self, id: NodeId, now: Instant) -> Option<OwnSurface> {
        let slot = self.slot(id)?;
        let card = self.painted_rect(id, now);
        let bounds = holding(card, slot.rect);
        (card.w > 0.0 && card.h > 0.0).then(|| OwnSurface {
            id,
            bounds,
            card,
            radius: match slot.kind {
                ViewKind::Box { radius, .. } => radius,
                _ => 0.0,
            },
            opacity: self.effective_opacity(id, now),
            leaving: !self.is_shown(id),
        })
    }

    /// The nodes the host paints elsewhere from now on
    /// ([`Tree::paint_apart`]): [`Tree::paint`] leaves their subtrees out,
    /// and [`Tree::plates`] their plates. The whole list replaces the last.
    pub fn set_apart(&mut self, nodes: Vec<NodeId>) {
        self.apart = nodes;
    }

    /// Whether the host paints the node `id` elsewhere.
    #[must_use]
    pub fn is_apart(&self, id: NodeId) -> bool {
        self.apart.contains(&id)
    }

    /// Paints the node `id` and its subtree alone, where the tree puts them
    /// and at the opacity its ancestors give it. Nothing is behind it on its
    /// surface: no box of it frosts.
    pub fn paint_apart(&mut self, painter: &mut Painter, now: Instant, id: NodeId) {
        let theme = self.shape(painter, now);
        let parent = self.slot(id).and_then(|s| s.parent);
        let base = parent.map_or((0.0, 0.0), |parent| self.slide_of(parent, now));
        painter.push_state();
        painter.opacity(parent.map_or(1.0, |parent| self.effective_opacity(parent, now)));
        let visits = self.walk(Scope::Only(id));
        self.paint_visits(painter, now, &theme, &visits, base, None, None, true);
        painter.pop_state();
    }

    /// The plates inside the node `id`, as [`Tree::plates`] gives the
    /// window's.
    #[must_use]
    pub fn plates_apart(&self, id: NodeId, now: Instant) -> Vec<(Rect, f32)> {
        self.plates_under(vec![(id, None)], now)
    }

    /// Whether the glass plate `id` lies on the frost of a box painted in the
    /// window: the compositor's plates are under the window, so it is drawn
    /// as a card there.
    pub(crate) fn on_frost(&self, id: NodeId) -> bool {
        let mut at = Some(id);
        while let Some(slot) = at.and_then(|id| self.slot(id)) {
            if at.is_some_and(|id| self.is_apart(id)) {
                return false;
            }
            if slot.frosted {
                return true;
            }
            at = slot.parent;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use celestina_paint::{Rect, Role, Theme};

    use super::holding;
    use crate::{
        testing::{fake_measure, id, AVAILABLE},
        tree::{Scope, Visit},
        view, Key, NodeId, Tree, View,
    };

    fn key(name: &'static str) -> Key {
        Key::named(name)
    }

    fn plate(name: &'static str) -> View {
        view::col(key(name))
            .fill(Role::Card)
            .radius(12.0)
            .size(80.0, 30.0)
            .glass_plate()
    }

    /// A window with a plate, and a panel over it with one of its own.
    fn window(panel: Option<(f32, f32)>) -> View {
        let panel = panel.map(|(w, h)| {
            view::col(key("panel"))
                .haze(20.0)
                .own_surface()
                .absolute(300.0, 40.0)
                .size(w, h)
                .padding(10.0)
                .child(plate("inner"))
        });
        view::col(key("root"))
            .size(AVAILABLE.0, AVAILABLE.1)
            .child(plate("outer"))
            .children(panel)
    }

    fn laid_out(view: View, now: Instant) -> Tree {
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(view, now);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree
    }

    /// The nodes a frame of the window paints.
    fn painted(tree: &Tree) -> Vec<NodeId> {
        tree.without(tree.walk(Scope::All), &[])
            .into_iter()
            .filter_map(|visit| match visit {
                Visit::Enter(id) => Some(id),
                Visit::Leave(_) => None,
            })
            .collect()
    }

    #[test]
    fn a_panel_is_listed_with_whole_bounds() {
        let now = Instant::now();
        let tree = laid_out(window(Some((200.0, 100.0))), now);
        let own = tree.own_surfaces(now);
        assert_eq!(own.len(), 1);
        assert_eq!(own[0].id, id(&tree, key("panel")));
        assert_eq!((own[0].radius, own[0].leaving), (20.0, false));
        let rect = tree.rect(own[0].id);
        assert_eq!((own[0].card, own[0].bounds), (rect, rect));
        // Part way through a glide it holds where it is and where it settles.
        let gliding = Rect {
            x: rect.x - 2.5,
            ..rect
        };
        let held = holding(gliding, rect);
        assert_eq!((held.x, held.w), (rect.x - 3.0, rect.w + 3.0));
        assert!(laid_out(window(None), now).own_surfaces(now).is_empty());
    }

    #[test]
    fn the_subtree_is_not_painted_in_the_window() {
        let now = Instant::now();
        let mut tree = laid_out(window(Some((200.0, 100.0))), now);
        let (panel, inner) = (id(&tree, key("panel")), id(&tree, key("inner")));
        assert!(painted(&tree).contains(&inner), "in place until told");
        tree.set_apart(vec![panel]);
        let window = painted(&tree);
        assert!(!window.contains(&panel) && !window.contains(&inner));
        assert!(window.contains(&id(&tree, key("outer"))));
        // Still in the tree: the pointer and the keys find it.
        assert!(tree.keys_at(320.0, 60.0, now).contains(&key("inner")));
    }

    #[test]
    fn plates_of_the_subtree_only() {
        let now = Instant::now();
        let mut tree = laid_out(window(Some((200.0, 100.0))), now);
        let panel = id(&tree, key("panel"));
        let outer = vec![(tree.rect(id(&tree, key("outer"))), 12.0)];
        // In place it is frosted: its plate would lie under the window.
        assert_eq!(tree.plates(now), outer);
        assert!(tree.on_frost(id(&tree, key("inner"))));
        tree.set_apart(vec![panel]);
        assert_eq!(tree.plates(now), outer);
        assert!(!tree.on_frost(id(&tree, key("inner"))));
        assert_eq!(
            tree.plates_apart(panel, now),
            vec![(tree.rect(id(&tree, key("inner"))), 12.0)]
        );
    }

    #[test]
    fn a_panel_that_went_is_listed_until_it_has_faded() {
        let now = Instant::now();
        let mut tree = laid_out(window(Some((200.0, 100.0))), now);
        let later = now + Duration::from_secs(2);
        tree.apply(window(None), later);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert!(tree.own_surfaces(later).iter().all(|own| own.leaving));
        assert_eq!(tree.own_surfaces(later).len(), 1);
        assert!(tree
            .plates_apart(tree.own_surfaces(later)[0].id, later)
            .is_empty());
        assert!(tree.own_surfaces(later + Duration::from_secs(2)).is_empty());
    }

    #[test]
    fn a_panel_inside_a_panel_is_part_of_it() {
        let now = Instant::now();
        let inside = view::col(key("inside")).size(20.0, 20.0).own_surface();
        let outer = view::col(key("panel"))
            .size(100.0, 100.0)
            .own_surface()
            .child(inside);
        let tree = laid_out(view::col(key("root")).child(outer), now);
        let listed: Vec<Key> = tree
            .own_surfaces(now)
            .iter()
            .map(|own| tree.key_of(own.id))
            .collect();
        assert_eq!(listed, vec![key("panel")]);
    }
}
