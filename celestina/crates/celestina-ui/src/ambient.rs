//! The nodes that move on their own, [`ViewKind::Waves`] and
//! [`ViewKind::Marquee`] (the Now Bar design, "Waves" and "Title marquee"):
//! the clock of their motion, the frame the tree asks for on their behalf and
//! how they are drawn.
//!
//! Their motion is not an animation of the tree: [`Tree::is_animating`] does
//! not count it, so it never runs at the compositor's frame rate. After a
//! frame a product asks [`Tree::ambient_wait`] and arms one redraw deadline of
//! [`AMBIENT_FRAME`]. Only the ramp of a wave's level is such an animation.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_paint::{marquee, wave, Color, Painter, Rect, Role, TextSystem};

use crate::{
    anim::{Animated, Reduced},
    curve::LINEAR,
    ellipsis::fit_end,
    paint::text_origin,
    tree::{Slot, Tree},
    view::{ViewKind, WaveShape},
};

/// The time between two frames of the nodes that move on their own: at most
/// about 30 a second.
pub const AMBIENT_FRAME: Duration = Duration::from_millis(33);

/// The share of its height a wave keeps while it does not play.
const IDLE_LEVEL: f32 = 0.18;

/// The distance between two points of a wave's crest, px.
const WAVE_STEP: f32 = 2.0;

/// A band's waves run between these shares of its width.
const BAND_SPAN: (f32, f32) = (0.08, 0.92);
/// The line under a band, between these shares of the waves' span.
const BAND_LINE_SPAN: (f32, f32) = (0.04, 0.96);
const BAND_LINE: f32 = 1.0;
const BAND_LINE_PLAYING: f32 = 0.8;
const BAND_LINE_PAUSED: f32 = 0.45;

/// A progress wave's baseline above the bottom of its node, px.
const PROGRESS_BASE: f32 = 5.0;
const PROGRESS_AMPLITUDE: f32 = 17.0;
/// The thickness of the progress lines, whose ends are round.
const PROGRESS_LINE: f32 = 4.0;
/// From the position to the centre of the first end of the track, px.
const TRACK_GAP: f32 = 5.0;
/// The position's mark, and how far above the baseline it starts, px.
const MARK_SIZE: (f32, f32) = (3.0, 12.0);
const MARK_RISE: f32 = 7.0;
/// The least the position is from the node's left edge, px.
const LEAST_POSITION: f32 = 4.0;

/// How long a node has moved: the time it ran before it last stopped, and the
/// time since it last started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clock {
    run: Duration,
    since: Option<Instant>,
}

impl Clock {
    /// The time moved by `now`; a `now` before the last start adds nothing.
    #[must_use]
    pub fn run_at(&self, now: Instant) -> Duration {
        self.since.map_or(self.run, |since| {
            self.run
                .saturating_add(now.saturating_duration_since(since))
        })
    }

    /// Runs the clock from `now` on, or stops it at `now`; asking for what it
    /// already does changes nothing.
    pub fn set(&mut self, moving: bool, now: Instant) {
        match (moving, self.since) {
            (true, None) => self.since = Some(now),
            (false, Some(_)) => {
                self.run = self.run_at(now);
                self.since = None;
            }
            _ => {}
        }
    }

    /// Back to no time moved, stopped.
    pub fn reset(&mut self) {
        *self = Clock::default();
    }
}

/// What a slot keeps for a node that moves on its own; any other node keeps it
/// at rest.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ambient {
    /// Runs while the node plays, never under reduced motion.
    pub clock: Clock,
    /// How high the waves swell: 1 while they play, [`IDLE_LEVEL`] else.
    pub level: Animated,
}

impl Ambient {
    /// The state of a node of `kind` that appears at `now`.
    pub(crate) fn new(kind: &ViewKind, reduced: bool, now: Instant) -> Ambient {
        let mut clock = Clock::default();
        clock.set(playing(kind) && !reduced, now);
        Ambient {
            clock,
            level: Animated::new(level_of(kind)),
        }
    }

    /// Takes in that the node went from `old` to `new` at `now`: waves keep
    /// the time they moved and ramp their level over `ramp`; a marquee goes
    /// back to its start when it stops or its title changes. A node that
    /// became another kind starts as a new one.
    pub(crate) fn follow(
        &mut self,
        old: &ViewKind,
        new: &ViewKind,
        reduced: bool,
        ramp: Duration,
        now: Instant,
    ) {
        match (old, new) {
            (ViewKind::Waves { .. }, ViewKind::Waves { .. }) => {
                self.level
                    .animate_to(level_of(new), ramp, LINEAR, now, Reduced::spatial(reduced));
            }
            (ViewKind::Marquee { text: before, .. }, ViewKind::Marquee { text, .. }) => {
                if before != text || !playing(new) {
                    self.clock.reset();
                }
            }
            _ => *self = Ambient::new(new, reduced, now),
        }
        self.clock.set(playing(new) && !reduced, now);
    }

    /// Reduced motion switched to `reduced` at `now`: on, the clock stops (a
    /// marquee goes back to its start) and the level lands; off, what plays
    /// runs again.
    pub(crate) fn switch_reduced(&mut self, kind: &ViewKind, reduced: bool, now: Instant) {
        if reduced {
            if matches!(kind, ViewKind::Marquee { .. }) {
                self.clock.reset();
            }
            self.level.settle();
        }
        self.clock.set(playing(kind) && !reduced, now);
    }
}

fn playing(kind: &ViewKind) -> bool {
    matches!(
        kind,
        ViewKind::Waves { playing: true, .. } | ViewKind::Marquee { playing: true, .. }
    )
}

fn level_of(kind: &ViewKind) -> f32 {
    match kind {
        ViewKind::Waves { playing: false, .. } => IDLE_LEVEL,
        _ => 1.0,
    }
}

/// Whether the next frame would draw `slot` elsewhere: it plays and, a
/// marquee, its shaped title is wider than its box.
fn moves(slot: &Slot) -> bool {
    playing(&slot.kind)
        && match slot.kind {
            ViewKind::Marquee { .. } => slot
                .run
                .as_ref()
                .is_some_and(|run| run.size().0 > slot.rect.w),
            _ => true,
        }
}

impl Tree {
    /// How long until the nodes that move on their own want another frame:
    /// The time to the focused editor's next caret blink, or
    /// [`AMBIENT_FRAME`] while a node that is shown, not leaving and not fully
    /// transparent at `now` is a playing wave, or a playing marquee wider than
    /// its box; `None` otherwise, and always under reduced motion. A marquee
    /// counts once [`Tree::layout`] or a paint has shaped its title.
    #[must_use]
    pub fn ambient_wait(&self, now: Instant) -> Option<Duration> {
        if self.reduced_motion {
            return None;
        }
        let ambient = self
            .slots
            .iter()
            .enumerate()
            .any(|(id, slot)| {
                slot.as_ref().is_some_and(moves)
                    && self.is_shown(id)
                    && self.effective_opacity(id, now) > 0.0
            })
            .then_some(AMBIENT_FRAME);
        let caret = self
            .highlight
            .focused
            .filter(|&id| self.is_shown(id) && self.effective_opacity(id, now) > 0.0)
            .and_then(|id| self.slot(id)?.editor.as_deref())
            .map(|editor| editor.blink_wait(now));
        match (ambient, caret) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Shapes what a marquee lacks: its title on one line and, under reduced
    /// motion, that line cut at its end to the box it was laid out in. Shaped
    /// lines are kept, so a frame that changed neither shapes nothing.
    pub(crate) fn shape_marquees(&mut self, text: &mut TextSystem, dpr: f32) {
        let reduced = self.reduced_motion;
        for slot in self.slots.iter_mut().flatten() {
            let ViewKind::Marquee {
                text: title, style, ..
            } = &slot.kind
            else {
                continue;
            };
            let run = slot
                .run
                .get_or_insert_with(|| text.layout(title, style, None, dpr));
            let width = slot.rect.w;
            // No width yet before the first layout.
            if !reduced || width <= 0.0 || run.size().0 <= width {
                continue;
            }
            if slot.cut.as_ref().is_none_or(|(at, _)| *at != width) {
                let line = fit_end(title, width, |s| text.measure(s, style, None, dpr).0);
                slot.cut = Some((width, text.layout(&line, style, None, dpr)));
            }
        }
    }
}

/// A rounded bar of a wave node, filled with `role` at `alpha` of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bar {
    rect: Rect,
    radius: f32,
    role: Role,
    alpha: f32,
}

/// Where the parts of a wave node lie: what is under the waves, the span and
/// baseline of the waves, and what is over them, in paint order.
#[derive(Clone, Copy, Debug, PartialEq)]
struct WavePlan {
    under: Option<Bar>,
    x0: f32,
    x1: f32,
    base: f32,
    amplitude: f32,
    over: [Option<Bar>; 2],
}

fn wave_plan(shape: WaveShape, rect: Rect, playing: bool) -> WavePlan {
    match shape {
        WaveShape::Band { amplitude } => {
            let x0 = rect.x + rect.w * BAND_SPAN.0;
            let x1 = rect.x + rect.w * BAND_SPAN.1;
            let base = rect.y + rect.h;
            let line = Bar {
                rect: Rect {
                    x: x0 + (x1 - x0) * BAND_LINE_SPAN.0,
                    y: base - BAND_LINE,
                    w: (x1 - x0) * (BAND_LINE_SPAN.1 - BAND_LINE_SPAN.0),
                    h: BAND_LINE,
                },
                radius: 0.0,
                role: Role::GlyphDevice,
                alpha: if playing {
                    BAND_LINE_PLAYING
                } else {
                    BAND_LINE_PAUSED
                },
            };
            WavePlan {
                under: None,
                x0,
                x1,
                base,
                amplitude,
                over: [Some(line), None],
            }
        }
        WaveShape::Progress { fraction } => {
            let base = rect.y + rect.h - PROGRESS_BASE;
            let end = rect.x + rect.w;
            // `max` passes over a NaN: an unknown position is the start.
            let along = (rect.w * fraction.clamp(0.0, 1.0)).max(LEAST_POSITION);
            let at = rect.x + along;
            let half = PROGRESS_LINE / 2.0;
            // A line whose centre runs from `from` to `to`, round ends and
            // all, cut to the node.
            let line = |from: f32, to: f32, role: Role| {
                let (left, right) = ((from - half).max(rect.x), (to + half).min(end));
                Bar {
                    rect: Rect {
                        x: left,
                        y: base - half,
                        w: right - left,
                        h: PROGRESS_LINE,
                    },
                    radius: half,
                    role,
                    alpha: 1.0,
                }
            };
            let (from, to) = (at + TRACK_GAP, end - half);
            let mark = Bar {
                rect: Rect {
                    x: at - MARK_SIZE.0 / 2.0,
                    y: base - MARK_RISE,
                    w: MARK_SIZE.0,
                    h: MARK_SIZE.1,
                },
                radius: MARK_SIZE.0 / 2.0,
                role: Role::MediaProgress,
                alpha: 1.0,
            };
            WavePlan {
                under: (from < to).then(|| line(from, to, Role::MediaProgressTrack)),
                x0: rect.x + half,
                x1: at,
                base,
                amplitude: PROGRESS_AMPLITUDE,
                over: [Some(line(rect.x + half, at, Role::AccentLink)), Some(mark)],
            }
        }
    }
}

fn faded(color: Color, alpha: f32) -> Color {
    color.with_alpha(color.3 * alpha)
}

/// A wave node's shape in `rect` at `level` of its height after `moved` of
/// motion: the three layers, each filled on its own, between the parts of its
/// [`WavePlan`]. Nothing for a rect with no area. It clips nothing of its own.
pub(crate) fn paint_waves(
    painter: &mut Painter,
    rect: Rect,
    shape: WaveShape,
    playing: bool,
    level: f32,
    moved: Duration,
) {
    if !(rect.w > 0.0 && rect.h > 0.0) {
        return;
    }
    let plan = wave_plan(shape, rect, playing);
    let bar = |painter: &mut Painter, bar: Bar| {
        if bar.rect.w > 0.0 {
            let color = faded(painter.color(bar.role), bar.alpha);
            painter.fill_rounded(bar.rect, bar.radius, color);
        }
    };
    if let Some(under) = plan.under {
        bar(painter, under);
    }
    for layer in &wave::LAYERS {
        let path = wave::path(
            layer,
            plan.x0,
            plan.x1,
            plan.base,
            plan.amplitude * level,
            WAVE_STEP,
            wave::phase_time(moved),
        );
        if !path.is_empty() {
            painter.fill_path(&path, faded(painter.color(layer.role), layer.alpha));
        }
    }
    for over in plan.over.into_iter().flatten() {
        bar(painter, over);
    }
}

/// Where the left edges of a title `text_w` wide, moved `off` px to the left,
/// and of the copy behind it are drawn in a box from `box_x`, `box_w` wide;
/// `None` for the one that does not show.
fn copies(box_x: f32, box_w: f32, text_w: f32, off: f32) -> [Option<f32>; 2] {
    let title = box_x - off;
    let copy = title + text_w + marquee::GAP;
    [
        (title + text_w > box_x).then_some(title),
        (copy < box_x + box_w).then_some(copy),
    ]
}

/// Where a running title in `rect` shows: cut at the box's sides only. Marks
/// above the ascender and tall glyphs of fallback faces show as they do on a
/// title that fits.
fn title_window(rect: Rect) -> Rect {
    Rect {
        y: rect.y - rect.h,
        h: rect.h * 3.0,
        ..rect
    }
}

/// A marquee's line in `rect` after `moved` of motion. A title that fits is
/// still and whole. A wider one is cut to the box and fades at the right edge,
/// at the left one too while displaced; under reduced motion it is the line cut
/// with an ellipsis instead. Nothing before the title is shaped.
pub(crate) fn paint_marquee(
    painter: &mut Painter,
    slot: &Slot,
    rect: Rect,
    color: Color,
    reduced: bool,
    moved: Duration,
) {
    let Some(run) = &slot.run else {
        return;
    };
    let (_, y) = text_origin(rect, run.size());
    let width = run.size().0;
    if width <= rect.w {
        painter.glyphs(run, rect.x, y, color);
    } else if reduced {
        if let Some((_, cut)) = &slot.cut {
            painter.glyphs(cut, rect.x, y, color);
        }
    } else {
        let off = marquee::offset(moved, width, rect.w);
        for x in copies(rect.x, rect.w, width, off).into_iter().flatten() {
            let window = title_window(rect);
            painter.glyphs_windowed(run, x, y, color, window, off > 0.0, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use celestina_paint::{marquee, Rect, Role, Theme};

    use super::*;
    use crate::{
        key::Key,
        testing::{body, dur, fake_measure, id, system, AVAILABLE},
        tree::Tree,
        view::{self, TextFit, View, WaveShape},
        Motion,
    };

    /// Wider than the 190 px box of [`title`] at 13 px.
    const LONG: &str = "An artist with a long name - A title that cannot fit its box";
    const SHORT: &str = "Short";
    const BAND: WaveShape = WaveShape::Band { amplitude: 11.0 };

    fn secs(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_secs(n)
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    fn wave_key() -> Key {
        Key::named("wave")
    }

    fn title_key() -> Key {
        Key::named("title")
    }

    fn wave(playing: bool) -> View {
        view::waves(wave_key(), playing, BAND).size(282.0, 40.0)
    }

    fn title(text: &str, playing: bool) -> View {
        view::marquee(title_key(), text, body(), playing).size(190.0, 17.0)
    }

    fn root(children: impl IntoIterator<Item = View>) -> View {
        view::col(Key::named("root"))
            .size(400.0, 200.0)
            .children(children)
    }

    /// Applies `view` at `now` and lays it out, shaping with the real fonts.
    fn show(tree: &mut Tree, view: View, now: Instant) {
        tree.apply(view, now);
        tree.layout(AVAILABLE, &mut system(), 1.0);
    }

    fn shown(view: View, reduced: bool, t0: Instant) -> Tree {
        let mut tree = Tree::new(reduced, &Theme::dark());
        show(&mut tree, view, t0);
        tree
    }

    fn run(tree: &Tree, key: Key, now: Instant) -> Duration {
        let slot = tree.slot(id(tree, key)).expect("slot");
        slot.ambient.clock.run_at(now)
    }

    fn level(tree: &Tree, now: Instant) -> f32 {
        let slot = tree.slot(id(tree, wave_key())).expect("slot");
        slot.ambient.level.value(now)
    }

    fn line(tree: &Tree) -> Option<&str> {
        let slot = tree.slot(id(tree, title_key())).expect("slot");
        slot.run.as_ref().map(|r| r.text())
    }

    fn cut(tree: &Tree) -> Option<(f32, &str, f32)> {
        let slot = tree.slot(id(tree, title_key())).expect("slot");
        slot.cut.as_ref().map(|(w, r)| (*w, r.text(), r.size().0))
    }

    #[test]
    fn a_clock_counts_only_while_it_moves() {
        let t0 = Instant::now();
        let mut clock = Clock::default();
        assert_eq!(clock.run_at(secs(t0, 9)), Duration::ZERO);
        clock.set(true, t0);
        assert_eq!(clock.run_at(secs(t0, 2)), Duration::from_secs(2));
        // Asked again, it does not start over.
        clock.set(true, secs(t0, 1));
        assert_eq!(clock.run_at(secs(t0, 2)), Duration::from_secs(2));
        clock.set(false, secs(t0, 3));
        clock.set(false, secs(t0, 8));
        assert_eq!(clock.run_at(secs(t0, 20)), Duration::from_secs(3));
        // A time before it started adds nothing.
        clock.set(true, secs(t0, 30));
        assert_eq!(clock.run_at(t0), Duration::from_secs(3));
        clock.reset();
        assert_eq!(clock, Clock::default());
    }

    #[test]
    fn a_playing_wave_asks_for_a_frame_and_a_paused_one_does_not() {
        assert_eq!(AMBIENT_FRAME, Duration::from_millis(33));
        let t0 = Instant::now();
        let mut tree = shown(root([wave(true)]), false, t0);
        assert_eq!(tree.ambient_wait(t0), Some(AMBIENT_FRAME));
        assert_eq!(tree.ambient_wait(secs(t0, 600)), Some(AMBIENT_FRAME));
        // Its motion is not an animation of the tree: no frame callbacks.
        assert!(!tree.is_animating(secs(t0, 1)));
        show(&mut tree, root([wave(false)]), secs(t0, 1));
        assert_eq!(tree.ambient_wait(secs(t0, 1)), None);
        // The level ramps down over the slow step, and that is an animation.
        let slow = dur(Motion::Slow);
        assert_eq!(level(&tree, secs(t0, 1)), 1.0);
        let mid = level(&tree, secs(t0, 1) + slow / 2);
        assert!((mid - 0.59).abs() < 1e-3, "{mid}");
        assert!(tree.is_animating(secs(t0, 1) + slow / 2));
        assert_eq!(level(&tree, secs(t0, 1) + slow), 0.18);
        assert!(!tree.is_animating(secs(t0, 1) + slow));
    }

    #[test]
    fn a_wave_starts_at_the_level_of_its_state() {
        let t0 = Instant::now();
        for (playing, expected) in [(true, 1.0), (false, 0.18)] {
            let tree = shown(root([wave(playing)]), false, t0);
            assert_eq!(level(&tree, t0), expected);
            assert!(!tree.is_animating(t0));
        }
        // A node that turns into a wave starts as a new one would.
        let mut tree = shown(root([view::col(wave_key()).size(282.0, 40.0)]), false, t0);
        show(&mut tree, root([wave(false)]), secs(t0, 1));
        assert_eq!(level(&tree, secs(t0, 1)), 0.18);
        show(&mut tree, root([wave(true)]), secs(t0, 2));
        assert_eq!(run(&tree, wave_key(), secs(t0, 3)), Duration::from_secs(1));
    }

    #[test]
    fn a_running_title_is_cut_at_its_sides_only() {
        let rect = Rect {
            x: 44.0,
            y: 11.0,
            w: 190.0,
            h: 17.0,
        };
        let window = super::title_window(rect);
        assert_eq!((window.x, window.w), (rect.x, rect.w));
        assert!(window.y <= rect.y - rect.h && window.y + window.h >= rect.y + 2.0 * rect.h);
    }

    #[test]
    fn reduced_motion_never_asks_and_never_advances() {
        let t0 = Instant::now();
        let both = |playing| root([wave(playing), title(LONG, playing)]);
        let mut tree = shown(both(true), true, t0);
        for at in [t0, secs(t0, 10)] {
            assert_eq!(tree.ambient_wait(at), None);
            assert_eq!(run(&tree, wave_key(), at), Duration::ZERO);
            assert_eq!(run(&tree, title_key(), at), Duration::ZERO);
        }
        // The level changes at once.
        show(&mut tree, both(false), secs(t0, 1));
        assert_eq!(level(&tree, secs(t0, 1)), 0.18);
        assert!(!tree.is_animating(secs(t0, 1)));
        show(&mut tree, both(true), secs(t0, 2));
        assert_eq!(level(&tree, secs(t0, 2)), 1.0);
        assert_eq!(run(&tree, wave_key(), secs(t0, 9)), Duration::ZERO);
        assert_eq!(tree.ambient_wait(secs(t0, 9)), None);
    }

    #[test]
    fn switching_reduced_motion_stops_the_clocks_and_starts_them_again() {
        let t0 = Instant::now();
        let both = |playing| root([wave(playing), title(LONG, playing)]);
        let mut tree = shown(both(true), false, t0);
        show(&mut tree, both(false), secs(t0, 1));
        // On while the level ramps: it lands at once.
        tree.set_reduced_motion_at(true, ms(t0, 1100));
        assert_eq!(level(&tree, ms(t0, 1100)), 0.18);
        assert!(!tree.is_animating(ms(t0, 1100)));
        tree.set_reduced_motion_at(false, secs(t0, 2));
        assert_eq!(tree.ambient_wait(secs(t0, 2)), None, "still paused");

        show(&mut tree, both(true), secs(t0, 3));
        tree.set_reduced_motion_at(true, secs(t0, 5));
        // Asked every frame, nothing changes.
        tree.set_reduced_motion_at(true, secs(t0, 6));
        assert_eq!(tree.ambient_wait(secs(t0, 6)), None);
        // The wave rests where it was; the title goes back to its start.
        assert_eq!(run(&tree, wave_key(), secs(t0, 9)), Duration::from_secs(3));
        assert_eq!(run(&tree, title_key(), secs(t0, 9)), Duration::ZERO);
        tree.set_reduced_motion_at(false, secs(t0, 10));
        tree.set_reduced_motion_at(false, secs(t0, 11));
        assert_eq!(tree.ambient_wait(secs(t0, 11)), Some(AMBIENT_FRAME));
        assert_eq!(run(&tree, wave_key(), secs(t0, 11)), Duration::from_secs(4));
        assert_eq!(
            run(&tree, title_key(), secs(t0, 11)),
            Duration::from_secs(1)
        );
    }

    #[test]
    fn the_public_switch_stops_a_running_clock() {
        let t0 = Instant::now();
        let mut tree = shown(root([wave(true)]), false, t0);
        tree.set_reduced_motion(true);
        let rest = run(&tree, wave_key(), secs(t0, 60));
        assert_eq!(run(&tree, wave_key(), secs(t0, 600)), rest);
        assert_eq!(tree.ambient_wait(secs(t0, 600)), None);
    }

    /// A wave and a title under a spacer `gap` high: a new gap moves both.
    fn below(gap: f32, wave_plays: bool) -> View {
        root([
            view::col(Key::named("spacer")).size(10.0, gap),
            wave(wave_plays),
            title(LONG, true),
        ])
    }

    #[test]
    fn stepping_keeps_the_running_title_and_the_ramping_level() {
        let t0 = Instant::now();
        let mut tree = shown(below(10.0, true), false, t0);
        // The wave pauses; halfway down its ramp something moves in a step.
        show(&mut tree, below(10.0, false), secs(t0, 2));
        let mid = secs(t0, 2) + dur(Motion::Slow) / 2;
        let halfway = level(&tree, mid);
        assert!(halfway > 0.18 && halfway < 1.0, "premise: {halfway}");
        tree.set_steps(true);
        assert!(!tree.reduced_motion());
        show(&mut tree, below(30.0, false), mid);
        tree.set_steps(false);
        assert_eq!(level(&tree, mid), halfway);
        assert!(tree.is_animating(mid), "the ramp still runs");
        assert_eq!(run(&tree, title_key(), secs(t0, 5)), Duration::from_secs(5));
        assert_eq!(tree.ambient_wait(secs(t0, 5)), Some(AMBIENT_FRAME));
    }

    #[test]
    fn stepping_lands_every_move_and_ends_with_the_switch() {
        let t0 = Instant::now();
        let mut tree = shown(below(10.0, true), false, t0);
        let offset = |tree: &Tree, at| tree.offset(id(tree, wave_key()), at).1;
        show(&mut tree, below(30.0, true), secs(t0, 1));
        assert_ne!(offset(&tree, secs(t0, 1)), 0.0, "premise: it slides");
        // The slide in flight lands, and the next move is one step.
        tree.set_steps(true);
        assert_eq!(offset(&tree, secs(t0, 1)), 0.0);
        show(&mut tree, below(50.0, true), secs(t0, 2));
        assert_eq!(offset(&tree, secs(t0, 2)), 0.0);
        tree.set_steps(false);
        show(&mut tree, below(70.0, true), secs(t0, 3));
        assert_ne!(offset(&tree, secs(t0, 3)), 0.0, "it slides again");
    }

    #[test]
    fn a_node_that_appears_while_stepping_moves_as_any_other() {
        let t0 = Instant::now();
        let mut tree = shown(root([]), false, t0);
        tree.set_steps(true);
        show(&mut tree, root([wave(true), title(LONG, true)]), t0);
        tree.set_steps(false);
        for key in [wave_key(), title_key()] {
            assert_eq!(run(&tree, key, secs(t0, 3)), Duration::from_secs(3));
        }
    }

    #[test]
    fn stepping_leaves_reduced_motion_in_charge_of_what_moves_on_its_own() {
        let t0 = Instant::now();
        let mut tree = shown(below(10.0, true), true, t0);
        tree.set_steps(true);
        show(&mut tree, below(30.0, true), secs(t0, 1));
        tree.set_steps(false);
        assert!(tree.reduced_motion());
        assert_eq!(tree.ambient_wait(secs(t0, 2)), None);
        assert_eq!(run(&tree, title_key(), secs(t0, 9)), Duration::ZERO);
        assert_eq!(tree.offset(id(&tree, wave_key()), secs(t0, 1)).1, 0.0);
    }

    #[test]
    fn a_hidden_or_transparent_wave_asks_for_nothing() {
        let t0 = Instant::now();
        let group =
            |view: View| root([view::col(Key::named("group")).size(300.0, 60.0).child(view)]);
        for view in [
            root([wave(true).hidden(true)]),
            root([wave(true).opacity(0.0)]),
            root([view::col(Key::named("group"))
                .size(300.0, 60.0)
                .hidden(true)
                .child(wave(true))]),
            root([view::col(Key::named("group"))
                .size(300.0, 60.0)
                .opacity(0.0)
                .child(wave(true))]),
        ] {
            let tree = shown(view, false, t0);
            assert_eq!(tree.ambient_wait(secs(t0, 1)), None);
        }
        // A faint one still asks.
        let tree = shown(group(wave(true).opacity(0.1)), false, t0);
        assert_eq!(tree.ambient_wait(t0), Some(AMBIENT_FRAME));

        // Gone from the view, it asks for nothing while it still fades.
        for leaves in [root([]), group(view::col(Key::named("other")))] {
            let mut tree = shown(group(wave(true)), false, t0);
            show(&mut tree, leaves, secs(t0, 1));
            let id = id(&tree, wave_key());
            assert!(tree.effective_opacity(id, ms(t0, 1010)) > 0.0, "premise");
            assert_eq!(tree.ambient_wait(ms(t0, 1010)), None);
        }
        let mut tree = shown(group(wave(true)), false, t0);
        show(&mut tree, root([]), secs(t0, 1));
        assert_eq!(tree.ambient_wait(ms(t0, 1010)), None);

        // Fading in from nothing: nothing until it shows.
        let mut tree = shown(root([]), false, t0);
        show(&mut tree, root([wave(true)]), secs(t0, 1));
        assert_eq!(tree.ambient_wait(secs(t0, 1)), None);
        assert_eq!(tree.ambient_wait(secs(t0, 2)), Some(AMBIENT_FRAME));
    }

    #[test]
    fn the_wave_clock_stops_in_pause_and_resumes_where_it_was() {
        let t0 = Instant::now();
        let mut tree = shown(root([wave(true)]), false, t0);
        // The same view again does not restart it.
        show(&mut tree, root([wave(true)]), ms(t0, 500));
        show(&mut tree, root([wave(false)]), secs(t0, 1));
        assert_eq!(run(&tree, wave_key(), secs(t0, 4)), Duration::from_secs(1));
        show(&mut tree, root([wave(true)]), secs(t0, 6));
        assert_eq!(run(&tree, wave_key(), secs(t0, 7)), Duration::from_secs(2));
        // A new shape moves nothing.
        let progress =
            view::waves(wave_key(), true, WaveShape::Progress { fraction: 0.5 }).size(282.0, 40.0);
        show(&mut tree, root([progress]), secs(t0, 8));
        assert_eq!(run(&tree, wave_key(), secs(t0, 8)), Duration::from_secs(3));
    }

    #[test]
    fn the_marquee_clock_restarts_on_pause_and_on_a_new_title() {
        let t0 = Instant::now();
        let at = |tree: &Tree, s| run(tree, title_key(), secs(t0, s));
        let mut tree = shown(root([title(LONG, true)]), false, t0);
        show(&mut tree, root([title(LONG, true)]), secs(t0, 1));
        assert_eq!(at(&tree, 3), Duration::from_secs(3));
        show(&mut tree, root([title(LONG, false)]), secs(t0, 3));
        assert_eq!(at(&tree, 5), Duration::ZERO);
        show(&mut tree, root([title(LONG, true)]), secs(t0, 5));
        assert_eq!(at(&tree, 7), Duration::from_secs(2));
        // Another colour is the same title.
        let mut style = body();
        style.role = Role::TextLo;
        let recoloured = view::marquee(title_key(), LONG, style, true).size(190.0, 17.0);
        show(&mut tree, root([recoloured]), secs(t0, 7));
        assert_eq!(at(&tree, 8), Duration::from_secs(3));
        show(&mut tree, root([title(SHORT, true)]), secs(t0, 8));
        assert_eq!(at(&tree, 8), Duration::ZERO);
        assert_eq!(at(&tree, 9), Duration::from_secs(1));
        // A new title that arrives paused stays at its start.
        show(&mut tree, root([title(LONG, false)]), secs(t0, 9));
        assert_eq!(at(&tree, 12), Duration::ZERO);
    }

    #[test]
    fn flapping_play_state_keeps_level_in_range_and_the_clock_monotonic() {
        let t0 = Instant::now();
        let both = |playing| root([wave(playing), title(LONG, playing)]);
        let mut tree = shown(both(true), false, t0);
        let mut last = Duration::ZERO;
        for i in 1..=200_u64 {
            let now = ms(t0, 5 * i);
            let playing = i % 2 == 0;
            show(&mut tree, both(playing), now);
            for after in 0..5 {
                let at = now + Duration::from_millis(after);
                let level = level(&tree, at);
                assert!((0.18..=1.0).contains(&level), "toggle {i}: {level}");
                let ran = run(&tree, wave_key(), at);
                assert!(ran >= last, "toggle {i}: {ran:?} after {last:?}");
                last = ran;
                assert!(run(&tree, title_key(), at) <= Duration::from_millis(5));
            }
            assert_eq!(tree.ambient_wait(now), playing.then_some(AMBIENT_FRAME));
        }
        // Half the time playing: the 100 odd-to-even gaps, and the last
        // state's tail up to the last sample.
        assert_eq!(last, Duration::from_millis(5 * 100 + 4));
        // Paused at the end: nothing is left asking.
        show(&mut tree, both(false), secs(t0, 2));
        assert_eq!(tree.ambient_wait(secs(t0, 2)), None);
        assert!(!tree.is_animating(secs(t0, 3)));
    }

    #[test]
    fn a_title_that_fits_asks_for_no_frame() {
        let t0 = Instant::now();
        let tree = shown(root([title(SHORT, true)]), false, t0);
        assert_eq!(tree.ambient_wait(t0), None);
        let mut tree = shown(root([title(LONG, true)]), false, t0);
        assert_eq!(tree.ambient_wait(t0), Some(AMBIENT_FRAME));
        show(&mut tree, root([title(LONG, false)]), secs(t0, 1));
        assert_eq!(tree.ambient_wait(secs(t0, 1)), None);
        // The same title in a box wide enough for it.
        let wide = title(LONG, true).width(600.0);
        show(&mut tree, root([wide.size(600.0, 17.0)]), secs(t0, 2));
        assert_eq!(tree.ambient_wait(secs(t0, 2)), None);
        // Nothing is shaped before a layout or a paint: nothing to move.
        let mut tree = Tree::new(false, &Theme::dark());
        tree.apply(root([title(LONG, true)]), t0);
        tree.layout_measured(AVAILABLE, fake_measure);
        assert_eq!(tree.ambient_wait(t0), None);
    }

    #[test]
    fn a_marquee_shapes_its_title_only_when_it_changes() {
        let t0 = Instant::now();
        let mut tree = shown(root([title(LONG, true)]), false, t0);
        assert_eq!(line(&tree), Some(LONG));
        // Pausing and playing keep the shaped line; so does a colour.
        tree.apply(root([title(LONG, false)]), t0);
        assert_eq!(line(&tree), Some(LONG));
        let mut style = body();
        style.role = Role::TextLo;
        let recoloured = view::marquee(title_key(), LONG, style, true).size(190.0, 17.0);
        tree.apply(root([recoloured]), t0);
        assert_eq!(line(&tree), Some(LONG));
        // A new title or a new size is shaped again, with no relayout asked.
        tree.apply(root([title(SHORT, true)]), t0);
        assert!(!tree.dirty, "the text measures nothing");
        assert_eq!(line(&tree), None);
        tree.layout(AVAILABLE, &mut system(), 1.0);
        assert_eq!(line(&tree), Some(SHORT));
        let mut style = body();
        style.size = 15.0;
        let larger = view::marquee(title_key(), SHORT, style, true).size(190.0, 17.0);
        tree.apply(root([larger]), t0);
        assert_eq!(line(&tree), None);
        // So is every title at a new device ratio.
        tree.layout(AVAILABLE, &mut system(), 1.0);
        let run_of = |tree: &Tree| {
            let slot = tree.slot(id(tree, title_key())).expect("slot");
            slot.run.as_ref().map(|r| r.size().0)
        };
        let before = run_of(&tree);
        tree.layout(AVAILABLE, &mut system(), 1.5);
        assert_ne!(run_of(&tree), before);
    }

    #[test]
    fn a_marquee_and_a_wave_take_only_the_size_the_view_gives() {
        let t0 = Instant::now();
        let bare = view::col(Key::named("root"))
            .width(300.0)
            .child(view::marquee(title_key(), LONG, body(), true))
            .child(view::waves(wave_key(), true, BAND));
        let tree = shown(bare, false, t0);
        for key in [title_key(), wave_key()] {
            let rect = tree.rect(id(&tree, key));
            assert_eq!((rect.w, rect.h), (300.0, 0.0));
        }
    }

    #[test]
    fn a_reduced_marquee_cuts_its_line_with_an_ellipsis() {
        let t0 = Instant::now();
        let mut tree = shown(root([title(LONG, true)]), true, t0);
        let (width, text, drawn) = cut(&tree).expect("a cut line");
        assert_eq!(width, 190.0);
        assert!(text.ends_with('\u{2026}'), "{text}");
        assert!(
            LONG.starts_with(text.trim_end_matches('\u{2026}')),
            "{text}"
        );
        assert!(drawn <= 190.0 && drawn > 160.0, "{drawn}");
        // The whole title is kept beside it.
        assert_eq!(line(&tree), Some(LONG));
        // A new width is cut again; a new title too.
        show(&mut tree, root([title(LONG, true).size(120.0, 17.0)]), t0);
        let (width, _, drawn) = cut(&tree).expect("a cut line");
        assert!(width == 120.0 && drawn <= 120.0, "{width} {drawn}");
        let other = LONG.to_uppercase();
        show(&mut tree, root([title(&other, true).size(120.0, 17.0)]), t0);
        let (_, text, _) = cut(&tree).expect("a cut line");
        assert!(
            other.starts_with(text.trim_end_matches('\u{2026}')),
            "{text}"
        );
        // A title that fits is not cut, nor is any without reduced motion.
        let tree = shown(root([title(SHORT, true)]), true, t0);
        assert_eq!(cut(&tree), None);
        let tree = shown(root([title(LONG, true)]), false, t0);
        assert_eq!(cut(&tree), None);
    }

    #[test]
    fn a_one_line_text_narrower_than_itself_ends_in_an_ellipsis() {
        let t0 = Instant::now();
        let name = |text: &str, w: f32| view::text(title_key(), text, body()).size(w, 17.0);
        let painted = |tree: &Tree, text: &str| {
            let slot = tree.slot(id(tree, title_key())).expect("slot");
            let (line, wrap) = slot.text.painted(text, TextFit::Natural, None);
            assert_eq!(wrap, None);
            line.to_owned()
        };
        let mut tree = shown(root([name(LONG, 190.0)]), false, t0);
        let text = painted(&tree, LONG);
        let drawn = system().measure(&text, &body(), None, 1.0).0;
        assert!(text.ends_with('\u{2026}'), "{text}");
        assert!(
            LONG.starts_with(text.trim_end_matches('\u{2026}')),
            "{text}"
        );
        assert!(drawn <= 190.0, "{drawn}");
        // Wide enough again, it is whole; a short name is never cut.
        show(&mut tree, root([name(LONG, 400.0)]), t0);
        assert_eq!(painted(&tree, LONG), LONG);
        let tree = shown(root([name(SHORT, 190.0)]), false, t0);
        assert_eq!(painted(&tree, SHORT), SHORT);
    }

    fn assert_rect(got: Rect, want: (f32, f32, f32, f32)) {
        let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
        assert!(
            near(got.x, want.0)
                && near(got.y, want.1)
                && near(got.w, want.2)
                && near(got.h, want.3),
            "{got:?} is not {want:?}"
        );
    }

    const CANVAS: Rect = Rect {
        x: 10.0,
        y: 20.0,
        w: 300.0,
        h: 40.0,
    };

    #[test]
    fn a_band_runs_between_8_and_92_percent_over_a_one_px_line() {
        for (playing, alpha) in [(true, 0.8), (false, 0.45)] {
            let plan = wave_plan(WaveShape::Band { amplitude: 11.0 }, CANVAS, playing);
            assert!((plan.x0 - 34.0).abs() < 1e-3 && (plan.x1 - 286.0).abs() < 1e-3);
            assert_eq!((plan.base, plan.amplitude), (60.0, 11.0));
            assert_eq!(plan.under, None);
            let [Some(line), None] = plan.over else {
                panic!("one line: {:?}", plan.over);
            };
            // From 4 % to 96 % of the waves' span, on the bottom edge.
            assert_rect(line.rect, (34.0 + 10.08, 59.0, 231.84, 1.0));
            assert_eq!(
                (line.radius, line.role, line.alpha),
                (0.0, Role::GlyphDevice, alpha)
            );
        }
    }

    #[test]
    fn a_progress_wave_runs_up_to_its_position() {
        let canvas = Rect {
            x: 100.0,
            y: 50.0,
            w: 300.0,
            h: 24.0,
        };
        let plan = wave_plan(WaveShape::Progress { fraction: 0.5 }, canvas, true);
        assert_eq!((plan.x0, plan.x1), (102.0, 250.0));
        assert_eq!((plan.base, plan.amplitude), (69.0, 17.0));
        let track = plan.under.expect("the track left to play");
        // 4 px thick with round ends, from 5 px past the position to 2 px
        // short of the end.
        assert_rect(track.rect, (253.0, 67.0, 147.0, 4.0));
        assert_eq!(
            (track.radius, track.role, track.alpha),
            (2.0, Role::MediaProgressTrack, 1.0)
        );
        let [Some(played), Some(mark)] = plan.over else {
            panic!("a line and a mark: {:?}", plan.over);
        };
        assert_rect(played.rect, (100.0, 67.0, 152.0, 4.0));
        assert_eq!((played.radius, played.role), (2.0, Role::AccentLink));
        assert_rect(mark.rect, (248.5, 62.0, 3.0, 12.0));
        assert_eq!((mark.radius, mark.role), (1.5, Role::MediaProgress));
        // Paused it looks the same; the level alone flattens the waves.
        assert_eq!(
            wave_plan(WaveShape::Progress { fraction: 0.5 }, canvas, false),
            plan
        );
    }

    #[test]
    fn a_progress_wave_stays_in_its_node_at_both_ends() {
        let canvas = Rect {
            x: 100.0,
            y: 50.0,
            w: 300.0,
            h: 24.0,
        };
        let at = |fraction| wave_plan(WaveShape::Progress { fraction }, canvas, true);
        // The position never comes closer than 4 px to the start.
        for fraction in [0.0, -3.0, f32::NAN] {
            let plan = at(fraction);
            assert_eq!(plan.x1, 104.0, "{fraction}");
            assert!(plan.under.is_some());
        }
        for fraction in [1.0, 7.0] {
            let plan = at(fraction);
            assert_eq!(plan.x1, 400.0, "{fraction}");
            assert_eq!(plan.under, None, "nothing left to play");
            let played = plan.over[0].expect("the line");
            assert_rect(played.rect, (100.0, 67.0, 300.0, 4.0));
        }
    }

    #[test]
    fn a_title_and_its_copy_are_drawn_only_where_they_show() {
        let copy = 300.0 + marquee::GAP;
        // At the start the copy is past the box.
        assert_eq!(copies(10.0, 190.0, 300.0, 0.0), [Some(10.0), None]);
        // Both across the box.
        assert_eq!(
            copies(10.0, 190.0, 300.0, 200.0),
            [Some(-190.0), Some(-190.0 + copy)]
        );
        // The title has left it; the copy is about to reach the start.
        assert_eq!(copies(10.0, 190.0, 300.0, 340.0), [None, Some(18.0)]);
    }
}
