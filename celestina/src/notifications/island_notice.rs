//! The Island growing a notification under its clock, the burst sheets behind
//! it, the level display and the gestures. Pure: every method takes the instant,
//! nothing reads a clock and nothing paints. The surface that borrows the
//! Island asks [`IslandNotice::look`] for what to draw each frame.

use std::time::{Duration, Instant};

use celestina_paint::{Rect, Theme};
use celestina_shell::{notifications::Notification, osd::Kind};
use celestina_ui::{Animated, Easing, Key, Motion, Reduced, LINEAR, ONE_UI};

use super::banners::{self, BannerAction};
use crate::island::state::{CAPSULE_H, TOP_GAP};
use crate::providers::notifications::NotificationsCommand;
use crate::sheet::motion::lerp;

/// The notice's width.
const NOTICE_W: f32 = 420.0;
/// The notice's height under the clock's line, and with a row of buttons.
pub(crate) const NOTICE_H: f32 = 88.0;
pub(crate) const NOTICE_H_BUTTONS: f32 = 120.0;
/// The level display's size.
pub(crate) const LEVEL_W: f32 = 274.0;
pub(crate) const LEVEL_H: f32 = 40.0;
/// How much lower, and narrower in all, each edge at rest is than the card
/// in front of it.
const EDGE_STEP: f32 = 12.0;
const EDGE_NARROW: f32 = 18.0;
/// The blur and the fade an edge gains per step behind the front card.
const EDGE_BLUR: f32 = 0.9;
const EDGE_FADE: f32 = 0.11;
/// The pill that counts what the list has no room for.
pub(crate) const MORE_W: f32 = 96.0;
pub(crate) const MORE_H: f32 = 28.0;
/// The room left under the list.
const LIST_MARGIN: f32 = 16.0;
/// A fanned card's distance from the Island and from the card above.
const FAN_GAP: f32 = 8.0;
/// The glass of a sheet.
const SHEET_GLASS: f32 = 0.92;
/// How far above its place a sheet enters from.
const SHEET_RISE: f32 = 10.0;
/// The face blur's peak, the offset's reach and the fade times: the values
/// of the crossfade the open piece had (CEL-D-010), which the CEL-D-011
/// design reuses for the notice's face.
const FACE_BLUR: f32 = 4.0;
const FACE_DY: f32 = 10.0;
/// Durations, in ms.
const FACE_OUT_MS: u64 = 120;
const FACE_IN_MS: u64 = 200;
/// Never under [`FACE_OUT_MS`]: a face comes in once the one before is gone.
const FACE_DELAY_MS: u64 = 120;
const REST_DELAY_MS: u64 = 140;
const REDUCED_FADE_MS: u64 = 150;
const SHEET_IN_MS: u64 = 200;
const SHEET_OUT_MS: u64 = 150;
const FOLD_GRACE_MS: u64 = 250;
/// How many edges show behind the card at rest.
const MAX_EDGES: usize = 3;

/// How many notices of `heights` (newest first) a list starting at `top` and
/// ending by `limit` shows under its first, and how many it leaves to the
/// pill. The first always shows.
fn list_fit(heights: &[f32], top: f32, limit: f32) -> (usize, usize) {
    let under = heights.len().saturating_sub(1);
    let mut bottom = top + heights.first().copied().unwrap_or(0.0);
    let ends: Vec<f32> = heights
        .iter()
        .skip(1)
        .map(|h| {
            bottom += FAN_GAP + h;
            bottom
        })
        .collect();
    if ends.last().is_none_or(|end| *end <= limit) {
        return (under, 0);
    }
    let room = limit - FAN_GAP - MORE_H;
    let shown = ends.iter().take_while(|end| **end <= room).count();
    (shown, under - shown)
}

/// What the level display shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    pub kind: Kind,
    pub percent: u8,
    pub muted: bool,
}

/// The Island at rest, which a notice grows from and goes back to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    /// Its whole rect: the line, and the card of a live activity when one is
    /// open under it.
    pub rect: Rect,
    /// The x of the clock's middle, which never moves: one side of the line
    /// may reach further than the other.
    pub centre: f32,
}

impl Rest {
    /// The line alone of a resting Island at `rect`: the clock and what is
    /// beside it.
    #[must_use]
    pub fn line(rect: Rect) -> Rect {
        Rect {
            h: CAPSULE_H.min(rect.h),
            ..rect
        }
    }

    /// The Island with `w` by `h` under the line: around the clock, no
    /// narrower than it is at rest on either side.
    fn over(&self, w: f32, h: f32) -> Rect {
        let Rect { x, y, w: own, .. } = self.rect;
        let half = (self.centre - x).max(x + own - self.centre).max(w / 2.0);
        Rect {
            x: self.centre - half,
            y,
            w: 2.0 * half,
            h: CAPSULE_H + h,
        }
    }
}

/// What sits under the line of the Island, which always shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaceKind {
    /// What the resting Island has there: a live activity's card, or nothing.
    Rest,
    /// The notification with this id.
    Notice(u32),
    /// The level display.
    Level,
}

/// One face's look: opacity, blur and offset towards the capsule's bottom.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    pub kind: FaceKind,
    pub opacity: f32,
    pub blur: f32,
    pub dy: f32,
}

/// One sheet under the Island.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetLook {
    pub id: u32,
    pub rect: Rect,
    pub radius: f32,
    /// The glass's opacity.
    pub glass: f32,
    /// The content's opacity: 0 collapsed, 1 fanned.
    pub content: f32,
    /// The blur its glass is drawn through, px.
    pub blur: f32,
    /// It is fading out: painted under the card that takes its slot.
    pub leaving: bool,
}

/// The pill under the list: where, how many notices it stands for, and its
/// opacity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoreLook {
    pub rect: Rect,
    pub count: usize,
    pub opacity: f32,
}

/// What to draw at an instant.
#[derive(Clone, Debug, PartialEq)]
pub struct NoticeLook {
    /// The Island's rect and corner radius.
    pub island: (Rect, f32),
    /// The faces still visible, the wanted one first of any that is shown.
    pub faces: Vec<Face>,
    /// The sheets, nearest the Island first.
    pub sheets: Vec<SheetLook>,
    /// The pill under the hovered list, while it leaves notices out.
    pub more: Option<MoreLook>,
}

/// A person's gesture on a notice or a sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    /// A left click on this node.
    Left(Key),
    Right,
    Middle,
    /// The wheel, towards the top.
    WheelUp,
}

/// How long the wheel must be quiet before another scroll gesture counts.
pub(crate) const WHEEL_QUIET: Duration = Duration::from_millis(300);

/// Makes a scroll gesture close one notice: a touchpad swipe or a hi-res
/// wheel sends many axis events, and the notice under the pointer after the
/// first close would take the next ones. The toolkit says nothing of where a
/// gesture ends, so a gesture ends when no axis event came for
/// [`WHEEL_QUIET`] (or, on the page card, the pointer left the card).
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WheelLatch {
    last: Option<Instant>,
    closed: bool,
}

impl WheelLatch {
    /// Whether this vertical axis event is the one that closes: the first
    /// one towards the top of its gesture.
    pub(crate) fn up(&mut self, vertical: f32, now: Instant) -> bool {
        let quiet = self
            .last
            .is_none_or(|last| now.saturating_duration_since(last) >= WHEEL_QUIET);
        self.last = Some(now);
        if quiet {
            self.closed = false;
        }
        let fires = vertical < 0.0 && !self.closed;
        self.closed |= fires;
        fires
    }

    /// The gesture is over (the pointer left the page card).
    pub(crate) fn reset(&mut self) {
        *self = WheelLatch::default();
    }
}

/// Opacity, blur, offset.
type Look3 = (f32, f32, f32);

fn lerp3(a: Look3, b: Look3, k: f32) -> Look3 {
    (lerp(a.0, b.0, k), lerp(a.1, b.1, k), lerp(a.2, b.2, k))
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The fraction of `dur` that `elapsed` covers, 0..=1.
fn fraction(elapsed: Duration, dur: Duration) -> f32 {
    if dur.is_zero() || elapsed >= dur {
        1.0
    } else {
        elapsed.as_secs_f32() / dur.as_secs_f32()
    }
}

/// One face's clock: a flight from a look to another after a delay.
#[derive(Clone, Copy, Debug)]
struct FaceClock {
    from: Look3,
    to: Look3,
    start: Instant,
    delay: Duration,
    dur: Duration,
    curve: Easing,
}

impl FaceClock {
    const SHOWN: Look3 = (1.0, 0.0, 0.0);

    fn settled_shown(now: Instant) -> FaceClock {
        FaceClock {
            from: FaceClock::SHOWN,
            to: FaceClock::SHOWN,
            start: now,
            delay: Duration::ZERO,
            dur: Duration::ZERO,
            curve: Easing::Bezier(ONE_UI),
        }
    }

    fn value(&self, now: Instant) -> Look3 {
        let elapsed = now.saturating_duration_since(self.start);
        if elapsed < self.delay {
            return self.from;
        }
        let x = elapsed - self.delay;
        if x >= self.dur {
            return self.to;
        }
        lerp3(self.from, self.to, self.curve.eval(fraction(x, self.dur)))
    }

    fn settled(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.start) >= self.delay + self.dur
    }

    /// Flies to shown after `delay`. Under reduced motion the two halves of
    /// the fade follow each other, out and then in.
    fn enter(&mut self, now: Instant, delay_ms: u64, reduced: bool) {
        let cur = self.value(now);
        if self.to == FaceClock::SHOWN && self.start <= now {
            return;
        }
        let hidden = if reduced {
            (0.0, 0.0, 0.0)
        } else {
            (0.0, FACE_BLUR, -FACE_DY)
        };
        *self = FaceClock {
            from: if cur.0 <= 0.0 { hidden } else { cur },
            to: FaceClock::SHOWN,
            start: now,
            delay: ms(if reduced {
                REDUCED_FADE_MS / 2
            } else {
                delay_ms
            }),
            dur: ms(if reduced {
                REDUCED_FADE_MS / 2
            } else {
                FACE_IN_MS
            }),
            curve: if reduced {
                Easing::Bezier(LINEAR)
            } else {
                Easing::Bezier(ONE_UI)
            },
        };
    }

    /// Flies to hidden.
    fn leave(&mut self, now: Instant, reduced: bool) {
        if self.to.0 == 0.0 {
            return;
        }
        let gone = if reduced {
            (0.0, 0.0, 0.0)
        } else {
            (0.0, FACE_BLUR, FACE_DY)
        };
        *self = FaceClock {
            from: self.value(now),
            to: gone,
            start: now,
            delay: Duration::ZERO,
            dur: ms(if reduced {
                REDUCED_FADE_MS / 2
            } else {
                FACE_OUT_MS
            }),
            curve: if reduced {
                Easing::Bezier(LINEAR)
            } else {
                Easing::Bezier(ONE_UI)
            },
        };
    }
}

/// The fan's clock: a flight to fanned on the spring, and a fold that
/// starts only once the grace after the pointer left has passed.
#[derive(Clone, Copy, Debug)]
struct Fan {
    from: f32,
    to: f32,
    start: Instant,
    fold_at: Option<Instant>,
    dur: Duration,
    curve: Easing,
}

impl Fan {
    fn seg(from: f32, to: f32, start: Instant, now: Instant, dur: Duration, curve: Easing) -> f32 {
        let elapsed = now.saturating_duration_since(start);
        if from == to || elapsed >= dur {
            return to;
        }
        lerp(from, to, curve.eval(fraction(elapsed, dur)))
    }

    fn value(&self, now: Instant) -> f32 {
        let first =
            |at: Instant| Fan::seg(self.from, self.to, self.start, at, self.dur, self.curve);
        match self.fold_at {
            Some(f) if now >= f => Fan::seg(first(f), 0.0, f, now, self.dur, self.curve),
            _ => first(now),
        }
    }

    fn animating(&self, now: Instant) -> bool {
        match self.fold_at {
            Some(f) => now < f + self.dur,
            None => self.from != self.to && now < self.start + self.dur,
        }
    }
}

/// A sheet under the Island.
#[derive(Clone, Debug)]
struct SheetSlot {
    id: u32,
    /// Its place under the Island, 1 or 2, flying when it changes.
    pos: Animated,
    slot: usize,
    /// Its height when fanned.
    h: f32,
    born: Instant,
    gone: Option<Instant>,
}

/// What the Island shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    Rest,
    Level,
    Notice,
}

/// The Island that grows into notifications and level displays.
#[derive(Debug)]
pub struct IslandNotice {
    theme: Theme,
    reduced: bool,
    rest: Rest,
    /// The latest instant a call carried.
    now: Instant,
    toasts: Vec<Notification>,
    level: Option<Level>,
    last_level: Option<Level>,
    hovered: bool,
    fan: Fan,
    /// x, y, w, h and radius of the Island.
    geo: [Animated; 5],
    faces: Vec<(FaceKind, FaceClock)>,
    sheets: Vec<SheetSlot>,
    /// The height of the surface the list may grow into.
    room: f32,
    /// How many notices the hovered list shows under the front, and leaves out.
    listed: usize,
    left_out: usize,
}

/// What `gesture` on notification `target` among `toasts` asks the app to
/// do: the Island's notice, a sheet, or the card inside a page.
#[must_use]
pub fn gesture_on(toasts: &[Notification], target: u32, gesture: Gesture) -> Vec<BannerAction> {
    if !toasts.iter().any(|n| n.id == target) {
        return Vec::new();
    }
    match gesture {
        Gesture::Left(key) => banners::actions_for(toasts, key),
        Gesture::Right | Gesture::WheelUp => {
            vec![BannerAction::Send(NotificationsCommand::Close(target))]
        }
        Gesture::Middle => vec![BannerAction::Send(NotificationsCommand::DismissAll)],
    }
}

impl IslandNotice {
    /// An Island at rest. `rest` is set with [`IslandNotice::set_rest`].
    #[must_use]
    pub fn new(theme: &Theme, reduced: bool) -> IslandNotice {
        let now = Instant::now();
        let rest = Rest {
            rect: Rect {
                x: 0.0,
                y: TOP_GAP,
                w: 0.0,
                h: CAPSULE_H,
            },
            centre: 0.0,
        };
        let mut m = IslandNotice {
            theme: theme.clone(),
            reduced,
            rest,
            now,
            toasts: Vec::new(),
            level: None,
            last_level: None,
            hovered: false,
            fan: Fan {
                from: 0.0,
                to: 0.0,
                start: now,
                fold_at: None,
                dur: Duration::ZERO,
                curve: Easing::Bezier(ONE_UI),
            },
            geo: [Animated::new(0.0); 5],
            faces: vec![(FaceKind::Rest, FaceClock::settled_shown(now))],
            sheets: Vec::new(),
            room: banners::SURFACE_H as f32,
            listed: 0,
            left_out: 0,
        };
        m.jump_geometry();
        m
    }

    /// The panel's resting Island on this output. At rest the Island
    /// follows it at once; while something shows, the flight carries on to
    /// the notice around the new one.
    pub fn set_rest(&mut self, rest: Rest, now: Instant) {
        self.now = now;
        self.rest = rest;
        if self.shape() == Shape::Rest && !self.moving(now) {
            self.jump_geometry();
        } else {
            self.retarget(now);
        }
    }

    /// The surface is `height` tall: how far down the hovered list may go.
    pub fn set_room(&mut self, height: f32, now: Instant) {
        if height != self.room {
            self.now = now;
            self.room = height;
            self.sync_sheets(now);
        }
    }

    /// Takes the notifications on screen, newest first; whether anything
    /// about them changed.
    pub fn set_toasts(&mut self, toasts: &[Notification], now: Instant) -> bool {
        self.now = now;
        let new = toasts.to_vec();
        if new == self.toasts {
            return false;
        }
        self.toasts = new;
        self.sync(now);
        true
    }

    /// The level display on (`Some`) or off.
    pub fn set_level(&mut self, level: Option<Level>, now: Instant) {
        self.now = now;
        if level == self.level {
            return;
        }
        if level.is_some() {
            self.last_level = level;
        }
        self.level = level;
        self.sync(now);
    }

    /// The pointer is over a notice or a sheet, or left them. Leaving
    /// folds the sheets after a grace.
    pub fn set_hovered(&mut self, over: bool, now: Instant) {
        self.now = now;
        if over == self.hovered {
            return;
        }
        self.hovered = over;
        if over {
            let v = self.fan.value(now);
            self.fan = Fan {
                from: v,
                to: 1.0,
                start: now,
                fold_at: None,
                dur: self.spring(),
                curve: self.spring_curve(),
            };
        } else if self.fan.value(now) > 0.0 || self.fan.to > 0.0 {
            self.fan.fold_at = Some(now + ms(FOLD_GRACE_MS));
            self.fan.dur = self.spring();
        }
    }

    /// What to draw at `now`.
    #[must_use]
    pub fn look(&self, now: Instant) -> NoticeLook {
        let island = self.island(now);
        let wanted = self.wanted_face();
        let mut faces: Vec<Face> = self
            .faces
            .iter()
            .filter_map(|(kind, clock)| {
                let (opacity, blur, dy) = clock.value(now);
                (*kind == wanted || opacity > 0.0).then_some(Face {
                    kind: *kind,
                    opacity,
                    blur,
                    dy,
                })
            })
            .collect();
        faces.sort_by_key(|f| f.kind != wanted);
        NoticeLook {
            island: (island, self.geo[4].value(now)),
            faces,
            sheets: self.sheet_looks(island, now),
            more: self.more_look(island, now),
        }
    }

    /// Nothing shows and every motion has settled: the surface may go.
    #[must_use]
    pub fn at_rest(&self, now: Instant) -> bool {
        self.toasts.is_empty() && self.level.is_none() && !self.hovered && !self.is_animating(now)
    }

    /// Whether a frame is still owed: a motion runs or the fold's grace is
    /// pending.
    #[must_use]
    pub fn is_animating(&self, now: Instant) -> bool {
        self.moving(now)
            || self.fan.animating(now)
            || self.faces.iter().any(|(_, c)| !c.settled(now))
            || self.sheets.iter().any(|s| {
                s.pos.is_animating(now)
                    || match s.gone {
                        Some(g) => now < g + self.sheet_out(),
                        None => now < s.born + self.sheet_in(),
                    }
            })
    }

    /// Whether the server's clock stays held: the pointer is over a notice
    /// or a level display shows.
    #[must_use]
    pub fn holds_timeouts(&self) -> bool {
        self.hovered || self.level.is_some()
    }

    /// Whether the Island's face is the level display, which takes no input.
    #[must_use]
    pub fn shows_level(&self) -> bool {
        self.level.is_some()
    }

    /// The level shown, or the last one while it fades.
    #[must_use]
    pub fn level(&self) -> Option<Level> {
        self.level.or(self.last_level)
    }

    /// The notifications on screen, newest first.
    #[must_use]
    pub fn toasts(&self) -> &[Notification] {
        &self.toasts
    }

    /// What `gesture` on notification `target` asks the app to do.
    #[must_use]
    pub fn gesture(&self, target: u32, gesture: Gesture) -> Vec<BannerAction> {
        gesture_on(&self.toasts, target, gesture)
    }

    fn spring(&self) -> Duration {
        if self.reduced {
            Duration::ZERO
        } else {
            Motion::Slow.duration(&self.theme.motion)
        }
    }

    fn spring_curve(&self) -> Easing {
        Easing::OutBack(self.theme.overshoot)
    }

    fn sheet_in(&self) -> Duration {
        ms(if self.reduced {
            REDUCED_FADE_MS
        } else {
            SHEET_IN_MS
        })
    }

    fn sheet_out(&self) -> Duration {
        ms(if self.reduced {
            REDUCED_FADE_MS
        } else {
            SHEET_OUT_MS
        })
    }

    fn shape(&self) -> Shape {
        if self.level.is_some() {
            Shape::Level
        } else if self.toasts.is_empty() {
            Shape::Rest
        } else {
            Shape::Notice
        }
    }

    fn wanted_face(&self) -> FaceKind {
        match (self.level, self.toasts.first()) {
            (Some(_), _) => FaceKind::Level,
            (None, Some(n)) => FaceKind::Notice(n.id),
            (None, None) => FaceKind::Rest,
        }
    }

    fn notice_h(&self, n: &Notification) -> f32 {
        banners::banner_height(&self.theme, banners::buttons(n).next().is_some())
    }

    /// The rect and radius the Island flies to.
    fn target(&self) -> (Rect, f32) {
        let rect = match self.shape() {
            Shape::Rest => self.rest.rect,
            Shape::Level => self.rest.over(LEVEL_W, LEVEL_H),
            Shape::Notice => self.rest.over(
                NOTICE_W,
                self.toasts.first().map_or(NOTICE_H, |n| self.notice_h(n)),
            ),
        };
        (rect, self.theme.radius_lg)
    }

    fn island(&self, now: Instant) -> Rect {
        Rect {
            x: self.geo[0].value(now),
            y: self.geo[1].value(now),
            w: self.geo[2].value(now),
            h: self.geo[3].value(now),
        }
    }

    fn moving(&self, now: Instant) -> bool {
        self.geo.iter().any(|a| a.is_animating(now))
    }

    fn jump_geometry(&mut self) {
        let (r, radius) = self.target();
        for (a, v) in self.geo.iter_mut().zip([r.x, r.y, r.w, r.h, radius]) {
            a.set(v);
        }
    }

    /// Flies the Island to its target: the spring out, ONE_UI back to rest.
    fn retarget(&mut self, now: Instant) {
        let (r, radius) = self.target();
        let (dur, curve) = if self.shape() == Shape::Rest {
            (
                Motion::Exit.duration(&self.theme.motion),
                Easing::Bezier(ONE_UI),
            )
        } else {
            (
                Motion::Slow.duration(&self.theme.motion),
                self.spring_curve(),
            )
        };
        let reduced = Reduced::spatial(self.reduced);
        for (a, v) in self.geo.iter_mut().zip([r.x, r.y, r.w, r.h, radius]) {
            a.animate_to(v, dur, curve, now, reduced);
        }
    }

    /// Brings geometry, faces and sheets to what the toasts and the level
    /// ask.
    fn sync(&mut self, now: Instant) {
        self.retarget(now);
        self.sync_faces(now);
        self.sync_sheets(now);
    }

    fn sync_faces(&mut self, now: Instant) {
        let wanted = self.wanted_face();
        let reduced = self.reduced;
        if !self.faces.iter().any(|(k, _)| *k == wanted) {
            let mut clock = FaceClock::settled_shown(now);
            clock.from = (0.0, 0.0, 0.0);
            clock.to = (0.0, 0.0, 0.0);
            self.faces.push((wanted, clock));
        }
        let delay = if wanted == FaceKind::Rest {
            REST_DELAY_MS
        } else {
            FACE_DELAY_MS
        };
        for (kind, clock) in &mut self.faces {
            if *kind == wanted {
                clock.enter(now, delay, reduced);
            } else {
                clock.leave(now, reduced);
            }
        }
        self.faces
            .retain(|(k, c)| *k == wanted || !(c.settled(now) && c.value(now).0 <= 0.0));
    }

    fn sync_sheets(&mut self, now: Instant) {
        let heights: Vec<f32> = if self.level.is_some() {
            Vec::new()
        } else {
            self.toasts.iter().map(|n| self.notice_h(n)).collect()
        };
        let top = self.rest.rect.y + CAPSULE_H;
        (self.listed, self.left_out) = list_fit(&heights, top, self.room - LIST_MARGIN);
        let under = heights.len().saturating_sub(1);
        let wanted: Vec<(u32, f32)> = self
            .toasts
            .iter()
            .zip(heights)
            .skip(1)
            .take(self.listed.max(under.min(MAX_EDGES)))
            .map(|(n, h)| (n.id, h))
            .collect();
        let out = self.sheet_out();
        self.sheets.retain(|s| s.gone.is_none_or(|g| now < g + out));
        for s in &mut self.sheets {
            if s.gone.is_none() && !wanted.iter().any(|(id, _)| *id == s.id) {
                s.gone = Some(now);
            }
        }
        let dur = self.spring();
        let curve = self.spring_curve();
        let reduced = Reduced::spatial(self.reduced);
        for (i, (id, h)) in wanted.iter().enumerate() {
            let slot = i + 1;
            match self
                .sheets
                .iter_mut()
                .find(|s| s.id == *id && s.gone.is_none())
            {
                Some(s) => {
                    s.slot = slot;
                    s.h = *h;
                    s.pos.animate_to(slot as f32, dur, curve, now, reduced);
                }
                None => self.sheets.push(SheetSlot {
                    id: *id,
                    pos: Animated::new(slot as f32),
                    slot,
                    h: *h,
                    born: now,
                    gone: None,
                }),
            }
        }
        self.sheets.sort_by_key(|s| s.slot);
    }

    fn sheet_looks(&self, island: Rect, now: Instant) -> Vec<SheetLook> {
        // No fan under a level display: the sheets are gone.
        let fan = if self.level.is_some() {
            0.0
        } else {
            self.fan.value(now)
        };
        let spread = fan.clamp(0.0, 1.0);
        let (t_in, t_out) = (self.sheet_in(), self.sheet_out());
        let bottom = island.y + island.h;
        let cx = self.rest.centre;
        // As wide as the Island is with a notice, which its line may widen.
        let front_w = self.rest.over(NOTICE_W, 0.0).w;
        let mut sheets = Vec::new();
        for s in &self.sheets {
            if s.gone.is_some_and(|g| now >= g + t_out) {
                continue;
            }
            let enter = ONE_UI.eval(fraction(now.saturating_duration_since(s.born), t_in));
            let leave = s.gone.map_or(1.0, |g| {
                1.0 - fraction(now.saturating_duration_since(g), t_out)
            });
            let fade = enter * leave;
            let pos = s.pos.value(now);
            let depth = pos.min(MAX_EDGES as f32);
            // At rest: a card the front's size, one step lower and narrower
            // per step behind, of which only the edge shows.
            let w = front_w - EDGE_NARROW * depth;
            let collapsed = Rect {
                x: cx - w / 2.0,
                y: island.y + EDGE_STEP * depth,
                w,
                h: island.h,
            };
            let above: f32 = self
                .sheets
                .iter()
                .filter(|o| o.gone.is_none() && o.slot < s.slot)
                .map(|o| o.h + FAN_GAP)
                .sum();
            let fanned = Rect {
                x: cx - NOTICE_W / 2.0,
                y: bottom + FAN_GAP + above,
                w: NOTICE_W,
                h: s.h,
            };
            let rise = if self.reduced {
                0.0
            } else {
                SHEET_RISE * (1.0 - enter)
            };
            let mut rect = Rect {
                x: lerp(collapsed.x, fanned.x, fan),
                y: lerp(collapsed.y, fanned.y, fan),
                w: lerp(collapsed.w, fanned.w, fan),
                h: lerp(collapsed.h, fanned.h, fan),
            };
            rect.y -= rise;
            let at_rest = if s.slot <= MAX_EDGES {
                1.0 - EDGE_FADE * depth
            } else {
                0.0
            };
            let listed = if s.slot <= self.listed { 1.0 } else { 0.0 };
            sheets.push(SheetLook {
                id: s.id,
                rect,
                radius: lerp(self.theme.radius_md, self.theme.radius_lg, spread),
                glass: SHEET_GLASS * lerp(at_rest, listed, spread) * fade,
                content: spread * listed * fade,
                blur: EDGE_BLUR * depth * (1.0 - spread),
                leaving: s.gone.is_some(),
            });
        }
        sheets
    }
    fn more_look(&self, island: Rect, now: Instant) -> Option<MoreLook> {
        let spread = self.fan.value(now).clamp(0.0, 1.0);
        if self.left_out == 0 || self.level.is_some() || spread <= 0.0 {
            return None;
        }
        let list: f32 = self
            .sheets
            .iter()
            .filter(|s| s.gone.is_none() && s.slot <= self.listed)
            .map(|s| s.h + FAN_GAP)
            .sum();
        Some(MoreLook {
            rect: Rect {
                x: self.rest.centre - MORE_W / 2.0,
                y: island.y + island.h + FAN_GAP + list,
                w: MORE_W,
                h: MORE_H,
            },
            count: self.left_out,
            opacity: spread,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use celestina_paint::{Rect, Theme};
    use celestina_shell::{
        notifications::{Incoming, Notification, Notifications, Urgency},
        osd::Kind,
    };

    use super::*;
    use crate::{
        notifications::banners::{banner_key, dismiss_key, BannerAction},
        providers::notifications::NotificationsCommand,
    };

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    fn rest() -> Rect {
        r(870.0, 8.0, 180.0, 40.0)
    }

    /// The Island at rest at `rect`, the clock in its middle.
    fn at(rect: Rect) -> Rest {
        Rest {
            rect,
            centre: rect.x + rect.w / 2.0,
        }
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.01
    }

    fn near_rect(a: Rect, b: Rect) -> bool {
        near(a.x, b.x) && near(a.y, b.y) && near(a.w, b.w) && near(a.h, b.h)
    }

    /// `n` toasts, newest first; the first has buttons when `buttons`.
    fn toasts(n: usize, buttons: bool) -> Vec<Notification> {
        let mut machine = Notifications::new();
        for i in 0..n {
            let actions: Vec<String> = if buttons && i + 1 == n {
                vec!["reply".to_owned(), "Reply".to_owned()]
            } else {
                Vec::new()
            };
            machine.post(
                &Incoming {
                    app_name: "app".to_owned(),
                    replaces_id: 0,
                    app_icon: String::new(),
                    summary: format!("s{i}"),
                    body: "body".to_owned(),
                    actions,
                    urgency: Urgency::Normal,
                    image: None,
                    expire_timeout: -1,
                    ..Incoming::default()
                },
                i as u64,
            );
        }
        let mut live = machine.live().to_vec();
        live.reverse();
        live
    }

    fn model() -> IslandNotice {
        let mut m = IslandNotice::new(&Theme::dark(), false);
        m.set_rest(at(rest()), Instant::now());
        m
    }

    fn face(look: &NoticeLook, kind: FaceKind) -> Option<Face> {
        look.faces.iter().find(|f| f.kind == kind).copied()
    }

    #[test]
    fn a_toast_grows_the_island_to_the_notice() {
        let t0 = Instant::now();
        let mut m = model();
        assert!(m.at_rest(t0));
        let list = toasts(1, false);
        assert!(m.set_toasts(&list, t0));
        assert!(!m.at_rest(t0));
        assert!(near_rect(m.look(t0).island.0, rest()));
        let end = m.look(ms(t0, 350));
        assert!(near_rect(end.island.0, r(750.0, 8.0, 420.0, 128.0)));
        assert_eq!(end.island.1, 20.0);
        // The spring overshoots on the way.
        assert!(m.look(ms(t0, 200)).island.0.w > 420.0);
        let id = list[0].id;
        let at160 = m.look(ms(t0, 160));
        assert_eq!(face(&at160, FaceKind::Rest).map_or(0.0, |f| f.opacity), 0.0);
        let notice = |t| face(&m.look(ms(t0, t)), FaceKind::Notice(id)).unwrap();
        assert_eq!(notice(100).opacity, 0.0);
        assert_eq!(notice(120).opacity, 0.0);
        assert!(notice(200).opacity > 0.0 && notice(200).opacity < 1.0);
        assert_eq!(notice(320).opacity, 1.0);
        assert_eq!((notice(320).blur, notice(320).dy), (0.0, 0.0));
        assert_eq!(notice(0).dy, -10.0);
        assert_eq!(notice(0).blur, 4.0);
        let clock = face(&m.look(ms(t0, 0)), FaceKind::Rest).unwrap();
        assert_eq!((clock.opacity, clock.blur, clock.dy), (1.0, 0.0, 0.0));
        let gone = face(&m.look(ms(t0, 100)), FaceKind::Rest).unwrap();
        assert!(gone.dy > 0.0 && gone.blur > 0.0 && gone.opacity < 1.0);
        assert!(!m.is_animating(ms(t0, 351)));
        assert!(!m.at_rest(ms(t0, 400)));
    }

    #[test]
    fn notice_keeps_the_clock_row() {
        // One side of the line reaches further: the clock stays at 960.
        let sided = Rest {
            rect: r(870.0, 8.0, 420.0, 40.0),
            centre: 960.0,
        };
        let level = Level {
            kind: Kind::Volume,
            percent: 40,
            muted: false,
        };
        for resting in [at(rest()), sided] {
            for shown in [Some(level), None] {
                let t0 = Instant::now();
                let mut m = IslandNotice::new(&Theme::dark(), false);
                m.set_rest(resting, t0);
                m.set_toasts(&toasts(3, false), t0);
                m.set_level(shown, t0);
                let line = resting.rect;
                for t in (0..=1_000).step_by(20) {
                    let look = m.look(ms(t0, t));
                    let island = look.island.0;
                    let holds = island.x <= line.x + 0.01
                        && island.x + island.w >= line.x + line.w - 0.01
                        && near(island.y, line.y)
                        && island.h >= CAPSULE_H - 0.01;
                    assert!(holds, "{t}: {island:?}");
                }
                let end = m.look(ms(t0, 1_000));
                let island = end.island.0;
                assert!(near(island.x + island.w / 2.0, 960.0));
                let below = if shown.is_some() { LEVEL_H } else { NOTICE_H };
                assert!(near(island.h, CAPSULE_H + below));
                if shown.is_none() {
                    // The stack is as wide as the Island, one step in.
                    assert!(near(end.sheets[0].rect.w, island.w - EDGE_NARROW));
                }
            }
        }
    }

    #[test]
    fn buttons_add_32_to_the_notice() {
        let t0 = Instant::now();
        let mut m = model();
        m.set_toasts(&toasts(1, true), t0);
        assert!(near_rect(
            m.look(ms(t0, 400)).island.0,
            r(750.0, 8.0, 420.0, 160.0)
        ));
    }

    #[test]
    fn the_last_toast_leaving_shrinks_to_rest_in_300_ms_without_overshoot() {
        let t0 = Instant::now();
        let mut m = model();
        m.set_toasts(&toasts(1, false), t0);
        let t1 = ms(t0, 1000);
        assert!(m.set_toasts(&[], t1));
        for t in (0..=300).step_by(10) {
            let island = m.look(ms(t1, t)).island.0;
            assert!(island.h >= 40.0 - 0.01 && island.w >= 180.0 - 0.01, "{t}");
        }
        assert!(near_rect(m.look(ms(t1, 300)).island.0, rest()));
        // The clock comes back 140 ms after the start.
        assert_eq!(
            face(&m.look(ms(t1, 140)), FaceKind::Rest).unwrap().opacity,
            0.0
        );
        assert_eq!(
            face(&m.look(ms(t1, 340)), FaceKind::Rest).unwrap().opacity,
            1.0
        );
        assert!(!m.at_rest(ms(t1, 200)));
        assert!(m.at_rest(ms(t1, 340)));
    }

    #[test]
    fn the_next_toast_takes_the_island_without_going_to_rest() {
        let t0 = Instant::now();
        let mut m = model();
        let two = toasts(2, false);
        m.set_toasts(&two, t0);
        let t1 = ms(t0, 1000);
        m.set_toasts(&two[1..], t1);
        for t in (0..=700).step_by(10) {
            let island = m.look(ms(t1, t)).island.0;
            assert!(island.h > 80.0 && island.w > 400.0, "{t}");
        }
        // The old notice leaves, the next one comes in.
        let look = m.look(ms(t1, 320));
        assert_eq!(face(&look, FaceKind::Notice(two[0].id)), None);
        assert_eq!(
            face(&look, FaceKind::Notice(two[1].id)).unwrap().opacity,
            1.0
        );
    }

    #[test]
    fn a_burst_shows_three_edges_under_the_island() {
        let t0 = Instant::now();
        let mut m = model();
        let list = toasts(5, false);
        m.set_room(1080.0, t0);
        assert!(m.set_toasts(&list, t0));
        let look = m.look(ms(t0, 1000));
        let ids: Vec<u32> = look.sheets.iter().map(|s| s.id).collect();
        assert!(ids.starts_with(&[list[1].id, list[2].id, list[3].id]));
        assert!(near_rect(look.sheets[0].rect, r(759.0, 20.0, 402.0, 128.0)));
        assert!(look
            .sheets
            .iter()
            .all(|s| s.content == 0.0 && s.radius == 12.0));
        // Three edges at most: the fourth sheet has no glass at rest.
        assert_eq!(look.sheets[3].glass, 0.0);
        let mid = m.look(ms(t0, 100)).sheets;
        assert!(mid[0].glass > 0.0 && mid[0].glass < look.sheets[0].glass);
    }

    #[test]
    fn hover_fans_the_sheets_and_folding_waits_250_ms() {
        let t0 = Instant::now();
        let mut m = model();
        let list = toasts(3, false);
        m.set_toasts(&list, t0);
        let t1 = ms(t0, 1000);
        m.set_hovered(true, t1);
        assert!(m.holds_timeouts());
        let fanned = m.look(ms(t1, 400)).sheets;
        assert!(near_rect(fanned[0].rect, r(750.0, 144.0, 420.0, 88.0)));
        assert!(near_rect(fanned[1].rect, r(750.0, 240.0, 420.0, 88.0)));
        assert!(fanned.iter().all(|s| s.radius == 20.0 && s.content == 1.0));
        // Leave: nothing moves for 250 ms.
        let t2 = ms(t1, 1000);
        m.set_hovered(false, t2);
        assert!(!m.holds_timeouts());
        assert!(m.is_animating(t2));
        let held = m.look(ms(t2, 249)).sheets;
        assert!(near_rect(held[0].rect, fanned[0].rect));
        let folding = m.look(ms(t2, 400)).sheets;
        assert!(folding[0].rect.w < 420.0);
        let folded = m.look(ms(t2, 250 + 350)).sheets;
        assert!(near_rect(folded[0].rect, r(759.0, 20.0, 402.0, 128.0)));
        assert!(folded[0].content == 0.0);
        // Coming back during the grace keeps it fanned.
        let t3 = ms(t2, 2000);
        m.set_hovered(true, t3);
        m.set_hovered(false, ms(t3, 500));
        m.set_hovered(true, ms(t3, 600));
        assert!(near_rect(
            m.look(ms(t3, 5000)).sheets[0].rect,
            fanned[0].rect
        ));
    }

    #[test]
    fn a_level_widens_the_island_in_place_and_holds_timeouts() {
        let t0 = Instant::now();
        let mut m = model();
        let level = Level {
            kind: Kind::Volume,
            percent: 40,
            muted: false,
        };
        m.set_level(Some(level), t0);
        assert!(m.holds_timeouts());
        let look = m.look(ms(t0, 400));
        assert!(near_rect(look.island.0, r(823.0, 8.0, 274.0, 80.0)));
        assert_eq!(look.island.1, 20.0);
        assert_eq!(face(&look, FaceKind::Level).unwrap().opacity, 1.0);
        assert_eq!(face(&look, FaceKind::Rest), None);
        assert_eq!(m.level(), Some(level));
        let t1 = ms(t0, 3000);
        m.set_level(None, t1);
        assert!(!m.holds_timeouts());
        assert!(near_rect(m.look(ms(t1, 300)).island.0, rest()));
        assert!(m.at_rest(ms(t1, 340)));
    }

    #[test]
    fn the_notice_comes_back_after_the_level() {
        let t0 = Instant::now();
        let mut m = model();
        let list = toasts(1, false);
        m.set_toasts(&list, t0);
        let t1 = ms(t0, 1000);
        let level = Level {
            kind: Kind::Brightness,
            percent: 70,
            muted: false,
        };
        m.set_level(Some(level), t1);
        let looked = m.look(ms(t1, 400));
        assert!(near_rect(looked.island.0, r(823.0, 8.0, 274.0, 80.0)));
        assert_eq!(face(&looked, FaceKind::Notice(list[0].id)), None);
        let t2 = ms(t1, 3000);
        m.set_level(None, t2);
        assert!(!m.holds_timeouts());
        let back = m.look(ms(t2, 400));
        assert!(near_rect(back.island.0, r(750.0, 8.0, 420.0, 128.0)));
        assert_eq!(
            face(&back, FaceKind::Notice(list[0].id)).unwrap().opacity,
            1.0
        );
        assert_eq!(face(&back, FaceKind::Level), None);
        assert_eq!(face(&back, FaceKind::Rest), None);
    }

    #[test]
    fn right_click_and_wheel_up_close_middle_dismisses_all() {
        let t0 = Instant::now();
        let mut m = model();
        let list = toasts(2, false);
        m.set_toasts(&list, t0);
        let sheet = list[1].id;
        let close = |id| vec![BannerAction::Send(NotificationsCommand::Close(id))];
        assert_eq!(m.gesture(list[0].id, Gesture::Right), close(list[0].id));
        assert_eq!(m.gesture(sheet, Gesture::WheelUp), close(sheet));
        assert_eq!(
            m.gesture(sheet, Gesture::Middle),
            vec![BannerAction::Send(NotificationsCommand::DismissAll)]
        );
        assert_eq!(
            m.gesture(list[0].id, Gesture::Left(dismiss_key(list[0].id))),
            close(list[0].id)
        );
        assert_eq!(
            m.gesture(list[0].id, Gesture::Left(banner_key(list[0].id))),
            vec![
                BannerAction::OpenPage,
                BannerAction::Send(NotificationsCommand::Close(list[0].id))
            ]
        );
        assert!(m.gesture(999, Gesture::Right).is_empty());
    }

    #[test]
    fn reduced_motion_jumps_geometry_and_fades_150_ms() {
        let t0 = Instant::now();
        let mut m = IslandNotice::new(&Theme::dark(), true);
        m.set_rest(at(rest()), t0);
        let list = toasts(2, false);
        m.set_toasts(&list, t0);
        assert!(near_rect(m.look(t0).island.0, r(750.0, 8.0, 420.0, 128.0)));
        let id = list[0].id;
        // The old face fades out, then the new one in.
        let out = m.look(ms(t0, 40));
        for f in &out.faces {
            assert_eq!((f.blur, f.dy), (0.0, 0.0));
        }
        assert!(face(&out, FaceKind::Rest).unwrap().opacity < 1.0);
        assert_eq!(face(&out, FaceKind::Notice(id)).unwrap().opacity, 0.0);
        let into = m.look(ms(t0, 110));
        assert!(face(&into, FaceKind::Notice(id)).unwrap().opacity > 0.0);
        let end = m.look(ms(t0, 150));
        assert_eq!(face(&end, FaceKind::Rest), None);
        assert_eq!(face(&end, FaceKind::Notice(id)).unwrap().opacity, 1.0);
        assert!(!m.is_animating(ms(t0, 150)));
        // Sheets fade, no offset.
        let s = m.look(ms(t0, 75)).sheets;
        assert!(near(s[0].rect.y, 20.0) && s[0].glass > 0.0 && s[0].glass < 0.92);
        m.set_toasts(&[], ms(t0, 1000));
        assert!(near_rect(m.look(ms(t0, 1000)).island.0, rest()));
    }

    #[test]
    fn at_rest_only_after_every_motion_settled() {
        let t0 = Instant::now();
        let mut m = model();
        assert!(m.at_rest(t0) && !m.is_animating(t0));
        let list = toasts(3, false);
        m.set_toasts(&list, t0);
        assert!(!m.at_rest(ms(t0, 5000)));
        let t1 = ms(t0, 5000);
        m.set_toasts(&[], t1);
        // Sheets fade over 150 ms, the island shrinks 300, the clock is back at 140 + 200.
        assert!(!m.at_rest(ms(t1, 339)));
        assert!(m.is_animating(ms(t1, 339)));
        assert!(m.at_rest(ms(t1, 340)));
        assert!(m.look(ms(t1, 340)).sheets.is_empty());
        assert_eq!(m.look(ms(t1, 340)).faces.len(), 1);
        // A toast arriving mid-shrink turns it into the grow.
        m.set_toasts(&toasts(1, false), ms(t1, 1000));
        m.set_toasts(&[], ms(t1, 1050));
        m.set_toasts(&toasts(1, false), ms(t1, 1150));
        let h = m.look(ms(t1, 1150)).island.0.h;
        assert!(h > 40.0);
        assert!(near_rect(
            m.look(ms(t1, 1600)).island.0,
            r(750.0, 8.0, 420.0, 128.0)
        ));
    }

    #[test]
    fn the_rest_rect_can_move_while_at_rest() {
        let t0 = Instant::now();
        let mut m = model();
        m.set_rest(at(r(100.0, 8.0, 200.0, 40.0)), t0);
        assert!(near_rect(m.look(t0).island.0, r(100.0, 8.0, 200.0, 40.0)));
        m.set_toasts(&toasts(1, false), t0);
        assert!(near_rect(
            m.look(ms(t0, 400)).island.0,
            r(-10.0, 8.0, 420.0, 128.0)
        ));
    }

    #[test]
    fn a_rest_rect_that_changes_late_flies_from_where_the_island_is() {
        let t0 = Instant::now();
        let mut m = model();
        m.set_toasts(&toasts(1, false), t0);
        let settled = r(750.0, 8.0, 420.0, 128.0);
        assert!(near_rect(m.look(ms(t0, 1000)).island.0, settled));
        // The capsule's width changes a second after the last call: the
        // Island starts to move now, it does not snap.
        let late = ms(t0, 1000);
        m.set_rest(at(r(900.0, 8.0, 220.0, 40.0)), late);
        assert!(near_rect(m.look(late).island.0, settled));
        assert!(m.is_animating(ms(late, 50)));
        assert!(near_rect(
            m.look(ms(late, 1000)).island.0,
            r(800.0, 8.0, 420.0, 128.0)
        ));
        // A motion that finished long ago is not reported as running.
        let mut m = model();
        m.set_toasts(&toasts(1, false), t0);
        m.set_toasts(&[], ms(t0, 3000));
        m.set_rest(at(r(850.0, 8.0, 220.0, 40.0)), ms(t0, 9000));
        assert!(!m.is_animating(ms(t0, 9000)));
        assert!(near_rect(
            m.look(ms(t0, 9000)).island.0,
            r(850.0, 8.0, 220.0, 40.0)
        ));
    }

    #[test]
    fn sheets_leave_while_a_level_shows_and_return_after() {
        let t0 = Instant::now();
        let mut m = model();
        let list = toasts(3, false);
        m.set_toasts(&list, t0);
        let t1 = ms(t0, 1000);
        m.set_hovered(true, t1);
        let level = Level {
            kind: Kind::Volume,
            percent: 40,
            muted: false,
        };
        m.set_level(Some(level), t1);
        assert!(m.look(ms(t1, 75)).sheets.iter().all(|s| s.glass < 0.92));
        assert!(m.look(ms(t1, 150)).sheets.is_empty());
        assert!(m.look(ms(t1, 2000)).sheets.is_empty());
        m.set_hovered(false, ms(t1, 2000));
        let t2 = ms(t1, 3000);
        m.set_level(None, t2);
        let back = m.look(t2).sheets;
        assert_eq!(back.len(), 2);
        assert!(back.iter().all(|s| s.glass == 0.0 && s.content == 0.0));
        let done = m.look(ms(t2, 1000)).sheets;
        assert!(near_rect(done[0].rect, r(759.0, 20.0, 402.0, 128.0)));
        assert!(near(done[0].glass, 0.92 * 0.89));
    }

    #[test]
    fn the_list_fits_more_notices_the_taller_the_output() {
        let heights = [88.0_f32; 40];
        // From the panel's Island at y 8: 88 px cards, 8 px apart.
        let fit = |output: f32| list_fit(&heights, 8.0, output - LIST_MARGIN);
        assert_eq!(fit(1080.0), (9, 30));
        assert_eq!(fit(1440.0), (13, 26));
        // All of them fit: no pill and no room kept for it.
        assert_eq!(
            list_fit(&heights[..3], 8.0, 8.0 + 3.0 * 88.0 + 16.0),
            (2, 0)
        );
        assert_eq!(list_fit(&[], 8.0, 500.0), (0, 0));
    }

    #[test]
    fn the_pill_counts_what_the_hovered_list_leaves_out() {
        let t0 = Instant::now();
        let mut m = model();
        let list = toasts(20, false);
        m.set_room(1080.0, t0);
        m.set_toasts(&list, t0);
        let t1 = ms(t0, 1000);
        assert_eq!(m.look(t1).more, None, "no pill at rest");
        m.set_hovered(true, t1);
        let look = m.look(ms(t1, 1000));
        let shown = look.sheets.iter().filter(|s| s.content > 0.0).count();
        let more = look.more.expect("pill");
        assert_eq!((shown, more.count), (9, 10));
        let last = look.sheets[shown - 1].rect;
        assert!(near(more.rect.y, last.y + last.h + FAN_GAP));
        assert!(more.rect.y + more.rect.h <= 1080.0 - LIST_MARGIN);
    }

    #[test]
    fn at_rest_only_the_edges_of_three_sheets_show_under_the_front() {
        let t0 = Instant::now();
        let mut m = model();
        m.set_toasts(&toasts(8, false), t0);
        let look = m.look(ms(t0, 1000));
        let (front, _) = look.island;
        let shown: Vec<&SheetLook> = look.sheets.iter().filter(|s| s.glass > 0.0).collect();
        assert_eq!(shown.len(), 3);
        for (depth, sheet) in (1u8..).zip(shown) {
            let depth = f32::from(depth);
            let below = (sheet.rect.y + sheet.rect.h) - (front.y + front.h);
            assert!(near(below, 12.0 * depth), "{below}");
            assert!(near(sheet.rect.w, front.w - 18.0 * depth));
            assert!(near(sheet.blur, 0.9 * depth));
            assert!(near(sheet.glass, 0.92 * (1.0 - 0.11 * depth)));
            assert_eq!(sheet.content, 0.0);
        }
    }

    #[test]
    fn two_faces_are_never_visible_at_once() {
        for reduced in [false, true] {
            let t0 = Instant::now();
            let mut m = IslandNotice::new(&Theme::dark(), reduced);
            m.set_rest(at(rest()), t0);
            let list = toasts(3, false);
            let check = |m: &IslandNotice, from: u64| {
                for t in (from..from + 700).step_by(5) {
                    let look = m.look(ms(t0, t));
                    let visible = look.faces.iter().filter(|f| f.opacity > 0.0).count();
                    assert!(visible <= 1, "{t} reduced {reduced}: {:?}", look.faces);
                }
            };
            // In, advance to the next, dismiss the rest.
            m.set_toasts(&list, t0);
            check(&m, 0);
            m.set_toasts(&list[1..], ms(t0, 1000));
            check(&m, 1000);
            m.set_toasts(&[], ms(t0, 2000));
            check(&m, 2000);
        }
    }
}
