//! Dragging a live activity between the Island and the bar (CEL-D-050): what
//! was taken hold of, where the pointer carries it, and what putting it down
//! asks for. Both are this surface's, so it is no Wayland drag.

use std::time::{Duration, Instant};

use celestina_paint::{Painter, Rect, Theme};
use celestina_shell::live::{Action, Kind, Place};
use celestina_ui::{Key, Motion, Tree, ONE_UI};
use celestina_wayland::InputEvent;

use super::{drag::Press, view, Live};
use crate::{
    island::{
        state::{CAPSULE_H, TOP_GAP},
        Island, IslandAction, BTN_LEFT,
    },
    sheet::silhouette::Shape,
};

/// An activity under a press.
#[derive(Clone, Copy, Debug)]
pub struct Grip {
    id: u64,
    kind: Kind,
    from: Place,
    /// The bar's node it was taken from; none on the Island.
    node: Option<Key>,
    home: Rect,
    /// Where it was pressed.
    at: (f32, f32),
}

/// An activity off its place, under the pointer or on its way back.
#[derive(Debug)]
pub struct Carry {
    grip: Grip,
    /// Where the pointer is, or let go of it.
    at: (f32, f32),
    /// Where it goes back to, and since when.
    back: Option<(Rect, Instant)>,
    /// How long the way back takes.
    time: Duration,
    tree: Tree,
}

impl Carry {
    fn new(grip: Grip, at: (f32, f32), theme: &Theme) -> Self {
        Self {
            grip,
            at,
            back: None,
            time: Motion::Normal.duration(&theme.motion),
            tree: Tree::new(true, theme),
        }
    }

    /// The activity carried.
    pub(super) fn id(&self) -> u64 {
        self.grip.id
    }

    fn returned(&self, now: Instant) -> bool {
        self.back
            .is_some_and(|(_, since)| now.saturating_duration_since(since) >= self.time)
    }

    /// Its capsule at `now`, on whole px, held by the point it was pressed at.
    fn rect(&self, now: Instant) -> Rect {
        let w = self
            .tree
            .node_by_key(view::lifted_key())
            .map_or(0.0, |id| self.tree.rect(id).w);
        let Grip { home, at, .. } = self.grip;
        let mut x = self.at.0 - (at.0 - home.x).clamp(0.0, w);
        let mut y = self.at.1 - (at.1 - home.y).clamp(0.0, CAPSULE_H);
        if let Some((home, since)) = self.back {
            let passed = now.saturating_duration_since(since).as_secs_f32();
            let k = ONE_UI.eval(passed / self.time.as_secs_f32());
            x += (home.x - x) * k;
            y += (home.y + (home.h - CAPSULE_H) / 2.0 - y) * k;
        }
        Rect {
            x: x.round(),
            y: y.round(),
            w,
            h: CAPSULE_H,
        }
    }
}

impl Live {
    /// Whether the pointer carries an activity: one on its way back is free.
    fn carrying(&self) -> bool {
        self.carry
            .as_ref()
            .is_some_and(|carry| carry.back.is_none())
    }

    /// Where the carried activity is, for what redraws when it moves.
    pub(in crate::island) fn carried_to(&self) -> Option<(f32, f32)> {
        self.carry.as_ref().map(|carry| carry.at)
    }

    /// The activity whose segment is off the Island.
    pub(super) fn carried(&self) -> Option<u64> {
        let grip = self.carry.as_ref()?.grip;
        (grip.from == Place::Island).then_some(grip.id)
    }

    /// The bar's node whose activity is off it.
    pub(in crate::island) fn carried_node(&self) -> Option<Key> {
        self.carry.as_ref()?.grip.node
    }

    pub(in crate::island) fn carry_moves(&self) -> bool {
        self.carry.as_ref().is_some_and(|c| c.back.is_some())
    }

    /// Forgets the press and what it carries; whether anything was carried.
    pub(super) fn drop_carry(&mut self) -> bool {
        self.grip = Press::default();
        self.carry.take().is_some()
    }

    /// Lets go of what is back in its place; whether it was.
    pub(super) fn settle_carry(&mut self, now: Instant) -> bool {
        self.carry.take_if(|carry| carry.returned(now)).is_some()
    }

    /// Shuts the card of `id`, so its segment has its side again.
    fn fold(&mut self, id: u64) {
        self.hovered.take_if(|held| *held == id);
        self.announced.take_if(|(held, _)| *held == id);
        self.arrange();
    }
}

impl Island {
    /// The drag of an activity, before anything else on the surface takes
    /// `ev`: `Some` when the event is the drag's.
    pub(in crate::island) fn carry_input(
        &mut self,
        ev: &InputEvent,
        now: Instant,
    ) -> Option<Vec<IslandAction>> {
        if self.live.carrying() {
            match *ev {
                InputEvent::PointerMotion { x, y } => {
                    if let Some(carry) = self.live.carry.as_mut() {
                        carry.at = (x, y);
                    }
                    return Some(Vec::new());
                }
                InputEvent::PointerRelease {
                    x,
                    y,
                    button: BTN_LEFT,
                    ..
                } => return Some(self.put_down(x, y, now).into_iter().collect()),
                InputEvent::PointerPress { .. }
                | InputEvent::PointerRelease { .. }
                | InputEvent::Axis { .. } => return Some(Vec::new()),
                InputEvent::PointerLeave | InputEvent::FocusLost => self.send_back(now),
                _ => {}
            }
            return None;
        }
        if matches!(ev, InputEvent::FocusLost) {
            self.live.grip = Press::default();
        }
        let start = self.live.settings.drag_start_px as f32;
        let mut press = std::mem::take(&mut self.live.grip);
        let began = press.pointer(ev, start, |x, y| self.grip_at(x, y, now));
        self.live.grip = press;
        let (grip, _) = began?;
        let InputEvent::PointerMotion { x, y } = *ev else {
            return None;
        };
        // The trees under it lose the press, so the release is no click.
        self.capsule_pointer(&InputEvent::PointerLeave, now);
        if let Some(bar) = self.bar.as_mut() {
            bar.leave(now);
        }
        self.live.carry = Some(Carry::new(grip, (x, y), &self.theme));
        self.live.fold(grip.id);
        self.stale = true;
        Some(Vec::new())
    }

    /// The activity a press at (`x`, `y`) takes hold of: a segment, the head
    /// of its open card or a capsule of the bar, never by a button. None
    /// while a page or a window is open.
    fn grip_at(&self, x: f32, y: f32, now: Instant) -> Option<Grip> {
        if self.state.is_open() || self.sheets.is_open() || self.live.locked {
            return None;
        }
        let at = (x, y);
        let on_bar = self
            .bar
            .as_ref()
            .filter(|_| self.on_bar(x, y, now))
            .and_then(|bar| {
                let mut all = self.live.activities.iter();
                all.find_map(|a| Some((a, bar.live_at(a, x, y)?)))
            });
        if let Some((activity, (node, home))) = on_bar {
            return Some(Grip {
                id: activity.id,
                kind: activity.kind,
                from: Place::Bar,
                node: Some(node),
                home,
                at,
            });
        }
        // While lent the notices surface paints it: nothing could be lifted.
        if !self.paints_capsule(now) {
            return None;
        }
        let layout = self.live.layout;
        let under = |key: Key| self.capsule_rect(key).filter(|r| r.contains(x, y));
        self.live
            .activities
            .iter()
            .filter(|a| a.kind.has_capsule())
            .find_map(|a| {
                let home = if layout.below == Some(a.id) {
                    under(view::head_key())
                } else if [layout.left, layout.right].contains(&Some(a.id)) {
                    under(view::segment_key(a.id))
                } else {
                    None
                }?;
                let mut buttons = a.actions(Place::Island).into_iter();
                (!buttons.any(|act| under(view::action_key(a.id, act)).is_some())).then_some(Grip {
                    id: a.id,
                    kind: a.kind,
                    from: Place::Island,
                    node: None,
                    home,
                    at,
                })
            })
    }

    /// Which of the two (`x`, `y`) is on: the Island, or the bar's band
    /// beside it.
    fn place_at(&self, x: f32, y: f32, now: Instant) -> Option<Place> {
        if self.state.rect(now, self.size.0).contains(x, y) {
            return Some(Place::Island);
        }
        let band = Rect {
            x: 0.0,
            y: 0.0,
            w: self.size.0,
            h: TOP_GAP + CAPSULE_H,
        };
        (self.bar.is_some() && band.contains(x, y)).then_some(Place::Bar)
    }

    /// Lets go of the carried activity at (`x`, `y`): it goes to the other
    /// place, or back to its own.
    fn put_down(&mut self, x: f32, y: f32, now: Instant) -> Option<IslandAction> {
        let grip = self.live.carry.as_ref()?.grip;
        let to = self.place_at(x, y, now);
        let action = match (grip.from, to) {
            (Place::Island, Some(Place::Bar)) => Action::ToBar,
            (Place::Bar, Some(Place::Island)) => Action::ToIsland,
            _ => {
                self.send_back(now);
                return None;
            }
        };
        // The bar may have no piece or no room for it.
        let mut all = self.live.activities.iter();
        if !all.any(|a| a.id == grip.id && a.actions(grip.from).contains(&action)) {
            self.send_back(now);
            return None;
        }
        self.live.drop_carry();
        self.stale = true;
        Some(IslandAction::Live {
            id: grip.id,
            kind: grip.kind,
            action,
        })
    }

    /// The carried activity glides back to where it is now drawn from; at once
    /// under reduced motion.
    fn send_back(&mut self, now: Instant) {
        let Some(grip) = self.live.carry.as_ref().map(|carry| carry.grip) else {
            return;
        };
        self.stale = true;
        if self.reduced {
            self.live.drop_carry();
            return;
        }
        let home = match grip.node {
            Some(node) => self.bar.as_ref().and_then(|bar| bar.home_rect(node)),
            None => self.capsule_rect(view::segment_key(grip.id)),
        };
        if let Some(carry) = self.live.carry.as_mut() {
            carry.back = Some((home.unwrap_or(grip.home), now));
        }
    }

    /// Builds and lays out what is carried.
    pub(in crate::island) fn lay_carry(
        &mut self,
        now: Instant,
        lay: &mut dyn FnMut(&mut Tree, (f32, f32)),
    ) {
        let live = &mut self.live;
        let Some(carry) = live.carry.as_mut() else {
            return;
        };
        let Some(activity) = live.activities.iter().find(|a| a.id == carry.grip.id) else {
            return;
        };
        let max_w = live.settings.segment_max_w as f32;
        carry
            .tree
            .apply(view::lifted(activity, max_w, &self.theme), now);
        lay(&mut carry.tree, self.size);
    }

    /// The glass of what is carried: in the blur region, never in the input
    /// one, for the pointer that carries it is grabbed.
    pub(in crate::island) fn carry_shape(&self, now: Instant) -> Option<Shape> {
        let rect = self.live.carry.as_ref()?.rect(now);
        (rect.w > 0.0).then_some((rect, self.theme.radius_lg))
    }

    /// Paints what is carried, over everything else.
    pub(in crate::island) fn paint_carry(&mut self, painter: &mut Painter, now: Instant) {
        let Some((rect, radius)) = self.carry_shape(now) else {
            return;
        };
        let Some(carry) = self.live.carry.as_mut() else {
            return;
        };
        // Its glass shows what is behind the surface, not the words under it.
        painter.erase_rounded(rect, radius);
        painter.haze(rect, radius);
        painter.push_state();
        painter.translate(rect.x, rect.y);
        carry.tree.paint(painter, now);
        painter.pop_state();
    }
}
