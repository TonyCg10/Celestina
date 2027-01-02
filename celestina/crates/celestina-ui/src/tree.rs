//! The node tree: a slab of nodes with their taffy twins, laid-out rects,
//! animated properties and the highlight mirror.
//!
//! Nodes live in a slab indexed by [`NodeId`]; an id stays valid for as
//! long as its key survives in the views given to `Tree::apply`
//! (`reconcile.rs`), and is reused only after the node it named is pruned
//! and forgotten by the highlight. Each node has a taffy twin for layout
//! (`layout.rs`); the paint walk is `paint.rs`.
#![forbid(unsafe_code)]

use celestina_tokens::generated::motion as motion_tokens;
use std::{
    cell::RefCell,
    time::{Duration, Instant},
};

use celestina_paint::{Color, MotionMs, Rect, Role, TextRun, TextWeights, Theme};
use taffy::{Display, TaffyTree};

use crate::{
    ambient::Ambient,
    anim::{Animated, Reduced},
    curve::{Easing, Motion},
    editor::{EditorId, TextEditor},
    field::{Field, FieldId},
    highlight::{glide_lifts, lifts_moving, Highlight, Lift, Plate},
    key::Key,
    layout::text::TextCache,
    pieces::TileLifts,
    slider::{Slider, SliderMetrics},
    view::ViewKind,
};

/// A node's index in the tree's slab.
pub type NodeId = usize;

/// A rounded plate painted inside a box, under its children
/// ([`Tree::set_plate`]): the grey pill behind the open piece of a bar
/// capsule. Not to be confused with [`crate::Plate`], the kind of plate a
/// box lifts to under the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeldPlate {
    /// Where it is drawn, in painted surface coordinates; no slide is added.
    pub rect: Rect,
    pub radius: f32,
    pub role: Role,
    /// Multiplies the role colour's own alpha; at 0 or less nothing is drawn.
    pub alpha: f32,
}

/// How a node is held open ([`Tree::set_held`]): the piece a menu is open
/// on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Held {
    /// Its own box takes no pointer lift: it is painted as if neither
    /// hovered nor pressed.
    pub quiet: bool,
    /// The opacity of what is painted after its own box: its children and
    /// its focus ring.
    pub inside: f32,
}

/// The layout engine refused an operation on its own node ids: the tree's
/// bookkeeping and taffy's disagree. The tree records the first such fault
/// and keeps serving the last good layout.
#[derive(Debug, thiserror::Error)]
pub enum TreeError {
    #[error("the layout engine refused to {op}")]
    Layout {
        op: &'static str,
        #[source]
        source: taffy::TaffyError,
    },
}

pub(crate) fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a.x.max(b.x);
    let y = a.y.max(b.y);
    Rect {
        x,
        y,
        w: ((a.x + a.w).min(b.x + b.w) - x).max(0.0),
        h: ((a.y + a.h).min(b.y + b.h) - y).max(0.0),
    }
}

const EMPTY: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 0.0,
    h: 0.0,
};

/// One node: what the view said, its animated state and its place.
pub(crate) struct Slot {
    pub key: Key,
    pub kind: ViewKind,
    pub style: taffy::Style,
    pub interactive: bool,
    pub focusable: bool,
    /// The view's [`crate::View::hover_only`].
    pub hover_only: bool,
    /// The view's [`crate::View::label`].
    pub label: Option<crate::view::LabelText>,
    pub clip: bool,
    /// What is hidden past the window above and below this content.
    pub(crate) scroll_edges: Option<(f32, f32)>,
    /// The view's opacity; inserted nodes fade in, leaving ones fade out,
    /// unless [`Slot::at_once`].
    pub opacity: Animated,
    /// The blur its subtree is painted through, sigma in logical px: only
    /// while it swaps in or out ([`Tree::swap_by_fading`]).
    pub blur: Animated,
    /// The view's [`crate::View::blur_now`]: `blur` holds it, no swap moves it.
    pub blur_now: Option<f32>,
    /// 1.0 = none; the press recoil animates it about the node's centre.
    pub scale: Animated,
    /// Degrees clockwise about the node's centre: the view's rotation, which
    /// turns on the open spring when it changes.
    pub rotation: Animated,
    /// The view's [`crate::View::zoom`], which runs on the open spring when
    /// it changes; painted with `scale`.
    pub zoom: Animated,
    /// The view's [`crate::View::still`]: a move starts no slide.
    pub still: bool,
    /// The view's [`crate::View::slides`].
    pub slides: bool,
    /// The view's [`crate::View::carries`]: a still node whose subtree jumps
    /// with it.
    pub carries: bool,
    /// The view's [`crate::View::frosted`].
    pub frosted: bool,
    /// The view's [`crate::View::liquid`].
    pub liquid: bool,
    /// The view's [`crate::View::own_surface`].
    pub own_surface: bool,
    /// The view's [`crate::View::eases_height`].
    pub eases_height: bool,
    /// The view's [`crate::View::ring_outset`].
    pub ring_outset: f32,
    /// The view's [`crate::View::ring_on`].
    pub ring_on: Option<Key>,
    /// Asked to fade in ([`crate::View::fades_in`]): on a swapping tree it
    /// enters and leaves as a popup does, blurring.
    pub(crate) popped: bool,
    /// The view's [`crate::View::at_once`]: no fade in or out of its own.
    pub at_once: bool,
    /// The view's [`crate::View::plate`].
    pub plate: Plate,
    /// The view's [`crate::View::glass_plate`].
    pub glass_plate: bool,
    /// The view's [`crate::View::tile`].
    pub tile: Option<crate::view::Tile>,
    /// The slide of a node a reconciliation moved, from its old place to
    /// its new one, relative to its parent's own slide; painted as a
    /// translate of its subtree.
    pub offset_x: Animated,
    pub offset_y: Animated,
    /// How much taller than its layout rect an `eases_height` node is drawn
    /// after it shrank, easing to 0 on the slide's clock.
    pub lag_h: Animated,
    /// How much wider than its layout rect a [`crate::View::slides`] node
    /// is drawn after its width changed, easing to 0 with its slide.
    pub lag_w: Animated,
    /// Removed from the view: fading out, out of layout, hit-test and
    /// focus, pruned when the fade settles.
    pub leaving: bool,
    pub taffy: taffy::NodeId,
    pub parent: Option<NodeId>,
    /// In paint order, leaving children kept where they were.
    pub children: Vec<NodeId>,
    /// Absolute, in logical px, from the last layout.
    pub rect: Rect,
    /// Whether `rect` comes from a layout yet.
    pub laid_out: bool,
    /// The rect before the last `apply`, for the slide `layout` starts.
    pub moved_from: Option<Rect>,
    /// The content width (`rect` less its padding) at the layout before the
    /// last one, if it was laid out: a child of a node whose content width
    /// changed (a resize, or a padding that moved a bar's end) does not slide.
    pub prev_w: Option<f32>,
    /// The content width at the last layout.
    pub inner_w: f32,
    /// How many children were shown at the last layout.
    pub shown: usize,
    /// The shaped text of a `Text` node, or the placeholder of a `Field`,
    /// built by the paint walk; the title of a `Marquee`, built by the layout
    /// or the paint walk.
    pub run: Option<TextRun>,
    /// A reduced-motion `Marquee`'s line cut with an ellipsis, and the width
    /// it was cut to.
    pub cut: Option<(f32, TextRun)>,
    /// What a `Text` node measured and what it shows of its text.
    pub text: TextCache,
    /// The motion of a `Waves` or `Marquee` node.
    pub ambient: Ambient,
    /// The editor of a `Field` node; it outlives every update that keeps
    /// the node's key and field id.
    pub field: Option<Field>,
    /// The editor of an `Editor` node, kept as the field is.
    pub editor: Option<Box<TextEditor>>,
}

impl Slot {
    pub(crate) fn is_animating(&self, now: Instant) -> bool {
        self.opacity.is_animating(now)
            || self.blur.is_animating(now)
            || self.scale.is_animating(now)
            || self.rotation.is_animating(now)
            || self.zoom.is_animating(now)
            || self.offset_x.is_animating(now)
            || self.offset_y.is_animating(now)
            || self.lag_h.is_animating(now)
            || self.lag_w.is_animating(now)
            || self.ambient.level.is_animating(now)
    }

    pub(crate) fn hidden(&self) -> bool {
        self.style.display == Display::None
    }
}

/// One step of a walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Visit {
    Enter(NodeId),
    Leave(NodeId),
}

/// What a walk covers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Every visible node.
    All,
    /// This node and its subtree alone, as the whole walk would shift them.
    Only(NodeId),
    /// The subtrees of this node's children, even when the node itself is
    /// hidden (their rects are then the ones they had when last laid out).
    Inside(NodeId),
}

/// The retained UI tree of one surface.
pub struct Tree {
    /// The eased hover and press of the marked tiles ([`Tree::pieces`]).
    pub(crate) tile_lifts: RefCell<TileLifts>,
    /// The nodes last handed out as pieces: their rings are their painter's.
    pub(crate) pieced: RefCell<Vec<NodeId>>,
    pub(crate) slots: Vec<Option<Slot>>,
    pub(crate) free: Vec<NodeId>,
    /// Leaving roots first, the live root last.
    pub(crate) roots: Vec<NodeId>,
    /// Every node carries its `NodeId` as context for the measure call.
    pub(crate) taffy: TaffyTree<NodeId>,
    pub(crate) dirty: bool,
    /// The available size of the cached layout.
    pub(crate) laid_out: Option<(f32, f32)>,
    /// The device pixel ratio text was measured and shaped at.
    pub(crate) dpr: f32,
    /// When the last `apply` ran: the slides `layout` starts begin then.
    pub(crate) applied_at: Instant,
    pub(crate) highlight: Highlight,
    pub(crate) reduced_motion: bool,
    /// Spatial motion falls in one step for now ([`Tree::set_steps`]).
    steps: bool,
    /// The theme's duration ladder, read once per theme.
    ladder: MotionMs,
    /// The theme's press recoil scale.
    pub(crate) press_scale: f32,
    /// The theme's smaller recoil of a row's plate.
    pub(crate) row_press_scale: f32,
    /// The theme's overshoot, for the easing of a turn.
    pub(crate) overshoot: f32,
    edge_reach: f32,
    /// The theme's slider anatomy, shared by layout, hit-test and paint.
    pub(crate) slider_metrics: SliderMetrics,
    /// The text weights the shaped text was laid out in.
    text_weights: TextWeights,
    fault: Option<TreeError>,
    /// Boxes painted, clipped and reported at a rect of their own instead
    /// of their layout rect ([`Tree::set_extent`]).
    pub(crate) extents: Vec<(Key, Rect)>,
    /// Nodes that answer the pointer in a rect of their own instead of the
    /// one they are drawn in ([`Tree::set_hit_rect`]).
    pub(crate) hit_rects: Vec<(Key, Rect)>,
    /// Boxes whose Haze is painted by someone else ([`Tree::set_glassless`]).
    pub(crate) glassless: Vec<Key>,
    /// The outline of the glass plates the compositor draws
    /// ([`Tree::set_plate_edge`]).
    pub(crate) plate_edge: Option<Color>,
    /// The nodes painted elsewhere ([`Tree::set_apart`]).
    pub(crate) apart: Vec<NodeId>,
    /// Plates painted inside boxes ([`Tree::set_plate`]).
    pub(crate) plates: Vec<(Key, HeldPlate)>,
    /// Nodes held open ([`Tree::set_held`]).
    pub(crate) helds: Vec<(Key, Held)>,
    /// The slide the next layout starts, when it is not the usual one.
    pub(crate) slide_next: Option<NextSlide>,
    /// Hit-testing follows the painted rects (slides included).
    pub(crate) hit_painted: bool,
    /// The next `apply` lets what it removes go at once ([`Tree::cut_exits`]).
    pub(crate) cut_exits: bool,
    /// Changes swap by fading, nothing slides ([`Tree::swap_by_fading`]).
    pub(crate) swaps: bool,
    /// The swap also blurs ([`Tree::reveal_by_fading`]).
    pub(crate) reveals: bool,
    /// The first view fades in too ([`Tree::fade_in_first`]).
    pub(crate) fades_first: bool,
    /// What this `apply` inserted fading, shown whole at its end unless
    /// something left ([`crate::View::fades_in`]).
    pub(crate) entering: Vec<NodeId>,
    /// This `apply` made a node leave.
    pub(crate) replaced: bool,
    /// The boxes whose pointer lift glides, on a swapping tree only.
    pub(crate) lifts: Vec<Lift>,
    /// The keys and rects of the [`crate::View::slides`] nodes the last
    /// `apply` removed, for one of the same key entering elsewhere to slide
    /// on from; the next layout takes them.
    pub(crate) handed: Vec<(Key, Rect)>,
}

/// How the slides the next layout starts run ([`Tree::slide_with`]).
#[derive(Clone, Debug)]
pub(crate) struct NextSlide {
    pub duration: Duration,
    pub easing: Easing,
    /// The nodes that jump to their new place instead of sliding.
    pub still: Vec<Key>,
}

impl std::fmt::Debug for Tree {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tree")
            .field("nodes", &self.slots.iter().flatten().count())
            .field("roots", &self.roots)
            .field("dirty", &self.dirty)
            .field("highlight", &self.highlight)
            .field("reduced_motion", &self.reduced_motion)
            .finish_non_exhaustive()
    }
}

impl Tree {
    /// An empty tree animating on `theme`'s motion ladder and press scale;
    /// `reduced_motion` makes spatial and scale motion a single step while
    /// opacity fades stay.
    pub fn new(reduced_motion: bool, theme: &Theme) -> Tree {
        Tree {
            slots: Vec::new(),
            free: Vec::new(),
            roots: Vec::new(),
            taffy: TaffyTree::new(),
            dirty: true,
            laid_out: None,
            dpr: 1.0,
            applied_at: Instant::now(),
            highlight: Highlight::default(),
            reduced_motion,
            steps: false,
            ladder: theme.motion,
            press_scale: theme.press_scale,
            row_press_scale: theme.row_press_scale,
            overshoot: theme.overshoot,
            edge_reach: theme.scroll_edge.reach(),
            slider_metrics: SliderMetrics::of(theme),
            text_weights: theme.weights,
            fault: None,
            extents: Vec::new(),
            hit_rects: Vec::new(),
            glassless: Vec::new(),
            plate_edge: None,
            apart: Vec::new(),
            plates: Vec::new(),
            helds: Vec::new(),
            slide_next: None,
            hit_painted: false,
            cut_exits: false,
            swaps: false,
            reveals: false,
            fades_first: false,
            entering: Vec::new(),
            replaced: false,
            lifts: Vec::new(),
            tile_lifts: RefCell::default(),
            pieced: RefCell::default(),
            handed: Vec::new(),
        }
    }

    /// The first view applied fades in as anything inserted later does,
    /// instead of appearing at once: a popup that opens with its content.
    pub fn fade_in_first(&mut self) {
        self.fades_first = true;
    }

    /// From now on content that replaces content crossfades: what leaves
    /// fades out where it was, what enters fades in, both over the ladder's
    /// swap steps and with no blur, and nothing slides to make room or to
    /// take it; a [`Tree::slide_with`] still slides. A slide drawn under a
    /// fade put both in one place at once.
    pub fn swap_by_fading(&mut self) {
        self.swaps = true;
    }

    /// As [`Tree::swap_by_fading`] for a popup: what enters also sharpens
    /// and what leaves blurs, as the shell's menus do when they change.
    pub fn reveal_by_fading(&mut self) {
        self.swaps = true;
        self.reveals = true;
    }

    pub(crate) fn swap_in(&self) -> Duration {
        Duration::from_millis(u64::from(self.ladder.swap_in))
    }

    pub(crate) fn swap_out(&self) -> Duration {
        Duration::from_millis(u64::from(self.ladder.swap_out))
    }

    /// A popup's way out: the content swap's, at the person's speed, but
    /// kept when content changes at once.
    pub(crate) fn reveal_out(&self) -> Duration {
        self.ladder.ms(motion_tokens::SWAP_OUT_MS)
    }

    /// The box keyed `key` is painted (haze, fill, clip) and reported by
    /// [`Tree::painted_rect`] at `rect`, in surface coordinates, instead of
    /// its layout rect, until `None` puts it back. A capsule whose glass
    /// follows pieces that slide inside it, or its own glide, is drawn so.
    pub fn set_extent(&mut self, key: Key, rect: Option<Rect>) {
        self.extents.retain(|(k, _)| *k != key);
        if let Some(rect) = rect {
            self.extents.push((key, rect));
        }
    }

    /// The node keyed `key` answers the pointer in `rect`, in painted
    /// surface coordinates with no slide added, instead of its own rect,
    /// until `None` gives that back. Only the hit-test reads it: paint, the
    /// highlight fills, the focus ring and the clip its children get stay on
    /// the node's own rect, and its ancestors' clips still bound it. A bar
    /// piece whose cell is larger than its pill answers so.
    pub fn set_hit_rect(&mut self, key: Key, rect: Option<Rect>) {
        self.hit_rects.retain(|(k, _)| *k != key);
        if let Some(rect) = rect {
            self.hit_rects.push((key, rect));
        }
    }

    /// Whether the node takes the keyboard focus: a control, to a layout check.
    #[must_use]
    pub fn takes_focus(&self, id: NodeId) -> bool {
        self.slot(id).is_some_and(|s| s.focusable && !s.hover_only)
    }

    /// The hit rect set for the node `key`, if one is.
    #[must_use]
    pub fn hit_rect_of(&self, key: Key) -> Option<Rect> {
        self.hit_rects
            .iter()
            .find(|(k, _)| *k == key)
            .map(|(_, r)| *r)
    }

    /// While `glassless` is set the box keyed `key` skips its Haze: someone
    /// else paints the glass under it (a capsule joined to its window,
    /// CEL-D-013). Its fill, wash and stroke are unchanged.
    pub fn set_glassless(&mut self, key: Key, glassless: bool) {
        self.glassless.retain(|k| *k != key);
        if glassless {
            self.glassless.push(key);
        }
    }

    /// A plate is painted inside the box keyed `key`: after its own fill and
    /// haze and after its clip is pushed, before its children, at `plate.rect`
    /// as given. `None` takes it away.
    pub fn set_plate(&mut self, key: Key, plate: Option<HeldPlate>) {
        self.plates.retain(|(k, _)| *k != key);
        if let Some(plate) = plate {
            self.plates.push((key, plate));
        }
    }

    /// The plate set for the box `key`, if one is.
    #[must_use]
    pub fn plate_of(&self, key: Key) -> Option<HeldPlate> {
        self.plates.iter().find(|(k, _)| *k == key).map(|(_, p)| *p)
    }

    /// The node keyed `key` is held open (see [`Held`]); `None` lets it go.
    pub fn set_held(&mut self, key: Key, held: Option<Held>) {
        self.helds.retain(|(k, _)| *k != key);
        if let Some(held) = held {
            self.helds.push((key, held));
        }
    }

    /// How the node keyed `key` is held, if it is.
    #[must_use]
    pub fn held_of(&self, key: Key) -> Option<Held> {
        self.helds.iter().find(|(k, _)| *k == key).map(|(_, h)| *h)
    }

    /// Whether a pointer hit lands on what is painted (the node's slide and
    /// the extent [`Tree::set_extent`] gave count) instead of on its laid-out
    /// rect, which is the default: slides are visual only. A row whose pieces
    /// slide on the open spring asks for it.
    pub fn set_hit_painted(&mut self, on: bool) {
        self.hit_painted = on;
    }

    /// The slides the next layout starts (the one that follows the next
    /// `apply`) run for `duration` on `easing` instead of the theme's normal
    /// step, and the nodes keyed in `still` jump to their new place without a
    /// slide of their own: what is inside them slides from where it was drawn.
    /// Taken by that layout; reduced motion still makes every slide a step.
    pub fn slide_with(&mut self, duration: Duration, easing: Easing, still: &[Key]) {
        self.slide_next = Some(NextSlide {
            duration,
            easing,
            still: still.to_vec(),
        });
    }

    /// The nodes the next `apply` removes go at once, with no exit fade (a
    /// fade that stays under reduced motion would paint them over whatever
    /// takes their place). Taken by that `apply`.
    pub fn cut_exits(&mut self) {
        self.cut_exits = true;
    }

    /// The theme's [`celestina_paint::ScrollEdge::reach`].
    #[must_use]
    pub fn edge_reach(&self) -> f32 {
        self.edge_reach
    }

    /// Takes `theme`'s motion ladder and press scale for the animations
    /// started from now on (running ones finish as they were), and its
    /// slider anatomy, re-measuring every slider when it changed, and every
    /// text when the theme's text weight did.
    pub fn set_theme(&mut self, theme: &Theme) {
        self.ladder = theme.motion;
        self.press_scale = theme.press_scale;
        self.row_press_scale = theme.row_press_scale;
        self.overshoot = theme.overshoot;
        self.edge_reach = theme.scroll_edge.reach();
        if theme.weights != self.text_weights {
            self.text_weights = theme.weights;
            self.remeasure_text();
        }
        let metrics = SliderMetrics::of(theme);
        if metrics != self.slider_metrics {
            self.slider_metrics = metrics;
            let sliders: Vec<taffy::NodeId> = self
                .slots
                .iter()
                .flatten()
                .filter(|s| matches!(s.kind, ViewKind::Slider(_)))
                .map(|s| s.taffy)
                .collect();
            for node in sliders {
                let r = self.taffy.mark_dirty(node);
                self.checked("mark a slider for layout", r);
            }
            self.dirty = true;
        }
    }

    /// The theme's duration ladder, for what times its own motion.
    #[must_use]
    pub fn ladder(&self) -> MotionMs {
        self.ladder
    }

    /// `motion` on the theme's ladder.
    pub(crate) fn duration(&self, motion: Motion) -> Duration {
        motion.duration(&self.ladder)
    }

    /// Switches reduced motion; turning it on ends every running slide and
    /// recoil at its target, and stops what moves on its own (waves and
    /// marquees), which runs again when it is turned off.
    pub fn set_reduced_motion(&mut self, on: bool) {
        self.set_reduced_motion_at(on, Instant::now());
    }

    /// [`Tree::set_reduced_motion`] as of `now`.
    pub(crate) fn set_reduced_motion_at(&mut self, on: bool, now: Instant) {
        let switched = on != self.reduced_motion;
        self.reduced_motion = on;
        if switched {
            for slot in self.slots.iter_mut().flatten() {
                slot.ambient.switch_reduced(&slot.kind, on, now);
            }
        }
        if on {
            self.settle_spatial();
        }
    }

    /// Ends every spatial animation in flight at its target.
    fn settle_spatial(&mut self) {
        for slot in self.slots.iter_mut().flatten() {
            slot.scale.settle();
            slot.rotation.settle();
            slot.zoom.settle();
            slot.offset_x.settle();
            slot.offset_y.settle();
            slot.lag_h.settle();
            slot.lag_w.settle();
            slot.blur.settle();
        }
        self.tile_lifts
            .get_mut()
            .values_mut()
            .for_each(|l| l.settle());
    }

    /// While `on`, spatial motion falls in one step: slides, turns, zooms and
    /// recoils in flight end at their targets, and so do the ones started
    /// meanwhile (an apply and its layout that must move nothing on screen
    /// over time). Unlike [`Tree::set_reduced_motion`] it is no setting of the
    /// person's: [`Tree::reduced_motion`] answers the same, and what moves on
    /// its own (waves, their level's ramp, marquees) goes on as it was.
    pub fn set_steps(&mut self, on: bool) {
        self.steps = on;
        if on {
            self.settle_spatial();
        }
    }

    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// The policy for a spatial animation under the two switches.
    pub(crate) fn spatial(&self) -> Reduced {
        Reduced::spatial(self.reduced_motion || self.steps)
    }

    /// Pre-order: parent first, children in order, so the last child is
    /// painted on top. Hidden (`Display::None`) subtrees are left out, so
    /// they are neither painted, hit nor focused; leaving nodes are in
    /// (they are painted while they fade).
    pub fn paint_order(&self) -> Vec<NodeId> {
        self.walk(Scope::All)
            .into_iter()
            .filter_map(|v| match v {
                Visit::Enter(id) => Some(id),
                Visit::Leave(_) => None,
            })
            .collect()
    }

    /// The plates of the tree, in paint order: the rect at `now` (slides and
    /// height eases included) of every [`crate::View::glass_plate`] node and
    /// its corner radius, cut to what its clipping ancestors show. A plate cut
    /// to nothing, one that is leaving, one under a hidden node and one drawn
    /// at no opacity are left out, and so is what is inside a node painted
    /// elsewhere ([`Tree::set_apart`]) or in place on its own frost.
    pub fn plates(&self, now: Instant) -> Vec<(Rect, f32)> {
        self.plates_under(self.roots.iter().rev().map(|&id| (id, None)).collect(), now)
    }

    /// The plates of the subtrees in `stack`, each with the clip it is under,
    /// the last one first.
    pub(crate) fn plates_under(
        &self,
        mut stack: Vec<(NodeId, Option<Rect>)>,
        now: Instant,
    ) -> Vec<(Rect, f32)> {
        let from: Vec<NodeId> = stack.iter().map(|(id, _)| *id).collect();
        let mut out = Vec::new();
        while let Some((id, clip)) = stack.pop() {
            if self.is_apart(id) && !from.contains(&id) || self.on_frost(id) {
                continue;
            }
            let Some(slot) = self.slot(id).filter(|s| !s.hidden() && !s.leaving) else {
                continue;
            };
            let painted = self.painted_rect(id, now);
            let cut = |rect: Rect| clip.map_or(rect, |c| intersect(rect, c));
            if slot.glass_plate && self.effective_opacity(id, now) > 0.01 {
                let visible = cut(painted);
                if let ViewKind::Box { radius, .. } = slot.kind {
                    if visible.w > 0.0 && visible.h > 0.0 {
                        out.push((visible, radius));
                    }
                }
            }
            let inner = if slot.clip { Some(cut(painted)) } else { clip };
            stack.extend(slot.children.iter().rev().map(|&c| (c, inner)));
        }
        out
    }

    /// The compositor draws the [`crate::View::glass_plate`] boxes as plates:
    /// with `Some(edge)` they paint no fill and stroke `edge` as their
    /// outline. `None` paints them as cards.
    pub fn set_plate_edge(&mut self, edge: Option<Color>) {
        self.plate_edge = edge;
    }

    /// The outline set by [`Tree::set_plate_edge`].
    #[must_use]
    pub fn plate_edge(&self) -> Option<Color> {
        self.plate_edge
    }

    /// The visible tree in paint order under `scope`, each node entered and
    /// left. A stale or hidden scope node yields nothing.
    pub(crate) fn walk(&self, scope: Scope) -> Vec<Visit> {
        let mut stack: Vec<Visit> = match scope {
            Scope::All => self.roots.iter().rev().map(|&r| Visit::Enter(r)).collect(),
            Scope::Only(id) => vec![Visit::Enter(id)],
            Scope::Inside(parent) => match self.slot(parent) {
                Some(slot) => slot
                    .children
                    .iter()
                    .rev()
                    .map(|&c| Visit::Enter(c))
                    .collect(),
                None => Vec::new(),
            },
        };
        let mut out = Vec::new();
        while let Some(v) = stack.pop() {
            if let Visit::Enter(id) = v {
                let Some(slot) = self.slot(id) else {
                    continue;
                };
                if slot.hidden() {
                    continue;
                }
                stack.push(Visit::Leave(id));
                stack.extend(slot.children.iter().rev().map(|&c| Visit::Enter(c)));
            }
            out.push(v);
        }
        out
    }

    /// The slider under the point, as the pointer hit-test sees it: the
    /// key of the topmost interactive node at (`x`, `y`) when that node is
    /// a slider.
    pub fn slider_at(&self, x: f32, y: f32, now: Instant) -> Option<Key> {
        let id = crate::input::press_hit(self, x, y, now)?;
        let slot = self.slot(id)?;
        matches!(slot.kind, ViewKind::Slider(_)).then_some(slot.key)
    }

    /// The key of the raw area ([`crate::view::raw_area`]) that is the
    /// topmost interactive node at (`x`, `y`), if one is.
    pub fn raw_area_at(&self, x: f32, y: f32, now: Instant) -> Option<Key> {
        let id = crate::input::press_hit(self, x, y, now)?;
        let slot = self.slot(id)?;
        matches!(slot.kind, ViewKind::RawArea).then_some(slot.key)
    }

    /// The key of the focused node when it is a raw area.
    pub fn focused_raw_area(&self) -> Option<Key> {
        let slot = self.slot(self.highlight.focused?)?;
        matches!(slot.kind, ViewKind::RawArea).then_some(slot.key)
    }

    /// The top left corner of the shown raw area keyed `key`, logical px.
    pub fn raw_area_origin(&self, key: Key) -> Option<(f32, f32)> {
        let id = self.node_by_key(key)?;
        let slot = self.slot(id)?;
        if !matches!(slot.kind, ViewKind::RawArea) || slot.leaving || slot.hidden() {
            return None;
        }
        Some((slot.rect.x, slot.rect.y))
    }

    /// The keys of every node under (`x`, `y`), interactive or not, the
    /// topmost first: where a drop lands, for a target that is a card
    /// rather than a control.
    pub fn keys_at(&self, x: f32, y: f32, now: Instant) -> Vec<Key> {
        crate::input::keys_under(self, x, y, now)
    }

    /// The label of the node keyed `key` (the one [`Tree::node_by_key`]
    /// finds), if its view carried one.
    pub fn label_of(&self, key: Key) -> Option<&crate::view::LabelText> {
        let id = self.node_by_key(key)?;
        self.slot(id)?.label.as_ref()
    }

    /// Absolute rect in logical px after `layout`; empty for a stale id.
    /// Hit areas are these rects, unless [`Tree::set_hit_rect`] gave a node
    /// another one: slides and recoils are visual only.
    pub fn rect(&self, id: NodeId) -> Rect {
        self.slot(id).map_or(EMPTY, |s| s.rect)
    }

    /// The node's key; [`Key::STALE`] for an id the tree no longer holds.
    pub fn key_of(&self, id: NodeId) -> Key {
        self.slot(id).map_or(Key::STALE, |s| s.key)
    }

    /// The first node in paint order (hidden ones included) with `key`
    /// that is not leaving, else the first leaving one. A node under a
    /// leaving one is leaving too: it fades with its ancestor and is out of
    /// layout. Keys are matched among siblings; a product that wants events
    /// to name one node keeps its keys unique across the view.
    pub fn node_by_key(&self, key: Key) -> Option<NodeId> {
        let mut leaving = None;
        let mut stack: Vec<(NodeId, bool)> =
            self.roots.iter().rev().map(|&id| (id, false)).collect();
        while let Some((id, under)) = stack.pop() {
            let Some(slot) = self.slot(id) else {
                continue;
            };
            let gone = under || slot.leaving;
            if slot.key == key {
                if !gone {
                    return Some(id);
                }
                leaving = leaving.or(Some(id));
            }
            stack.extend(slot.children.iter().rev().map(|&c| (c, gone)));
        }
        leaving
    }

    /// The editor of the field the product named `id`: the first such node
    /// in paint order that is not leaving, nor under a leaving one.
    pub fn field(&self, id: FieldId) -> Option<&Field> {
        let node = self.field_node(id)?;
        self.slot(node)?.field.as_ref()
    }

    /// [`Tree::field`], to set its text or edit it.
    pub fn field_mut(&mut self, id: FieldId) -> Option<&mut Field> {
        let node = self.field_node(id)?;
        self.slot_mut(node)?.field.as_mut()
    }

    /// The editor the product named `id`: the first such node in paint
    /// order that is not leaving, nor under a leaving one.
    pub fn editor(&self, id: EditorId) -> Option<&TextEditor> {
        let node = self.editor_node(id)?;
        self.slot(node)?.editor.as_deref()
    }

    /// [`Tree::editor`], to set its text, colours or marks.
    pub fn editor_mut(&mut self, id: EditorId) -> Option<&mut TextEditor> {
        let node = self.editor_node(id)?;
        self.slot_mut(node)?.editor.as_deref_mut()
    }

    pub(crate) fn editor_node(&self, id: EditorId) -> Option<NodeId> {
        self.staying(|kind| matches!(kind, ViewKind::Editor { id: e, .. } if *e == id))
    }

    /// What the slider keyed `key` shows (its level after any press, drag
    /// or key since the last view), or `None` when that node is not a
    /// slider.
    pub fn slider(&self, key: Key) -> Option<Slider> {
        match self.slot(self.node_by_key(key)?)?.kind {
            ViewKind::Slider(s) => Some(s),
            _ => None,
        }
    }

    fn field_node(&self, id: FieldId) -> Option<NodeId> {
        self.staying(|kind| matches!(kind, ViewKind::Field { id: f, .. } if *f == id))
    }

    /// The first node in paint order whose kind `wanted` takes, leaving out
    /// the ones that leave with everything under them: only the top of what
    /// leaves is marked.
    fn staying(&self, wanted: impl Fn(&ViewKind) -> bool) -> Option<NodeId> {
        let mut stack: Vec<NodeId> = self.roots.iter().rev().copied().collect();
        while let Some(node) = stack.pop() {
            let Some(slot) = self.slot(node).filter(|s| !s.leaving) else {
                continue;
            };
            if wanted(&slot.kind) {
                return Some(node);
            }
            stack.extend(slot.children.iter().rev());
        }
        None
    }

    /// Whether any opacity, scale, slide or wave level is in flight. The
    /// motion of waves and marquees is not counted ([`Tree::ambient_wait`]).
    pub fn is_animating(&self, now: Instant) -> bool {
        self.slots.iter().flatten().any(|s| s.is_animating(now))
            || lifts_moving(&self.lifts, now)
            || self.tiles_moving(now)
    }

    pub fn highlight(&self) -> Highlight {
        self.highlight
    }

    pub(crate) fn set_highlight(&mut self, h: Highlight) {
        self.highlight = h;
    }

    /// On a swapping tree, the pointer lifts glide from `now` towards the
    /// highlight; the pointer is the only thing that moves them.
    pub(crate) fn glide_lifts(&mut self, now: Instant) {
        if self.swaps {
            let pace = (
                self.duration(Motion::Fast),
                Reduced::spatial(self.reduced_motion),
            );
            glide_lifts(&mut self.lifts, self.highlight, pace, now);
        }
    }

    /// How far the box `id` is lifted at `now` while its lift glides or
    /// holds: (hover, press). `None` on a tree that does not swap.
    pub(crate) fn lift_at(&self, id: NodeId, now: Instant) -> Option<(f32, f32)> {
        if !self.swaps {
            return None;
        }
        let lift = self.lifts.iter().find(|lift| lift.id == id);
        Some(lift.map_or((0.0, 0.0), |lift| lift.at(now)))
    }

    /// The node's opacity at `now` times every ancestor's: what it is drawn
    /// with; 0 for a stale id.
    pub fn effective_opacity(&self, id: NodeId, now: Instant) -> f32 {
        if self.slot(id).is_none() {
            return 0.0;
        }
        let mut opacity = 1.0;
        let mut current = Some(id);
        while let Some(slot) = current.and_then(|i| self.slot(i)) {
            opacity *= slot.opacity.value(now);
            current = slot.parent;
        }
        opacity
    }

    /// The blur the node's subtree is painted through at `now`, sigma in
    /// logical px, and whether it is leaving; `None` for a stale id.
    pub fn blur_of(&self, id: NodeId, now: Instant) -> Option<(f32, bool)> {
        self.slot(id).map(|s| (s.blur.value(now), s.leaving))
    }

    /// The node's own recoil scale at `now`; 1 for a stale id.
    pub fn scale(&self, id: NodeId, now: Instant) -> f32 {
        self.slot(id).map_or(1.0, |s| s.scale.value(now))
    }

    /// The node's own rotation at `now`, in degrees clockwise about its
    /// centre; 0 for a stale id.
    pub fn rotation(&self, id: NodeId, now: Instant) -> f32 {
        self.slot(id).map_or(0.0, |s| s.rotation.value(now))
    }

    /// The node's zoom at `now` ([`crate::View::zoom`]), the press recoil
    /// not included; 1.0 for a stale id.
    pub fn zoom(&self, id: NodeId, now: Instant) -> f32 {
        self.slot(id).map_or(1.0, |s| s.zoom.value(now))
    }

    /// The node's own slide at `now`, relative to its parent's; (0, 0) for
    /// a stale id.
    pub fn offset(&self, id: NodeId, now: Instant) -> (f32, f32) {
        self.slot(id).map_or((0.0, 0.0), |s| {
            (s.offset_x.value(now), s.offset_y.value(now))
        })
    }

    /// The parent of node `id`; `None` for a root or a stale id.
    #[must_use]
    pub fn parent_of(&self, id: NodeId) -> Option<NodeId> {
        self.slot(id).and_then(|s| s.parent)
    }

    /// The first layout fault since the last call, if any.
    pub fn take_fault(&mut self) -> Option<TreeError> {
        self.fault.take()
    }

    /// Keeps the first fault: later ones are usually its consequences.
    pub(crate) fn checked<T>(&mut self, op: &'static str, r: taffy::TaffyResult<T>) -> Option<T> {
        match r {
            Ok(v) => Some(v),
            Err(source) => {
                self.fault.get_or_insert(TreeError::Layout { op, source });
                None
            }
        }
    }

    pub(crate) fn slot(&self, id: NodeId) -> Option<&Slot> {
        self.slots.get(id).and_then(Option::as_ref)
    }

    pub(crate) fn slot_mut(&mut self, id: NodeId) -> Option<&mut Slot> {
        self.slots.get_mut(id).and_then(Option::as_mut)
    }

    /// Stores `slot` in a free id (or a new one) and returns it.
    pub(crate) fn alloc(&mut self, slot: Slot) -> NodeId {
        match self.free.pop() {
            Some(id) if id < self.slots.len() => {
                self.slots[id] = Some(slot);
                id
            }
            _ => {
                self.slots.push(Some(slot));
                self.slots.len() - 1
            }
        }
    }

    /// The id the next `alloc` returns.
    pub(crate) fn next_id(&self) -> NodeId {
        match self.free.last() {
            Some(&id) if id < self.slots.len() => id,
            _ => self.slots.len(),
        }
    }

    /// Whether `id` is a live node drawn in the tree: neither it nor an
    /// ancestor is hidden or leaving.
    pub(crate) fn is_shown(&self, id: NodeId) -> bool {
        let mut current = Some(id);
        while let Some(i) = current {
            let Some(slot) = self.slot(i) else {
                return false;
            };
            if slot.hidden() || slot.leaving {
                return false;
            }
            current = slot.parent;
        }
        true
    }

    /// Whether `id` is `ancestor` or below it.
    pub(crate) fn is_within(&self, id: NodeId, ancestor: NodeId) -> bool {
        let mut current = Some(id);
        while let Some(i) = current {
            if i == ancestor {
                return true;
            }
            current = self.slot(i).and_then(|s| s.parent);
        }
        false
    }

    /// Drops every leaving node whose fade has settled, with its subtree.
    pub(crate) fn prune(&mut self, now: Instant) {
        let settled: Vec<NodeId> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(id, s)| {
                s.as_ref()
                    .filter(|s| s.leaving && !s.opacity.is_animating(now))
                    .map(|_| id)
            })
            .collect();
        for id in settled {
            // An ancestor pruned first took this one with it.
            if self.slot(id).is_some() {
                self.remove_subtree(id);
            }
        }
    }

    /// Removes `id` and everything below it: from its parent (or the
    /// roots), from taffy and from the highlight, before any id is reused.
    fn remove_subtree(&mut self, id: NodeId) {
        match self.slot(id).and_then(|s| s.parent) {
            Some(parent) => {
                if let Some(p) = self.slot_mut(parent) {
                    p.children.retain(|&c| c != id);
                }
            }
            None => self.roots.retain(|&r| r != id),
        }
        let mut stack = vec![id];
        let mut removed = Vec::new();
        while let Some(n) = stack.pop() {
            let Some(slot) = self.slots.get_mut(n).and_then(Option::take) else {
                continue;
            };
            let r = self.taffy.remove(slot.taffy);
            self.checked("remove a node", r);
            stack.extend(slot.children);
            removed.push(n);
        }
        self.highlight.forget(|n| removed.contains(&n));
        self.lifts.retain(|lift| !removed.contains(&lift.id));
        self.free.extend(removed);
        self.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_paint::Theme;

    use super::*;
    use crate::{
        curve::{Motion, LINEAR},
        testing::{card, card_with_rows, dur, fake_measure, id, row_key, row_view, AVAILABLE},
        view,
    };

    #[test]
    fn a_node_whose_children_leave_lays_out_again() {
        let theme = Theme::dark();
        let t0 = std::time::Instant::now();
        let later = t0 + Duration::from_secs(5);
        let root = || view::row(Key::named("root"));
        let placed = || {
            view::row(Key::named("placed"))
                .size(10.0, 10.0)
                .absolute(4.0, 4.0)
        };
        let kept = || view::row(Key::named("kept")).size(5.0, 5.0);
        let inner = || view::row(Key::named("inner")).size(40.0, 40.0);
        // A root left with nothing, a node left with nothing, and a node
        // hidden as its child leaves.
        let cases: [(view::View, view::View); 3] = [
            (root().child(placed()), root()),
            (root().child(inner().child(placed())), root().child(inner())),
            (
                root().child(inner().child(placed()).child(kept())),
                root().child(inner().child(kept()).hidden(true)),
            ),
        ];
        for (full, empty) in cases {
            let mut tree = Tree::new(false, &theme);
            let show = |tree: &mut Tree, view: &view::View, at, width: f32| {
                tree.apply(view.clone(), at);
                tree.layout_measured((width, 100.0), fake_measure);
            };
            show(&mut tree, &full, t0, 100.0);
            show(&mut tree, &empty, t0, 100.0);
            // Once the leaving node has faded it is gone for good.
            show(&mut tree, &empty, later, 100.0);
            show(&mut tree, &empty, later, 120.0);
            // And it comes back as a node like any other.
            show(&mut tree, &full, later, 100.0);
            assert!(tree.take_fault().is_none());
            assert!(tree.node_by_key(Key::named("placed")).is_some_and(|id| {
                let rect = tree.rect(id);
                (rect.w, rect.h) == (10.0, 10.0)
            }));
        }
    }

    #[test]
    fn paint_order_is_preorder_last_child_on_top() {
        let mut tree = Tree::new(false, &Theme::dark());
        let rows = (0..3).map(|i| {
            let r = row_view(i);
            if i == 1 {
                r.child(view::col(Key::named("inner")).size(1.0, 1.0))
            } else {
                r
            }
        });
        tree.apply(card(rows), Instant::now());
        let card = id(&tree, Key::named("card"));
        let inner = id(&tree, Key::named("inner"));
        let rows = [0, 1, 2].map(|i| id(&tree, row_key(i)));
        assert_eq!(
            tree.paint_order(),
            vec![card, rows[0], rows[1], inner, rows[2]]
        );
    }

    #[test]
    fn a_scoped_walk_covers_one_subtree() {
        let mut tree = Tree::new(false, &Theme::dark());
        let rows = (0..3).map(|i| {
            if i == 1 {
                row_view(i).child(view::col(Key::named("inner")).size(1.0, 1.0))
            } else {
                row_view(i)
            }
        });
        tree.apply(card(rows), Instant::now());
        let card = id(&tree, Key::named("card"));
        let rows = [0, 1, 2].map(|i| id(&tree, row_key(i)));
        let enters = |scope| {
            tree.walk(scope)
                .into_iter()
                .filter_map(|v| match v {
                    Visit::Enter(id) => Some(id),
                    Visit::Leave(_) => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(enters(Scope::All), tree.paint_order());
        let inner = id(&tree, Key::named("inner"));
        assert_eq!(enters(Scope::Only(rows[1])), vec![rows[1], inner]);
        assert_eq!(enters(Scope::Only(card)), tree.paint_order());
    }

    #[test]
    fn slider_at_names_only_a_slider_under_the_point() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        let view = view::col(Key::named("card"))
            .width(300.0)
            .padding(20.0)
            .child(row_view(0))
            .child(
                view::slider(Key::named("level"), Slider::new(50))
                    .width(260.0)
                    .height(24.0),
            );
        tree.apply(view, t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        let slider = tree.rect(id(&tree, Key::named("level")));
        let row = tree.rect(id(&tree, row_key(0)));
        assert_eq!(
            tree.slider_at(slider.x + 5.0, slider.y + 5.0, t0),
            Some(Key::named("level"))
        );
        assert_eq!(tree.slider_at(row.x + 5.0, row.y + 5.0, t0), None);
        assert_eq!(tree.slider_at(-10.0, -10.0, t0), None);
        assert_eq!(tree.slider_at(f32::NAN, 5.0, t0), None);
    }

    #[test]
    fn hidden_subtrees_are_left_out_of_the_walk() {
        let t0 = Instant::now();
        let with_inner = |hidden: bool| {
            card((0..3).map(|i| {
                let r = row_view(i);
                if i == 1 {
                    r.child(view::col(Key::named("inner")).size(1.0, 1.0))
                        .hidden(hidden)
                } else {
                    r
                }
            }))
        };
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(with_inner(true), t0);
        let card = id(&tree, Key::named("card"));
        let inner = id(&tree, Key::named("inner"));
        let rows = [0, 1, 2].map(|i| id(&tree, row_key(i)));
        assert_eq!(tree.paint_order(), vec![card, rows[0], rows[2]]);
        tree.apply(with_inner(false), t0);
        assert_eq!(
            tree.paint_order(),
            vec![card, rows[0], rows[1], inner, rows[2]]
        );
    }

    #[test]
    fn keys_and_ids_map_both_ways() {
        let (tree, card, rows) = card_with_rows();
        assert_eq!(tree.key_of(card), Key::named("card"));
        assert_eq!(tree.key_of(rows[2]), row_key(2));
        assert_eq!(tree.node_by_key(row_key(1)), Some(rows[1]));
        assert_eq!(tree.node_by_key(Key::named("nothing")), None);
    }

    #[test]
    fn stale_ids_read_as_empty() {
        let (tree, _, _) = card_with_rows();
        let stale: NodeId = 999;
        let r = tree.rect(stale);
        assert_eq!((r.x, r.y, r.w, r.h), (0.0, 0.0, 0.0, 0.0));
        assert_eq!(tree.key_of(stale), Key::STALE);
        assert_eq!(tree.effective_opacity(stale, Instant::now()), 0.0);
    }

    #[test]
    fn effective_opacity_multiplies_the_ancestors() {
        let t0 = Instant::now();
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(
            card((0..3).map(|i| row_view(i).opacity(0.5))).opacity(0.5),
            t0,
        );
        let row = id(&tree, row_key(0));
        assert_eq!(tree.effective_opacity(row, t0), 0.25);
    }

    #[test]
    fn is_animating_follows_any_property() {
        let (mut tree, _, rows) = card_with_rows();
        let t0 = Instant::now();
        assert!(!tree.is_animating(t0));
        if let Some(slot) = tree.slot_mut(rows[2]) {
            slot.opacity
                .animate_to(0.0, dur(Motion::Fast), LINEAR, t0, Reduced::Opacity);
        }
        assert!(tree.is_animating(t0));
        assert!(!tree.is_animating(t0 + dur(Motion::Fast)));
        if let Some(slot) = tree.slot_mut(rows[1]) {
            slot.scale
                .animate_to(0.5, dur(Motion::Fast), LINEAR, t0, Reduced::Opacity);
        }
        assert!(tree.is_animating(t0 + Duration::from_millis(50)));
    }

    #[test]
    fn reduced_motion_settles_running_spatial_motion() {
        let (mut tree, _, rows) = card_with_rows();
        let t0 = Instant::now();
        if let Some(slot) = tree.slot_mut(rows[0]) {
            slot.scale
                .animate_to(0.96, dur(Motion::Slow), LINEAR, t0, Reduced::Opacity);
            slot.opacity
                .animate_to(0.0, dur(Motion::Slow), LINEAR, t0, Reduced::Opacity);
        }
        tree.set_reduced_motion(true);
        assert!(tree.reduced_motion());
        assert_eq!(tree.scale(rows[0], t0), 0.96);
        // Opacity keeps fading.
        assert!(tree.is_animating(t0));
    }

    #[test]
    fn the_tree_starts_empty() {
        let tree = Tree::new(false, &Theme::dark());
        assert!(tree.paint_order().is_empty());
        assert_eq!(tree.highlight(), Highlight::default());
        assert!(!tree.is_animating(Instant::now()));
        let mut tree = tree;
        tree.layout_measured(AVAILABLE, fake_measure);
        assert!(tree.take_fault().is_none());
    }
}
