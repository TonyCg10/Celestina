//! The trim's track: the time-to-x map, the twelve stills, the dimmed ends,
//! the handles and the playhead, in the track's own px.

use std::time::Duration;

use celestina_paint::Rect;

/// How many stills the track shows, at even times.
pub const STILLS: usize = 12;
/// The track's height, a handle's width and the outside's dim. Token
/// candidates.
pub const TRACK_HEIGHT: f32 = 52.0;
pub const HANDLE: f32 = 14.0;
pub const DIM: f32 = 0.45;
/// The span's frame, the playhead's width and how far it passes the track.
pub const FRAME_BORDER: f32 = 3.0;
pub const PLAYHEAD: f32 = 2.0;
pub const PLAYHEAD_OVERSHOOT: f32 = 8.0;
/// The grip on a handle.
pub const GRIP: (f32, f32) = (3.0, 16.0);

/// The track over a film `length` long, `width` px wide with a handle's room
/// at each end.
#[derive(Clone, Copy, Debug)]
pub struct Geometry {
    width: f32,
    length: Duration,
}

impl Geometry {
    pub fn new(width: f32, length: Duration) -> Geometry {
        Geometry {
            width: width.max(2.0 * HANDLE + 1.0),
            length,
        }
    }

    pub fn width(&self) -> f32 {
        self.width
    }

    /// The width the film's time runs along.
    pub fn inner(&self) -> f32 {
        self.width - 2.0 * HANDLE
    }

    pub fn x_of(&self, time: Duration) -> f32 {
        if self.length.is_zero() {
            return HANDLE;
        }
        let share = (time.as_secs_f64() / self.length.as_secs_f64()).clamp(0.0, 1.0);
        HANDLE + self.inner() * share as f32
    }

    pub fn time_at(&self, x: f32) -> Duration {
        let share = f64::from(((x - HANDLE) / self.inner()).clamp(0.0, 1.0));
        Duration::from_secs_f64(self.length.as_secs_f64() * share)
    }

    /// The start handle sits just before the span, the end handle just after.
    pub fn start_handle(&self, start: Duration) -> Rect {
        Rect {
            x: self.x_of(start) - HANDLE,
            y: 0.0,
            w: HANDLE,
            h: TRACK_HEIGHT,
        }
    }

    pub fn end_handle(&self, end: Duration) -> Rect {
        Rect {
            x: self.x_of(end),
            y: 0.0,
            w: HANDLE,
            h: TRACK_HEIGHT,
        }
    }

    pub fn still(&self, index: usize) -> Rect {
        let each = self.inner() / STILLS as f32;
        Rect {
            x: HANDLE + each * index as f32,
            y: 0.0,
            w: each,
            h: TRACK_HEIGHT,
        }
    }

    /// The parts outside the kept span, which dim.
    pub fn dims(&self, start: Duration, end: Duration) -> (Option<Rect>, Option<Rect>) {
        let (from, to) = (self.x_of(start), self.x_of(end));
        let (first, last) = (self.x_of(Duration::ZERO), self.x_of(self.length));
        let part = |x0: f32, x1: f32| {
            (x1 - x0 > 0.5).then_some(Rect {
                x: x0,
                y: 0.0,
                w: x1 - x0,
                h: TRACK_HEIGHT,
            })
        };
        (part(first, from), part(to, last))
    }

    pub fn playhead(&self, time: Duration) -> Rect {
        Rect {
            x: self.x_of(time) - PLAYHEAD / 2.0,
            y: -PLAYHEAD_OVERSHOOT,
            w: PLAYHEAD,
            h: TRACK_HEIGHT + 2.0 * PLAYHEAD_OVERSHOOT,
        }
    }
}
