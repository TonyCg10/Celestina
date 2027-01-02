//! Keyed reconciliation: a new `View` matched against the live nodes.
//!
//! Children are matched by key, in order, through a key → node map per
//! parent. A matched node is updated in place: its kind and style change
//! only when they differ (a text or style change marks it for layout, an
//! unchanged one does not), its opacity is retargeted, never restarted, and
//! its hover, press, focus, recoil and slide carry on. Before matching, every
//! laid-out node records its rect so `layout` can slide the ones that moved.
//! An unmatched new view is inserted fading in (0 → its opacity, `Normal`,
//! linear) unless its parent is new too; on a tree that swaps by fading it takes the
//! ladder's swap steps (a popup's reveal blurs too) and
//! fades only when something leaves in the same apply (or it asks,
//! [`View::fades_in`]); an unmatched old node is marked
//! leaving and fades out (`Exit`, linear) out of layout, then is pruned. A
//! node whose view says [`View::at_once`] does neither fade: it appears at
//! its opacity and, removed, is gone.
//! The behaviour is tested in `tests/reconcile.rs` through the public API.
#![forbid(unsafe_code)]

use std::{
    collections::{HashMap, HashSet, VecDeque},
    time::Instant,
};

use celestina_paint::TextStyle;

use crate::{
    ambient::Ambient,
    anim::{Animated, Reduced},
    curve::{Easing, Motion, LINEAR},
    field::Field,
    key::Key,
    layout::text::TextCache,
    tree::{NodeId, Slot, Tree},
    view::{View, ViewKind},
};

const EMPTY: celestina_paint::Rect = celestina_paint::Rect {
    x: 0.0,
    y: 0.0,
    w: 0.0,
    h: 0.0,
};

/// The blur sigma of a reveal's far end, logical px: what a popup, a dialog
/// or a notice sharpens from and blurs out to.
pub const SWAP_BLUR: f32 = 8.0;
/// The opacity of what a reveal brings in, over the ladder's normal step.
pub const SWAP_IN: Easing = Easing::Ramp { from: 0.2, to: 0.7 };
/// The sharpening of what a reveal brings in.
pub const SWAP_SHARPEN: Easing = Easing::Ramp { from: 0.2, to: 0.8 };

impl Tree {
    /// Reconciles the tree with `root`, a view of the whole surface, at
    /// `now`; leaving nodes whose fade has settled are pruned first.
    pub fn apply(&mut self, root: View, now: Instant) {
        self.prune(now);
        self.applied_at = now;
        for slot in self.slots.iter_mut().flatten() {
            slot.moved_from = (slot.laid_out && !slot.leaving).then_some(slot.rect);
        }
        let live = self
            .roots
            .last()
            .copied()
            .filter(|&r| self.slot(r).is_some_and(|s| !s.leaving));
        match live {
            Some(r) if self.key_of(r) == root.key => self.update(r, root, now),
            Some(r) => {
                self.leave(r, now);
                if let Some(id) = self.insert(root, None, true, now) {
                    self.roots.push(id);
                }
            }
            None => {
                // The first view appears at once; a view replacing a
                // leaving one fades in over it.
                let fade = !self.roots.is_empty() || self.fades_first;
                // A popup's first view fades in as asked, replacing nothing.
                self.replaced |= fade;
                if let Some(id) = self.insert(root, None, fade, now) {
                    self.roots.push(id);
                }
            }
        }
        // A node hidden, or under a hidden or leaving one, cannot keep the
        // focus: Enter and Space would activate something not drawn.
        if self.highlight.focused.is_some_and(|f| !self.is_shown(f)) {
            self.highlight.focused = None;
        }
        // Only a change that replaces something fades in: with nothing
        // leaving, what entered (first content, a row, a field) is shown
        // whole at once.
        let entered = std::mem::take(&mut self.entering);
        if !std::mem::take(&mut self.replaced) {
            for id in entered {
                if let Some(slot) = self.slot_mut(id) {
                    let full = slot.opacity.target();
                    slot.opacity.set(full);
                    slot.blur.set(0.0);
                }
            }
        }
        self.cut_exits = false;
    }

    /// Updates node `id` in place from `view` (same key) and reconciles
    /// its children.
    fn update(&mut self, id: NodeId, view: View, now: Instant) {
        let View {
            kind,
            style,
            interactive,
            focusable,
            hover_only,
            label,
            clip,
            scroll_edges,
            opacity,
            rotation,
            zoom,
            still,
            slides,
            carries,
            frosted,
            liquid,
            own_surface,
            eases_height,
            ring_outset,
            ring_on,
            at_once,
            opacity_now,
            blur_now,
            plate,
            glass_plate,
            tile,
            children,
            ..
        } = view;
        let normal = self.duration(Motion::Normal);
        let slow = self.duration(Motion::Slow);
        let turn = Easing::OutBack(self.overshoot);
        let leave_time = self.reveal_out();
        let spatial = self.spatial();
        let reduced = self.reduced_motion;
        let Some(slot) = self.slot_mut(id) else {
            return;
        };
        let taffy_id = slot.taffy;
        // A key that returns while leaving is revived where it is, and
        // sharpens again if it had begun to blur out.
        slot.leaving = false;
        slot.blur_now = blur_now;
        match blur_now {
            Some(px) => slot.blur.set(px),
            None => slot
                .blur
                .animate_to(0.0, leave_time, LINEAR, now, Reduced::Opacity),
        }
        let mut relayout = false;
        if slot.kind != kind {
            relayout = measure_changed(&slot.kind, &kind);
            match (&slot.kind, &kind) {
                // The same field keeps its text, cursor and selection.
                (ViewKind::Field { id: a, .. }, ViewKind::Field { id: b, .. }) if a == b => {}
                (_, ViewKind::Field { .. }) => slot.field = Some(Field::new()),
                _ => slot.field = None,
            }
            match (&slot.kind, &kind) {
                (ViewKind::Editor { id: a, .. }, ViewKind::Editor { id: b, .. }) if a == b => {}
                (_, ViewKind::Editor { .. }) => slot.editor = Some(Box::default()),
                _ => slot.editor = None,
            }
            if text_changed(&slot.kind, &kind) {
                slot.run = None;
                slot.cut = None;
                slot.text.clear();
            }
            slot.ambient.follow(&slot.kind, &kind, reduced, slow, now);
            slot.kind = kind;
        }
        let restyle = slot.style != style;
        if restyle {
            slot.style = style.clone();
        }
        slot.interactive = interactive;
        slot.focusable = focusable;
        slot.hover_only = hover_only;
        slot.label = label;
        slot.clip = clip;
        slot.scroll_edges = scroll_edges;
        slot.still = still;
        slot.slides = slides;
        slot.carries = carries;
        slot.frosted = frosted;
        slot.liquid = liquid;
        slot.own_surface = own_surface;
        slot.eases_height = eases_height;
        slot.ring_outset = ring_outset;
        slot.ring_on = ring_on;
        slot.at_once = at_once;
        slot.plate = plate;
        slot.glass_plate = glass_plate;
        slot.tile = tile;
        if opacity_now {
            slot.opacity.set(opacity);
        } else {
            slot.opacity
                .animate_to(opacity, normal, LINEAR, now, Reduced::Opacity);
        }
        slot.rotation.animate_to(rotation, slow, turn, now, spatial);
        slot.zoom.animate_to(zoom, slow, turn, now, spatial);
        if restyle {
            let r = self.taffy.set_style(taffy_id, style);
            self.checked("restyle a node", r);
            self.dirty = true;
        } else if relayout {
            let r = self.taffy.mark_dirty(taffy_id);
            self.checked("mark a node for layout", r);
            self.dirty = true;
        }
        if !focusable && self.highlight.focused == Some(id) {
            self.highlight.focused = None;
        }
        self.reconcile_children(id, children, now);
    }

    /// Matches `views` against `parent`'s children by key.
    fn reconcile_children(&mut self, parent: NodeId, views: Vec<View>, now: Instant) {
        let Some(slot) = self.slot_mut(parent) else {
            return;
        };
        let old = std::mem::take(&mut slot.children);
        let parent_taffy = slot.taffy;
        // Read before the children update: one that is renewed leaves this
        // list on its own.
        let read = self.taffy.children(parent_taffy);
        let before = self
            .checked("read a node's children", read)
            .unwrap_or_default();
        let mut by_key: HashMap<Key, VecDeque<NodeId>> = HashMap::new();
        for &c in &old {
            by_key.entry(self.key_of(c)).or_default().push_back(c);
        }
        let mut next = Vec::with_capacity(views.len().max(old.len()));
        for view in views {
            match by_key.get_mut(&view.key).and_then(VecDeque::pop_front) {
                Some(c) => {
                    self.update(c, view, now);
                    next.push(c);
                }
                None => {
                    if let Some(c) = self.insert(view, Some(parent), true, now) {
                        next.push(c);
                    }
                }
            }
        }
        let kept: HashSet<NodeId> = next.iter().copied().collect();
        for (i, &c) in old.iter().enumerate() {
            if !kept.contains(&c) {
                self.leave(c, now);
                next.insert(i.min(next.len()), c);
            }
        }
        let live: Vec<taffy::NodeId> = next
            .iter()
            .filter_map(|&c| self.slot(c).filter(|s| !s.leaving).map(|s| s.taffy))
            .collect();
        let parent_taffy = if before.iter().any(|c| !live.contains(c)) {
            let Some(fresh) = self.renew(parent) else {
                return;
            };
            fresh
        } else {
            parent_taffy
        };
        let current = self.taffy.children(parent_taffy);
        if self.checked("read a node's children", current).as_ref() != Some(&live) {
            let r = self.taffy.set_children(parent_taffy, &live);
            self.checked("set a node's children", r);
            self.dirty = true;
        }
        if let Some(slot) = self.slot_mut(parent) {
            slot.children = next;
        }
    }

    /// Adds `view` and its subtree under `parent` (a root when `None`);
    /// `fade` starts it at opacity 0, unless the view is
    /// [`View::at_once`]. `None` when the layout engine refuses the node
    /// (recorded as the tree's fault).
    fn insert(
        &mut self,
        view: View,
        parent: Option<NodeId>,
        fade: bool,
        now: Instant,
    ) -> Option<NodeId> {
        let View {
            key,
            kind,
            style,
            interactive,
            focusable,
            hover_only,
            label,
            clip,
            scroll_edges,
            opacity: target,
            rotation,
            zoom,
            still,
            slides,
            carries,
            frosted,
            liquid,
            own_surface,
            eases_height,
            ring_outset,
            ring_on,
            at_once,
            fades_in,
            opacity_now: _,
            blur_now,
            plate,
            glass_plate,
            tile,
            children,
        } = view;
        let field = matches!(kind, ViewKind::Field { .. }).then(Field::new);
        let editor = matches!(kind, ViewKind::Editor { .. }).then(Box::default);
        let fade = fade && !at_once;
        let id = self.next_id();
        let r = self.taffy.new_leaf_with_context(style.clone(), id);
        let taffy = self.checked("create a node", r)?;
        let mut opacity = Animated::new(if fade { 0.0 } else { target });
        let mut blur = Animated::new(0.0);
        if fade && self.swaps && (self.reveals || fades_in) {
            let time = self.duration(Motion::Normal);
            opacity.animate_to(target, time, SWAP_IN, now, Reduced::Opacity);
            if !self.reduced_motion && blur_now.is_none() {
                blur.set(SWAP_BLUR);
                blur.animate_to(0.0, time, SWAP_SHARPEN, now, Reduced::Opacity);
            }
        } else if fade && self.swaps {
            opacity.animate_to(target, self.swap_in(), LINEAR, now, Reduced::Opacity);
        } else if fade {
            let normal = self.duration(Motion::Normal);
            opacity.animate_to(target, normal, LINEAR, now, Reduced::Opacity);
        }
        if let Some(px) = blur_now {
            blur.set(px);
        }
        if fade && self.swaps && !fades_in {
            self.entering.push(id);
        }
        let ambient = Ambient::new(&kind, self.reduced_motion, now);
        let slot = Slot {
            key,
            kind,
            style,
            interactive,
            focusable,
            hover_only,
            label,
            clip,
            scroll_edges,
            opacity,
            blur,
            blur_now,
            scale: Animated::new(1.0),
            rotation: Animated::new(rotation),
            zoom: Animated::new(zoom),
            still,
            slides,
            carries,
            frosted,
            liquid,
            own_surface,
            eases_height,
            ring_outset,
            ring_on,
            at_once,
            popped: fades_in,
            plate,
            glass_plate,
            tile,
            offset_x: Animated::new(0.0),
            offset_y: Animated::new(0.0),
            lag_h: Animated::new(0.0),
            lag_w: Animated::new(0.0),
            leaving: false,
            taffy,
            parent,
            children: Vec::new(),
            rect: EMPTY,
            laid_out: false,
            moved_from: None,
            prev_w: None,
            inner_w: 0.0,
            shown: 0,
            run: None,
            cut: None,
            text: TextCache::default(),
            ambient,
            field,
            editor,
        };
        let id = self.alloc(slot);
        let mut kids = Vec::with_capacity(children.len());
        for child in children {
            if let Some(c) = self.insert(child, Some(id), false, now) {
                kids.push(c);
            }
        }
        let twins: Vec<taffy::NodeId> = kids
            .iter()
            .filter_map(|&c| self.slot(c).map(|s| s.taffy))
            .collect();
        if !twins.is_empty() {
            let r = self.taffy.set_children(taffy, &twins);
            self.checked("set a new node's children", r);
        }
        if let Some(slot) = self.slot_mut(id) {
            slot.children = kids;
        }
        self.dirty = true;
        Some(id)
    }

    /// Gives `id` a new layout node in place of its own, with no children
    /// yet; the caller sets them, and a parent's reconcile puts the new node
    /// among its own. Needed whenever a child leaves the layout: taffy 0.15
    /// records a node's absolutely placed children on it and does not clear
    /// the record when the node is left with none, or is hidden, so rounding
    /// the layout reads a node that is gone and panics.
    fn renew(&mut self, id: NodeId) -> Option<taffy::NodeId> {
        let slot = self.slot(id)?;
        let (old, style) = (slot.taffy, slot.style.clone());
        let r = self.taffy.new_leaf_with_context(style, id);
        let fresh = self.checked("renew a node", r)?;
        let r = self.taffy.remove(old);
        self.checked("remove a renewed node", r);
        if let Some(slot) = self.slot_mut(id) {
            slot.taffy = fresh;
        }
        self.dirty = true;
        Some(fresh)
    }

    /// Marks `id` leaving: it fades out (at once after [`Tree::cut_exits`]
    /// or for a [`View::at_once`] node) and drops out of layout (its
    /// parent's taffy children are rebuilt by the caller), hit-test and
    /// focus; a focus inside it is dropped now.
    fn leave(&mut self, id: NodeId, now: Instant) {
        let (exit, cut) = (self.duration(Motion::Exit), self.cut_exits);
        let (swaps, reduced) = (self.swaps, self.reduced_motion);
        let reveals = self.reveals;
        let (swap_out, reveal_out) = (self.swap_out(), self.reveal_out());
        self.replaced |= self
            .slot(id)
            .is_some_and(|s| !s.leaving && !s.at_once && !cut);
        if let Some(slot) = self
            .slot(id)
            .filter(|s| s.slides && s.laid_out && !s.leaving)
        {
            self.handed.push((slot.key, slot.rect));
        }
        if let Some(slot) = self.slot_mut(id) {
            slot.leaving = true;
            if cut || slot.at_once {
                slot.opacity.set(0.0);
            } else if swaps && (reveals || slot.popped) {
                slot.opacity
                    .animate_to(0.0, reveal_out, LINEAR, now, Reduced::Opacity);
                if !reduced && slot.blur_now.is_none() {
                    slot.blur
                        .animate_to(SWAP_BLUR, reveal_out, LINEAR, now, Reduced::Opacity);
                }
            } else if swaps {
                slot.opacity
                    .animate_to(0.0, swap_out, LINEAR, now, Reduced::Opacity);
            } else {
                slot.opacity
                    .animate_to(0.0, exit, LINEAR, now, Reduced::Opacity);
            }
        }
        if self
            .highlight
            .focused
            .is_some_and(|f| self.is_within(f, id))
        {
            self.highlight.focused = None;
        }
    }
}

/// Whether going from `old` to `new` changes the node's measured size.
fn measure_changed(old: &ViewKind, new: &ViewKind) -> bool {
    match (old, new) {
        (ViewKind::Box { .. }, ViewKind::Box { .. }) => false,
        (ViewKind::Image { .. }, ViewKind::Image { .. }) => false,
        // A picture is as large as the view makes it, whatever it shows.
        (ViewKind::Picture { .. }, ViewKind::Picture { .. }) => false,
        // A slider's height is the theme's; its level moves nothing.
        (ViewKind::Slider(_), ViewKind::Slider(_)) => false,
        // An editor is as large as the view makes it.
        (ViewKind::Editor { .. }, ViewKind::Editor { .. }) => false,
        // A shade is as large as the view makes it, whatever its stops.
        (ViewKind::Shade { .. }, ViewKind::Shade { .. }) => false,
        // Waves and a marquee are as large as the view makes them.
        (ViewKind::Waves { .. }, ViewKind::Waves { .. }) => false,
        (ViewKind::Marquee { .. }, ViewKind::Marquee { .. }) => false,
        // A drawing is as large as the view makes it, whatever it draws.
        (ViewKind::Draw { .. }, ViewKind::Draw { .. }) => false,
        (ViewKind::PointerArea(_), ViewKind::PointerArea(_)) => false,
        (ViewKind::RawArea, ViewKind::RawArea) => false,
        (ViewKind::Icon { size: a, .. }, ViewKind::Icon { size: b, .. }) => a != b,
        (
            ViewKind::Text {
                text: ta,
                style: sa,
                max_width: ma,
                fit: fa,
            },
            ViewKind::Text {
                text: tb,
                style: sb,
                max_width: mb,
                fit: fb,
            },
        ) => ta != tb || ma != mb || fa != fb || shaped_apart(sa, sb),
        (
            ViewKind::Field {
                placeholder: pa,
                style: sa,
                ..
            },
            ViewKind::Field {
                placeholder: pb,
                style: sb,
                ..
            },
        ) => pa != pb || shaped_apart(sa, sb),
        _ => true,
    }
}

/// Whether the two styles shape a text differently (the colour role is applied
/// at draw time and does not count).
fn shaped_apart(a: &TextStyle, b: &TextStyle) -> bool {
    a.size != b.size || a.weight != b.weight || a.tabular != b.tabular
}

/// Whether the shaped run of a `Text` node, of a `Marquee` or of the
/// placeholder of a `Field` is stale.
fn text_changed(old: &ViewKind, new: &ViewKind) -> bool {
    match (old, new) {
        (
            ViewKind::Marquee {
                text: ta,
                style: sa,
                ..
            },
            ViewKind::Marquee {
                text: tb,
                style: sb,
                ..
            },
        ) => ta != tb || shaped_apart(sa, sb),
        (ViewKind::Text { .. }, ViewKind::Text { .. })
        | (ViewKind::Field { .. }, ViewKind::Field { .. }) => measure_changed(old, new),
        _ => true,
    }
}
