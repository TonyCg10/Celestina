//! The pointer area ([`ViewKind::PointerArea`]): raw, node-local pointer events with capture
//! (pan, crop, ink, rubber band), wheel with modifiers, click counts and cursor regions.
#![forbid(unsafe_code)]

use std::{
    ops::BitOr,
    time::{Duration, Instant},
};

use celestina_paint::Rect;
use celestina_wayland::{CursorShape, InputEvent};

use crate::{
    input::{KeyMods, UiEvent, BTN_LEFT, BTN_MIDDLE},
    key::Key,
    tree::{NodeId, Tree},
    view::ViewKind,
};

/// Linux `BTN_RIGHT`.
pub(crate) const BTN_RIGHT: u32 = 0x111;

/// The longest wait from one press to the next that still counts it as the
/// next click of a double (or triple) click.
pub const DOUBLE_CLICK: Duration = Duration::from_millis(400);
/// How far, in logical px, the next press of a double click may land.
pub const DOUBLE_CLICK_SLOP: f32 = 4.0;

/// Double clicks of nodes that only report [`crate::UiEvent::Click`] (a
/// row, a tile): two clicks on one node within [`DOUBLE_CLICK`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClickPair {
    last: Option<(Key, Instant)>,
}

impl ClickPair {
    /// Records a click on `key` at `now`: `true` when it is the second click
    /// of a double click, after which the pair starts over (a third click
    /// is a first one again).
    pub fn click(&mut self, key: Key, now: Instant) -> bool {
        let double = self.last.is_some_and(|(last, at)| {
            last == key && now.saturating_duration_since(at) <= DOUBLE_CLICK
        });
        self.last = if double { None } else { Some((key, now)) };
        double
    }
}

#[cfg(test)]
mod click_pair_tests {
    use super::*;

    #[test]
    fn two_clicks_on_one_node_in_time_are_a_double_click_once() {
        let (a, b) = (Key::named("a"), Key::named("b"));
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let mut pair = ClickPair::default();
        assert!(!pair.click(a, t0));
        assert!(pair.click(a, ms(300)));
        // A third click starts over.
        assert!(!pair.click(a, ms(350)));
        // Too late, or on another node, is a first click.
        assert!(!pair.click(a, ms(900)));
        assert!(!pair.click(b, ms(950)));
        assert!(pair.click(b, ms(1000)));
    }
}

/// What a pointer area asks of the pointer.
#[derive(Clone, Debug, PartialEq)]
pub struct PointerSpec {
    /// The cursor while hovered, where no region holds the pointer.
    pub cursor: CursorShape,
    /// Node-local rects with their cursor; the first that holds the pointer
    /// wins, else `cursor`. Read on every motion, before the product hears
    /// of it.
    pub cursor_regions: Vec<(Rect, CursorShape)>,
    /// The cursor while a press is captured; `None` keeps the hover one.
    pub drag_cursor: Option<CursorShape>,
    /// The buttons that press and capture; the others do nothing here.
    pub buttons: ButtonMask,
    /// The wheel is the area's ([`PointerPhase::Wheel`]); else it stays a
    /// [`UiEvent::Scroll`].
    pub wheel: bool,
    /// In the Tab order; a press focuses it.
    pub focusable: bool,
}

impl Default for PointerSpec {
    /// The default cursor, no regions, the left button, no wheel, not
    /// focusable.
    fn default() -> PointerSpec {
        PointerSpec {
            cursor: CursorShape::Default,
            cursor_regions: Vec::new(),
            drag_cursor: None,
            buttons: ButtonMask::LEFT,
            wheel: false,
            focusable: false,
        }
    }
}

/// A set of pointer buttons; combine with `|`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonMask(u8);

impl ButtonMask {
    pub const NONE: ButtonMask = ButtonMask(0);
    pub const LEFT: ButtonMask = ButtonMask(1);
    pub const MIDDLE: ButtonMask = ButtonMask(2);
    pub const RIGHT: ButtonMask = ButtonMask(4);

    pub fn contains(self, button: PointerButton) -> bool {
        let bit = match button {
            PointerButton::Left => ButtonMask::LEFT,
            PointerButton::Middle => ButtonMask::MIDDLE,
            PointerButton::Right => ButtonMask::RIGHT,
        };
        self.0 & bit.0 != 0
    }
}

impl BitOr for ButtonMask {
    type Output = ButtonMask;

    fn bitor(self, other: ButtonMask) -> ButtonMask {
        ButtonMask(self.0 | other.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    Left,
    Middle,
    Right,
}

impl PointerButton {
    fn of(code: u32) -> Option<PointerButton> {
        match code {
            BTN_LEFT => Some(PointerButton::Left),
            BTN_MIDDLE => Some(PointerButton::Middle),
            BTN_RIGHT => Some(PointerButton::Right),
            _ => None,
        }
    }
}

/// What the pointer did over (or, captured, away from) a pointer area.
#[derive(Clone, Debug, PartialEq)]
pub struct PointerEvent {
    pub phase: PointerPhase,
    /// Logical px from the area's top left corner; while captured it goes
    /// negative or past the size.
    pub pos: (f32, f32),
    /// The button of a `Press`, and of the `Drag`, `Release` or `Cancel` of
    /// its capture; `None` otherwise.
    pub button: Option<PointerButton>,
    pub mods: KeyMods,
    /// 1 for a single press, 2 for a double, and on: the press's count,
    /// carried by its capture's events; 0 for the others.
    pub clicks: u8,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerPhase {
    Enter,
    Move,
    Press,
    Drag,
    Release,
    /// Escape, or the pointer lost, while captured: undo the drag.
    Cancel,
    Leave,
    /// A letter key (`a`–`z`, lowercased, or `[` or `]`) without Ctrl, Alt
    /// or Super, on the press and not on its repeats, while the area has the
    /// keyboard focus: a stage's own keys (Fluorita's `M`). `pos` is (0, 0);
    /// a focused field or list never sees it, so typing elsewhere loses
    /// nothing.
    Letter(char),
    /// `dx` and `dy` in logical px; `notches` as `InputEvent::Axis` has
    /// them (0 for a touchpad).
    Wheel {
        dx: f32,
        dy: f32,
        notches: f32,
    },
}

#[derive(Clone, Copy, Debug)]
struct Capture {
    id: NodeId,
    key: Key,
    button: PointerButton,
    clicks: u8,
    /// The last node-local position, for a cancel.
    at: (f32, f32),
}

#[derive(Clone, Copy, Debug)]
struct LastPress {
    at: Instant,
    pos: (f32, f32),
    key: Key,
    button: PointerButton,
    clicks: u8,
}

/// The pointer areas' side of one surface's `Interaction`.
#[derive(Debug, Default)]
pub(crate) struct Areas {
    hovered: Option<(NodeId, Key)>,
    capture: Option<Capture>,
    last_press: Option<LastPress>,
}

/// Whether the area `spec` takes the button with Linux code `code`.
pub(crate) fn takes(spec: &PointerSpec, code: u32) -> bool {
    PointerButton::of(code).is_some_and(|b| spec.buttons.contains(b))
}

/// The spec of area `id` while it is still the node keyed `key`, shown.
fn spec(tree: &Tree, id: NodeId, key: Key) -> Option<&PointerSpec> {
    let slot = tree
        .slot(id)
        .filter(|s| s.key == key && !s.leaving && !s.hidden())?;
    match &slot.kind {
        ViewKind::PointerArea(spec) => Some(spec),
        _ => None,
    }
}

pub(crate) fn area_spec(tree: &Tree, id: NodeId) -> Option<&PointerSpec> {
    spec(tree, id, tree.key_of(id))
}

fn local(tree: &Tree, id: NodeId, (x, y): (f32, f32)) -> (f32, f32) {
    let r = tree.rect(id);
    (x - r.x, y - r.y)
}

fn push(out: &mut Vec<UiEvent>, key: Key, event: PointerEvent) {
    out.push(UiEvent::Pointer(key, event));
}

fn event(phase: PointerPhase, pos: (f32, f32), mods: KeyMods) -> PointerEvent {
    PointerEvent {
        phase,
        pos,
        button: None,
        mods,
        clicks: 0,
    }
}

impl Capture {
    fn event(&self, phase: PointerPhase, mods: KeyMods) -> PointerEvent {
        PointerEvent {
            button: Some(self.button),
            clicks: self.clicks,
            ..event(phase, self.at, mods)
        }
    }
}

impl Areas {
    /// While a press is captured: `Drag` on a motion, `Release` on its
    /// button's release, `Cancel` on a leave or once the area is gone.
    /// Returns whether the event is spent; the release that ends the
    /// capture, a leave and a wheel go on to the usual hover and scroll.
    pub(crate) fn captured(
        &mut self,
        tree: &Tree,
        ev: &InputEvent,
        mods: KeyMods,
        out: &mut Vec<UiEvent>,
    ) -> bool {
        let Some(c) = self.capture.as_mut() else {
            return false;
        };
        if spec(tree, c.id, c.key).is_none() {
            push(out, c.key, c.event(PointerPhase::Cancel, mods));
            self.capture = None;
            return false;
        }
        match *ev {
            InputEvent::PointerMotion { x, y } => {
                c.at = local(tree, c.id, (x, y));
                push(out, c.key, c.event(PointerPhase::Drag, mods));
                true
            }
            InputEvent::PointerRelease { x, y, button, .. } => {
                if PointerButton::of(button) != Some(c.button) {
                    return true;
                }
                c.at = local(tree, c.id, (x, y));
                push(out, c.key, c.event(PointerPhase::Release, mods));
                self.capture = None;
                false
            }
            InputEvent::PointerPress { .. } => true,
            InputEvent::PointerLeave => {
                push(out, c.key, c.event(PointerPhase::Cancel, mods));
                self.capture = None;
                false
            }
            _ => false,
        }
    }

    /// `Cancel` for the capture, which ends.
    pub(crate) fn cancel(&mut self, mods: KeyMods) -> Option<UiEvent> {
        let c = self.capture.take()?;
        Some(UiEvent::Pointer(c.key, c.event(PointerPhase::Cancel, mods)))
    }

    /// Follows the hovered node `hovered` with the pointer at `at`: `Leave`
    /// and `Enter` when the area under it changes, `Move` when `moved` over
    /// the same one. Nothing while captured.
    pub(crate) fn hover(
        &mut self,
        tree: &Tree,
        hovered: Option<NodeId>,
        at: Option<(f32, f32)>,
        moved: bool,
        mods: KeyMods,
        out: &mut Vec<UiEvent>,
    ) {
        if self.capture.is_some() {
            return;
        }
        let new = hovered
            .filter(|&id| area_spec(tree, id).is_some())
            .map(|id| (id, tree.key_of(id)));
        let here = |id| at.map_or((0.0, 0.0), |p| local(tree, id, p));
        if new != self.hovered {
            if let Some((id, key)) = self
                .hovered
                .filter(|&(id, key)| spec(tree, id, key).is_some())
            {
                push(out, key, event(PointerPhase::Leave, here(id), mods));
            }
            if let Some((id, key)) = new {
                push(out, key, event(PointerPhase::Enter, here(id), mods));
            }
            self.hovered = new;
        } else if let Some((id, key)) = new.filter(|_| moved) {
            push(out, key, event(PointerPhase::Move, here(id), mods));
        }
    }

    /// A press (`ev`) on area `id`: `Press`, and the capture, when the
    /// area takes its button; `None` when it does not.
    pub(crate) fn press(
        &mut self,
        tree: &Tree,
        id: NodeId,
        ev: &InputEvent,
        now: Instant,
        mods: KeyMods,
    ) -> Option<UiEvent> {
        let InputEvent::PointerPress { x, y, button, .. } = *ev else {
            return None;
        };
        let key = tree.key_of(id);
        let button = PointerButton::of(button)
            .filter(|&b| area_spec(tree, id).is_some_and(|s| s.buttons.contains(b)))?;
        let clicks = match self.last_press {
            Some(last)
                if last.key == key
                    && last.button == button
                    && now.saturating_duration_since(last.at) <= DOUBLE_CLICK
                    && (last.pos.0 - x).hypot(last.pos.1 - y) <= DOUBLE_CLICK_SLOP =>
            {
                last.clicks.saturating_add(1)
            }
            _ => 1,
        };
        self.last_press = Some(LastPress {
            at: now,
            pos: (x, y),
            key,
            button,
            clicks,
        });
        let capture = Capture {
            id,
            key,
            button,
            clicks,
            at: local(tree, id, (x, y)),
        };
        self.capture = Some(capture);
        Some(UiEvent::Pointer(
            key,
            capture.event(PointerPhase::Press, mods),
        ))
    }

    /// A wheel over area `id`: `Wheel` when the area takes the wheel.
    pub(crate) fn wheel(
        &self,
        tree: &Tree,
        id: NodeId,
        at: (f32, f32),
        (dx, dy, notches): (f32, f32, f32),
        mods: KeyMods,
    ) -> Option<UiEvent> {
        area_spec(tree, id).filter(|s| s.wheel)?;
        let phase = PointerPhase::Wheel { dx, dy, notches };
        let event = event(phase, local(tree, id, at), mods);
        Some(UiEvent::Pointer(tree.key_of(id), event))
    }

    /// The cursor the areas ask for with the pointer at `at`: the captured
    /// area's drag cursor, else the hovered one's region or cursor; `None`
    /// over no area.
    pub(crate) fn cursor(&self, tree: &Tree, at: Option<(f32, f32)>) -> Option<CursorShape> {
        if let Some(c) = self.capture {
            let s = spec(tree, c.id, c.key)?;
            return Some(s.drag_cursor.unwrap_or(s.cursor));
        }
        let (id, key) = self.hovered?;
        let s = spec(tree, id, key)?;
        let (x, y) = local(tree, id, at?);
        let region = s.cursor_regions.iter().find(|(r, _)| r.contains(x, y));
        Some(region.map_or(s.cursor, |&(_, shape)| shape))
    }
}
