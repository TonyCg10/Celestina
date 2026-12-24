//! Gesture recogniser: raw XY deltas while a button is held become press or one of four directions.

/// Raw-XY counts needed to fire at 1000 dpi, about 6 mm of travel; scales
/// linearly with dpi.
pub const THRESHOLD_AT_1000_DPI: i32 = 236;

/// Screen coordinates as HID++ reports them: `Up` is negative `dy`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Up,
    Down,
    Left,
    Right,
}

/// A release with no direction fired.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press;

#[derive(Debug, Clone)]
pub struct Recogniser {
    threshold: i32,
    x: i32,
    y: i32,
    down: bool,
    fired: bool,
}

fn threshold_for(dpi: u16) -> i32 {
    let dpi = if dpi == 0 { 1000 } else { i32::from(dpi) };
    (THRESHOLD_AT_1000_DPI * dpi / 1000).max(1)
}

impl Recogniser {
    pub fn new(dpi: u16) -> Recogniser {
        Recogniser {
            threshold: threshold_for(dpi),
            x: 0,
            y: 0,
            down: false,
            fired: false,
        }
    }

    pub fn threshold(&self) -> i32 {
        self.threshold
    }

    /// Takes effect at the next `press`.
    pub fn set_dpi(&mut self, dpi: u16) {
        self.threshold = threshold_for(dpi);
    }

    pub fn press(&mut self) {
        self.x = 0;
        self.y = 0;
        self.down = true;
        self.fired = false;
    }

    /// The direction, once per press, when the larger axis's sum reaches the
    /// threshold and is at least twice the other: a diagonal fires nothing.
    pub fn motion(&mut self, dx: i16, dy: i16) -> Option<Direction> {
        if !self.down || self.fired {
            return None;
        }
        self.x = self.x.saturating_add(i32::from(dx));
        self.y = self.y.saturating_add(i32::from(dy));
        let horizontal = self.x.abs() >= self.y.abs();
        let (big, dir) = if horizontal {
            (
                self.x,
                if self.x >= 0 {
                    Direction::Right
                } else {
                    Direction::Left
                },
            )
        } else {
            (
                self.y,
                if self.y >= 0 {
                    Direction::Down
                } else {
                    Direction::Up
                },
            )
        };
        let small = if horizontal { self.y } else { self.x };
        if big.abs() >= self.threshold && big.abs() >= small.abs().saturating_mul(2) {
            self.fired = true;
            Some(dir)
        } else {
            None
        }
    }

    /// `Some(Press)` only when no direction fired and the pointer stayed
    /// within half the threshold on both axes.
    pub fn release(&mut self) -> Option<Press> {
        let still = self.x.abs().max(self.y.abs()) <= self.threshold / 2;
        let press = self.down && !self.fired && still;
        self.down = false;
        self.fired = false;
        self.x = 0;
        self.y = 0;
        press.then_some(Press)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gesture_table() {
        // (motions, expected fired directions, release is a press)
        type Row = (&'static [(i16, i16)], &'static [Direction], bool);
        let rows: &[Row] = &[
            (&[], &[], true),
            (&[(10, 5)], &[], true),
            // A slip under half the threshold is still a press.
            (&[(110, 0)], &[], true),
            (&[(60, 0)], &[], true),
            (&[(240, 0)], &[Direction::Right], false),
            (&[(-240, 0)], &[Direction::Left], false),
            (&[(0, -240)], &[Direction::Up], false),
            (&[(0, 240)], &[Direction::Down], false),
            (&[(120, 0), (120, 0)], &[Direction::Right], false),
            (&[(100, 240)], &[Direction::Down], false),
            (&[(240, 100)], &[Direction::Right], false),
            // A diagonal fires nothing, and having moved it is no press.
            (&[(240, 200)], &[], false),
            (&[(200, 0)], &[], false),
            (&[(240, 0), (-480, 0), (0, 360)], &[Direction::Right], false),
        ];
        for (motions, want, press) in rows {
            let mut r = Recogniser::new(1000);
            r.press();
            let got: Vec<Direction> = motions
                .iter()
                .filter_map(|(dx, dy)| r.motion(*dx, *dy))
                .collect();
            assert_eq!(&got, want, "{motions:?}");
            assert_eq!(r.release().is_some(), *press, "{motions:?}");
        }
        // release resets: the next press starts from zero and fires again
        let mut r = Recogniser::new(1000);
        r.press();
        assert_eq!(r.motion(240, 0), Some(Direction::Right));
        r.release();
        r.press();
        assert_eq!(r.motion(30, 0), None);
        assert_eq!(r.motion(0, -240), Some(Direction::Up));
        assert!(r.release().is_none());
        assert!(r.release().is_none());
        assert_eq!(r.motion(240, 0), None);
    }

    #[test]
    fn threshold_scales_with_dpi() {
        assert_eq!(Recogniser::new(1000).threshold(), 236);
        assert_eq!(Recogniser::new(1600).threshold(), 377);
        assert_eq!(Recogniser::new(2000).threshold(), 472);
        assert_eq!(Recogniser::new(500).threshold(), 118);
        assert_eq!(Recogniser::new(1).threshold(), 1);
        let mut still = Recogniser::new(1);
        still.press();
        assert!(still.release().is_some(), "a click is a press at any dpi");
        let mut r = Recogniser::new(2000);
        r.press();
        assert_eq!(r.motion(240, 0), None);
        assert_eq!(r.motion(240, 0), Some(Direction::Right));
        r.release();
        r.set_dpi(500);
        r.press();
        assert_eq!(r.motion(118, 0), Some(Direction::Right));
    }
}
