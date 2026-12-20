//! What the media stage needs from no window: the zoom and pan of a picture,
//! the idle clock that hides the chrome, and the reveal and the slide of the
//! stage.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_paint::Rect;
use celestina_tokens::generated::radius;
use celestina_ui::ONE_UI;

/// Width and height in logical px.
pub type Size = (f32, f32);

/// The zoom of a still in its view: 1 shows it whole (contain), up to 8
/// times that. `centre` is the point of the picture, as a share of its width
/// and height, that sits at the view's centre; at 1 it is the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomState {
    pub level: f32,
    pub centre: (f32, f32),
    changed: Option<Instant>,
    dragging: Option<(f32, f32)>,
}

impl Default for ZoomState {
    fn default() -> ZoomState {
        ZoomState {
            level: ZoomState::MIN,
            centre: (0.5, 0.5),
            changed: None,
            dragging: None,
        }
    }
}

impl ZoomState {
    pub const MIN: f32 = 1.0;
    pub const MAX: f32 = 8.0;
    /// The level a double click zooms to.
    const TOGGLE: f32 = 2.0;
    /// One wheel notch.
    const NOTCH: f32 = 1.15;
    /// How long after the last change a decode may re-sharpen.
    pub const SETTLE: Duration = Duration::from_millis(250);

    pub fn is_fit(&self) -> bool {
        self.level <= Self::MIN
    }

    /// Zooms by `notches` (×1.15 each, negative out), the picture point under
    /// `anchor` (view px) staying under it.
    pub fn wheel(&mut self, notches: f32, anchor: (f32, f32), view: Size, picture: Size) {
        if !notches.is_finite() {
            return;
        }
        self.set_level(
            self.level * Self::NOTCH.powf(notches),
            anchor,
            view,
            picture,
        );
    }

    /// Fit becomes 2× at `at` (view px), a zoomed picture becomes fit.
    pub fn toggle(&mut self, at: (f32, f32), view: Size, picture: Size) {
        let level = if self.is_fit() {
            Self::TOGGLE
        } else {
            Self::MIN
        };
        self.set_level(level, at, view, picture);
    }

    /// Moves the picture by `d` view px, never past its edges.
    pub fn pan(&mut self, d: (f32, f32), view: Size, picture: Size) {
        let shown = self.transform(view, picture);
        if shown.w <= 0.0 || shown.h <= 0.0 || !d.0.is_finite() || !d.1.is_finite() {
            return;
        }
        let before = *self;
        self.centre = (self.centre.0 - d.0 / shown.w, self.centre.1 - d.1 / shown.h);
        self.clamp(view, picture);
        self.stamp(before);
    }

    /// Where the picture is in the view, in view px.
    pub fn transform(&self, view: Size, picture: Size) -> Rect {
        let fit = fit_scale(view, picture);
        let (w, h) = (picture.0 * fit * self.level, picture.1 * fit * self.level);
        Rect {
            x: view.0 / 2.0 - self.centre.0 * w,
            y: view.1 / 2.0 - self.centre.1 * h,
            w,
            h,
        }
    }

    /// When the zoom last changed, once it has: a decode may re-sharpen
    /// [`ZoomState::SETTLE`] after it.
    pub fn settled_since(&self) -> Option<Instant> {
        self.changed
    }

    /// A press at `at` may start a pan; only a zoomed picture pans.
    pub fn begin_drag(&mut self, at: (f32, f32)) {
        self.dragging = (!self.is_fit()).then_some(at);
    }

    /// The pointer moved to `to` during a pan; true when it moved the picture.
    pub fn drag_to(&mut self, to: (f32, f32), view: Size, picture: Size) -> bool {
        let Some(from) = self.dragging else {
            return false;
        };
        self.dragging = Some(to);
        self.pan((to.0 - from.0, to.1 - from.1), view, picture);
        true
    }

    pub fn end_drag(&mut self) {
        self.dragging = None;
    }

    pub fn is_dragging(&self) -> bool {
        self.dragging.is_some()
    }

    fn set_level(&mut self, level: f32, anchor: (f32, f32), view: Size, picture: Size) {
        if !level.is_finite() {
            return;
        }
        let before = *self;
        let shown = self.transform(view, picture);
        let under = if shown.w > 0.0 && shown.h > 0.0 {
            (
                (anchor.0 - shown.x) / shown.w,
                (anchor.1 - shown.y) / shown.h,
            )
        } else {
            (0.5, 0.5)
        };
        self.level = level.clamp(Self::MIN, Self::MAX);
        let now = self.transform(view, picture);
        if now.w > 0.0 && now.h > 0.0 {
            // The anchor's picture point stays at the anchor: solve the
            // centre from `anchor = view/2 - centre * size + under * size`.
            self.centre = (
                (view.0 / 2.0 - anchor.0) / now.w + under.0,
                (view.1 / 2.0 - anchor.1) / now.h + under.1,
            );
        }
        self.clamp(view, picture);
        self.stamp(before);
    }

    /// Keeps the view inside the picture; a picture smaller than the view
    /// stays centred on that axis.
    fn clamp(&mut self, view: Size, picture: Size) {
        let shown = self.transform(view, picture);
        let axis = |centre: f32, size: f32, room: f32| {
            if size <= room || size <= 0.0 {
                0.5
            } else {
                let half = room / 2.0 / size;
                centre.clamp(half, 1.0 - half)
            }
        };
        self.centre = (
            axis(self.centre.0, shown.w, view.0),
            axis(self.centre.1, shown.h, view.1),
        );
    }

    fn stamp(&mut self, before: ZoomState) {
        if self.level != before.level || self.centre != before.centre {
            self.changed = Some(Instant::now());
        }
    }
}

/// The scale that fits `picture` whole into `view`.
fn fit_scale(view: Size, picture: Size) -> f32 {
    if picture.0 <= 0.0 || picture.1 <= 0.0 {
        return 0.0;
    }
    (view.0 / picture.0).min(view.1 / picture.1).max(0.0)
}

/// Why the chrome stays shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pin {
    Paused,
    Menu,
    Focus,
}

impl Pin {
    fn bit(self) -> u8 {
        match self {
            Pin::Paused => 1,
            Pin::Menu => 2,
            Pin::Focus => 4,
        }
    }
}

/// When the chrome over the media is shown: until the idle time has passed
/// since the last poke (motion, a key, focus), and always while pinned. Poke
/// it when the stage opens: before the first poke it shows and has no
/// deadline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IdleClock {
    idle: Duration,
    last: Option<Instant>,
    pins: u8,
}

impl IdleClock {
    pub fn new(idle: Duration) -> IdleClock {
        IdleClock {
            idle,
            last: None,
            pins: 0,
        }
    }

    pub fn poke(&mut self, now: Instant) {
        self.last = Some(now);
    }

    pub fn pin(&mut self, reason: Pin) {
        self.pins |= reason.bit();
    }

    pub fn unpin(&mut self, reason: Pin) {
        self.pins &= !reason.bit();
    }

    pub fn visible(&self, now: Instant) -> bool {
        match self.last {
            Some(last) if self.pins == 0 => now.saturating_duration_since(last) < self.idle,
            _ => true,
        }
    }

    /// The instant the chrome starts to hide, while it is shown and nothing
    /// pins it: the frame to ask for.
    pub fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let last = self.last?;
        (self.pins == 0 && self.visible(now)).then_some(last + self.idle)
    }
}

/// How long the picture takes to grow from its cell, and then the backdrop
/// to fade in.
pub const GROW: Duration = Duration::from_millis(240);
/// The backdrop's fade in, after the grow.
pub const BACKDROP_IN: Duration = Duration::from_millis(240);
/// The backdrop's and the chrome's way out, before the shrink.
pub const BACKDROP_OUT: Duration = Duration::from_millis(150);
/// A fade that stays under reduced motion: opacity only.
pub const REDUCED_FADE: Duration = Duration::from_millis(100);
/// The corner radius of the cell's end of the grow.
pub const CELL_RADIUS: f32 = radius::MD;

/// What a [`Reveal`] shows at an instant, each 0..=1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shown {
    /// 0 is the picture on its cell, 1 at its size in the window.
    pub grow: f32,
    /// The canvas, the ambient light and the chrome.
    pub backdrop: f32,
    /// The picture's own opacity (it fades when it has no cell to grow from).
    pub picture: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Leaving {
    at: Instant,
    from: Shown,
    /// The picture shrinks to its cell, or fades where it stands.
    to_cell: bool,
}

/// The stage opening and closing: the picture grows from its cell, and only
/// then the backdrop fades in; closing is the reverse, the backdrop first.
/// Without a cell the picture and the backdrop fade in together and the
/// picture fades out where it stands. Reduced motion keeps the fades (100 ms)
/// and drops the grow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reveal {
    opened: Instant,
    from_cell: bool,
    reduced: bool,
    leaving: Option<Leaving>,
}

fn ramp(since: Duration, over: Duration) -> f32 {
    if over.is_zero() {
        return 1.0;
    }
    (since.as_secs_f32() / over.as_secs_f32()).clamp(0.0, 1.0)
}

impl Reveal {
    pub fn open(now: Instant, from_cell: bool, reduced: bool) -> Reveal {
        Reveal {
            opened: now,
            from_cell: from_cell && !reduced,
            reduced,
            leaving: None,
        }
    }

    fn grow_time(&self) -> Duration {
        if self.reduced {
            Duration::ZERO
        } else {
            GROW
        }
    }

    fn fade_in(&self) -> Duration {
        if self.reduced {
            REDUCED_FADE
        } else {
            BACKDROP_IN
        }
    }

    fn fade_out(&self) -> Duration {
        if self.reduced {
            REDUCED_FADE
        } else {
            BACKDROP_OUT
        }
    }

    /// The backdrop's delay: the grow comes first when there is a cell.
    fn delay(&self) -> Duration {
        if self.from_cell {
            self.grow_time()
        } else {
            Duration::ZERO
        }
    }

    pub fn at(&self, now: Instant) -> Shown {
        let Some(leaving) = self.leaving else {
            let since = now.saturating_duration_since(self.opened);
            let backdrop = ONE_UI.eval(ramp(since.saturating_sub(self.delay()), self.fade_in()));
            let grow = if self.from_cell {
                ONE_UI.eval(ramp(since, self.grow_time()))
            } else {
                1.0
            };
            return Shown {
                grow,
                backdrop,
                picture: if self.from_cell { 1.0 } else { backdrop },
            };
        };
        let since = now.saturating_duration_since(leaving.at);
        let from = leaving.from;
        let first = self.fade_out().mul_f32(from.backdrop);
        let backdrop = from.backdrop * (1.0 - ramp(since, first));
        let after = since.saturating_sub(first);
        if leaving.to_cell {
            let shrink = ONE_UI.eval(ramp(after, self.grow_time()));
            Shown {
                grow: from.grow * (1.0 - shrink),
                backdrop,
                picture: from.picture,
            }
        } else {
            Shown {
                grow: from.grow,
                backdrop,
                picture: from.picture * (1.0 - ramp(after, self.fade_out())),
            }
        }
    }

    /// Turns back from where it is: the backdrop goes, then the picture
    /// shrinks to its cell (`to_cell`) or fades where it stands.
    pub fn close(&mut self, now: Instant, to_cell: bool) {
        if self.leaving.is_none() {
            self.leaving = Some(Leaving {
                at: now,
                from: self.at(now),
                to_cell: to_cell && !self.reduced,
            });
        }
    }

    pub fn closing(&self) -> bool {
        self.leaving.is_some()
    }

    /// Open and at rest, or (closing) gone.
    pub fn settled(&self, now: Instant) -> bool {
        match self.leaving {
            None => {
                let end = self.delay() + self.fade_in();
                now.saturating_duration_since(self.opened) >= end
            }
            Some(_) => self.closed(now),
        }
    }

    /// The close is over and the stage can go.
    pub fn closed(&self, now: Instant) -> bool {
        let Some(leaving) = self.leaving else {
            return false;
        };
        let first = self.fade_out().mul_f32(leaving.from.backdrop);
        let tail = if leaving.to_cell {
            self.grow_time()
        } else {
            self.fade_out()
        };
        now.saturating_duration_since(leaving.at) >= first + tail
    }
}

/// The position of the stage among its items, a whole number at rest: it
/// glides to another item over [`SLIDE`] on the standard curve, from where it
/// is when asked again, never from further than one item away.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slide {
    from: f32,
    to: f32,
    start: Option<Instant>,
}

/// One slide from item to item.
pub const SLIDE: Duration = Duration::from_millis(240);

impl Slide {
    pub fn at_rest(index: usize) -> Slide {
        Slide {
            from: index as f32,
            to: index as f32,
            start: None,
        }
    }

    /// The position at `now`.
    pub fn at(&self, now: Instant) -> f32 {
        match self.start {
            Some(start) => {
                let e = ONE_UI.eval(ramp(now.saturating_duration_since(start), SLIDE));
                self.from + (self.to - self.from) * e
            }
            None => self.to,
        }
    }

    /// Glide to `index`; with `reduced` the position jumps.
    pub fn go(&mut self, index: usize, now: Instant, reduced: bool) {
        let to = index as f32;
        let here = self.at(now).clamp(to - 1.0, to + 1.0);
        *self = Slide {
            from: here,
            to,
            start: (!reduced && here != to).then_some(now),
        };
    }

    pub fn moving(&self, now: Instant) -> bool {
        self.start
            .is_some_and(|start| now.saturating_duration_since(start) < SLIDE)
    }
}

#[cfg(test)]
mod tests;
