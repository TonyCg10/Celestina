//! What a control's view moves with: values that glide to their target
//! between frames ([`Glide`], read through `ViewCx::glide`), the pointer and
//! keyboard state of a control (`ViewCx::lit`) and the poses a gallery shows
//! a control in ([`Pose`]).
//!
//! The view is rebuilt on every frame that moves, so a control asks for a
//! value by its key and a slot, names the target its state gives it, and
//! draws with what it is given. The host owns the table ([`Motions`]), asks
//! for the next frame while a value is in flight and forgets the values a
//! view no longer asks for. Under reduced motion every value is its target.
#![forbid(unsafe_code)]

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    time::{Duration, Instant},
};

use celestina_ui::{Easing, Highlight, Key, Tree, LINEAR, ONE_UI};

/// The time a window waits after a frame to draw a paced glide's next one. A
/// frame asked for lands on the monitor's next refresh, so this sits under
/// two refreshes at 60 Hz: about 30 frames a second on any monitor.
pub const PACED_FRAME: Duration = Duration::from_millis(25);

/// How a value travels to a new target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glide {
    /// How long the travel takes once it starts.
    pub duration: Duration,
    /// How long the value keeps still before it starts.
    pub delay: Duration,
    pub easing: Easing,
    /// The travel asks for a frame every [`PACED_FRAME`], not every refresh.
    pub paced: bool,
}

impl Glide {
    /// A travel at constant speed, as colours and opacities change.
    pub fn linear(duration: Duration) -> Glide {
        Glide {
            duration,
            delay: Duration::ZERO,
            easing: LINEAR.into(),
            paced: false,
        }
    }

    /// A travel on the style's standard curve, as shapes move.
    pub fn standard(duration: Duration) -> Glide {
        Glide {
            duration,
            delay: Duration::ZERO,
            easing: ONE_UI.into(),
            paced: false,
        }
    }

    /// The same travel, started `delay` later.
    pub fn after(mut self, delay: Duration) -> Glide {
        self.delay = delay;
        self
    }

    /// The same travel at [`PACED_FRAME`]: for a slow one that never ends,
    /// whose step between two refreshes is under a pixel.
    pub fn paced(mut self) -> Glide {
        self.paced = true;
        self
    }
}

/// A state a gallery shows a control in without the pointer: see
/// `ViewCx::pose`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pose {
    /// As under the pointer.
    Hovered,
    /// As held down under the pointer.
    Pressed,
}

/// The pointer and keyboard state of one control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Lit {
    /// The pointer is over it (or it is held down).
    pub hovered: bool,
    /// It is held down.
    pub pressed: bool,
    /// It has the keyboard focus.
    pub focused: bool,
}

/// The keys of the nodes the tree's highlight names.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LitKeys {
    hovered: Option<Key>,
    pressed: Option<Key>,
    focused: Option<Key>,
}

impl LitKeys {
    /// The keys of `highlight`'s nodes in `tree`.
    pub fn of(tree: &Tree, highlight: Highlight) -> LitKeys {
        LitKeys {
            hovered: highlight.hovered.map(|id| tree.key_of(id)),
            pressed: highlight.pressed.map(|id| tree.key_of(id)),
            focused: highlight.focused.map(|id| tree.key_of(id)),
        }
    }

    /// These keys with the focus on `focused`, whatever the tree's is.
    pub fn focused_on(self, focused: Option<Key>) -> LitKeys {
        LitKeys { focused, ..self }
    }

    /// The state of the control keyed `key`, with `pose` laid over it.
    pub fn lit(&self, key: Key, pose: Option<Pose>) -> Lit {
        let pressed = self.pressed == Some(key) || pose == Some(Pose::Pressed);
        Lit {
            hovered: self.hovered == Some(key) || pressed || pose == Some(Pose::Hovered),
            pressed,
            focused: self.focused == Some(key),
        }
    }
}

/// The nodes before and after one in its group.
type Beside = (Option<Key>, Option<Key>);

/// A node the pointer and the keys slide a level along: see
/// `ViewCx::slides`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slide {
    pub level: u8,
    pub max: u8,
}

impl Slide {
    /// The level a pointer at `x` asks for along a node from `left`, `width`
    /// wide: the whole width is the whole range, rounded to the nearest
    /// level and kept within it.
    pub fn level_at(self, x: f32, left: f32, width: f32) -> u8 {
        if width <= 0.0 || !x.is_finite() {
            return self.level.min(self.max);
        }
        let share = ((x - left) / width).clamp(0.0, 1.0);
        (share * f32::from(self.max)).round() as u8
    }
}

/// One gliding value.
#[derive(Clone, Copy, Debug)]
struct Track {
    from: f32,
    to: f32,
    /// When the travel starts: the retarget plus the delay.
    start: Instant,
    duration: Duration,
    easing: Easing,
    paced: bool,
    /// The view of this frame asked for it.
    seen: bool,
}

impl Track {
    fn value(&self, now: Instant) -> f32 {
        let Some(elapsed) = now.checked_duration_since(self.start) else {
            return self.from;
        };
        if elapsed >= self.duration {
            return self.to;
        }
        let t = elapsed.as_secs_f32() / self.duration.as_secs_f32();
        self.from + (self.to - self.from) * self.easing.eval(t)
    }

    fn in_flight(&self, now: Instant) -> bool {
        self.from != self.to && now < self.start + self.duration
    }
}

/// The gliding values and poses of one window, between its frames.
#[derive(Debug, Default)]
pub struct Motions {
    tracks: RefCell<HashMap<(Key, u8), Track>>,
    poses: RefCell<HashMap<Key, Pose>>,
    /// The nodes the arrow keys move the focus to from a node, as the view
    /// last built named them: the one before and the one after.
    neighbours: RefCell<HashMap<Key, Beside>>,
    /// The nodes the last view made sliders of.
    slides: RefCell<HashMap<Key, Slide>>,
    /// When the window's clock started: the first frame that read a phase.
    epoch: Cell<Option<Instant>>,
    /// The view of this frame read a phase, so the next frame is due.
    turning: Cell<bool>,
}

impl Motions {
    /// Before a view is built: nothing is asked for yet.
    pub fn begin(&self) {
        for track in self.tracks.borrow_mut().values_mut() {
            track.seen = false;
        }
        self.poses.borrow_mut().clear();
        self.neighbours.borrow_mut().clear();
        self.slides.borrow_mut().clear();
        self.turning.set(false);
    }

    /// After the view is built: the values it did not ask for are forgotten,
    /// so a control shown again starts at rest.
    pub fn end(&self) {
        self.tracks.borrow_mut().retain(|_, track| track.seen);
    }

    /// Whether a value is in flight or waiting to start at `now`, or the
    /// last view read a phase.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.turning.get() || self.tracks.borrow().values().any(|t| t.in_flight(now))
    }

    /// [`Motions::is_animating`] without the paced glides, which
    /// [`Motions::paced_wait`] times.
    pub fn wants_every_frame(&self, now: Instant) -> bool {
        self.turning.get()
            || self
                .tracks
                .borrow()
                .values()
                .any(|t| !t.paced && t.in_flight(now))
    }

    /// How long until a paced glide in flight wants its next frame; `None`
    /// with none in flight.
    pub fn paced_wait(&self, now: Instant) -> Option<Duration> {
        self.tracks
            .borrow()
            .values()
            .any(|t| t.paced && t.in_flight(now))
            .then_some(PACED_FRAME)
    }

    /// The value of `slot` of the control keyed `key` at `now`, on its way
    /// to `target`. The first time it is asked for it rests at `target`;
    /// a new target starts a travel from where it is. `reduced` makes it
    /// the target at once. A non-finite `target` keeps the last one.
    pub fn glide(
        &self,
        (key, slot): (Key, u8),
        target: f32,
        glide: Glide,
        now: Instant,
        reduced: bool,
    ) -> f32 {
        let mut tracks = self.tracks.borrow_mut();
        let track = tracks.entry((key, slot)).or_insert(Track {
            from: target,
            to: target,
            start: now,
            duration: Duration::ZERO,
            easing: glide.easing,
            paced: glide.paced,
            seen: true,
        });
        track.seen = true;
        if target.is_finite() && track.to != target {
            track.from = if reduced { target } else { track.value(now) };
            track.to = target;
            track.start = now + glide.delay;
            track.duration = glide.duration;
            track.easing = glide.easing;
            track.paced = glide.paced;
        }
        if !track.from.is_finite() {
            track.from = track.to;
        }
        track.value(now)
    }

    /// How far through a turn of `period` the window's clock is at `now`,
    /// 0..1, and the next frame is asked for. Under `reduced`, or with an
    /// empty period, it stands at 0 and asks for nothing.
    pub fn phase(&self, period: Duration, now: Instant, reduced: bool) -> f32 {
        if reduced || period.is_zero() {
            return 0.0;
        }
        self.turning.set(true);
        let epoch = self.epoch.get().unwrap_or(now);
        self.epoch.set(Some(epoch));
        let elapsed = now.saturating_duration_since(epoch).as_secs_f32();
        (elapsed / period.as_secs_f32()).fract()
    }

    /// Shows the control keyed `key` in `pose` in the view being built.
    pub fn pose(&self, key: Key, pose: Pose) {
        self.poses.borrow_mut().insert(key, pose);
    }

    /// Names the nodes beside the one keyed `key` in its group.
    pub fn set_neighbours(&self, key: Key, before: Option<Key>, after: Option<Key>) {
        self.neighbours.borrow_mut().insert(key, (before, after));
    }

    /// Whether the last view put the node keyed `key` in a group, and then
    /// the nodes before and after it.
    pub fn neighbours(&self, key: Key) -> Option<Beside> {
        self.neighbours.borrow().get(&key).copied()
    }

    /// Makes the node keyed `key` a slider at `slide`.
    pub fn set_slide(&self, key: Key, slide: Slide) {
        self.slides.borrow_mut().insert(key, slide);
    }

    /// The slider the last view made of the node keyed `key`, if it did.
    pub fn slide(&self, key: Key) -> Option<Slide> {
        self.slides.borrow().get(&key).copied()
    }

    /// The pose the view being built asked for the control keyed `key`.
    pub fn posed(&self, key: Key) -> Option<Pose> {
        self.poses.borrow().get(&key).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SLOT: (Key, u8) = (Key::STALE, 0);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn a_value_first_asked_for_rests_at_its_target() {
        let motions = Motions::default();
        let now = Instant::now();
        assert_eq!(
            motions.glide(SLOT, 1.0, Glide::linear(ms(100)), now, false),
            1.0
        );
        assert!(!motions.is_animating(now));
    }

    #[test]
    fn a_new_target_travels_from_where_the_value_is() {
        let motions = Motions::default();
        let t0 = Instant::now();
        let glide = Glide::linear(ms(100));
        motions.glide(SLOT, 0.0, glide, t0, false);
        assert_eq!(motions.glide(SLOT, 1.0, glide, t0, false), 0.0);
        assert!(motions.is_animating(t0));
        let half = motions.glide(SLOT, 1.0, glide, t0 + ms(50), false);
        assert!((half - 0.5).abs() < 1e-3, "{half}");
        // Turned back mid-flight: it leaves from the half, not from 1.
        let back = motions.glide(SLOT, 0.0, glide, t0 + ms(50), false);
        assert!((back - 0.5).abs() < 1e-3, "{back}");
        assert_eq!(motions.glide(SLOT, 0.0, glide, t0 + ms(150), false), 0.0);
        assert!(!motions.is_animating(t0 + ms(150)));
    }

    #[test]
    fn a_paced_travel_moves_without_asking_for_every_frame() {
        let motions = Motions::default();
        let t0 = Instant::now();
        let glide = Glide::linear(ms(100)).paced();
        motions.glide(SLOT, 0.0, glide, t0, false);
        assert_eq!(motions.paced_wait(t0), None, "at rest");
        motions.glide(SLOT, 1.0, glide, t0, false);
        let half = motions.glide(SLOT, 1.0, glide, t0 + ms(50), false);
        assert!((half - 0.5).abs() < 1e-3, "{half}");
        assert!(motions.is_animating(t0 + ms(50)));
        assert!(!motions.wants_every_frame(t0 + ms(50)));
        assert_eq!(motions.paced_wait(t0 + ms(50)), Some(PACED_FRAME));
        assert_eq!(motions.paced_wait(t0 + ms(100)), None, "landed");
        // Beside a glide that is not paced, every frame is asked for again.
        let other = (Key::STALE, 1);
        motions.glide(other, 0.0, Glide::linear(ms(100)), t0, false);
        motions.glide(other, 1.0, Glide::linear(ms(100)), t0, false);
        assert!(motions.wants_every_frame(t0 + ms(50)));
    }

    #[test]
    fn a_delayed_travel_keeps_still_and_still_counts_as_moving() {
        let motions = Motions::default();
        let t0 = Instant::now();
        let glide = Glide::standard(ms(100)).after(ms(80));
        motions.glide(SLOT, 0.0, glide, t0, false);
        motions.glide(SLOT, 1.0, glide, t0, false);
        assert_eq!(motions.glide(SLOT, 1.0, glide, t0 + ms(79), false), 0.0);
        assert!(motions.is_animating(t0 + ms(79)));
        assert_eq!(motions.glide(SLOT, 1.0, glide, t0 + ms(180), false), 1.0);
        assert!(!motions.is_animating(t0 + ms(180)));
    }

    #[test]
    fn reduced_motion_steps_to_the_target() {
        let motions = Motions::default();
        let now = Instant::now();
        let glide = Glide::standard(ms(300)).after(ms(80));
        motions.glide(SLOT, 0.0, glide, now, true);
        assert_eq!(motions.glide(SLOT, 1.0, glide, now, true), 1.0);
        assert!(!motions.is_animating(now));
        assert_eq!(motions.phase(ms(900), now, true), 0.0);
        assert!(!motions.is_animating(now));
    }

    #[test]
    fn a_value_the_view_stops_asking_for_is_forgotten() {
        let motions = Motions::default();
        let now = Instant::now();
        let glide = Glide::linear(ms(100));
        motions.glide(SLOT, 0.0, glide, now, false);
        motions.begin();
        motions.end();
        // Asked for again, it rests at its new target instead of travelling.
        motions.begin();
        assert_eq!(motions.glide(SLOT, 1.0, glide, now, false), 1.0);
        motions.end();
        assert!(!motions.is_animating(now));
    }

    #[test]
    fn a_non_finite_target_keeps_the_last_one() {
        let motions = Motions::default();
        let now = Instant::now();
        let glide = Glide::linear(ms(100));
        motions.glide(SLOT, 0.5, glide, now, false);
        assert_eq!(motions.glide(SLOT, f32::NAN, glide, now, false), 0.5);
        assert!(!motions.is_animating(now));
    }

    #[test]
    fn a_phase_runs_from_the_first_frame_that_read_it_and_asks_for_frames() {
        let motions = Motions::default();
        let t0 = Instant::now();
        motions.begin();
        assert_eq!(motions.phase(ms(1000), t0, false), 0.0);
        assert!(motions.is_animating(t0));
        let quarter = motions.phase(ms(1000), t0 + ms(1250), false);
        assert!((quarter - 0.25).abs() < 1e-3, "{quarter}");
        // A view that reads no phase stops the frames.
        motions.begin();
        motions.end();
        assert!(!motions.is_animating(t0));
    }

    #[test]
    fn a_slide_maps_its_whole_width_to_its_whole_range() {
        let slide = Slide { level: 7, max: 150 };
        assert_eq!(slide.level_at(100.0, 100.0, 300.0), 0);
        assert_eq!(slide.level_at(400.0, 100.0, 300.0), 150);
        assert_eq!(slide.level_at(300.0, 100.0, 300.0), 100);
        // Past either end it stays within the range.
        assert_eq!(slide.level_at(-50.0, 100.0, 300.0), 0);
        assert_eq!(slide.level_at(900.0, 100.0, 300.0), 150);
        // With nothing to measure against it keeps its level.
        assert_eq!(slide.level_at(200.0, 100.0, 0.0), 7);
        assert_eq!(slide.level_at(f32::NAN, 100.0, 300.0), 7);
    }

    #[test]
    fn a_pose_lasts_one_view_and_lies_over_the_real_state() {
        let motions = Motions::default();
        let key = Key::named("control");
        motions.pose(key, Pose::Pressed);
        let lit = LitKeys::default().lit(key, motions.posed(key));
        assert_eq!(
            lit,
            Lit {
                hovered: true,
                pressed: true,
                focused: false
            }
        );
        motions.begin();
        assert_eq!(
            LitKeys::default().lit(key, motions.posed(key)),
            Lit::default()
        );
        let hovered = LitKeys {
            hovered: Some(key),
            ..LitKeys::default()
        };
        assert!(hovered.lit(key, None).hovered);
        assert!(!hovered.lit(Key::named("other"), None).hovered);
    }
}
