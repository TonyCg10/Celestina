//! What the media stage needs from no window: the zoom and pan of a picture,
//! the idle clock that hides the chrome, and the grow from a cell to the
//! window.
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

/// The picture growing from its cell to the whole window (and back):
/// the clip's rect and corner radius, on the style's standard curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrowFrom {
    cell: Rect,
    window: Rect,
    duration: Duration,
    start: Option<Instant>,
    reduced: bool,
    from: (Rect, f32),
    toward_window: bool,
}

impl GrowFrom {
    /// The corner radius of the cell's end.
    const CELL_RADIUS: f32 = radius::MD;

    /// At rest on the cell until [`GrowFrom::begin`].
    pub fn new(from: Rect, to: Rect, duration: Duration) -> GrowFrom {
        GrowFrom {
            cell: from,
            window: to,
            duration,
            start: None,
            reduced: false,
            from: (from, Self::CELL_RADIUS),
            toward_window: true,
        }
    }

    /// Starts the grow; with `reduced_motion` it is over at once.
    pub fn begin(&mut self, now: Instant, reduced_motion: bool) {
        self.start = Some(now);
        self.reduced = reduced_motion;
    }

    /// The clip's rect and radius at `now`.
    pub fn at(&self, now: Instant) -> (Rect, f32) {
        let (to, to_radius) = self.target();
        let e = ONE_UI.eval(self.fraction(now));
        let (from, from_radius) = self.from;
        let lerp = |a: f32, b: f32| a + (b - a) * e;
        (
            Rect {
                x: lerp(from.x, to.x),
                y: lerp(from.y, to.y),
                w: lerp(from.w, to.w),
                h: lerp(from.h, to.h),
            },
            lerp(from_radius, to_radius),
        )
    }

    pub fn is_done(&self, now: Instant) -> bool {
        self.fraction(now) >= 1.0
    }

    /// Turns back from where it is, the other way over the same time.
    pub fn reverse(&mut self, now: Instant) {
        self.from = self.at(now);
        self.toward_window = !self.toward_window;
        self.start = Some(now);
    }

    fn target(&self) -> (Rect, f32) {
        if self.toward_window {
            (self.window, 0.0)
        } else {
            (self.cell, Self::CELL_RADIUS)
        }
    }

    fn fraction(&self, now: Instant) -> f32 {
        let Some(start) = self.start else {
            return 0.0;
        };
        if self.reduced || self.duration.is_zero() {
            return 1.0;
        }
        (now.saturating_duration_since(start).as_secs_f32() / self.duration.as_secs_f32())
            .clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests;
