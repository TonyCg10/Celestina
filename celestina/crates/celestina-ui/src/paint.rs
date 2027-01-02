//! The paint walk: the tree drawn through the `Painter` in paint order,
//! each node translated by its slide offset, scaled by its recoil about its
//! centre and faded by its opacity, scoped to its subtree.
//!
//! The painter has no translate, so the walk carries the accumulated slide
//! of the ancestors and adds it to every rect it draws; the recoil scale is
//! a painter transform pushed per node, so a child's slide happens inside
//! its parent's scale.
//!
//! A clipping box clips its subtree to its rounded rect. The painter keeps
//! exact rounded corners only for the first clip, or for a clip whose rect
//! contains the current one under the same transform; a nested clip that
//! does not contain its parent's falls back to a plain rectangle (Task 7's
//! `push_clip`). Hit-testing clips to the rectangles in every case.
#![forbid(unsafe_code)]

use std::time::Instant;

use celestina_paint::{Color, Painter, Rect, Role, Seg, ShapePath, Theme};

use crate::{
    ambient::{paint_marquee, paint_waves},
    highlight::{
        box_fill, box_hairline, box_wash, focus_ring, focus_ring_outside, gliding_inks, Plate,
        FOCUS_WIDTH, HAIRLINE_WIDTH,
    },
    slider::{self, SliderPaint},
    tree::{intersect, NodeId, Scope, Slot, Tree, Visit},
    view::{unit, DrawPart, DrawShape, Ink, ShadeAxis, TextFit, Tile, ViewKind},
    Key,
};

/// The alpha the accent is painted at behind selected text: a wash that
/// leaves the text readable in both schemes.
const SELECTION_ALPHA: f32 = 0.35;
/// The most stops a shade draws.
const SHADE_STOPS: usize = 8;
/// A box outline's width, logical px.
pub(crate) const STROKE_WIDTH: f32 = 1.0;
/// The text caret's width, and the preedit underline's thickness, in
/// logical px.
const CARET_WIDTH: f32 = 1.5;
const UNDERLINE_WIDTH: f32 = 1.0;
/// The blur of what a frosted box shows behind it: the Haze's sigma.
const FROST_SIGMA: f32 = celestina_tokens::generated::haze::SIGMA;
/// Below this sigma, logical px, a swapping node is painted plainly.
const MIN_SWAP_BLUR: f32 = 0.05;

impl Tree {
    /// Paints the tree in `paint_order` at `now`. Per node: its slide as a
    /// translate, its recoil scale about its centre and its opacity, scoped
    /// to its subtree; a clip after its own fill; the focus ring on top of
    /// its children (a text field shows its caret instead). Leaving nodes whose fade settled are pruned first.
    pub fn paint(&mut self, painter: &mut Painter, now: Instant) {
        self.paint_scoped(painter, now, Scope::All, &[]);
    }

    /// [`Tree::paint`] with the subtrees of the nodes keyed in `hidden` painted
    /// by nobody: the rest of the walk is unchanged and the node keeps its
    /// place in the layout. The tray's windows paint their rows blurred
    /// apart from the rest with it and [`Tree::paint_node`].
    pub fn paint_hiding(&mut self, painter: &mut Painter, now: Instant, hidden: &[Key]) {
        self.paint_scoped(painter, now, Scope::All, hidden);
    }

    /// Paints the node keyed `key` and its subtree alone, where the whole
    /// walk would put them (its ancestors' slides apply). Nothing for a key
    /// the tree does not have.
    pub fn paint_node(&mut self, painter: &mut Painter, now: Instant, key: Key) {
        let Some(id) = self.node_by_key(key) else {
            return;
        };
        self.paint_scoped(painter, now, Scope::Only(id), &[]);
    }

    /// Paints what is inside the node `id` alone (its children's subtrees,
    /// not its own box), even while `id` is hidden (out of the layout, at
    /// the rects it was last laid out at): a piece that fades out of or into
    /// its slot is drawn so, by whoever owns its fade. The slides of its
    /// ancestors still shift it.
    pub fn paint_inside(&mut self, painter: &mut Painter, now: Instant, id: NodeId) {
        self.paint_scoped(painter, now, Scope::Inside(id), &[]);
    }

    /// Whether the focus ring is drawn around node `id`, keyed `key`: the
    /// focused node's own ring, or the one it sends to the node keyed its
    /// [`crate::View::ring_on`]; none until Tab shows it, nor after a pointer
    /// press. A focused field or editor shows its caret instead: it holds
    /// the focus whenever its surface takes typing, not only after a key.
    #[must_use]
    pub fn rings(&self, id: NodeId, key: Key) -> bool {
        let h = self.highlight;
        let Some(focused) = h.focused.filter(|_| h.ring_shown) else {
            return false;
        };
        let Some(slot) = self.slot(focused) else {
            return false;
        };
        if matches!(slot.kind, ViewKind::Field { .. } | ViewKind::Editor { .. }) {
            return false;
        }
        match slot.ring_on {
            Some(target) => target == key,
            None => focused == id,
        }
    }

    /// The fill and the wash the walk draws for the box `id` now: the pointer
    /// lift of the highlight, none while the box is held quiet
    /// ([`Tree::set_held`]). `(None, None)` for a stale id or a node that is
    /// not a box.
    #[must_use]
    pub fn box_roles(&self, id: NodeId) -> (Option<Role>, Option<Role>) {
        let Some(slot) = self.slot(id) else {
            return (None, None);
        };
        let ViewKind::Box { fill, .. } = &slot.kind else {
            return (None, None);
        };
        let h = self.highlight;
        let quiet = self.held_of(slot.key).is_some_and(|held| held.quiet);
        // A bubble lightens whole.
        let quiet = quiet || slot.tile == Some(Tile::Bubble);
        let (hovered, pressed) = (
            !quiet && h.hovered == Some(id),
            !quiet && h.pressed == Some(id),
        );
        (
            box_fill(*fill, slot.plate, slot.interactive, hovered, pressed),
            box_wash(*fill, slot.plate, slot.interactive, hovered, pressed),
        )
    }

    /// The fill and wash inks of the interactive box `id` on a swapping
    /// tree, its lift gliding ([`gliding_inks`]); `None` where
    /// [`Tree::box_roles`] holds: another tree, a box held quiet, one not
    /// interactive.
    fn gliding_lift(&self, id: NodeId, now: Instant) -> Option<(Option<Ink>, Option<Ink>)> {
        let slot = self.slot(id)?;
        let ViewKind::Box { fill, .. } = &slot.kind else {
            return None;
        };
        let quiet = self.held_of(slot.key).is_some_and(|held| held.quiet);
        let amounts = self
            .lift_at(id, now)
            .filter(|_| slot.interactive && !quiet)?;
        Some(gliding_inks(*fill, slot.plate, amounts))
    }

    /// The hairline the walk strokes inside the box `id` now
    /// ([`box_hairline`]): its level's, from the fill [`Tree::box_roles`]
    /// shows. `None` for a stale id or a node that is not a box.
    #[must_use]
    pub fn box_hairline(&self, id: NodeId) -> Option<Role> {
        let slot = self.slot(id)?;
        let ViewKind::Box { stroke, .. } = &slot.kind else {
            return None;
        };
        let (shown, _) = self.box_roles(id);
        box_hairline(shown, slot.plate, slot.interactive, stroke.is_some())
    }

    /// Whether the walk paints a Haze for the box `id`: it has one and
    /// nobody took it over ([`Tree::set_glassless`]). `false` for a stale id
    /// or a node that is not a box.
    #[must_use]
    pub fn paints_haze(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|slot| {
            matches!(slot.kind, ViewKind::Box { haze: true, .. })
                && !self.glassless.contains(&slot.key)
        })
    }

    /// The node `id`'s rect as it is painted at `now`: its layout rect moved
    /// by its slide and its ancestors', or the rect [`Tree::set_extent`] gave
    /// it. An empty rect for a stale id.
    #[must_use]
    pub fn painted_rect(&self, id: NodeId, now: Instant) -> Rect {
        let Some(slot) = self.slot(id) else {
            return Rect {
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 0.0,
            };
        };
        if slot.leaving {
            return slot.rect;
        }
        self.extent_of(slot.key)
            .unwrap_or_else(|| translated(drawn(slot, now), self.slide_of(id, now)))
    }

    /// What of node `id` shows at `now`: its painted rect cut to the rects of
    /// its clipping ancestors. `None` for a stale or hidden node, one under a
    /// hidden node, or one cut to nothing.
    #[must_use]
    pub fn visible_rect(&self, id: NodeId, now: Instant) -> Option<Rect> {
        let mut rect = self.painted_rect(id, now);
        if self.slot(id)?.hidden() {
            return None;
        }
        let mut up = self.slot(id)?.parent;
        while let Some(parent) = up {
            let slot = self.slot(parent)?;
            if slot.hidden() {
                return None;
            }
            if slot.clip {
                rect = intersect(rect, self.painted_rect(parent, now));
            }
            up = slot.parent;
        }
        (rect.w > 0.0 && rect.h > 0.0).then_some(rect)
    }

    /// Whether the node clips its children to its rect.
    #[must_use]
    pub fn clips(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|s| s.clip)
    }

    /// The radius the node's own corners are drawn with (0 for a node with
    /// square corners or none).
    #[must_use]
    pub fn corner_radius(&self, id: NodeId) -> f32 {
        self.slot(id).map_or(0.0, |s| match &s.kind {
            ViewKind::Box { radius, .. }
            | ViewKind::Picture { radius, .. }
            | ViewKind::Shade { radius, .. }
            | ViewKind::Draw { radius, .. } => *radius,
            _ => 0.0,
        })
    }

    /// Whether the node draws anything of its own (a fill, an outline, the
    /// haze, text, a picture) rather than only holding children or taking
    /// the pointer.
    #[must_use]
    pub fn paints(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|s| match &s.kind {
            ViewKind::Box {
                fill, stroke, haze, ..
            } => fill.is_some() || stroke.is_some() || *haze || s.liquid,
            ViewKind::Text { text, .. } => !text.is_empty(),
            ViewKind::PointerArea(_) => false,
            _ => true,
        })
    }

    /// The rect set for the box `key`, if one is.
    fn extent_of(&self, key: Key) -> Option<Rect> {
        self.extents
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, r)| *r)
    }

    /// The children of `id` that are not leaving, in order, each with its
    /// key, the rect it is painted at `now` and whether it is hidden (out of
    /// the layout: the rect is then where it was, not where it is drawn).
    #[must_use]
    pub fn painted_children(&self, id: NodeId, now: Instant) -> Vec<(Key, Rect, bool)> {
        let Some(slot) = self.slot(id) else {
            return Vec::new();
        };
        let base = self.slide_of(id, now);
        slot.children
            .iter()
            .filter_map(|&c| self.slot(c).filter(|s| !s.leaving).map(|s| (c, s)))
            .map(|(c, s)| {
                let own = self.offset(c, now);
                let shift = (base.0 + own.0, base.1 + own.1);
                (s.key, translated(s.rect, shift), s.hidden())
            })
            .collect()
    }

    /// Drops what has faded out and shapes the text a walk at `now` draws;
    /// the theme to draw it with.
    pub(crate) fn shape(&mut self, painter: &mut Painter, now: Instant) -> Theme {
        self.prune(now);
        let dpr = self.dpr;
        for slot in self.slots.iter_mut().flatten() {
            match &slot.kind {
                ViewKind::Text {
                    text,
                    style,
                    max_width,
                    fit,
                } => {
                    // A hidden text has no box to shape for.
                    if slot.laid_out && slot.run.is_none() {
                        let (shown, wrap) = slot.text.painted(text, *fit, *max_width);
                        let text = painter.text();
                        slot.run = Some(match fit {
                            TextFit::WrapMiddle { .. } => {
                                text.layout_centred(shown, style, wrap, dpr)
                            }
                            _ => text.layout(shown, style, wrap, dpr),
                        });
                    }
                }
                ViewKind::Field {
                    placeholder, style, ..
                } => {
                    if slot.run.is_none() {
                        slot.run = Some(painter.text().layout(placeholder, style, None, dpr));
                    }
                    if let Some(field) = &mut slot.field {
                        field.shape(painter.text(), style, dpr);
                        field.reveal_caret(slot.rect.w);
                    }
                }
                ViewKind::Editor { style, .. } => {
                    if let Some(editor) = &mut slot.editor {
                        editor.set_reach(painter.theme().scroll_edge.reach());
                        editor.prepare(painter.text(), (slot.rect.w, slot.rect.h), style, dpr);
                    }
                }
                _ => {}
            }
        }
        self.shape_marquees(painter.text(), dpr);
        painter.theme().clone()
    }

    pub(crate) fn paint_scoped(
        &mut self,
        painter: &mut Painter,
        now: Instant,
        scope: Scope,
        hidden: &[Key],
    ) {
        let theme = self.shape(painter, now);
        let base = match scope {
            Scope::Inside(root) => self.slide_of(root, now),
            Scope::Only(id) => self
                .slot(id)
                .and_then(|s| s.parent)
                .map_or((0.0, 0.0), |parent| self.slide_of(parent, now)),
            _ => (0.0, 0.0),
        };
        let visits = self.without(self.walk(scope), hidden);
        self.paint_visits(painter, now, &theme, &visits, base, None, None, false);
    }

    /// Paints `visits` from the slide `base`. A node swapping in or out
    /// ([`Slot::blur`]) is painted with its subtree through a blurred layer,
    /// unless it is `layered`, the one whose layer this walk already is. A
    /// frosted node first paints the window behind it blurred, unless this
    /// walk is `frosting`, painting that.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn paint_visits(
        &self,
        painter: &mut Painter,
        now: Instant,
        theme: &Theme,
        visits: &[Visit],
        base: (f32, f32),
        layered: Option<NodeId>,
        edged: Option<NodeId>,
        frosting: bool,
    ) {
        let mut shifts: Vec<(f32, f32)> = vec![base];
        let mut i = 0;
        while i < visits.len() {
            match visits[i] {
                Visit::Enter(id) => {
                    let base = shifts.last().copied().unwrap_or((0.0, 0.0));
                    let own = self.offset(id, now);
                    // A node that left fades where it was drawn: the slide of
                    // the ancestors that move because it left does not carry
                    // its frozen rect.
                    let shift = if self.slot(id).is_some_and(|s| s.leaving) {
                        (0.0, 0.0)
                    } else {
                        (base.0 + own.0, base.1 + own.1)
                    };
                    let sigma = self.slot(id).map_or(0.0, |s| s.blur.value(now));
                    let end = visits[i..]
                        .iter()
                        .position(|v| *v == Visit::Leave(id))
                        .map(|n| i + n);
                    if let (Some(end), Some(slot)) = (end, self.slot(id)) {
                        if let Some((window, radius, hidden)) = self
                            .edge_window(slot, now, base)
                            .filter(|_| edged != Some(id))
                        {
                            painter.soft_scroll(window, radius, hidden, &mut |p| {
                                self.paint_visits(
                                    p,
                                    now,
                                    theme,
                                    &visits[i..=end],
                                    base,
                                    layered,
                                    Some(id),
                                    frosting,
                                );
                            });
                            i = end + 1;
                            continue;
                        }
                        // A frosted node fades plainly: its frost is a layer
                        // already, and a layer inside a layer draws plainly.
                        if layered != Some(id)
                            && sigma >= MIN_SWAP_BLUR
                            && (frosting || !slot.frosted)
                        {
                            let rect = blur_reach(translated(drawn(slot, now), shift), sigma);
                            painter.layer(rect, sigma, &mut |p| {
                                self.paint_visits(
                                    p,
                                    now,
                                    theme,
                                    &visits[i..=end],
                                    base,
                                    Some(id),
                                    edged,
                                    frosting,
                                );
                            });
                            i = end + 1;
                            continue;
                        }
                    }
                    shifts.push(shift);
                    if let Some(slot) = self.slot(id).filter(|s| s.frosted && !frosting) {
                        self.paint_frost(
                            painter,
                            now,
                            theme,
                            slot,
                            translated(drawn(slot, now), shift),
                        );
                    }
                    self.paint_enter(id, painter, theme, shift, now);
                }
                Visit::Leave(id) => {
                    let shift = shifts.pop().unwrap_or((0.0, 0.0));
                    self.paint_leave(id, painter, theme, shift);
                }
            }
            i += 1;
        }
    }

    /// The window of the scrolled content `slot`, its corner radius and
    /// what is hidden past it: its own rect when it clips, else the
    /// parent's, at the parent's slide.
    fn edge_window(
        &self,
        slot: &Slot,
        now: Instant,
        base: (f32, f32),
    ) -> Option<(Rect, f32, (f32, f32))> {
        let hidden = slot.scroll_edges?;
        let parent = if slot.clip {
            slot
        } else {
            self.slot(slot.parent?)?
        };
        let radius = match parent.kind {
            ViewKind::Box { radius, .. } => radius,
            _ => 0.0,
        };
        Some((translated(drawn(parent, now), base), radius, hidden))
    }

    /// The window behind the frosted `slot`, at `rect`: everything else in
    /// the tree painted blurred through its rounded rect, over the opaque
    /// glass so the sharp content under it does not show through.
    fn paint_frost(
        &self,
        painter: &mut Painter,
        now: Instant,
        theme: &Theme,
        slot: &Slot,
        rect: Rect,
    ) {
        let radius = match slot.kind {
            ViewKind::Box { radius, .. } => radius,
            _ => 0.0,
        };
        let mut behind = self.without(self.walk(Scope::All), &[slot.key]);
        let reached = blur_reach(rect, FROST_SIGMA);
        painter.push_state();
        painter.opacity(slot.opacity.value(now).max(0.0));
        if slot.liquid {
            // Glass is drawn every frame over a film: only what can show
            // through it is painted again.
            behind = self.within(&behind, reached, now);
            // It sinks with the press as its glyph does ([`Tree::paint_enter`]).
            let scale = slot.scale.value(now) * slot.zoom.value(now);
            if scale != 1.0 {
                painter.scale_about(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, scale);
            }
            let drawn = painter.liquid_glass(rect, radius, &mut |p| {
                p.fill_rounded(reached, 0.0, p.color(Role::Canvas));
                self.paint_visits(p, now, theme, &behind, (0.0, 0.0), None, None, true);
            });
            if !drawn {
                painter.fill_rounded(rect, radius, painter.color(Role::MediaScrim));
            }
            painter.pop_state();
            return;
        }
        painter.push_clip(rect, radius);
        painter.fill_rounded(rect, radius, painter.color(Role::CompositorGlassFallback));
        painter.blurred(reached, FROST_SIGMA, &mut |p| {
            self.paint_visits(p, now, theme, &behind, (0.0, 0.0), None, None, true);
        });
        painter.pop_clip();
        painter.pop_state();
    }

    /// `visits` without what cannot show inside `area`: a clipping box that
    /// misses it, with its subtree, and a childless node that misses it.
    fn within(&self, visits: &[Visit], area: Rect, now: Instant) -> Vec<Visit> {
        let misses = |id: NodeId| {
            let cut = intersect(self.painted_rect(id, now), area);
            !(cut.w > 0.0 && cut.h > 0.0)
        };
        let mut out = Vec::with_capacity(visits.len());
        let mut dropped: Option<NodeId> = None;
        for (i, &v) in visits.iter().enumerate() {
            match v {
                Visit::Enter(id) if dropped.is_none() => {
                    let leaf = visits.get(i + 1) == Some(&Visit::Leave(id));
                    if (leaf || self.clips(id)) && misses(id) {
                        dropped = Some(id);
                    } else {
                        out.push(v);
                    }
                }
                Visit::Leave(id) if dropped == Some(id) => dropped = None,
                _ if dropped.is_none() => out.push(v),
                _ => {}
            }
        }
        out
    }

    /// `visits` without the subtrees of the nodes keyed in `hidden`, nor of
    /// those painted elsewhere ([`Tree::set_apart`]).
    pub(crate) fn without(&self, visits: Vec<Visit>, hidden: &[Key]) -> Vec<Visit> {
        if hidden.is_empty() && self.apart.is_empty() {
            return visits;
        }
        let mut inside: Option<NodeId> = None;
        let mut out = Vec::with_capacity(visits.len());
        for v in visits {
            match v {
                Visit::Enter(id) => {
                    let out_of_it =
                        self.is_apart(id) || self.slot(id).is_some_and(|s| hidden.contains(&s.key));
                    if inside.is_none() && out_of_it {
                        inside = Some(id);
                    }
                    if inside.is_none() {
                        out.push(v);
                    }
                }
                Visit::Leave(id) => {
                    if inside == Some(id) {
                        inside = None;
                    } else if inside.is_none() {
                        out.push(v);
                    }
                }
            }
        }
        out
    }

    /// The accumulated slide of `id` and its ancestors.
    pub(crate) fn slide_of(&self, id: NodeId, now: Instant) -> (f32, f32) {
        let mut sum = (0.0, 0.0);
        let mut at = Some(id);
        while let Some(n) = at {
            let own = self.offset(n, now);
            sum = (sum.0 + own.0, sum.1 + own.1);
            at = self.slot(n).and_then(|s| s.parent);
        }
        sum
    }

    fn paint_enter(
        &self,
        id: NodeId,
        painter: &mut Painter,
        theme: &Theme,
        shift: (f32, f32),
        now: Instant,
    ) {
        painter.push_state();
        let Some(slot) = self.slot(id) else {
            return;
        };
        let rect = self
            .extent_of(slot.key)
            .unwrap_or_else(|| translated(drawn(slot, now), shift));
        // A row's recoil sinks the plate behind it alone; what the row
        // shows holds still (DESIGN §7). Anything else sinks whole.
        let recoil = slot.scale.value(now);
        let (scale, plate) = if slot.plate == Plate::Row {
            (slot.zoom.value(now), scaled_about_centre(rect, recoil))
        } else {
            (recoil * slot.zoom.value(now), rect)
        };
        if scale != 1.0 {
            painter.scale_about(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, scale);
        }
        let turn = slot.rotation.value(now);
        if turn != 0.0 {
            painter.rotate_about(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0, turn);
        }
        let opacity = slot.opacity.value(now);
        if opacity < 1.0 {
            painter.opacity(opacity.max(0.0));
        }
        match &slot.kind {
            ViewKind::Box {
                fill,
                stroke,
                stroke_width,
                radius,
                ..
            } => {
                // What lies on the liquid is inked; a filled box is a plate or
                // a control, and what it holds is not.
                if self.paints_haze(id) {
                    painter.haze(rect, *radius);
                    painter.set_ink(true);
                } else if slot.liquid {
                    painter.set_glass_ink();
                } else if fill.is_some() {
                    painter.set_ink(false);
                }
                let (shown, wash) = self.box_roles(id);
                let (fill, wash_ink) = match self.gliding_lift(id, now) {
                    Some(inks) => inks,
                    None => (shown.map(Ink::of), wash.map(Ink::of)),
                };
                // The compositor draws a plate: no fill, its hard edge only.
                let compositor_plate = self
                    .plate_edge
                    .filter(|_| slot.glass_plate && !self.on_frost(id));
                if let Some(ink) = fill.filter(|_| compositor_plate.is_none()) {
                    painter.fill_rounded(plate, *radius, ink_color(|r| painter.color(r), ink));
                }
                if let Some(ink) = wash_ink.filter(|_| compositor_plate.is_none()) {
                    painter.fill_rounded(plate, *radius, ink_color(|r| painter.color(r), ink));
                }
                if let Some(color) = compositor_plate {
                    let width = if stroke.is_some() {
                        *stroke_width
                    } else {
                        HAIRLINE_WIDTH
                    };
                    let (edge, radius) = stroke_edge(plate, *radius, width);
                    painter.stroke_rounded(edge, radius, width, color);
                } else if let Some(role) = stroke {
                    let (edge, radius) = stroke_edge(plate, *radius, *stroke_width);
                    painter.stroke_rounded(edge, radius, *stroke_width, painter.color(*role));
                } else if let Some(role) = self.box_hairline(id) {
                    let (edge, radius) = stroke_edge(plate, *radius, HAIRLINE_WIDTH);
                    painter.stroke_rounded(edge, radius, HAIRLINE_WIDTH, painter.color(role));
                }
            }
            ViewKind::Text { style, .. } => {
                if let Some(run) = &slot.run {
                    let (x, y) = text_origin(rect, run.size());
                    painter.glyphs(run, x, y, painter.color(style.role));
                }
            }
            ViewKind::Field { .. } => {
                paint_field(slot, painter, rect, self.highlight.focused == Some(id));
            }
            ViewKind::Editor { .. } => {
                let focused = self.highlight.focused == Some(id);
                let caret = focused
                    && slot
                        .editor
                        .as_deref()
                        .is_some_and(|e| e.caret_on(now, self.reduced_motion));
                let hidden = slot.editor.as_deref().map_or((0.0, 0.0), |e| e.hidden());
                let dpr = self.dpr;
                painter.soft_scroll(rect, 0.0, hidden, &mut |p| {
                    crate::editor_paint::paint_editor(slot, p, rect, caret, dpr);
                });
            }
            ViewKind::Icon { key, tint, .. } => {
                painter.icon(key, rect, tint.map(|r| painter.color(r)));
            }
            ViewKind::Image { id, alpha } => painter.image(*id, rect, *alpha),
            ViewKind::Picture { id, size, radius } => painter.picture(*id, rect, *radius, *size),
            ViewKind::Shade {
                axis,
                stops,
                radius,
            } => {
                let (from, to) = shade_line(rect, *axis);
                painter.fill_gradient(
                    rect,
                    *radius,
                    from,
                    to,
                    &shade_stops(|r| painter.color(r), stops),
                );
            }
            ViewKind::Slider(s) => {
                let h = self.highlight;
                let p = SliderPaint {
                    slider: *s,
                    rect,
                    plate: slot.plate,
                    hovered: h.hovered == Some(id),
                    pressed: h.pressed == Some(id),
                };
                slider::paint(painter, theme, &self.slider_metrics, &p);
            }
            ViewKind::Waves { playing, shape } => paint_waves(
                painter,
                rect,
                *shape,
                *playing,
                slot.ambient.level.value(now),
                slot.ambient.clock.run_at(now),
            ),
            ViewKind::Marquee { style, .. } => paint_marquee(
                painter,
                slot,
                rect,
                painter.color(style.role),
                self.reduced_motion,
                slot.ambient.clock.run_at(now),
            ),
            ViewKind::Draw { parts, .. } => paint_parts(painter, rect, parts),
            ViewKind::PointerArea(_) | ViewKind::RawArea => {}
        }
        if let Some((clip, radius)) = clip_of(&slot.kind, slot.clip, rect) {
            painter.push_clip(clip, radius);
        }
        if let Some(plate) = self.plate_of(slot.key).filter(|p| p.alpha > 0.0) {
            let colour = painter.color(plate.role);
            painter.fill_rounded(
                plate.rect,
                plate.radius,
                colour.with_alpha(colour.3 * plate.alpha),
            );
        }
        if let Some(held) = self.held_of(slot.key) {
            painter.opacity(held.inside.max(0.0));
        }
    }

    fn paint_leave(&self, id: NodeId, painter: &mut Painter, theme: &Theme, shift: (f32, f32)) {
        if let Some(slot) = self.slot(id) {
            let rect = translated(slot.rect, shift);
            if clip_of(&slot.kind, slot.clip, rect).is_some() {
                painter.pop_clip();
            }
            if self.rings(id, slot.key) && !self.pieced.borrow().contains(&id) {
                let radius = match slot.kind {
                    ViewKind::Box { radius, .. } | ViewKind::Draw { radius, .. } => radius,
                    // A slider's ring is a pill around the whole control.
                    ViewKind::Slider(_) => rect.h / 2.0,
                    _ => theme.radius_sm,
                };
                let (ring, radius) = if slot.ring_outset > 0.0 {
                    focus_ring_outside(rect, radius, slot.ring_outset)
                } else {
                    focus_ring(rect, radius)
                };
                painter.stroke_rounded(ring, radius, FOCUS_WIDTH, painter.color(Role::FocusRing));
            }
        }
        painter.pop_state();
    }
}

/// `rect` drawn at `scale` about its centre.
fn scaled_about_centre(rect: Rect, scale: f32) -> Rect {
    if scale == 1.0 {
        return rect;
    }
    let (w, h) = (rect.w * scale, rect.h * scale);
    Rect {
        x: rect.x + (rect.w - w) / 2.0,
        y: rect.y + (rect.h - h) / 2.0,
        w,
        h,
    }
}

/// The colours of a shade's `stops` in `theme`: each role's, its alpha
/// scaled by the stop's share. The first [`SHADE_STOPS`] count; fewer than
/// two give none, which fills nothing.
fn shade_stops(resolve: impl Fn(Role) -> Color, stops: &[(f32, Role, f32)]) -> Vec<(f32, Color)> {
    if stops.len() < 2 {
        return Vec::new();
    }
    stops
        .iter()
        .take(SHADE_STOPS)
        .map(|&(offset, role, share)| {
            let color = resolve(role);
            (offset, color.with_alpha(color.3 * share))
        })
        .collect()
}

/// The two ends of the line a shade of `rect` runs along.
fn shade_line(rect: Rect, axis: ShadeAxis) -> ((f32, f32), (f32, f32)) {
    match axis {
        ShadeAxis::Down => ((rect.x, rect.y), (rect.x, rect.y + rect.h)),
        ShadeAxis::Right => ((rect.x, rect.y), (rect.x + rect.w, rect.y)),
        ShadeAxis::Diagonal => {
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            let reach = (rect.w + rect.h) / 4.0;
            ((x - reach, y - reach), (x + reach, y + reach))
        }
    }
}

/// The parts of a drawing over the node at `rect`, in order. A part whose
/// ink is fully transparent paints nothing.
fn paint_parts(painter: &mut Painter, rect: Rect, parts: &[DrawPart]) {
    let origin = (rect.x, rect.y);
    for part in parts {
        let color = ink_color(|role| painter.color(role), part.ink);
        if color.3 <= 0.0 {
            continue;
        }
        match &part.shape {
            DrawShape::Fill { rect, radius } => {
                painter.fill_rounded(translated(*rect, origin), *radius, color);
            }
            DrawShape::Edge {
                rect,
                radius,
                width,
            } => {
                let (edge, radius) = stroke_edge(translated(*rect, origin), *radius, *width);
                painter.stroke_rounded(edge, radius, *width, color);
            }
            DrawShape::Line { path, width } => {
                painter.stroke_path(&shifted(path, origin), *width, color);
            }
            DrawShape::Area { path } => {
                painter.fill_path(&closed(&shifted(path, origin)), color);
            }
            DrawShape::EvenOdd { path } => {
                painter.fill_path_even_odd(&closed(&shifted(path, origin)), color);
            }
            DrawShape::Gradient {
                path,
                y0,
                y1,
                bottom,
                even_odd,
            } => {
                let end = ink_color(|role| painter.color(role), *bottom);
                painter.fill_path_vertical_gradient(
                    &closed(&shifted(path, origin)),
                    (y0 + origin.1, color),
                    (y1 + origin.1, end),
                    *even_odd,
                );
            }
            DrawShape::Plate { radius } => painter.fill_rounded(rect, *radius, color),
            DrawShape::Rim { radius, width } => {
                let (edge, radius) = stroke_edge(rect, *radius, *width);
                painter.stroke_rounded(edge, radius, *width, color);
            }
        }
    }
}

/// The colour of `ink`: its two roles mixed premultiplied, as CSS mixes two
/// colours in a transition, at the ink's share of the mix's alpha.
fn ink_color(resolve: impl Fn(Role) -> Color, ink: Ink) -> Color {
    // The fields are public: what was set past the builders is bounded here.
    let (t, own) = (unit(ink.mix), unit(ink.alpha));
    if let Some(color) = ink.literal {
        return color.with_alpha(color.3 * own);
    }
    let from = resolve(ink.role);
    if t <= 0.0 || ink.toward == ink.role {
        return from.with_alpha(from.3 * own);
    }
    let to = resolve(ink.toward);
    let alpha = from.3 + (to.3 - from.3) * t;
    if alpha <= 0.0 {
        return from.with_alpha(0.0);
    }
    let channel = |a: u8, b: u8| {
        let mixed = f32::from(a) * from.3 * (1.0 - t) + f32::from(b) * to.3 * t;
        (mixed / alpha).round().clamp(0.0, 255.0) as u8
    };
    Color(
        channel(from.0, to.0),
        channel(from.1, to.1),
        channel(from.2, to.2),
        alpha * own,
    )
}

/// `path` with every open sub-path closed, so what is filled is what was
/// drawn.
fn closed(path: &ShapePath) -> ShapePath {
    let mut out = ShapePath::new();
    let mut open = false;
    for seg in path.segs() {
        match *seg {
            Seg::Move(x, y) => {
                if open {
                    out.close();
                }
                out.move_to(x, y);
                open = true;
            }
            Seg::Line(x, y) => out.line_to(x, y),
            Seg::Cubic { c1, c2, to } => out.cubic_to(c1, c2, to),
            Seg::Close => {
                out.close();
                open = false;
            }
        }
    }
    if open {
        out.close();
    }
    out
}

/// `path` moved by (`dx`, `dy`).
fn shifted(path: &ShapePath, (dx, dy): (f32, f32)) -> ShapePath {
    let mut out = ShapePath::new();
    for seg in path.segs() {
        match *seg {
            Seg::Move(x, y) => out.move_to(x + dx, y + dy),
            Seg::Line(x, y) => out.line_to(x + dx, y + dy),
            Seg::Cubic { c1, c2, to } => out.cubic_to(
                (c1.0 + dx, c1.1 + dy),
                (c2.0 + dx, c2.1 + dy),
                (to.0 + dx, to.1 + dy),
            ),
            Seg::Close => out.close(),
        }
    }
    out
}

/// A field inside `rect`, clipped to it: the selection wash, the text (or
/// the placeholder in the faint role while it is empty), the underline of
/// the composition in progress, and the caret while the field has the focus.
fn paint_field(slot: &Slot, painter: &mut Painter, rect: Rect, focused: bool) {
    let (ViewKind::Field { style, .. }, Some(field)) = (&slot.kind, &slot.field) else {
        return;
    };
    painter.push_clip(rect, 0.0);
    if let Some(run) = field.run() {
        let (_, y) = text_origin(rect, run.size());
        let h = run.size().1;
        let x = rect.x - field.scroll_x();
        if let Some((lo, hi)) = field.selection_span().filter(|_| focused) {
            let wash = painter.color(Role::Accent).with_alpha(SELECTION_ALPHA);
            painter.fill_rounded(
                Rect {
                    x: x + lo,
                    y,
                    w: hi - lo,
                    h,
                },
                0.0,
                wash,
            );
        }
        painter.glyphs(run, x, y, painter.color(style.role));
        if let Some((lo, hi)) = field.preedit_span() {
            let line = Rect {
                x: x + lo,
                y: y + h - UNDERLINE_WIDTH,
                w: hi - lo,
                h: UNDERLINE_WIDTH,
            };
            painter.fill_rounded(line, 0.0, painter.color(style.role));
        }
        if focused {
            let caret = Rect {
                x: x + field.caret_x() - CARET_WIDTH / 2.0,
                y,
                w: CARET_WIDTH,
                h,
            };
            painter.fill_rounded(caret, 0.0, painter.color(style.role));
        }
    }
    if field.text().is_empty() && field.preedit().is_none() {
        if let Some(run) = &slot.run {
            let (x, y) = text_origin(rect, run.size());
            painter.glyphs(run, x, y, painter.color(Role::TextFaint));
        }
    }
    painter.pop_clip();
}

/// The rect and radius a box's outline is stroked on: the stroke is centred
/// on that rect, so the rect is inset by half the width and the outline lies
/// wholly inside the box.
fn stroke_edge(rect: Rect, radius: f32, width: f32) -> (Rect, f32) {
    let inset = width / 2.0;
    let edge = Rect {
        x: rect.x + inset,
        y: rect.y + inset,
        w: (rect.w - width).max(0.0),
        h: (rect.h - width).max(0.0),
    };
    (edge, (radius - inset).max(0.0))
}

/// The clip pushed around a node's subtree: its own rect and radius, for a
/// `Box` with `clip` set. Pushed after the node's own haze and fill (which
/// it does not clip) and popped before its focus ring.
pub(crate) fn clip_of(kind: &ViewKind, clip: bool, rect: Rect) -> Option<(Rect, f32)> {
    match kind {
        ViewKind::Box { radius, .. } if clip => Some((rect, *radius)),
        _ => None,
    }
}

/// The node's layout rect at the size it is drawn at `now`: taller or
/// shorter while an [`crate::View::eases_height`] change runs, and wider or
/// narrower while a [`crate::View::slides`] node slides.
fn drawn(slot: &Slot, now: Instant) -> Rect {
    Rect {
        w: (slot.rect.w + slot.lag_w.value(now)).max(0.0),
        h: (slot.rect.h + slot.lag_h.value(now)).max(0.0),
        ..slot.rect
    }
}

/// `rect` grown by the reach of a `sigma` blur, three sigmas a side: the
/// layer a blurred drawing of `rect` needs.
pub fn blur_reach(rect: Rect, sigma: f32) -> Rect {
    let reach = 3.0 * sigma;
    Rect {
        x: rect.x - reach,
        y: rect.y - reach,
        w: rect.w + 2.0 * reach,
        h: rect.h + 2.0 * reach,
    }
}

pub(crate) fn translated(rect: Rect, (dx, dy): (f32, f32)) -> Rect {
    Rect {
        x: rect.x + dx,
        y: rect.y + dy,
        ..rect
    }
}

/// Where a run of `size` is drawn in `rect`: at the left edge, centred
/// vertically, never above the top.
pub(crate) fn text_origin(rect: Rect, size: (f32, f32)) -> (f32, f32) {
    (rect.x, rect.y + ((rect.h - size.1) / 2.0).max(0.0))
}

#[cfg(test)]
mod tests {
    use celestina_paint::{IconKey, Role};

    use super::*;

    #[test]
    fn literal_ink_paints_its_colour() {
        let resolve = |_: Role| Color(1, 2, 3, 1.0);
        let own = Color(200, 120, 40, 0.8);
        assert_eq!(ink_color(resolve, Ink::literal(own)), own);
        assert_eq!(
            ink_color(resolve, Ink::literal(own).alpha(0.5)),
            Color(200, 120, 40, 0.4)
        );
    }

    #[test]
    fn an_ink_mixes_its_roles_premultiplied_and_scales_the_alpha() {
        let resolve = |role: Role| match role {
            Role::ControlFill => Color(255, 255, 255, 0.2),
            Role::Accent => Color(0, 100, 200, 1.0),
            _ => Color(10, 20, 30, 1.0),
        };
        // A role as it is, and at half its own alpha.
        assert_eq!(
            ink_color(resolve, Ink::of(Role::ControlFill)),
            Color(255, 255, 255, 0.2)
        );
        assert_eq!(
            ink_color(resolve, Ink::of(Role::ControlFill).alpha(0.5)),
            Color(255, 255, 255, 0.1)
        );
        // The ends of a mix are its two roles.
        assert_eq!(
            ink_color(resolve, Ink::mixed(Role::ControlFill, Role::Accent, 0.0)),
            Color(255, 255, 255, 0.2)
        );
        assert_eq!(
            ink_color(resolve, Ink::mixed(Role::ControlFill, Role::Accent, 1.0)),
            Color(0, 100, 200, 1.0)
        );
        // Half way: alpha 0.6, and each channel weighted by its side's alpha
        // (0.1 of white against 0.5 of the accent), not a straight average.
        let half = ink_color(resolve, Ink::mixed(Role::ControlFill, Role::Accent, 0.5));
        assert!((half.3 - 0.6).abs() < 1e-6, "{half:?}");
        assert_eq!((half.0, half.1, half.2), (43, 126, 209));
        // An alpha set past the builder paints nothing rather than a NaN.
        let raw = Ink {
            alpha: f32::NAN,
            ..Ink::of(Role::Accent)
        };
        assert_eq!(ink_color(resolve, raw).3, 0.0);
        // A mix of two transparent colours paints nothing.
        let clear = |_: Role| Color(9, 9, 9, 0.0);
        assert_eq!(
            ink_color(clear, Ink::mixed(Role::Card, Role::Accent, 0.5)).3,
            0.0
        );
    }

    #[test]
    fn a_path_is_shifted_segment_for_segment() {
        let mut path = ShapePath::new();
        path.move_to(1.0, 2.0);
        path.line_to(3.0, 4.0);
        path.cubic_to((5.0, 6.0), (7.0, 8.0), (9.0, 10.0));
        path.close();
        let moved = shifted(&path, (10.0, 100.0));
        assert_eq!(
            moved.segs(),
            [
                Seg::Move(11.0, 102.0),
                Seg::Line(13.0, 104.0),
                Seg::Cubic {
                    c1: (15.0, 106.0),
                    c2: (17.0, 108.0),
                    to: (19.0, 110.0)
                },
                Seg::Close,
            ]
        );
        assert_eq!(shifted(&path, (0.0, 0.0)), path);
    }

    #[test]
    fn an_area_part_fills_its_closed_path() {
        let mut path = ShapePath::new();
        path.move_to(0.0, 10.0);
        path.cubic_to((1.0, 2.0), (2.0, 2.0), (3.0, 10.0));
        path.line_to(3.0, 12.0);
        path.close();
        path.move_to(5.0, 5.0);
        path.line_to(6.0, 6.0);
        let filled = closed(&shifted(&path, (10.0, 100.0)));
        let segs = filled.segs();
        // The closed sub-path stays as it was, shifted; the open one is closed.
        assert_eq!(segs[0], Seg::Move(10.0, 110.0));
        assert_eq!(segs[3], Seg::Close);
        assert_eq!(segs.len(), 7);
        assert_eq!(segs[6], Seg::Close);
        assert_eq!(closed(&filled), filled);
        assert!(closed(&ShapePath::new()).is_empty());
    }

    use crate::view::{ShadeAxis, ViewKind};

    const R: Rect = Rect {
        x: 1.0,
        y: 2.0,
        w: 3.0,
        h: 4.0,
    };

    #[test]
    fn a_shade_stop_takes_its_roles_colour_at_its_own_share_of_the_alpha() {
        let theme = Theme::dark();
        let scrim = theme.color(Role::MediaScrim);
        assert!((scrim.3 - 0.80).abs() < 1e-6, "premise: {}", scrim.3);
        // The media card's veil.
        let veil = [
            (0.0, Role::MediaScrim, 0.5625),
            (0.24, Role::MediaScrim, 0.125),
            (0.36, Role::MediaScrim, 0.1875),
            (0.54, Role::MediaScrim, 0.9),
            (1.0, Role::MediaScrim, 1.0),
        ];
        let stops = shade_stops(|r| theme.color(r), &veil);
        let offsets: Vec<f32> = stops.iter().map(|s| s.0).collect();
        assert_eq!(offsets, [0.0, 0.24, 0.36, 0.54, 1.0]);
        for ((_, color), want) in stops.iter().zip([0.45, 0.10, 0.15, 0.72, 0.80]) {
            assert_eq!((color.0, color.1, color.2), (scrim.0, scrim.1, scrim.2));
            assert!((color.3 - want).abs() < 1e-6, "{} {want}", color.3);
        }
    }

    #[test]
    fn a_shade_takes_at_most_eight_stops_and_needs_two() {
        let theme = Theme::dark();
        let stops: Vec<(f32, Role, f32)> = (0..12u8)
            .map(|i| (f32::from(i) / 11.0, Role::Accent, 1.0))
            .collect();
        assert!(shade_stops(|r| theme.color(r), &[]).is_empty());
        assert!(shade_stops(|r| theme.color(r), &stops[..1]).is_empty());
        assert_eq!(shade_stops(|r| theme.color(r), &stops[..2]).len(), 2);
        let many = shade_stops(|r| theme.color(r), &stops);
        assert_eq!(many.len(), 8);
        assert_eq!(many[7].0, stops[7].0, "the first eight");
    }

    #[test]
    fn a_shade_runs_down_its_rect_or_across_it_at_135_degrees() {
        let rect = Rect {
            x: 10.0,
            y: 20.0,
            w: 420.0,
            h: 272.0,
        };
        assert_eq!(
            shade_line(rect, ShadeAxis::Down),
            ((10.0, 20.0), (10.0, 292.0))
        );
        assert_eq!(
            shade_line(rect, ShadeAxis::Right),
            ((10.0, 20.0), (430.0, 20.0))
        );
        // As a 135 degree CSS gradient: a quarter of width plus height from
        // the centre, both ways.
        assert_eq!(
            shade_line(rect, ShadeAxis::Diagonal),
            ((47.0, -17.0), (393.0, 329.0))
        );
    }

    #[test]
    fn clip_applies_to_clipping_boxes_only() {
        let boxed = ViewKind::Box {
            fill: None,
            stroke: None,
            stroke_width: 1.0,
            haze: false,
            radius: 20.0,
        };
        assert_eq!(clip_of(&boxed, false, R), None);
        assert_eq!(clip_of(&boxed, true, R), Some((R, 20.0)));
        let icon = ViewKind::Icon {
            key: IconKey::Semantic("bell"),
            tint: Some(Role::TextHi),
            size: 16.0,
        };
        assert_eq!(clip_of(&icon, true, R), None);
    }

    #[test]
    fn the_outline_lies_inside_the_box() {
        let (edge, radius) = stroke_edge(R, 10.0, STROKE_WIDTH);
        assert_eq!((edge.x, edge.y, edge.w, edge.h), (1.5, 2.5, 2.0, 3.0));
        assert_eq!(radius, 9.5);
        let (_, radius) = stroke_edge(R, 0.0, STROKE_WIDTH);
        assert_eq!(radius, 0.0);
    }

    #[test]
    fn a_wider_stroke_still_lies_inside_its_box() {
        let square = Rect {
            x: 0.0,
            y: 0.0,
            w: 64.0,
            h: 64.0,
        };
        let (edge, radius) = stroke_edge(square, 8.0, 1.5);
        assert_eq!((edge.x, edge.y, edge.w, edge.h), (0.75, 0.75, 62.5, 62.5));
        assert_eq!(radius, 7.25);
        let (edge, radius) = stroke_edge(square, 8.0, 1.0);
        assert_eq!((edge.x, edge.y, edge.w, edge.h), (0.5, 0.5, 63.0, 63.0));
        assert_eq!(radius, 7.5);
    }

    /// The capsule of `layout.rs`'s tests: three 30 px pieces, 10 px
    /// padding, 8 px gap, the one `hide` hidden, hugging as `cap`.
    fn capsule(hide: Option<u64>) -> crate::view::View {
        let shown = if hide.is_some() { 2.0 } else { 3.0 };
        crate::view::row(Key::named("cap"))
            .absolute(100.0, 8.0)
            .width(20.0 + 30.0 * shown + 8.0 * (shown - 1.0))
            .height(40.0)
            .padding_xy(10.0, 0.0)
            .gap(8.0)
            .children((0..3).map(|i| {
                crate::view::row(crate::testing::row_key(i))
                    .size(30.0, 40.0)
                    .hidden(hide == Some(i))
            }))
    }

    fn lifted_capsule() -> (Tree, NodeId, Instant) {
        use crate::testing::{fake_measure, id, AVAILABLE};
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(capsule(None), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        tree.slide_with(
            std::time::Duration::from_millis(350),
            crate::Easing::OutBack(1.15),
            &[Key::named("cap")],
        );
        tree.apply(capsule(Some(1)), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let cap = id(&tree, Key::named("cap"));
        (tree, cap, t0)
    }

    #[test]
    fn a_box_with_an_extent_is_painted_and_reported_there() {
        let (mut tree, cap, t0) = lifted_capsule();
        // At its layout rect: placed at 100, 88 wide.
        let rect = tree.painted_rect(cap, t0);
        assert_eq!((rect.x, rect.w, rect.y, rect.h), (100.0, 88.0, 8.0, 40.0));
        let wider = Rect {
            x: 100.0,
            y: 8.0,
            w: 126.0,
            h: 40.0,
        };
        tree.set_extent(Key::named("cap"), Some(wider));
        assert_eq!(tree.painted_rect(cap, t0), wider);
        // Only the box keyed so, and until it is put back.
        let kid = crate::testing::id(&tree, crate::testing::row_key(0));
        assert_ne!(tree.painted_rect(kid, t0), wider);
        tree.set_extent(Key::named("cap"), None);
        assert_eq!(tree.painted_rect(cap, t0), rect);
        assert_eq!(tree.painted_rect(usize::MAX, t0).w, 0.0);
    }

    #[test]
    fn a_glassless_box_paints_no_haze_but_keeps_its_fill() {
        use crate::testing::{fake_measure, id, AVAILABLE};
        let now = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        let key = Key::named("cap");
        tree.apply(
            crate::view::row(key)
                .absolute(100.0, 8.0)
                .size(90.0, 40.0)
                .haze(20.0)
                .fill(Role::ControlFill)
                .stroke(Role::ControlHover),
            now,
        );
        tree.layout_measured(AVAILABLE, fake_measure);
        let cap = id(&tree, key);
        let (fill, wash) = tree.box_roles(cap);
        assert!(tree.paints_haze(cap));
        tree.set_glassless(key, true);
        assert!(!tree.paints_haze(cap), "the glass is someone else's");
        assert_eq!(tree.box_roles(cap), (fill, wash), "the fill stays");
        assert!(fill.is_some(), "premise: the box has a fill");
        // Only the box keyed so, and until it is given back.
        tree.set_glassless(Key::named("other"), true);
        tree.set_glassless(key, false);
        assert!(tree.paints_haze(cap));
        assert!(!tree.paints_haze(usize::MAX), "a stale id paints nothing");
    }

    #[test]
    fn painted_children_name_hidden_ones_and_skip_leaving_ones() {
        let (tree, cap, t0) = lifted_capsule();
        let kids = tree.painted_children(cap, t0);
        assert_eq!(kids.len(), 3);
        assert_eq!(
            kids.iter().map(|k| k.2).collect::<Vec<_>>(),
            [false, true, false]
        );
        assert_eq!(kids[0].0, crate::testing::row_key(0));
        assert_eq!(
            tree.painted_children(usize::MAX, t0),
            Vec::<(Key, Rect, bool)>::new()
        );
    }

    #[test]
    fn an_inside_walk_enters_what_is_in_a_hidden_node_but_not_the_node() {
        let (tree, cap, _) = lifted_capsule();
        let hidden = crate::testing::id(&tree, crate::testing::row_key(1));
        // The whole walk leaves the hidden node out; the inside walk paints
        // its children and not its own box.
        assert!(!tree.walk(Scope::All).contains(&Visit::Enter(hidden)));
        let inside = tree.walk(Scope::Inside(hidden));
        assert!(!inside.contains(&Visit::Enter(hidden)));
        assert!(!inside.contains(&Visit::Enter(cap)));
        // A stale id yields nothing.
        assert!(tree.walk(Scope::Inside(usize::MAX)).is_empty());
    }

    #[test]
    fn a_hidden_key_takes_its_subtree_out_of_the_walk_only() {
        let (tree, card, rows) = crate::testing::card_with_rows();
        let all = tree.walk(Scope::Inside(card));
        let kept = tree.without(all.clone(), &[crate::testing::row_key(1)]);
        assert_eq!(kept.len(), all.len() - 2);
        assert!(!kept.contains(&Visit::Enter(rows[1])));
        assert!(!kept.contains(&Visit::Leave(rows[1])));
        assert!(kept.contains(&Visit::Enter(rows[0])) && kept.contains(&Visit::Leave(rows[2])));
        assert_eq!(tree.without(all.clone(), &[]), all);
        assert_eq!(tree.without(all.clone(), &[Key::named("nope")]), all);
        // Several keys leave several subtrees out.
        let two = tree.without(
            all.clone(),
            &[crate::testing::row_key(0), crate::testing::row_key(2)],
        );
        assert_eq!(two.len(), all.len() - 4);
        assert!(two.contains(&Visit::Enter(rows[1])));
    }

    #[test]
    fn a_plate_is_kept_per_key_until_cleared() {
        let (mut tree, _, rows) = crate::testing::card_with_rows();
        let _ = rows;
        let plate = crate::HeldPlate {
            rect: R,
            radius: 12.0,
            role: Role::ControlHover,
            alpha: 0.5,
        };
        let (a, b) = (crate::testing::row_key(0), crate::testing::row_key(1));
        assert_eq!(tree.plate_of(a), None);
        tree.set_plate(a, Some(plate));
        tree.set_plate(
            b,
            Some(crate::HeldPlate {
                alpha: 1.0,
                ..plate
            }),
        );
        assert_eq!(tree.plate_of(a), Some(plate));
        // Setting again replaces; clearing one leaves the other.
        tree.set_plate(
            a,
            Some(crate::HeldPlate {
                alpha: 0.25,
                ..plate
            }),
        );
        assert_eq!(tree.plate_of(a).map(|p| p.alpha), Some(0.25));
        tree.set_plate(a, None);
        assert_eq!(tree.plate_of(a), None);
        assert_eq!(tree.plate_of(b).map(|p| p.alpha), Some(1.0));
    }

    #[test]
    fn a_held_box_takes_no_pointer_lift() {
        let (mut tree, _, rows) = crate::testing::card_with_rows();
        tree.highlight.hovered = Some(rows[0]);
        tree.highlight.pressed = Some(rows[0]);
        let key = crate::testing::row_key(0);
        assert_eq!(tree.box_roles(rows[0]), (Some(Role::ControlPressed), None));
        tree.set_held(
            key,
            Some(crate::Held {
                quiet: true,
                inside: 0.8,
            }),
        );
        assert_eq!(tree.held_of(key).map(|h| h.inside), Some(0.8));
        assert_eq!(tree.box_roles(rows[0]), (None, None));
        // Held but not quiet keeps the lift; letting go gives it back.
        tree.set_held(
            key,
            Some(crate::Held {
                quiet: false,
                inside: 1.0,
            }),
        );
        assert_eq!(tree.box_roles(rows[0]), (Some(Role::ControlPressed), None));
        tree.set_held(
            key,
            Some(crate::Held {
                quiet: true,
                inside: 1.0,
            }),
        );
        tree.set_held(key, None);
        assert_eq!(tree.held_of(key), None);
        assert_eq!(tree.box_roles(rows[0]), (Some(Role::ControlPressed), None));
        // A stale id draws nothing.
        assert_eq!(tree.box_roles(usize::MAX), (None, None));
    }

    #[test]
    fn a_held_box_with_its_own_fill_keeps_it_and_gets_no_wash() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        let key = Key::named("go");
        tree.apply(
            crate::view::row(key)
                .size(60.0, 30.0)
                .fill(Role::Accent)
                .interactive(),
            t0,
        );
        tree.layout_measured(crate::testing::AVAILABLE, crate::testing::fake_measure);
        let go = crate::testing::id(&tree, key);
        tree.highlight.hovered = Some(go);
        assert_eq!(
            tree.box_roles(go),
            (Some(Role::Accent), Some(Role::ControlHover))
        );
        tree.set_held(
            key,
            Some(crate::Held {
                quiet: true,
                inside: 0.8,
            }),
        );
        assert_eq!(tree.box_roles(go), (Some(Role::Accent), None));
    }

    #[test]
    fn a_box_lifts_to_the_roles_of_the_plate_its_view_names() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        let key = Key::named("piece");
        let view = |plate| {
            crate::view::row(key)
                .size(60.0, 30.0)
                .interactive()
                .plate(plate)
        };
        tree.apply(view(crate::Plate::Piece), t0);
        tree.layout_measured(crate::testing::AVAILABLE, crate::testing::fake_measure);
        let piece = crate::testing::id(&tree, key);
        tree.highlight.hovered = Some(piece);
        assert_eq!(tree.box_roles(piece), (Some(Role::PieceHover), None));
        tree.highlight.pressed = Some(piece);
        assert_eq!(tree.box_roles(piece), (Some(Role::PiecePressed), None));
        // An update carries a new plate to the live node.
        tree.apply(view(crate::Plate::Row), t0);
        assert_eq!(tree.box_roles(piece), (Some(Role::RowPressed), None));
        tree.highlight.pressed = None;
        assert_eq!(tree.box_roles(piece), (Some(Role::RowHover), None));
        tree.apply(view(crate::Plate::Control), t0);
        assert_eq!(tree.box_roles(piece), (Some(Role::ControlHover), None));
    }

    #[test]
    fn a_box_strokes_the_hairline_of_the_level_it_is_drawn_at() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        let key = Key::named("button");
        let view = |plate, stroke: Option<Role>| {
            let v = crate::view::row(key)
                .size(60.0, 30.0)
                .fill(Role::ControlFill)
                .interactive()
                .plate(plate);
            match stroke {
                Some(role) => v.stroke(role),
                None => v,
            }
        };
        tree.apply(view(crate::Plate::Control, None), t0);
        tree.layout_measured(crate::testing::AVAILABLE, crate::testing::fake_measure);
        let button = crate::testing::id(&tree, key);
        assert_eq!(tree.box_hairline(button), Some(Role::HairlineControl));
        tree.highlight.hovered = Some(button);
        assert_eq!(tree.box_hairline(button), Some(Role::HairlineControlHover));
        tree.highlight.pressed = Some(button);
        assert_eq!(tree.box_hairline(button), None, "a press drops it");
        tree.highlight.pressed = None;
        // Its own stroke is its only edge.
        tree.apply(view(crate::Plate::Control, Some(Role::Divider)), t0);
        assert_eq!(tree.box_hairline(button), None);
        // A row or a piece never has one.
        tree.apply(view(crate::Plate::Row, None), t0);
        assert_eq!(tree.box_hairline(button), None);
        tree.apply(view(crate::Plate::Piece, None), t0);
        assert_eq!(tree.box_hairline(button), None);
        assert_eq!(tree.box_hairline(usize::MAX), None, "a stale id");
    }

    /// A row under the pointer of `swaps` tree, hovered at `t0` through
    /// the interaction.
    fn hovered_row(swaps: bool, t0: Instant) -> (Tree, NodeId) {
        let mut tree = Tree::new(false, &Theme::dark());
        if swaps {
            tree.swap_by_fading();
        }
        let key = Key::named("row");
        let view = crate::view::row(key)
            .size(60.0, 30.0)
            .interactive()
            .plate(crate::Plate::Row);
        tree.apply(view, t0);
        tree.layout_measured(crate::testing::AVAILABLE, crate::testing::fake_measure);
        let mut input = crate::Interaction::new();
        input.pointer(
            &mut tree,
            &celestina_wayland::InputEvent::PointerMotion { x: 10.0, y: 10.0 },
            t0,
        );
        let row = crate::testing::id(&tree, key);
        (tree, row)
    }

    #[test]
    fn an_app_row_glides_to_its_hover_over_the_fast_step() {
        let t0 = Instant::now();
        let ms = |n| t0 + std::time::Duration::from_millis(n);
        let (mut tree, row) = hovered_row(true, t0);
        assert_eq!(tree.highlight.hovered, Some(row));
        let fill = |tree: &Tree, at| tree.gliding_lift(row, at).and_then(|(fill, _)| fill);
        assert_eq!(fill(&tree, t0), Some(Ink::of(Role::RowHover).alpha(0.0)));
        assert_eq!(
            fill(&tree, ms(35)),
            Some(Ink::of(Role::RowHover).alpha(0.5))
        );
        assert_eq!(fill(&tree, ms(70)), Some(Ink::of(Role::RowHover)));
        assert!(tree.is_animating(ms(35)));
        assert!(!tree.is_animating(ms(70)));
        // Leaving, it glides back to transparent.
        let mut input = crate::Interaction::new();
        input.pointer(
            &mut tree,
            &celestina_wayland::InputEvent::PointerMotion { x: 10.0, y: 10.0 },
            ms(70),
        );
        input.pointer(
            &mut tree,
            &celestina_wayland::InputEvent::PointerLeave,
            ms(200),
        );
        assert_eq!(
            fill(&tree, ms(235)),
            Some(Ink::of(Role::RowHover).alpha(0.5))
        );
        assert_eq!(
            fill(&tree, ms(270)),
            Some(Ink::of(Role::RowHover).alpha(0.0))
        );
    }

    #[test]
    fn a_shell_row_lifts_at_once() {
        let t0 = Instant::now();
        let (tree, row) = hovered_row(false, t0);
        assert_eq!(tree.gliding_lift(row, t0), None);
        assert_eq!(tree.box_roles(row), (Some(Role::RowHover), None));
        assert!(!tree.is_animating(t0));
    }

    #[test]
    fn a_gliding_press_mixes_from_the_hover_and_a_coloured_box_keeps_its_fill() {
        assert_eq!(
            gliding_inks(None, Plate::Control, (1.0, 0.25)),
            (
                Some(Ink::mixed(Role::ControlHover, Role::ControlPressed, 0.25)),
                None
            )
        );
        assert_eq!(
            gliding_inks(Some(Role::ControlFill), Plate::Control, (0.5, 0.0)),
            (
                Some(Ink::mixed(Role::ControlFill, Role::ControlHover, 0.5)),
                None
            )
        );
        let (fill, wash) = gliding_inks(Some(Role::BadgeAccentFill), Plate::Control, (0.5, 0.0));
        assert_eq!(fill, Some(Ink::of(Role::BadgeAccentFill)));
        assert_eq!(wash, Some(Ink::of(Role::ControlHover).alpha(0.5)));
        let (_, rest) = gliding_inks(Some(Role::BadgeAccentFill), Plate::Control, (0.0, 0.0));
        assert_eq!(rest, None);
    }

    #[test]
    fn rects_are_moved_by_the_offset() {
        let moved = translated(R, (10.0, -2.0));
        assert_eq!((moved.x, moved.y, moved.w, moved.h), (11.0, 0.0, 3.0, 4.0));
    }

    #[test]
    fn text_sits_at_the_left_and_centred_vertically() {
        assert_eq!(text_origin(R, (2.0, 2.0)), (1.0, 3.0));
        // A run taller than its rect starts at the top.
        assert_eq!(text_origin(R, (2.0, 8.0)), (1.0, 2.0));
    }
}
