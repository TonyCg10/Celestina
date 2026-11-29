//! The corner's pure state: what one output's corner shows and how it moves.
//!
//! The corner is open by the pointer (it entered the rest scale and has not
//! left [`CLOSE_RADIUS`]), by a drag (niri moves a window on this output,
//! whose ghost is then the main plate) or by a drop's hold (niri minimized the
//! dropped window, which travels to the main slot; the first pointer event
//! decides, or [`HOLD`] runs out). The wheel turns the arc; a click on a
//! plate restores its window. No Wayland and no painting:
//! [`Corner::picture`] is what to paint at a moment, and [`Corner::face`] and
//! [`Corner::label`] are what a plate shows and is called.
//!
//! Every plate animates its fractional offset from the main slot, and its
//! rect comes from [`slot`] at that offset, so a plate grows or shrinks as it
//! travels along the arc (the toolkit cannot animate a size).

use std::time::{Duration, Instant};

use celestina_paint::{MotionMs, Rect, Theme};
use celestina_shell::melibea::Window;
use celestina_ui::{Animated, Motion, Reduced, BTN_LEFT, LINEAR, ONE_UI};
use celestina_wayland::InputEvent;
use unicode_segmentation::UnicodeSegmentation;

use super::{
    carousel::{Carousel, Item},
    geometry::{distance, icon_rect, in_scale, plate_rect, slot, CLOSE_RADIUS, OPEN_RADIUS, SIDE},
};
use crate::{
    copy, island::pages::activity::truncate_title, pieces::MAX_WHEEL_STEPS,
    tray::model::scroll_steps,
};

/// The largest offset from the main slot still shown; past it a plate waits,
/// hidden, in a parking slot.
const SHOWN: f32 = 2.0;
/// An offset that changes by more than this in one update wraps round the
/// circle: the plate jumps and fades in instead of crossing the arc, or, when
/// its new slot is hidden, leaves by its own end.
const WRAP: f32 = 1.0;
/// After a drop, the longest the radial stays open waiting for the pointer.
pub const HOLD: Duration = Duration::from_millis(1200);
/// The ghost's opacity outside the drop zone, and inside it.
const GHOST_ALPHA: (f32, f32) = (0.45, 0.85);
/// A plate takes the pointer only when more opaque than this.
const HIT_ALPHA: f32 = 0.5;
/// The rest scale's size about C while it is hidden.
const SCALE_HIDDEN: f32 = 0.4;
/// Where the plates fold to while the radial is closed (the preview's): a
/// disc of side `.1` centred `.0` px from both edges.
const FOLDED: (f32, f32) = (8.0, 10.0);
/// The face of a window with neither an icon nor a printable title.
const NO_INITIAL: &str = "?";

/// A window niri is moving with the pointer over this corner's output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drag {
    pub window: u64,
    /// Whether a release now would minimize it.
    pub in_zone: bool,
    /// Its icon name, when the shell's niri model knows the window.
    pub icon: Option<String>,
}

/// What an input asks of the corner's owner.
#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    /// Something shown changed: paint a frame.
    Redraw,
    /// Restore `window_id`, starting from `plate`, the plate's rect in the
    /// surface now.
    Restore { window_id: u64, plate: Rect },
}

/// A plate's fill role.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PlateFill {
    /// `Role::ControlFill`.
    Rest,
    /// `Role::ControlFill` mixed towards `Role::ControlHover` by the fraction.
    Hover(f32),
    /// `Role::ControlPressed`.
    Pressed,
}

/// One plate to paint.
#[derive(Clone, Debug, PartialEq)]
pub struct Plate {
    pub item: Item,
    /// The disc's square, before [`Plate::scale`].
    pub rect: Rect,
    /// The icon's (or the initial's) square, centred on the plate.
    pub icon_rect: Rect,
    /// Above 0: a plate at 0 is not in the picture.
    pub alpha: f32,
    pub fill: PlateFill,
    /// The press recoil, about the plate's centre: 1 at rest.
    pub scale: f32,
}

/// What the corner shows at a moment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Picture {
    /// The rest scale's opacity; 0 when it is not drawn.
    pub scale_alpha: f32,
    /// The rest scale's size as a factor about C.
    pub scale_size: f32,
    /// The open radial's radius; 0 when it is not drawn.
    pub radius: f32,
    /// The visible plates in paint order: the main one last, on top.
    pub plates: Vec<Plate>,
}

impl Picture {
    /// Nothing to paint.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.scale_alpha <= 0.0 && self.radius <= 0.0 && self.plates.is_empty()
    }
}

/// What a plate shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Face {
    /// A theme icon by name.
    Icon(String),
    /// The window's initial, as text.
    Initial(String),
}

/// One item's plate and its motion.
#[derive(Clone, Debug)]
struct Track {
    item: Item,
    /// The fractional offset from the main slot.
    offset: Animated,
    alpha: Animated,
    /// 0 at rest, 1 hovered.
    hover: Animated,
    /// 1, or the press recoil.
    press: Animated,
}

impl Track {
    /// A plate appearing at offset `k`: it fades in where it is.
    fn new(item: Item, k: f32) -> Track {
        Track {
            item,
            offset: Animated::new(k),
            alpha: Animated::new(0.0),
            hover: Animated::new(0.0),
            press: Animated::new(1.0),
        }
    }
}

/// Every target the corner animates towards: two equal snapshots show the
/// same thing once settled, so an update that keeps them needs no frame.
#[derive(Debug, PartialEq)]
struct Targets {
    open: bool,
    hold: bool,
    drag: Option<Drag>,
    hovered: Option<Item>,
    pressed: Option<Item>,
    corner: [f32; 4],
    plates: Vec<(Item, [f32; 4])>,
}

/// One output's corner: what is shown and how it moves. No Wayland, no paint.
///
/// Every method takes the minimized windows as they are now, oldest first,
/// and empty unless the link is live and the duty on.
#[derive(Debug)]
pub struct Corner {
    /// Opened by the pointer through the scale, until it leaves. Never with
    /// an empty list.
    by_pointer: bool,
    /// After a drop: open until this deadline or the first pointer event.
    hold: Option<Instant>,
    /// After a drop: the dropped window, its ghost the main plate until the
    /// list holds it or the deadline passes.
    landing: Option<(Drag, Instant)>,
    /// The last pointer position on the surface, forgotten when a move
    /// starts: a sample from before the grab says nothing of where the
    /// pointer is when the move ends.
    pointer: Option<(f32, f32)>,
    hovered: Option<Item>,
    /// The plate a left press armed.
    pressed: Option<Item>,
    drag: Option<Drag>,
    carousel: Carousel,
    /// Whether the last update showed the radial.
    shown: bool,
    /// Whether the last update had windows.
    listed: bool,
    radius: Animated,
    /// 0 with the plates folded into C, 1 with them on the arc.
    spread: Animated,
    scale_alpha: Animated,
    scale_size: Animated,
    /// In the order of [`Carousel::items`].
    plates: Vec<Track>,
    ladder: MotionMs,
    press_scale: f32,
    /// Wheel px short of a whole step, kept for the next scroll.
    wheel_rest: i32,
}

impl Default for Corner {
    fn default() -> Self {
        Self::new()
    }
}

impl Corner {
    /// A closed corner with nothing to show.
    #[must_use]
    pub fn new() -> Corner {
        let theme = Theme::dark();
        Corner {
            by_pointer: false,
            hold: None,
            landing: None,
            pointer: None,
            hovered: None,
            pressed: None,
            drag: None,
            carousel: Carousel::default(),
            shown: false,
            listed: false,
            radius: Animated::new(0.0),
            spread: Animated::new(0.0),
            scale_alpha: Animated::new(0.0),
            scale_size: Animated::new(SCALE_HIDDEN),
            plates: Vec::new(),
            ladder: theme.motion,
            press_scale: theme.press_scale,
            wheel_rest: 0,
        }
    }

    /// The projection or the duty changed. `windows` is empty unless live and
    /// on. True when something shown changed. An empty list closes what the
    /// pointer opened (a drag keeps its radial) and forgets the hover, the
    /// press and the wheel's choice; it ends a drop's hold only when the list
    /// was not empty before (the first window minimized waits there for
    /// Melibea's projection). The hover follows the plates under a resting
    /// pointer.
    pub fn set_windows(&mut self, windows: &[u64], now: Instant, reduced: Reduced) -> bool {
        let before = self.targets();
        self.lapse(windows, now);
        if windows.is_empty() {
            self.by_pointer = false;
            if self.listed {
                self.hold = None;
            }
        }
        self.update(windows, now, reduced);
        self.follow_pointer(now, reduced);
        before != self.targets()
    }

    /// A frame at `now`: a drop's hold that ran out ends, and the radial
    /// stays open only with the pointer inside [`CLOSE_RADIUS`] and a list.
    /// True when something shown changed.
    pub fn tick(&mut self, windows: &[u64], now: Instant, reduced: Reduced) -> bool {
        if !self.deadlines().any(|until| now >= until) {
            return false;
        }
        let before = self.targets();
        self.lapse(windows, now);
        self.update(windows, now, reduced);
        self.follow_pointer(now, reduced);
        before != self.targets()
    }

    /// How long a drop's hold, or its landing ghost, still waits at `now`,
    /// while one does: the owner asks for a frame then, since nothing
    /// animates meanwhile.
    #[must_use]
    pub fn held_for(&self, now: Instant) -> Option<Duration> {
        self.deadlines()
            .min()
            .map(|until| until.saturating_duration_since(now))
    }

    /// A pointer event on the corner's surface, in surface coordinates.
    pub fn pointer(
        &mut self,
        ev: &InputEvent,
        windows: &[u64],
        now: Instant,
        reduced: Reduced,
    ) -> Vec<Effect> {
        let before = self.targets();
        self.lapse(windows, now);
        if self.hold.is_some() {
            if let Some(at) = sample(ev) {
                self.pointer = at;
                self.settle(windows);
            }
        }
        let mut restore = None;
        match *ev {
            InputEvent::PointerMotion { x, y } => {
                self.pointer = Some((x, y));
                if !self.by_pointer && in_scale(x, y) && !windows.is_empty() {
                    self.by_pointer = true;
                } else if self.by_pointer && !within_close(x, y) {
                    self.by_pointer = false;
                }
                self.update(windows, now, reduced);
                self.hovered = self.hit(x, y, now, false);
            }
            InputEvent::PointerLeave => {
                self.pointer = None;
                self.by_pointer = false;
                self.hovered = None;
                self.pressed = None;
                self.update(windows, now, reduced);
            }
            InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                ..
            } => {
                self.hovered = self.hit(x, y, now, false);
                self.pressed = self.hovered;
            }
            InputEvent::PointerRelease {
                x,
                y,
                button: BTN_LEFT,
                ..
            } => {
                let armed = self.pressed.take();
                self.hovered = self.hit(x, y, now, false);
                if let Some(Item::Window(id)) = armed.filter(|&item| self.hovered == Some(item)) {
                    restore = self
                        .rect_of(Item::Window(id), now)
                        .map(|plate| Effect::Restore {
                            window_id: id,
                            plate,
                        });
                }
            }
            // The wheel turns an open arc, not a drag's, near the corner only:
            // one step per whole step of px (one notch), at most
            // `MAX_WHEEL_STEPS` per event.
            InputEvent::Axis { x, y, vertical, .. }
                if self.is_open()
                    && self.ghost().is_none()
                    && vertical.is_finite()
                    && within_close(x, y) =>
            {
                self.pointer = Some((x, y));
                let steps = scroll_steps(vertical.round() as i32, &mut self.wheel_rest);
                let count = steps.unsigned_abs().min(u32::from(MAX_WHEEL_STEPS));
                // One update per step: a plate moves one slot per step, so a
                // wrap is told from a move when several steps land at once.
                for _ in 0..count {
                    self.carousel.step(windows, steps > 0);
                    self.update(windows, now, reduced);
                }
                if count > 0 {
                    // The plates moved under the pointer: hover what will be there.
                    self.hovered = self.hit(x, y, now, true);
                }
            }
            _ => {}
        }
        self.mark(now, reduced);
        let redraw = (before != self.targets()).then_some(Effect::Redraw);
        redraw.into_iter().chain(restore).collect()
    }

    /// A move event already known to be for this output (`Some(drag)`) or
    /// for another one / ended without a minimize / lost (`None`). True when
    /// something shown changed. A new move forgets the wheel's choice, so the
    /// window dropped ends as the main one, the pointer sample and any drop's
    /// hold. When a move ends here, or a hold ends because another one
    /// started, the radial stays open only with a pointer known inside
    /// [`CLOSE_RADIUS`] and a list that is not empty.
    pub fn set_drag(
        &mut self,
        drag: Option<Drag>,
        windows: &[u64],
        now: Instant,
        reduced: Reduced,
    ) -> bool {
        let before = self.targets();
        match drag {
            Some(drag) => {
                if self.drag.as_ref().map(|d| d.window) != Some(drag.window) {
                    self.carousel.reset();
                    self.wheel_rest = 0;
                    self.hovered = None;
                    self.pressed = None;
                    self.pointer = None;
                    self.hold = None;
                    self.landing = None;
                }
                self.drag = Some(drag);
            }
            None => {
                self.landing = None;
                let ended = self.drag.take().is_some();
                if self.hold.take().is_some() || ended {
                    self.by_pointer = self.pointer_inside() && !windows.is_empty();
                }
            }
        }
        self.update(windows, now, reduced);
        self.follow_pointer(now, reduced);
        before != self.targets()
    }

    /// niri minimized the window moved on this output: the radial stays open
    /// while the window travels to the main slot and becomes the main one,
    /// also with no list yet (Melibea's projection is on its way), until the
    /// first pointer event on the surface decides or [`HOLD`] runs out. A
    /// sample taken during the move is that event. Its ghost, opaque, stays
    /// the main plate until the list holds the window or [`HOLD`] runs out.
    /// True when something shown changed; nothing happens without a move
    /// here.
    pub fn dropped(&mut self, windows: &[u64], now: Instant, reduced: Reduced) -> bool {
        let before = self.targets();
        if let Some(drag) = self.drag.take() {
            self.by_pointer = false;
            self.hold = Some(now + HOLD);
            self.landing = Some((drag, now + HOLD));
            if self.pointer.is_some() {
                self.settle(windows);
            }
        }
        self.update(windows, now, reduced);
        self.follow_pointer(now, reduced);
        before != self.targets()
    }

    /// What to paint at `now`.
    #[must_use]
    pub fn picture(&self, now: Instant) -> Picture {
        Picture {
            scale_alpha: self.scale_alpha.value(now),
            scale_size: self.scale_size.value(now),
            radius: self.radius.value(now),
            plates: self.plates_at(now, false),
        }
    }

    /// Open by the pointer, by a drag or by a drop's hold.
    #[must_use]
    pub fn is_open(&self) -> bool {
        self.by_pointer || self.drag.is_some() || self.hold.is_some()
    }

    /// Whether anything shown is still moving at `now`.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        [
            &self.radius,
            &self.spread,
            &self.scale_alpha,
            &self.scale_size,
        ]
        .into_iter()
        .chain(
            self.plates
                .iter()
                .flat_map(|t| [&t.offset, &t.alpha, &t.hover, &t.press]),
        )
        .any(|a| a.is_animating(now))
    }

    /// The accessible name of `item`'s plate: what restoring its window does.
    /// `None` for the ghost and for a window `windows` does not hold.
    ///
    /// No accessibility tree reads it yet: the toolkit exposes no surface to
    /// AT-SPI. It stays because the design keeps the bar piece's accessible
    /// names (`"Restaurar {title}"`) for the corner's plates, and the tree,
    /// when it comes, names them from here.
    #[must_use]
    pub fn label(&self, item: Item, windows: &[Window]) -> Option<String> {
        let Item::Window(id) = item else {
            return None;
        };
        windows
            .iter()
            .find(|w| w.id == id)
            .map(|w| copy::bubble_restore(&title(w)))
    }

    /// What `item`'s plate shows: the window's icon, else its initial; the
    /// ghost's icon from its drag, else "?".
    #[must_use]
    pub fn face(&self, item: Item, windows: &[Window]) -> Face {
        let unknown = || Face::Initial(NO_INITIAL.to_owned());
        match item {
            Item::Window(id) => windows
                .iter()
                .find(|w| w.id == id)
                .map_or_else(unknown, window_face),
            Item::Ghost(id) => self
                .ghost()
                .filter(|d| d.window == id)
                .and_then(|d| d.icon.as_deref())
                .filter(|name| !name.is_empty())
                .map_or_else(unknown, |name| Face::Icon(name.to_owned())),
        }
    }

    /// Whether the last pointer sample is inside [`CLOSE_RADIUS`].
    fn pointer_inside(&self) -> bool {
        self.pointer.is_some_and(|(x, y)| within_close(x, y))
    }

    /// The window moved now, or the one dropped and not listed yet: the
    /// ghost on the arc.
    fn ghost(&self) -> Option<&Drag> {
        self.drag.as_ref().or(self.landing.as_ref().map(|(d, _)| d))
    }

    /// The deadlines of a drop's hold and of its landing ghost.
    fn deadlines(&self) -> impl Iterator<Item = Instant> {
        self.hold
            .into_iter()
            .chain(self.landing.as_ref().map(|l| l.1))
    }

    /// Ends a drop's hold and its landing ghost whose deadlines passed: the
    /// radial stays open only with the pointer inside and a list.
    fn lapse(&mut self, windows: &[u64], now: Instant) {
        if self.hold.is_some_and(|until| now >= until) {
            self.hold = None;
            self.by_pointer = self.pointer_inside() && !windows.is_empty();
        }
        if self.landing.as_ref().is_some_and(|l| now >= l.1) {
            self.landing = None;
        }
    }

    /// The first pointer event during a drop's hold decides as the pointer
    /// always does: inside [`CLOSE_RADIUS`] the radial stays open by the
    /// pointer, outside or gone it closes. A pointer inside while the list
    /// is still empty keeps the hold.
    fn settle(&mut self, windows: &[u64]) {
        let inside = self.pointer_inside();
        if inside && windows.is_empty() {
            return;
        }
        self.hold = None;
        self.by_pointer = inside;
    }

    /// The plates moved under a resting pointer: hover what will be there.
    fn follow_pointer(&mut self, now: Instant, reduced: Reduced) {
        if let Some((x, y)) = self.pointer {
            self.hovered = self.hit(x, y, now, true);
            self.mark(now, reduced);
        }
    }

    fn duration(&self, motion: Motion) -> Duration {
        motion.duration(&self.ladder)
    }

    /// Retargets every motion to the state: the plates' items and offsets,
    /// the radial, the scale, the hover and the press.
    fn update(&mut self, windows: &[u64], now: Instant, reduced: Reduced) {
        let open = self.is_open();
        // A landing ghost goes once the list holds its window (its plate
        // becomes the window's) or the radial closes.
        if !open
            || self
                .landing
                .as_ref()
                .is_some_and(|(d, _)| windows.contains(&d.window))
        {
            self.landing = None;
        }
        if !open && self.shown {
            self.carousel.reset();
            self.wheel_rest = 0;
        }
        self.carousel.reconcile(windows);
        let opening = open && !self.shown;
        let normal = self.duration(Motion::Normal);
        let slow = self.duration(Motion::Slow);
        let ghost = self.ghost().map(|d| d.window);
        let mut old = std::mem::take(&mut self.plates);
        for (item, k) in self.carousel.offsets(windows, ghost) {
            let k = k as f32;
            let alpha = if open && k.abs() <= SHOWN {
                self.alpha_of(item)
            } else {
                0.0
            };
            // A ghost that became a listed window keeps its plate.
            let found = old.iter().position(|t| {
                t.item == item
                    || matches!((t.item, item), (Item::Ghost(g), Item::Window(w)) if g == w)
            });
            let mut track = match found {
                Some(at) => {
                    let mut track = old.swap_remove(at);
                    track.item = item;
                    // Closed, the plates fold where they are and keep their
                    // offsets. A hidden one reopening goes straight to its
                    // slot, and a wrap jumps and fades in. A wrap into a
                    // hidden slot (six windows) leaves by its own end, one
                    // slot further out, fading; it jumps once hidden.
                    let from = track.offset.target();
                    let hidden = track.alpha.value(now) == 0.0;
                    if open {
                        if opening && hidden {
                            track.offset.set(k);
                        } else if (k - from).abs() > WRAP {
                            if k.abs() <= SHOWN || hidden {
                                track.offset.set(k);
                                track.alpha.set(0.0);
                            } else if from.abs() <= SHOWN {
                                let out = from + from.signum();
                                track.offset.animate_to(out, normal, ONE_UI, now, reduced);
                            }
                        } else {
                            track.offset.animate_to(k, normal, ONE_UI, now, reduced);
                        }
                    }
                    track
                }
                None => Track::new(item, k),
            };
            track
                .alpha
                .animate_to(alpha, normal, LINEAR, now, Reduced::Opacity);
            self.plates.push(track);
        }
        let listed = |item: &Item| self.plates.iter().any(|t| t.item == *item);
        let (hovered, pressed) = if open {
            (self.hovered.filter(listed), self.pressed.filter(listed))
        } else {
            (None, None)
        };
        (self.hovered, self.pressed) = (hovered, pressed);

        let (radius, grow) = if open {
            (OPEN_RADIUS, slow)
        } else {
            (0.0, normal)
        };
        self.radius.animate_to(radius, grow, ONE_UI, now, reduced);
        let spread = if open { 1.0 } else { 0.0 };
        self.spread.animate_to(spread, normal, ONE_UI, now, reduced);
        let rest = !open && !windows.is_empty();
        let (alpha, size) = if rest {
            (1.0, 1.0)
        } else {
            (0.0, SCALE_HIDDEN)
        };
        self.scale_alpha
            .animate_to(alpha, normal, LINEAR, now, Reduced::Opacity);
        self.scale_size.animate_to(size, slow, ONE_UI, now, reduced);
        self.shown = open;
        self.listed = !windows.is_empty();
        self.mark(now, reduced);
    }

    /// Retargets every plate's hover fill and press recoil.
    fn mark(&mut self, now: Instant, reduced: Reduced) {
        let fast = self.duration(Motion::Fast);
        let (hovered, pressed, recoil) = (self.hovered, self.pressed, self.press_scale);
        for track in &mut self.plates {
            let over = hovered == Some(track.item);
            let held = over && pressed == Some(track.item);
            let hover = if over { 1.0 } else { 0.0 };
            track
                .hover
                .animate_to(hover, fast, LINEAR, now, Reduced::Opacity);
            let scale = if held { recoil } else { 1.0 };
            track.press.animate_to(scale, fast, ONE_UI, now, reduced);
        }
    }

    /// The plate's opacity on the arc.
    fn alpha_of(&self, item: Item) -> f32 {
        match (item, &self.drag) {
            (Item::Ghost(_), Some(drag)) if drag.in_zone => GHOST_ALPHA.1,
            (Item::Ghost(_), Some(_)) => GHOST_ALPHA.0,
            // A window, or a dropped window's ghost: minimized now.
            _ => 1.0,
        }
    }

    /// The visible plates at `now`, in paint order: farthest from the main
    /// slot first. `settled` places them where they are going instead.
    fn plates_at(&self, now: Instant, settled: bool) -> Vec<Plate> {
        let at = |a: &Animated| if settled { a.target() } else { a.value(now) };
        let spread = at(&self.spread);
        let mut placed: Vec<(f32, Plate)> = self
            .plates
            .iter()
            .filter_map(|track| {
                let alpha = at(&track.alpha);
                if alpha <= 0.0 {
                    return None;
                }
                let k = at(&track.offset);
                let (rect, icon_rect) = squares_at(k, spread);
                let over = self.hovered == Some(track.item);
                let fill = match track.hover.value(now) {
                    _ if over && self.pressed == Some(track.item) => PlateFill::Pressed,
                    v if v > 0.0 => PlateFill::Hover(v),
                    _ => PlateFill::Rest,
                };
                let plate = Plate {
                    item: track.item,
                    rect,
                    icon_rect,
                    alpha,
                    fill,
                    scale: track.press.value(now),
                };
                Some((k.abs(), plate))
            })
            .collect();
        placed.sort_by(|a, b| b.0.total_cmp(&a.0));
        placed.into_iter().map(|(_, plate)| plate).collect()
    }

    /// The topmost window plate opaque enough whose disc holds the point, at
    /// `now` or, `settled`, where the plates are going.
    fn hit(&self, x: f32, y: f32, now: Instant, settled: bool) -> Option<Item> {
        if !self.is_open() {
            return None;
        }
        self.plates_at(now, settled)
            .into_iter()
            .rev()
            .find(|p| {
                let (cx, cy) = (p.rect.x + p.rect.w / 2.0, p.rect.y + p.rect.h / 2.0);
                matches!(p.item, Item::Window(_))
                    && p.alpha > HIT_ALPHA
                    && (x - cx).hypot(y - cy) <= p.rect.w / 2.0
            })
            .map(|p| p.item)
    }

    /// `item`'s plate rect at `now`, while it is visible.
    fn rect_of(&self, item: Item, now: Instant) -> Option<Rect> {
        self.plates_at(now, false)
            .into_iter()
            .find(|p| p.item == item)
            .map(|p| p.rect)
    }

    fn targets(&self) -> Targets {
        Targets {
            open: self.is_open(),
            hold: self.hold.is_some(),
            drag: self.drag.clone(),
            hovered: self.hovered,
            pressed: self.pressed,
            corner: [
                self.radius.target(),
                self.spread.target(),
                self.scale_alpha.target(),
                self.scale_size.target(),
            ],
            plates: self
                .plates
                .iter()
                .map(|t| {
                    let motion = [&t.offset, &t.alpha, &t.hover, &t.press].map(Animated::target);
                    (t.item, motion)
                })
                .collect(),
        }
    }
}

/// Where a pointer event puts the pointer: `Some(None)` when it leaves,
/// `None` for an event that is not the pointer's.
fn sample(ev: &InputEvent) -> Option<Option<(f32, f32)>> {
    match *ev {
        InputEvent::PointerMotion { x, y }
        | InputEvent::PointerPress { x, y, .. }
        | InputEvent::PointerRelease { x, y, .. }
        | InputEvent::Axis { x, y, .. } => Some(Some((x, y))),
        InputEvent::PointerLeave => Some(None),
        _ => None,
    }
}

/// Whether the point is inside the open radial's closing margin.
fn within_close(x: f32, y: f32) -> bool {
    distance(x, y) <= CLOSE_RADIUS
}

/// The plate's and the icon's squares at offset `k`, `spread` of the way out
/// from the fold at C to the arc.
fn squares_at(k: f32, spread: f32) -> (Rect, Rect) {
    let slot = slot(k);
    if spread >= 1.0 {
        return (plate_rect(&slot), icon_rect(&slot));
    }
    let arc = plate_rect(&slot);
    let fold = (FOLDED.0, SIDE - FOLDED.0);
    let centre = (
        fold.0 + (arc.x + arc.w / 2.0 - fold.0) * spread,
        fold.1 + (arc.y + arc.h / 2.0 - fold.1) * spread,
    );
    let side = FOLDED.1 + (slot.plate - FOLDED.1) * spread;
    (
        square(centre, side),
        square(centre, slot.icon * side / slot.plate),
    )
}

fn square((x, y): (f32, f32), side: f32) -> Rect {
    Rect {
        x: x - side / 2.0,
        y: y - side / 2.0,
        w: side,
        h: side,
    }
}

/// What a listed window's plate shows: its icon, else its initial.
pub(crate) fn window_face(window: &Window) -> Face {
    match window.icon_name.as_deref().filter(|name| !name.is_empty()) {
        Some(name) => Face::Icon(name.to_owned()),
        None => Face::Initial(initial(window)),
    }
}

/// The first visible character of the window's title (its application id
/// when it has none), upper-cased, for a plate without an icon; "?" when
/// there is nothing printable.
pub(crate) fn initial(window: &Window) -> String {
    [window.title.as_deref(), window.app_id.as_deref()]
        .into_iter()
        .flatten()
        .find_map(|text| {
            text.graphemes(true)
                .find(|g| g.chars().any(|c| !c.is_whitespace() && !c.is_control()))
        })
        .map_or_else(|| NO_INITIAL.to_owned(), str::to_uppercase)
}

/// The window's title as its plate names it, bounded.
pub(crate) fn title(window: &Window) -> String {
    truncate_title(
        window
            .title
            .as_deref()
            .filter(|t| !t.is_empty())
            .or(window.app_id.as_deref())
            .unwrap_or(""),
    )
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use celestina_ui::BTN_LEFT;

    use super::*;
    use crate::{
        copy,
        corner::{
            carousel::Item::{Ghost, Window as W},
            geometry::{plate_rect, slot, OPEN_RADIUS},
        },
    };

    const FULL: Reduced = Reduced::Opacity;

    impl Corner {
        fn main_item(&self, windows: &[u64]) -> Option<Item> {
            self.carousel.main(windows, self.ghost().map(|d| d.window))
        }

        /// `item`'s offset and opacity at `now`, and whether it is flying.
        fn plate_offset(&self, item: Item, now: Instant) -> Option<(f32, f32, bool)> {
            self.plates.iter().find(|t| t.item == item).map(|t| {
                (
                    t.offset.value(now),
                    t.alpha.value(now),
                    t.offset.is_animating(now),
                )
            })
        }

        fn hovered(&self) -> Option<Item> {
            self.hovered
        }

        fn pressed(&self) -> Option<Item> {
            self.pressed
        }
    }
    /// The right button, which arms nothing.
    const BTN_RIGHT: u32 = 0x111;
    /// A point of the rest scale.
    const IN_SCALE: (f32, f32) = (4.0, 216.0);
    /// A point of the open radial away from every plate, inside 176.
    const INSIDE: (f32, f32) = (20.0, 200.0);
    /// Just past 176 from C.
    const OUTSIDE: (f32, f32) = (130.0, 100.0);
    /// One mouse wheel notch: the compositor's 15 px (libinput's 15° notch).
    const NOTCH: f32 = 15.0;

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn motion((x, y): (f32, f32)) -> InputEvent {
        InputEvent::PointerMotion { x, y }
    }

    fn press((x, y): (f32, f32), button: u32) -> InputEvent {
        InputEvent::PointerPress {
            x,
            y,
            button,
            serial: 1,
        }
    }

    fn release((x, y): (f32, f32), button: u32) -> InputEvent {
        InputEvent::PointerRelease {
            x,
            y,
            button,
            serial: 2,
        }
    }

    fn wheel((x, y): (f32, f32), vertical: f32) -> InputEvent {
        InputEvent::Axis {
            x,
            y,
            horizontal: 0.0,
            vertical,
        }
    }

    fn drag(window: u64, in_zone: bool) -> Drag {
        Drag {
            window,
            in_zone,
            icon: Some("kitty".to_owned()),
        }
    }

    fn window(id: u64, title: Option<&str>, app_id: Option<&str>, icon: Option<&str>) -> Window {
        Window {
            id,
            app_id: app_id.map(str::to_owned),
            title: title.map(str::to_owned),
            icon_name: icon.map(str::to_owned),
        }
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= 0.2
    }

    fn near_rect(a: Rect, b: Rect) -> bool {
        near(a.x, b.x) && near(a.y, b.y) && near(a.w, b.w) && near(a.h, b.h)
    }

    fn table(k: f32) -> Rect {
        plate_rect(&slot(k))
    }

    fn centre(rect: Rect) -> (f32, f32) {
        (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
    }

    fn plate(picture: &Picture, item: Item) -> Option<&Plate> {
        picture.plates.iter().find(|p| p.item == item)
    }

    fn restores(effects: &[Effect]) -> Vec<(u64, Rect)> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Restore { window_id, plate } => Some((*window_id, *plate)),
                Effect::Redraw => None,
            })
            .collect()
    }

    /// A corner over `windows`, opened by the pointer at `t0`.
    fn opened(windows: &[u64], t0: Instant) -> Corner {
        let mut corner = Corner::new();
        corner.set_windows(windows, t0, FULL);
        corner.pointer(&motion(IN_SCALE), windows, t0, FULL);
        assert!(corner.is_open());
        corner
    }

    /// Every plate at its offset from the table, settled at `now`.
    fn assert_table(corner: &Corner, now: Instant, offsets: &[(Item, f32)]) {
        let picture = corner.picture(now);
        for &(item, k) in offsets {
            let p = plate(&picture, item).unwrap_or_else(|| panic!("{item:?} drawn"));
            assert!(near_rect(p.rect, table(k)), "{item:?}: {:?}", p.rect);
            assert_eq!(p.alpha, 1.0, "{item:?}");
        }
    }

    #[test]
    fn motion_in_the_scale_opens_and_leaving_176_closes() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = Corner::new();
        c.set_windows(&w, t0, FULL);
        assert!(!c.is_open());
        // Inside the square but not in the scale: closed.
        c.pointer(&motion((30.0, 190.0)), &w, t0, FULL);
        assert!(!c.is_open());
        let effects = c.pointer(&motion(IN_SCALE), &w, t0, FULL);
        assert!(c.is_open());
        assert!(effects.contains(&Effect::Redraw));
        // Anywhere inside 176 keeps it open; just past it closes.
        c.pointer(&motion((120.0, 100.0)), &w, t0, FULL);
        assert!(c.is_open());
        let effects = c.pointer(&motion(OUTSIDE), &w, t0, FULL);
        assert!(!c.is_open());
        assert!(effects.contains(&Effect::Redraw));
        // Coming back inside 176 but not through the scale does not reopen.
        c.pointer(&motion(INSIDE), &w, t0, FULL);
        assert!(!c.is_open());
        c.pointer(&motion(IN_SCALE), &w, t0, FULL);
        assert!(c.is_open());
        c.pointer(&InputEvent::PointerLeave, &w, t0, FULL);
        assert!(!c.is_open());
    }

    #[test]
    fn nothing_opens_without_windows() {
        let t0 = Instant::now();
        let mut c = Corner::new();
        assert!(!c.set_windows(&[], t0, FULL));
        assert!(c.pointer(&motion(IN_SCALE), &[], t0, FULL).is_empty());
        assert!(c.pointer(&wheel(IN_SCALE, NOTCH), &[], t0, FULL).is_empty());
        assert!(!c.is_open());
        assert!(c.picture(t0).is_empty());
    }

    #[test]
    fn the_radius_takes_350_ms_and_the_plates_200() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let c = opened(&w, t0);
        let growing = c.picture(ms(t0, 175)).radius;
        assert!(growing > 0.0 && growing < OPEN_RADIUS, "{growing}");
        assert!(c.is_animating(ms(t0, 349)));
        let offsets = [(W(3), 0.0), (W(1), 1.0), (W(2), -1.0)];
        assert_table(&c, ms(t0, 200), &offsets);
        let main = plate(&c.picture(ms(t0, 200)), W(3)).map(|p| p.rect);
        let anchor = Rect {
            x: 64.85,
            y: 115.15,
            w: 40.0,
            h: 40.0,
        };
        assert!(main.is_some_and(|r| near_rect(r, anchor)), "{main:?}");
        let settled = c.picture(ms(t0, 350));
        assert_eq!(settled.radius, OPEN_RADIUS);
        assert_eq!(settled.scale_alpha, 0.0, "the radial hides the scale");
        assert!(!c.is_animating(ms(t0, 350)));
        assert_table(&c, ms(t0, 350), &offsets);
    }

    #[test]
    fn closing_takes_200_ms() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        c.pointer(&InputEvent::PointerLeave, &w, t1, FULL);
        let shrinking = c.picture(ms(t1, 100));
        assert!(shrinking.radius > 0.0 && shrinking.radius < OPEN_RADIUS);
        assert!(!shrinking.plates.is_empty());
        let closed = c.picture(ms(t1, 200));
        assert_eq!(closed.radius, 0.0);
        assert!(closed.plates.is_empty(), "{:?}", closed.plates);
        // The scale comes back: opacity in 200 ms, size from 0.4 in 350.
        assert_eq!(closed.scale_alpha, 1.0);
        assert!(closed.scale_size < 1.0);
        let rest = c.picture(ms(t1, 350));
        assert_eq!((rest.scale_alpha, rest.scale_size), (1.0, 1.0));
        assert!(!c.is_animating(ms(t1, 350)));
    }

    #[test]
    fn reduced_motion_is_instant() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let spatial = Reduced::Spatial;
        let mut c = Corner::new();
        c.set_windows(&w, t0, spatial);
        assert_eq!(c.picture(t0).scale_size, 1.0);
        c.pointer(&motion(IN_SCALE), &w, t0, spatial);
        let first = c.picture(t0);
        assert_eq!(first.radius, OPEN_RADIUS);
        assert_eq!(first.scale_size, 0.4);
        // Opacity still fades (DESIGN.md), but no plate moves: from its first
        // painted frame every plate sits at its table rect.
        let early = c.picture(ms(t0, 1));
        for (item, k) in [(W(3), 0.0), (W(1), 1.0), (W(2), -1.0)] {
            let p = plate(&early, item).unwrap_or_else(|| panic!("{item:?} drawn"));
            assert!(near_rect(p.rect, table(k)), "{item:?}: {:?}", p.rect);
            assert!(p.alpha < 1.0);
        }
        // A wheel step moves the plates at once; window 2 wraps from −1 to 1
        // and fades in there.
        let t1 = ms(t0, 400);
        c.pointer(&wheel(INSIDE, NOTCH), &w, t1, spatial);
        assert_table(&c, t1, &[(W(1), 0.0), (W(3), -1.0)]);
        assert!(!c.is_animating(ms(t1, 200)));
        assert_table(&c, ms(t1, 200), &[(W(1), 0.0), (W(2), 1.0), (W(3), -1.0)]);
    }

    #[test]
    fn a_click_restores_with_the_plates_rect() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        let main = centre(table(0.0));
        let side = centre(table(1.0));
        c.pointer(&motion(main), &w, t1, FULL);
        assert!(restores(&c.pointer(&press(main, BTN_LEFT), &w, t1, FULL)).is_empty());
        let done = restores(&c.pointer(&release(main, BTN_LEFT), &w, t1, FULL));
        assert_eq!(done.len(), 1, "{done:?}");
        let (id, rect) = done[0];
        assert_eq!(id, 3);
        let anchor = Rect {
            x: 64.85,
            y: 115.15,
            w: 40.0,
            h: 40.0,
        };
        assert!(near_rect(rect, anchor), "{rect:?}");
        // Pressed on one plate and released on another: nothing.
        c.pointer(&press(main, BTN_LEFT), &w, t1, FULL);
        c.pointer(&motion(side), &w, t1, FULL);
        assert!(restores(&c.pointer(&release(side, BTN_LEFT), &w, t1, FULL)).is_empty());
        // That release disarmed the press: a second one restores nothing.
        assert!(restores(&c.pointer(&release(main, BTN_LEFT), &w, t1, FULL)).is_empty());
        // A release away from every plate disarms too.
        c.pointer(&press(side, BTN_LEFT), &w, t1, FULL);
        c.pointer(&release(INSIDE, BTN_LEFT), &w, t1, FULL);
        assert!(restores(&c.pointer(&release(side, BTN_LEFT), &w, t1, FULL)).is_empty());
        // Another button does nothing.
        c.pointer(&press(side, BTN_RIGHT), &w, t1, FULL);
        assert!(restores(&c.pointer(&release(side, BTN_RIGHT), &w, t1, FULL)).is_empty());
        // The side plate restores its own window.
        c.pointer(&press(side, BTN_LEFT), &w, t1, FULL);
        let done = restores(&c.pointer(&release(side, BTN_LEFT), &w, t1, FULL));
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].0, 1);
        assert!(near_rect(done[0].1, table(1.0)));
    }

    #[test]
    fn hover_and_press_show_on_the_plate() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        let main = centre(table(0.0));
        let effects = c.pointer(&motion(main), &w, t1, FULL);
        assert!(effects.contains(&Effect::Redraw));
        assert_eq!(c.hovered(), Some(W(3)));
        let fill = |c: &Corner, n| plate(&c.picture(ms(t1, n)), W(3)).map(|p| p.fill);
        match fill(&c, 50) {
            Some(PlateFill::Hover(v)) => assert!(v > 0.3 && v < 0.7, "{v}"),
            other => panic!("{other:?}"),
        }
        assert_eq!(fill(&c, 100), Some(PlateFill::Hover(1.0)));
        // Moving inside the same plate changes nothing.
        assert!(c
            .pointer(&motion((main.0 + 2.0, main.1)), &w, t1, FULL)
            .is_empty());
        let t2 = ms(t1, 200);
        c.pointer(&press(main, BTN_LEFT), &w, t2, FULL);
        let pressed = c.picture(ms(t2, 100));
        let p = plate(&pressed, W(3)).map(|p| (p.fill, p.scale));
        assert_eq!(p, Some((PlateFill::Pressed, 0.96)));
        // Off the plate while held: hover and press go, the arm stays.
        c.pointer(&motion(INSIDE), &w, t2, FULL);
        assert_eq!(c.hovered(), None);
        assert_eq!(c.pressed(), Some(W(3)));
        let off = c.picture(ms(t2, 200));
        assert_eq!(
            plate(&off, W(3)).map(|p| (p.fill, p.scale)),
            Some((PlateFill::Rest, 1.0))
        );
    }

    #[test]
    fn the_wheel_turns_and_wraps_with_a_fade() {
        let t0 = Instant::now();
        let w = [1, 2, 3, 4, 5, 6, 7];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        let effects = c.pointer(&wheel(INSIDE, NOTCH), &w, t1, FULL);
        assert!(effects.contains(&Effect::Redraw));
        assert_eq!(c.main_item(&w), Some(W(1)));
        // Window 4 went from −3 to 3: at its new slot at once, hidden.
        assert_eq!(c.plate_offset(W(4), t1), Some((3.0, 0.0, false)));
        assert!(plate(&c.picture(t1), W(4)).is_none());
        // The others travel one slot: half-way at +100 ms.
        let mid = c.picture(ms(t1, 100));
        for item in [W(1), W(7)] {
            let p = plate(&mid, item).unwrap_or_else(|| panic!("{item:?}"));
            assert!(p.rect.w > 28.5 && p.rect.w < 39.5, "{item:?}: {:?}", p.rect);
        }
        // Window 3 comes in from the parking slot, window 5 leaves to it.
        for item in [W(3), W(5)] {
            let p = plate(&mid, item).unwrap_or_else(|| panic!("{item:?}"));
            assert!(p.alpha > 0.3 && p.alpha < 0.7, "{item:?}: {}", p.alpha);
        }
        let (k3, _, flying) = c.plate_offset(W(3), ms(t1, 100)).unwrap_or_default();
        assert!(flying && k3 > 2.0 && k3 < 3.0, "{k3}");
        assert_table(
            &c,
            ms(t1, 200),
            &[
                (W(1), 0.0),
                (W(2), 1.0),
                (W(3), 2.0),
                (W(6), -2.0),
                (W(7), -1.0),
            ],
        );
        assert!(plate(&c.picture(ms(t1, 200)), W(5)).is_none());
        assert!(!c.is_animating(ms(t1, 200)));
    }

    #[test]
    fn with_five_windows_the_wrapped_plate_fades_in_without_flying() {
        let t0 = Instant::now();
        let w = [1, 2, 3, 4, 5];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        assert_table(
            &c,
            t1,
            &[
                (W(5), 0.0),
                (W(1), 1.0),
                (W(2), 2.0),
                (W(3), -2.0),
                (W(4), -1.0),
            ],
        );
        c.pointer(&wheel(INSIDE, NOTCH), &w, t1, FULL);
        // Window 3 wraps from −2 to 2: it does not cross the arc.
        assert_eq!(c.plate_offset(W(3), t1), Some((2.0, 0.0, false)));
        assert!(plate(&c.picture(t1), W(3)).is_none());
        for n in [50, 100, 150] {
            let picture = c.picture(ms(t1, n));
            let p = plate(&picture, W(3)).unwrap_or_else(|| panic!("+{n}"));
            assert!(near_rect(p.rect, table(2.0)), "+{n}: {:?}", p.rect);
            let want = n as f32 / 200.0;
            assert!((p.alpha - want).abs() < 0.02, "+{n}: {}", p.alpha);
        }
        assert_table(
            &c,
            ms(t1, 200),
            &[
                (W(1), 0.0),
                (W(2), 1.0),
                (W(3), 2.0),
                (W(4), -2.0),
                (W(5), -1.0),
            ],
        );
    }

    #[test]
    fn the_wheel_steps_back_and_needs_two_windows() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        c.pointer(&wheel(INSIDE, -NOTCH), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(2)));
        // A horizontal scroll is no step.
        let sideways = InputEvent::Axis {
            x: INSIDE.0,
            y: INSIDE.1,
            horizontal: 5.0,
            vertical: 0.0,
        };
        assert!(c.pointer(&sideways, &w, t0, FULL).is_empty());
        assert_eq!(c.main_item(&w), Some(W(2)));
        let one = [1];
        let mut c = opened(&one, t0);
        assert!(c.pointer(&wheel(INSIDE, NOTCH), &one, t0, FULL).is_empty());
        assert_eq!(c.main_item(&one), Some(W(1)));
    }

    #[test]
    fn the_wheel_is_ignored_outside_176_and_during_a_drag() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        assert!(c.pointer(&wheel(OUTSIDE, NOTCH), &w, t0, FULL).is_empty());
        assert_eq!(c.main_item(&w), Some(W(3)));
        c.set_drag(Some(drag(9, false)), &w, t0, FULL);
        assert!(c.pointer(&wheel(INSIDE, NOTCH), &w, t0, FULL).is_empty());
        assert_eq!(c.main_item(&w), Some(Ghost(9)));
        c.pointer(&motion(INSIDE), &w, t0, FULL);
        c.set_drag(None, &w, t0, FULL);
        // The pointer is inside 176: still open, and the step never happened.
        assert!(c.is_open());
        assert_eq!(c.main_item(&w), Some(W(3)));
        // Closed: the wheel over the scale does nothing.
        let mut closed = Corner::new();
        closed.set_windows(&w, t0, FULL);
        assert!(closed
            .pointer(&wheel(IN_SCALE, NOTCH), &w, t0, FULL)
            .is_empty());
        assert!(!closed.is_open());
    }

    #[test]
    fn a_drag_opens_with_a_ghost_at_45_percent_then_85() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = Corner::new();
        c.set_windows(&w, t0, FULL);
        assert!(c.set_drag(Some(drag(9, false)), &w, t0, FULL));
        assert!(c.is_open());
        assert_eq!(c.main_item(&w), Some(Ghost(9)));
        let t1 = ms(t0, 400);
        let picture = c.picture(t1);
        let ghost = plate(&picture, Ghost(9)).map(|p| (p.rect, p.alpha));
        assert!(
            ghost.is_some_and(|(r, a)| near_rect(r, table(0.0)) && a == 0.45),
            "{ghost:?}"
        );
        // The windows shift to the side slots.
        let near_slot =
            |item, k| plate(&picture, item).is_some_and(|p| near_rect(p.rect, table(k)));
        assert!(near_slot(W(3), -1.0) && near_slot(W(1), 1.0) && near_slot(W(2), 2.0));
        assert!(c.set_drag(Some(drag(9, true)), &w, t1, FULL));
        let brighter = c.picture(ms(t1, 200));
        assert_eq!(plate(&brighter, Ghost(9)).map(|p| p.alpha), Some(0.85));
        // Asking again changes nothing.
        assert!(!c.set_drag(Some(drag(9, true)), &w, ms(t1, 200), FULL));
        // The ghost takes no input.
        let t2 = ms(t1, 400);
        let main = centre(table(0.0));
        c.pointer(&motion(main), &w, t2, FULL);
        assert_eq!(c.hovered(), None);
        c.pointer(&press(main, BTN_LEFT), &w, t2, FULL);
        assert_eq!(c.pressed(), None);
        assert!(restores(&c.pointer(&release(main, BTN_LEFT), &w, t2, FULL)).is_empty());
        let fill = plate(&c.picture(ms(t2, 200)), Ghost(9)).map(|p| (p.fill, p.scale));
        assert_eq!(fill, Some((PlateFill::Rest, 1.0)));
    }

    #[test]
    fn the_ghost_shows_its_icon_or_a_question_mark() {
        let t0 = Instant::now();
        let mut c = Corner::new();
        c.set_drag(Some(drag(9, false)), &[], t0, FULL);
        assert!(c.is_open(), "a drag opens even an empty corner");
        assert_eq!(c.face(Ghost(9), &[]), Face::Icon("kitty".to_owned()));
        for icon in [None, Some(String::new())] {
            let unknown = Drag {
                window: 9,
                in_zone: false,
                icon,
            };
            c.set_drag(Some(unknown), &[], t0, FULL);
            assert_eq!(c.face(Ghost(9), &[]), Face::Initial("?".to_owned()));
        }
        // A ghost of another window than the drag's has no icon.
        assert_eq!(c.face(Ghost(5), &[]), Face::Initial("?".to_owned()));
    }

    #[test]
    fn the_pointer_cannot_close_a_drags_radial() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = Corner::new();
        c.set_windows(&w, t0, FULL);
        c.set_drag(Some(drag(9, false)), &w, t0, FULL);
        c.pointer(&motion(OUTSIDE), &w, t0, FULL);
        assert!(c.is_open());
        c.pointer(&InputEvent::PointerLeave, &w, t0, FULL);
        assert!(c.is_open());
        assert!(c.set_drag(None, &w, t0, FULL));
        assert!(!c.is_open(), "the pointer is gone");
        // The pointer inside 176 keeps it open when the drag ends.
        c.set_drag(Some(drag(9, false)), &w, t0, FULL);
        c.pointer(&motion(INSIDE), &w, t0, FULL);
        c.set_drag(None, &w, t0, FULL);
        assert!(c.is_open());
        // Past 176 it does not.
        c.set_drag(Some(drag(9, false)), &w, t0, FULL);
        c.pointer(&motion(OUTSIDE), &w, t0, FULL);
        c.set_drag(None, &w, t0, FULL);
        assert!(!c.is_open());
    }

    #[test]
    fn ended_without_started_leaves_no_ghost() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = Corner::new();
        c.set_windows(&w, t0, FULL);
        assert!(!c.set_drag(None, &w, t0, FULL));
        assert!(!c.is_open());
        // After a drag ends its ghost is gone at once.
        c.set_drag(Some(drag(9, true)), &w, t0, FULL);
        let t1 = ms(t0, 400);
        c.set_drag(None, &w, t1, FULL);
        assert!(plate(&c.picture(t1), Ghost(9)).is_none());
        assert_eq!(c.plate_offset(Ghost(9), t1), None);
        assert!(!c.is_animating(ms(t1, 350)));
    }

    #[test]
    fn changed_without_started_opens() {
        let t0 = Instant::now();
        let w = [1, 2];
        let mut c = Corner::new();
        c.set_windows(&w, t0, FULL);
        // A subscription that starts mid-move sees `Changed` first.
        assert!(c.set_drag(Some(drag(4, true)), &w, t0, FULL));
        assert!(c.is_open());
        assert_eq!(c.main_item(&w), Some(Ghost(4)));
        assert_eq!(
            plate(&c.picture(ms(t0, 400)), Ghost(4)).map(|p| p.alpha),
            Some(0.85)
        );
        // Another window's move replaces the ghost.
        c.set_drag(Some(drag(5, false)), &w, ms(t0, 400), FULL);
        assert_eq!(c.plate_offset(Ghost(4), ms(t0, 400)), None);
        assert_eq!(c.main_item(&w), Some(Ghost(5)));
    }

    #[test]
    fn a_dropped_window_ends_as_the_main_one() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        c.pointer(&wheel(INSIDE, NOTCH), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(1)));
        c.set_drag(Some(drag(9, true)), &w, t0, FULL);
        c.dropped(&w, t0, FULL);
        assert!(c.is_open());
        // Melibea lists the dropped window last: it is the main one.
        let listed = [1, 2, 3, 9];
        c.set_windows(&listed, t0, FULL);
        assert_eq!(c.main_item(&listed), Some(W(9)));
        // The list arriving before the move ended: the ghost is not doubled.
        let mut early = Corner::new();
        early.set_windows(&w, t0, FULL);
        early.set_drag(Some(drag(9, true)), &w, t0, FULL);
        let t1 = ms(t0, 400);
        early.set_windows(&listed, t1, FULL);
        let picture = early.picture(t1);
        assert!(plate(&picture, Ghost(9)).is_none());
        // The ghost's plate becomes the window's: it brightens, never blinks.
        let kept = plate(&picture, W(9)).map(|p| (p.rect, p.alpha));
        assert!(
            kept.is_some_and(|(r, a)| near_rect(r, table(0.0)) && a == 0.85),
            "{kept:?}"
        );
        assert_table(&early, ms(t1, 200), &[(W(9), 0.0)]);
    }

    #[test]
    fn the_list_emptying_closes_and_forgets() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        c.pointer(&wheel(INSIDE, NOTCH), &w, t0, FULL);
        let t1 = ms(t0, 400);
        let main = centre(table(0.0));
        c.pointer(&motion(main), &w, t1, FULL);
        c.pointer(&press(main, BTN_LEFT), &w, t1, FULL);
        assert_eq!((c.hovered(), c.pressed()), (Some(W(1)), Some(W(1))));
        assert!(c.set_windows(&[], t1, FULL));
        assert!(!c.is_open());
        assert_eq!((c.hovered(), c.pressed()), (None, None));
        assert!(c.picture(t1).plates.is_empty(), "dropped at once");
        assert!(restores(&c.pointer(&release(main, BTN_LEFT), &[], t1, FULL)).is_empty());
        // The choice is forgotten: the list coming back opens on its last.
        c.set_windows(&w, t1, FULL);
        assert_eq!(c.main_item(&w), Some(W(3)));
        // Closing by the pointer forgets the choice too.
        let mut c = opened(&w, t0);
        c.pointer(&wheel(INSIDE, NOTCH), &w, t0, FULL);
        c.pointer(&InputEvent::PointerLeave, &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(3)));
        // An empty list ends in an empty picture.
        c.set_windows(&[], t0, FULL);
        assert!(c.picture(ms(t0, 400)).is_empty());
    }

    #[test]
    fn a_restored_main_falls_back() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        c.pointer(&wheel(INSIDE, NOTCH), &w, t0, FULL);
        let t1 = ms(t0, 400);
        let main = centre(table(0.0));
        c.pointer(&motion(main), &w, t1, FULL);
        c.pointer(&press(main, BTN_LEFT), &w, t1, FULL);
        // Window 1, the main one, is restored by the keyboard; window 3
        // takes the main slot under the pointer.
        let left = [2, 3];
        assert!(c.set_windows(&left, t1, FULL));
        assert!(c.is_open());
        assert_eq!(c.main_item(&left), Some(W(3)));
        assert_eq!((c.hovered(), c.pressed()), (Some(W(3)), None));
        assert!(plate(&c.picture(t1), W(1)).is_none(), "dropped at once");
        assert!(restores(&c.pointer(&release(main, BTN_LEFT), &left, t1, FULL)).is_empty());
        assert_table(&c, ms(t1, 200), &[(W(3), 0.0), (W(2), 1.0)]);
    }

    #[test]
    fn at_rest_nothing_animates() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = Corner::new();
        assert!(!c.is_animating(t0));
        assert!(c.picture(t0).is_empty());
        assert!(c.set_windows(&w, t0, FULL));
        assert!(!c.set_windows(&w, ms(t0, 10), FULL), "the same list again");
        assert!(c.is_animating(ms(t0, 100)));
        let t1 = ms(t0, 350);
        assert!(!c.is_animating(t1));
        let rest = c.picture(t1);
        assert_eq!(
            (rest.scale_alpha, rest.scale_size, rest.radius),
            (1.0, 1.0, 0.0)
        );
        assert!(rest.plates.is_empty());
        c.pointer(&motion(IN_SCALE), &w, t1, FULL);
        let t2 = ms(t1, 350);
        assert!(!c.is_animating(t2));
        assert!(c.pointer(&motion(INSIDE), &w, t2, FULL).is_empty());
        assert!(!c.is_animating(t2));
        c.set_windows(&[], t2, FULL);
        let t3 = ms(t2, 350);
        assert!(!c.is_animating(t3));
        assert!(c.picture(t3).is_empty());
    }

    #[test]
    fn one_notch_is_one_step_and_a_touchpad_adds_up() {
        assert_eq!(NOTCH as i32, crate::tray::model::SCROLL_PX_PER_STEP);
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        assert!(c
            .pointer(&wheel(INSIDE, NOTCH), &w, t0, FULL)
            .contains(&Effect::Redraw));
        assert_eq!(c.main_item(&w), Some(W(1)));
        assert!(c
            .pointer(&wheel(INSIDE, -NOTCH), &w, t0, FULL)
            .contains(&Effect::Redraw));
        assert_eq!(c.main_item(&w), Some(W(3)));
        // A touchpad's small deltas: seven of 2 px are no step, the eighth is.
        for _ in 0..7 {
            assert!(c.pointer(&wheel(INSIDE, 2.0), &w, t0, FULL).is_empty());
        }
        assert_eq!(c.main_item(&w), Some(W(3)));
        c.pointer(&wheel(INSIDE, 2.0), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(1)));
        // Non-finite deltas do nothing and keep the rest (1 px): 14 more make a step.
        for v in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(c.pointer(&wheel(INSIDE, v), &w, t0, FULL).is_empty(), "{v}");
        }
        c.pointer(&wheel(INSIDE, 14.0), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(2)));
    }

    #[test]
    fn a_flick_steps_at_most_four_times() {
        let t0 = Instant::now();
        let w = [1, 2, 3, 4, 5, 6, 7];
        let mut c = opened(&w, t0);
        c.pointer(&wheel(INSIDE, 10.0 * NOTCH), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(4)), "7 → 1, 2, 3, 4");
        c.pointer(&wheel(INSIDE, -10.0 * NOTCH), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(7)));
    }

    #[test]
    fn the_wheels_rest_is_forgotten_on_close_and_drag() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        c.pointer(&wheel(INSIDE, 10.0), &w, t0, FULL);
        c.pointer(&InputEvent::PointerLeave, &w, t0, FULL);
        c.pointer(&motion(IN_SCALE), &w, t0, FULL);
        c.pointer(&wheel(INSIDE, 10.0), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(3)), "10 + 10 would have stepped");
        c.set_drag(Some(drag(9, false)), &w, t0, FULL);
        c.pointer(&motion(INSIDE), &w, t0, FULL);
        c.set_drag(None, &w, t0, FULL);
        assert!(c.is_open());
        c.pointer(&wheel(INSIDE, 10.0), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(3)), "the drag forgot the 10 px");
        c.pointer(&wheel(INSIDE, 5.0), &w, t0, FULL);
        assert_eq!(c.main_item(&w), Some(W(1)));
    }

    #[test]
    fn two_steps_at_once_still_wrap_with_a_fade() {
        let t0 = Instant::now();
        let w = [1, 2, 3, 4, 5];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        c.pointer(&wheel(INSIDE, 2.0 * NOTCH), &w, t1, FULL);
        assert_eq!(c.main_item(&w), Some(W(2)));
        // Window 4 wraps from −1 (via −2) to 2: no flight across the arc.
        assert_eq!(c.plate_offset(W(4), t1), Some((2.0, 0.0, false)));
        // Window 3 wrapped on the first step and travels on from slot 2 to 1.
        let (k3, a3, flying) = c.plate_offset(W(3), t1).unwrap_or_default();
        assert_eq!((k3, a3, flying), (2.0, 0.0, true));
        // The others fly two slots, not round the circle.
        let mid = c.picture(ms(t1, 100));
        for (item, from, to) in [
            (W(1), 1.0_f32, -1.0_f32),
            (W(2), 2.0, 0.0),
            (W(5), 0.0, -2.0),
        ] {
            let (k, _, flying) = c.plate_offset(item, ms(t1, 100)).unwrap_or_default();
            let between = k > from.min(to) && k < from.max(to);
            assert!(flying && between, "{item:?}: {k}");
        }
        assert!(plate(&mid, W(4)).is_some_and(|p| near_rect(p.rect, table(2.0))));
        assert_table(
            &c,
            ms(t1, 200),
            &[
                (W(1), -1.0),
                (W(2), 0.0),
                (W(3), 1.0),
                (W(4), 2.0),
                (W(5), -2.0),
            ],
        );
    }

    #[test]
    fn after_a_step_the_hover_follows_the_pointer() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        let main = centre(table(0.0));
        c.pointer(&motion(main), &w, t1, FULL);
        c.pointer(&press(main, BTN_LEFT), &w, t1, FULL);
        assert_eq!(c.hovered(), Some(W(3)));
        // The wheel over the main plate: window 1 comes under the pointer.
        c.pointer(&wheel(main, NOTCH), &w, t1, FULL);
        assert_eq!(c.hovered(), Some(W(1)));
        assert_eq!(c.pressed(), Some(W(3)), "the arm stays on its plate");
        let settled = c.picture(ms(t1, 200));
        let fill = |item| plate(&settled, item).map(|p| (p.fill, p.scale));
        assert_eq!(fill(W(1)), Some((PlateFill::Hover(1.0), 1.0)));
        assert_eq!(fill(W(3)), Some((PlateFill::Rest, 1.0)));
        // Released over window 1: it was not the plate pressed.
        let t2 = ms(t1, 200);
        assert!(restores(&c.pointer(&release(main, BTN_LEFT), &w, t2, FULL)).is_empty());
        // A wheel away from every plate clears the hover.
        c.pointer(&motion(main), &w, t2, FULL);
        c.pointer(&wheel(INSIDE, NOTCH), &w, t2, FULL);
        assert_eq!(c.hovered(), None);
    }

    #[test]
    fn labels_name_the_window_and_the_ghost_has_none() {
        let windows = [
            window(1, Some("Terminal"), Some("kitty"), None),
            window(2, None, None, None),
        ];
        let c = Corner::new();
        assert_eq!(
            c.label(W(1), &windows),
            Some(copy::bubble_restore("Terminal"))
        );
        assert_eq!(
            c.label(W(2), &windows),
            Some(copy::bubble_restore(copy::WINDOW_UNTITLED))
        );
        assert_eq!(c.label(W(99), &windows), None);
        assert_eq!(c.label(Ghost(1), &windows), None);
    }

    #[test]
    fn the_icon_comes_from_the_icon_name_else_the_initial() {
        let windows = [
            window(1, Some("Terminal"), Some("kitty"), Some("kitty-icon")),
            window(2, Some("firefox page"), Some("firefox"), None),
            window(3, None, Some("code"), None),
            window(4, Some("   "), None, None),
            window(5, Some("\u{1f600} party"), None, None),
            window(6, Some("empty icon"), None, Some("")),
        ];
        let c = Corner::new();
        assert_eq!(c.face(W(1), &windows), Face::Icon("kitty-icon".to_owned()));
        let letters: Vec<Face> = (2..=6).map(|id| c.face(W(id), &windows)).collect();
        let want = ["F", "C", "?", "\u{1f600}", "E"].map(|s| Face::Initial(s.to_owned()));
        assert_eq!(letters, want);
        // A window the list does not hold.
        assert_eq!(c.face(W(99), &windows), Face::Initial("?".to_owned()));
        assert_eq!(initial(&windows[1]), "F");
    }

    #[test]
    fn hostile_titles_stay_bounded() {
        let windows = [window(1, Some(&"\u{1f600}".repeat(10_000)), None, None)];
        let label = Corner::new().label(W(1), &windows).unwrap_or_default();
        assert!(label.chars().count() < 100, "{}", label.chars().count());
        assert!(label.starts_with("Restaurar "));
        assert!(title(&windows[0]).chars().count() < 100);
    }

    #[test]
    fn with_six_windows_a_wrap_into_the_hidden_slot_leaves_by_its_end() {
        let t0 = Instant::now();
        let w = [1, 2, 3, 4, 5, 6];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        assert_table(
            &c,
            t1,
            &[
                (W(6), 0.0),
                (W(1), 1.0),
                (W(2), 2.0),
                (W(4), -2.0),
                (W(5), -1.0),
            ],
        );
        // Forward: window 4's slot is now the hidden 3, so it slides out to
        // −3 and fades instead of vanishing.
        c.pointer(&wheel(INSIDE, NOTCH), &w, t1, FULL);
        let (k, a, flying) = c.plate_offset(W(4), ms(t1, 100)).unwrap_or_default();
        assert!(flying && k < -2.0 && k > -3.0, "{k}");
        assert!(a > 0.3 && a < 0.7, "{a}");
        assert!(plate(&c.picture(ms(t1, 100)), W(4)).is_some());
        // Window 3 comes in from the hidden 3 to 2.
        let (k3, _, flying) = c.plate_offset(W(3), ms(t1, 100)).unwrap_or_default();
        assert!(flying && k3 > 2.0 && k3 < 3.0, "{k3}");
        assert_table(
            &c,
            ms(t1, 200),
            &[
                (W(1), 0.0),
                (W(2), 1.0),
                (W(3), 2.0),
                (W(5), -2.0),
                (W(6), -1.0),
            ],
        );
        assert!(plate(&c.picture(ms(t1, 200)), W(4)).is_none());
        assert!(!c.is_animating(ms(t1, 200)));
        // A second step brings window 4 in at 2 with a fade, from its
        // parking slot, never across the arc.
        let t2 = ms(t1, 400);
        c.pointer(&wheel(INSIDE, NOTCH), &w, t2, FULL);
        assert_eq!(c.plate_offset(W(4), t2), Some((2.0, 0.0, false)));
        // Backward from the start: window 2 slides out to 3 and fades;
        // window 3 fades in at −2 without flying.
        let mut c = opened(&w, t0);
        c.pointer(&wheel(INSIDE, -NOTCH), &w, t1, FULL);
        assert_eq!(c.main_item(&w), Some(W(5)));
        let (k2, a2, flying) = c.plate_offset(W(2), ms(t1, 100)).unwrap_or_default();
        assert!(
            flying && k2 > 2.0 && k2 < 3.0 && a2 > 0.3 && a2 < 0.7,
            "{k2} {a2}"
        );
        assert_eq!(c.plate_offset(W(3), t1), Some((-2.0, 0.0, false)));
        assert_table(
            &c,
            ms(t1, 200),
            &[
                (W(5), 0.0),
                (W(6), 1.0),
                (W(1), 2.0),
                (W(3), -2.0),
                (W(4), -1.0),
            ],
        );
    }

    #[test]
    fn the_hover_follows_a_plate_that_slides_under_the_pointer() {
        let t0 = Instant::now();
        let w = [1, 2, 3];
        let mut c = opened(&w, t0);
        let t1 = ms(t0, 400);
        let main = centre(table(0.0));
        c.pointer(&motion(main), &w, t1, FULL);
        assert_eq!(c.hovered(), Some(W(3)));
        // Window 3 is restored; window 2 takes the main slot under the pointer.
        let left = [1, 2];
        assert!(c.set_windows(&left, t1, FULL));
        assert_eq!(c.hovered(), Some(W(2)));
        let settled = c.picture(ms(t1, 200));
        assert_eq!(
            plate(&settled, W(2)).map(|p| p.fill),
            Some(PlateFill::Hover(1.0))
        );
    }

    /// A corner over `windows` with window 9 moved over it and dropped,
    /// niri minimizing it, at `t0`.
    fn dropped(windows: &[u64], t0: Instant) -> Corner {
        let mut c = Corner::new();
        c.set_windows(windows, t0, FULL);
        c.set_drag(Some(drag(9, true)), windows, t0, FULL);
        assert!(c.dropped(windows, t0, FULL));
        c
    }

    #[test]
    fn a_drop_holds_the_radial_until_the_deadline() {
        // Scenario A: no pointer event ever arrives (released 176–200 px
        // from C, outside the input region).
        let t0 = Instant::now();
        let w = [1, 2];
        let mut c = dropped(&w, t0);
        assert!(c.is_open());
        assert_eq!(c.held_for(t0), Some(HOLD));
        // The window travels and is listed: the main one, on an open radial.
        let listed = [1, 2, 9];
        let t1 = ms(t0, 350);
        c.set_windows(&listed, t1, FULL);
        assert!(c.is_open());
        assert_eq!(c.main_item(&listed), Some(W(9)));
        assert_table(&c, ms(t1, 200), &[(W(9), 0.0), (W(1), 1.0), (W(2), -1.0)]);
        // Nothing to draw before the deadline, and the hold ends at it.
        let before = ms(t0, 1199);
        assert!(!c.tick(&listed, before, FULL));
        assert!(!c.is_animating(before));
        assert_eq!(c.held_for(before), Some(Duration::from_millis(1)));
        let at = ms(t0, 1200);
        assert!(c.tick(&listed, at, FULL));
        assert!(!c.is_open());
        assert_eq!(c.held_for(at), None);
        // Then it closes as ever and comes to rest: nothing after.
        assert!(!c.is_animating(ms(at, 350)));
        assert!(!c.tick(&listed, ms(at, 350), FULL));
        assert_eq!(c.picture(ms(at, 350)).radius, 0.0);
    }

    #[test]
    fn a_drop_with_the_pointer_inside_stays_open_whichever_comes_first() {
        // Scenario B: the pointer's enter before niri's `Ended`, or after.
        let t0 = Instant::now();
        let w = [1, 2];
        let mut enter_first = Corner::new();
        enter_first.set_windows(&w, t0, FULL);
        enter_first.set_drag(Some(drag(9, true)), &w, t0, FULL);
        enter_first.pointer(&motion(INSIDE), &w, t0, FULL);
        enter_first.dropped(&w, t0, FULL);
        let mut ended_first = dropped(&w, t0);
        ended_first.pointer(&motion(INSIDE), &w, t0, FULL);
        for c in [&mut enter_first, &mut ended_first] {
            assert!(c.is_open());
            // The pointer decided; only the landing ghost's deadline waits.
            assert_eq!(c.held_for(t0), Some(HOLD));
            assert_eq!(c.main_item(&w), Some(Ghost(9)));
            c.tick(&w, ms(t0, 2000), FULL);
            assert!(c.is_open(), "open by the pointer");
            c.pointer(&motion(OUTSIDE), &w, ms(t0, 2000), FULL);
            assert!(!c.is_open(), "and it closes as the pointer's does");
        }
    }

    #[test]
    fn the_first_pointer_event_outside_ends_the_hold() {
        let t0 = Instant::now();
        let w = [1, 2];
        let mut c = dropped(&w, t0);
        assert!(c
            .pointer(&motion(OUTSIDE), &w, ms(t0, 100), FULL)
            .contains(&Effect::Redraw));
        assert!(!c.is_open());
        assert_eq!(c.held_for(ms(t0, 100)), None);
        let mut c = dropped(&w, t0);
        c.pointer(&InputEvent::PointerLeave, &w, ms(t0, 100), FULL);
        assert!(!c.is_open());
        // A click on a plate during the hold restores it.
        let mut c = dropped(&[1, 2, 9], t0);
        let main = centre(table(0.0));
        let t1 = ms(t0, 400);
        c.pointer(&press(main, BTN_LEFT), &[1, 2, 9], t1, FULL);
        let done = restores(&c.pointer(&release(main, BTN_LEFT), &[1, 2, 9], t1, FULL));
        assert_eq!(done.first().map(|d| d.0), Some(9));
    }

    #[test]
    fn a_sample_from_before_the_grab_does_not_end_the_hold() {
        let t0 = Instant::now();
        let w = [1, 2];
        // The pointer was inside 176 before the move started, then nothing.
        let mut c = opened(&w, t0);
        c.pointer(&motion(INSIDE), &w, t0, FULL);
        c.set_drag(Some(drag(9, true)), &w, t0, FULL);
        c.dropped(&w, t0, FULL);
        assert_eq!(c.held_for(t0), Some(HOLD), "the old sample decided nothing");
        c.tick(&w, ms(t0, 1200), FULL);
        assert!(
            !c.is_open(),
            "and it is not known inside when the hold ends"
        );
        // Nor does it keep a cancelled move's radial open.
        let mut c = opened(&w, t0);
        c.pointer(&motion(INSIDE), &w, t0, FULL);
        c.set_drag(Some(drag(9, false)), &w, t0, FULL);
        c.set_drag(None, &w, t0, FULL);
        assert!(!c.is_open());
    }

    #[test]
    fn the_first_window_minimized_is_held_until_the_list_comes() {
        let t0 = Instant::now();
        let mut c = dropped(&[], t0);
        assert!(c.is_open(), "held with no list yet");
        // An empty list again (another sync) keeps it.
        c.set_windows(&[], ms(t0, 50), FULL);
        assert!(c.is_open());
        // A pointer inside while the list is empty keeps the hold too.
        c.pointer(&motion(INSIDE), &[], ms(t0, 60), FULL);
        assert!(c.held_for(ms(t0, 60)).is_some());
        let listed = [9];
        c.set_windows(&listed, ms(t0, 100), FULL);
        assert_eq!(c.main_item(&listed), Some(W(9)));
        // At the deadline the pointer is known inside, with a list: it stays.
        c.tick(&listed, ms(t0, 1200), FULL);
        assert!(c.is_open());
        assert_eq!(c.held_for(ms(t0, 1200)), None);
        // With no pointer and no list by the deadline, it closes empty.
        let mut c = dropped(&[], t0);
        c.tick(&[], ms(t0, 1200), FULL);
        assert!(!c.is_open());
        assert!(c.picture(ms(t0, 1600)).is_empty());
    }

    #[test]
    fn the_hold_ends_when_the_list_empties_or_a_move_starts() {
        let t0 = Instant::now();
        let w = [1, 2, 9];
        let mut c = dropped(&w, t0);
        assert!(c.set_windows(&[], ms(t0, 100), FULL));
        assert!(!c.is_open());
        assert_eq!(c.held_for(ms(t0, 100)), None);
        let mut c = dropped(&w, t0);
        c.set_drag(Some(drag(5, false)), &w, ms(t0, 100), FULL);
        assert_eq!(c.held_for(ms(t0, 100)), None);
        assert_eq!(c.main_item(&w), Some(Ghost(5)));
        // Another output's move (or a link lost, a duty off) ends it too.
        let mut c = dropped(&w, t0);
        assert!(c.set_drag(None, &w, ms(t0, 100), FULL));
        assert!(!c.is_open());
    }

    #[test]
    fn a_cancelled_move_with_no_windows_closes() {
        // Scenario C: no minimized window, the pointer inside 176, the move
        // ends without a minimize.
        let t0 = Instant::now();
        let mut c = Corner::new();
        c.set_drag(Some(drag(9, false)), &[], t0, FULL);
        c.pointer(&motion(INSIDE), &[], t0, FULL);
        assert!(c.set_drag(None, &[], t0, FULL));
        assert!(!c.is_open());
        assert!(c.picture(ms(t0, 400)).is_empty());
    }

    #[test]
    fn the_dropped_window_stays_the_main_one_until_the_list_holds_it() {
        let t0 = Instant::now();
        let w = [1, 2];
        let mut c = dropped(&w, t0);
        // No list with it yet: its ghost is the main one, now fully opaque.
        assert_eq!(c.main_item(&w), Some(Ghost(9)));
        let t1 = ms(t0, 200);
        let ghost = plate(&c.picture(t1), Ghost(9)).map(|p| (p.rect, p.alpha));
        assert!(
            ghost.is_some_and(|(r, a)| near_rect(r, table(0.0)) && a == 1.0),
            "{ghost:?}"
        );
        // It takes no input.
        let main = centre(table(0.0));
        c.pointer(&motion(main), &w, t1, FULL);
        assert_eq!(c.hovered(), None);
        c.pointer(&press(main, BTN_LEFT), &w, t1, FULL);
        assert_eq!(c.pressed(), None);
        // That pointer event ended the hold, open by the pointer: the ghost
        // stays, and so does one deadline for it.
        assert!(c.is_open());
        assert_eq!(c.main_item(&w), Some(Ghost(9)));
        assert!(c.held_for(t1).is_some());
        // The list holds it: its plate becomes the window's, never blinks.
        let listed = [1, 2, 9];
        let t2 = ms(t0, 300);
        c.set_windows(&listed, t2, FULL);
        assert_eq!(c.main_item(&listed), Some(W(9)));
        let kept = plate(&c.picture(t2), W(9)).map(|p| (p.rect, p.alpha));
        assert!(
            kept.is_some_and(|(r, a)| near_rect(r, table(0.0)) && a == 1.0),
            "{kept:?}"
        );
        assert_eq!(c.held_for(t2), None);
        assert!(!c.is_animating(ms(t2, 200)));
    }

    #[test]
    fn the_dropped_windows_ghost_goes_at_the_deadline_or_on_an_end() {
        let t0 = Instant::now();
        let w = [1, 2];
        // Open by the pointer, the list never holds it: gone at 1200 ms.
        let mut c = dropped(&w, t0);
        c.pointer(&motion(INSIDE), &w, ms(t0, 100), FULL);
        assert!(!c.tick(&w, ms(t0, 1199), FULL));
        assert!(c.tick(&w, ms(t0, 1200), FULL));
        assert!(c.is_open());
        assert_eq!(c.main_item(&w), Some(W(2)));
        assert_eq!(c.held_for(ms(t0, 1200)), None);
        // A new drag.
        let mut c = dropped(&w, t0);
        c.set_drag(Some(drag(5, false)), &w, ms(t0, 100), FULL);
        assert_eq!(c.main_item(&w), Some(Ghost(5)));
        // A radial that closes.
        let mut c = dropped(&w, t0);
        c.pointer(&motion(OUTSIDE), &w, ms(t0, 100), FULL);
        assert_eq!(c.main_item(&w), Some(W(2)));
        assert_eq!(c.held_for(ms(t0, 100)), None);
        // The list emptying, the duty off or the link lost.
        let mut c = dropped(&w, t0);
        c.set_windows(&[], ms(t0, 100), FULL);
        assert_eq!(c.main_item(&[]), None);
        let mut c = dropped(&w, t0);
        c.pointer(&motion(INSIDE), &w, ms(t0, 100), FULL);
        c.set_drag(None, &w, ms(t0, 100), FULL);
        assert_eq!(c.main_item(&w), Some(W(2)));
        assert_eq!(c.held_for(ms(t0, 100)), None);
    }
}
