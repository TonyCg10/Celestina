//! Gamepad event mapping: D-pad, left stick, buttons to navigation events with key repeat.
//! Pure: the caller injects the clock, nothing here reads the time or a device.

use std::time::{Duration, Instant};

use super::{Dir, PadEvent};

/// First repeat after this long held.
pub const REPEAT_FIRST: Duration = Duration::from_millis(400);
/// Repeats after the first.
pub const REPEAT_EVERY: Duration = Duration::from_millis(80);

// Linux input event codes (`linux/input-event-codes.h`).
pub(super) const BTN_SOUTH: u16 = 0x130;
const BTN_EAST: u16 = 0x131;
const BTN_START: u16 = 0x13b;
pub(super) const BTN_MODE: u16 = 0x13c;
const BTN_DPAD_UP: u16 = 0x220;
const BTN_DPAD_DOWN: u16 = 0x221;
const BTN_DPAD_LEFT: u16 = 0x222;
const BTN_DPAD_RIGHT: u16 = 0x223;
const ABS_X: u16 = 0x00;
const ABS_Y: u16 = 0x01;
const ABS_HAT0X: u16 = 0x10;
const ABS_HAT0Y: u16 = 0x11;

/// Fraction of the axis half-range the stick must leave the centre by.
const DEAD_ZONE: f64 = 0.4;

/// A device event reduced to what the mapper reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raw {
    /// `EV_KEY`: `value` 1 press, 0 release, 2 kernel autorepeat (ignored).
    Key { code: u16, value: i32 },
    /// `EV_ABS`.
    Abs { code: u16, value: i32 },
}

/// Minimum and maximum of an absolute axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AxisRange {
    pub min: i32,
    pub max: i32,
}

impl AxisRange {
    /// -1, 0 or 1 once `value` leaves the dead zone around the centre.
    fn sign(self, value: i32) -> i32 {
        let centre = (f64::from(self.min) + f64::from(self.max)) / 2.0;
        let half = (f64::from(self.max) - f64::from(self.min)) / 2.0;
        if half <= 0.0 {
            return 0;
        }
        let offset = (f64::from(value) - centre) / half;
        if offset > DEAD_ZONE {
            1
        } else if offset < -DEAD_ZONE {
            -1
        } else {
            0
        }
    }
}

/// Per-device state: held directions and the repeat clock.
#[derive(Debug)]
pub struct Mapper {
    x_range: AxisRange,
    y_range: AxisRange,
    pad: [bool; 4],
    hat: (i32, i32),
    stick: (i32, i32),
    held: Option<Dir>,
    next_repeat: Option<Instant>,
}

impl Mapper {
    /// `x_range` and `y_range` are the ranges of `ABS_X` and `ABS_Y`.
    pub fn new(x_range: AxisRange, y_range: AxisRange) -> Self {
        Self {
            x_range,
            y_range,
            pad: [false; 4],
            hat: (0, 0),
            stick: (0, 0),
            held: None,
            next_repeat: None,
        }
    }

    /// Feeds one event; returns what it produces now.
    pub fn feed(&mut self, raw: Raw, now: Instant) -> Vec<PadEvent> {
        match raw {
            Raw::Key { code, value } => self.key(code, value, now),
            Raw::Abs { code, value } => {
                match code {
                    ABS_HAT0X => self.hat.0 = value.signum(),
                    ABS_HAT0Y => self.hat.1 = value.signum(),
                    ABS_X => self.stick.0 = self.x_range.sign(value),
                    ABS_Y => self.stick.1 = self.y_range.sign(value),
                    _ => return Vec::new(),
                }
                self.refresh(now)
            }
        }
    }

    /// Repeats due at `now`.
    pub fn tick(&mut self, now: Instant) -> Vec<PadEvent> {
        match (self.held, self.next_repeat) {
            (Some(dir), Some(due)) if due <= now => {
                self.next_repeat = Some(now + REPEAT_EVERY);
                vec![PadEvent::Nav(dir)]
            }
            _ => Vec::new(),
        }
    }

    /// When the next repeat is due, if a direction is held.
    pub fn next_deadline(&self) -> Option<Instant> {
        self.next_repeat
    }

    fn key(&mut self, code: u16, value: i32, now: Instant) -> Vec<PadEvent> {
        let down = match value {
            1 => true,
            0 => false,
            _ => return Vec::new(),
        };
        let slot = match code {
            BTN_DPAD_UP => Some(0),
            BTN_DPAD_DOWN => Some(1),
            BTN_DPAD_LEFT => Some(2),
            BTN_DPAD_RIGHT => Some(3),
            _ => None,
        };
        if let Some(slot) = slot {
            self.pad[slot] = down;
            return self.refresh(now);
        }
        if !down {
            return Vec::new();
        }
        match code {
            BTN_SOUTH => vec![PadEvent::Accept],
            BTN_EAST => vec![PadEvent::Back],
            BTN_START => vec![PadEvent::Menu],
            BTN_MODE => vec![PadEvent::Guide],
            _ => Vec::new(),
        }
    }

    /// The direction in force: D-pad buttons, then hat, then stick.
    fn active(&self) -> Option<Dir> {
        const ORDER: [Dir; 4] = [Dir::Up, Dir::Down, Dir::Left, Dir::Right];
        if let Some(i) = self.pad.iter().position(|&held| held) {
            return Some(ORDER[i]);
        }
        let (hx, hy) = self.hat;
        if hx != 0 || hy != 0 {
            return Some(dominant(hx, hy));
        }
        let (sx, sy) = self.stick;
        if sx != 0 || sy != 0 {
            return Some(dominant(sx, sy));
        }
        None
    }

    fn refresh(&mut self, now: Instant) -> Vec<PadEvent> {
        let active = self.active();
        if active == self.held {
            return Vec::new();
        }
        self.held = active;
        match active {
            Some(dir) => {
                self.next_repeat = Some(now + REPEAT_FIRST);
                vec![PadEvent::Nav(dir)]
            }
            None => {
                self.next_repeat = None;
                Vec::new()
            }
        }
    }
}

/// Vertical wins a diagonal, as a menu list expects.
fn dominant(x: i32, y: i32) -> Dir {
    match (x, y) {
        (_, -1) => Dir::Up,
        (_, 1) => Dir::Down,
        (-1, _) => Dir::Left,
        _ => Dir::Right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RANGE: AxisRange = AxisRange {
        min: -32768,
        max: 32767,
    };

    fn mapper() -> Mapper {
        Mapper::new(RANGE, RANGE)
    }

    fn ms(t0: Instant, n: u64) -> Instant {
        t0 + Duration::from_millis(n)
    }

    #[test]
    fn codes_match_evdev() {
        assert_eq!(BTN_SOUTH, evdev::KeyCode::BTN_SOUTH.code());
        assert_eq!(BTN_EAST, evdev::KeyCode::BTN_EAST.code());
        assert_eq!(BTN_START, evdev::KeyCode::BTN_START.code());
        assert_eq!(BTN_MODE, evdev::KeyCode::BTN_MODE.code());
        assert_eq!(BTN_DPAD_UP, evdev::KeyCode::BTN_DPAD_UP.code());
        assert_eq!(BTN_DPAD_RIGHT, evdev::KeyCode::BTN_DPAD_RIGHT.code());
        assert_eq!(ABS_HAT0X, evdev::AbsoluteAxisCode::ABS_HAT0X.0);
        assert_eq!(ABS_HAT0Y, evdev::AbsoluteAxisCode::ABS_HAT0Y.0);
        assert_eq!(ABS_Y, evdev::AbsoluteAxisCode::ABS_Y.0);
    }

    #[test]
    fn dpad_maps_to_nav() {
        let t = Instant::now();
        let mut m = mapper();
        assert_eq!(
            m.feed(
                Raw::Key {
                    code: BTN_DPAD_LEFT,
                    value: 1
                },
                t
            ),
            vec![PadEvent::Nav(Dir::Left)]
        );
        m.feed(
            Raw::Key {
                code: BTN_DPAD_LEFT,
                value: 0,
            },
            t,
        );
        assert_eq!(
            m.feed(
                Raw::Abs {
                    code: ABS_HAT0Y,
                    value: -1
                },
                t
            ),
            vec![PadEvent::Nav(Dir::Up)]
        );
        m.feed(
            Raw::Abs {
                code: ABS_HAT0Y,
                value: 0,
            },
            t,
        );
        assert_eq!(
            m.feed(
                Raw::Abs {
                    code: ABS_HAT0X,
                    value: 1
                },
                t
            ),
            vec![PadEvent::Nav(Dir::Right)]
        );
        m.feed(
            Raw::Abs {
                code: ABS_HAT0X,
                value: 0,
            },
            t,
        );
        assert_eq!(
            m.feed(
                Raw::Key {
                    code: BTN_SOUTH,
                    value: 1
                },
                t
            ),
            vec![PadEvent::Accept]
        );
        assert_eq!(
            m.feed(
                Raw::Key {
                    code: BTN_EAST,
                    value: 1
                },
                t
            ),
            vec![PadEvent::Back]
        );
        assert_eq!(
            m.feed(
                Raw::Key {
                    code: BTN_START,
                    value: 1
                },
                t
            ),
            vec![PadEvent::Menu]
        );
        assert!(m
            .feed(
                Raw::Key {
                    code: BTN_SOUTH,
                    value: 0
                },
                t
            )
            .is_empty());
        assert!(m
            .feed(
                Raw::Key {
                    code: BTN_SOUTH,
                    value: 2
                },
                t
            )
            .is_empty());
    }

    #[test]
    fn stick_dead_zone() {
        let t = Instant::now();
        let mut m = mapper();
        // 30 % of the range: inside the dead zone.
        assert!(m
            .feed(
                Raw::Abs {
                    code: ABS_X,
                    value: 9_800
                },
                t
            )
            .is_empty());
        assert_eq!(m.next_deadline(), None);
        // 50 %: out.
        assert_eq!(
            m.feed(
                Raw::Abs {
                    code: ABS_X,
                    value: 16_400
                },
                t
            ),
            vec![PadEvent::Nav(Dir::Right)]
        );
        m.feed(
            Raw::Abs {
                code: ABS_X,
                value: 0,
            },
            t,
        );
        assert_eq!(
            m.feed(
                Raw::Abs {
                    code: ABS_Y,
                    value: -20_000
                },
                t
            ),
            vec![PadEvent::Nav(Dir::Up)]
        );
    }

    #[test]
    fn held_direction_repeats_400_then_80() {
        let t = Instant::now();
        let mut m = mapper();
        m.feed(
            Raw::Key {
                code: BTN_DPAD_DOWN,
                value: 1,
            },
            t,
        );
        assert_eq!(m.next_deadline(), Some(ms(t, 400)));
        assert!(m.tick(ms(t, 399)).is_empty());
        assert_eq!(m.tick(ms(t, 400)), vec![PadEvent::Nav(Dir::Down)]);
        assert_eq!(m.next_deadline(), Some(ms(t, 480)));
        assert!(m.tick(ms(t, 479)).is_empty());
        assert_eq!(m.tick(ms(t, 480)), vec![PadEvent::Nav(Dir::Down)]);
        assert_eq!(m.next_deadline(), Some(ms(t, 560)));
    }

    #[test]
    fn btn_mode_is_guide() {
        let t = Instant::now();
        let mut m = mapper();
        assert_eq!(
            m.feed(
                Raw::Key {
                    code: BTN_MODE,
                    value: 1
                },
                t
            ),
            vec![PadEvent::Guide]
        );
        assert_eq!(m.next_deadline(), None);
        assert!(m.tick(ms(t, 1000)).is_empty());
        assert!(m
            .feed(
                Raw::Key {
                    code: BTN_MODE,
                    value: 0
                },
                t
            )
            .is_empty());
    }

    #[test]
    fn release_stops_repeat() {
        let t = Instant::now();
        let mut m = mapper();
        m.feed(
            Raw::Key {
                code: BTN_DPAD_UP,
                value: 1,
            },
            t,
        );
        assert!(m
            .feed(
                Raw::Key {
                    code: BTN_DPAD_UP,
                    value: 0
                },
                ms(t, 100)
            )
            .is_empty());
        assert_eq!(m.next_deadline(), None);
        assert!(m.tick(ms(t, 1000)).is_empty());
    }
}
