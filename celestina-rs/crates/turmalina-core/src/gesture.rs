//! Gesture recogniser: raw XY deltas while a button is held become press or one of four directions.

/// Raw-XY counts needed to fire at 1000 dpi; scales linearly with dpi.
pub const THRESHOLD_AT_1000_DPI: i32 = 50;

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

    /// The direction, once per press, when the larger axis's sum reaches the threshold.
    /// A tie between axes counts as horizontal.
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
        if big.abs() >= self.threshold {
            self.fired = true;
            Some(dir)
        } else {
            None
        }
    }

    /// `Some(Press)` only when no direction fired during this press.
    pub fn release(&mut self) -> Option<Press> {
        let press = self.down && !self.fired;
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
            (&[(60, 0)], &[Direction::Right], false),
            (&[(-60, 0)], &[Direction::Left], false),
            (&[(0, -60)], &[Direction::Up], false),
            (&[(0, 60)], &[Direction::Down], false),
            (&[(30, 0), (30, 0)], &[Direction::Right], false),
            (&[(40, 55)], &[Direction::Down], false),
            (&[(55, 40)], &[Direction::Right], false),
            (&[(60, 0), (-120, 0), (0, 90)], &[Direction::Right], false),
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
        assert_eq!(r.motion(60, 0), Some(Direction::Right));
        r.release();
        r.press();
        assert_eq!(r.motion(30, 0), None);
        assert_eq!(r.motion(0, -60), Some(Direction::Up));
        assert!(r.release().is_none());
        assert!(r.release().is_none());
        assert_eq!(r.motion(60, 0), None);
    }

    #[test]
    fn threshold_scales_with_dpi() {
        assert_eq!(Recogniser::new(1000).threshold(), 50);
        assert_eq!(Recogniser::new(2000).threshold(), 100);
        assert_eq!(Recogniser::new(500).threshold(), 25);
        assert_eq!(Recogniser::new(8000).threshold(), 400);
        assert_eq!(Recogniser::new(1).threshold(), 1);
        let mut r = Recogniser::new(2000);
        r.press();
        assert_eq!(r.motion(60, 0), None);
        assert_eq!(r.motion(60, 0), Some(Direction::Right));
        r.release();
        r.set_dpi(500);
        r.press();
        assert_eq!(r.motion(26, 0), Some(Direction::Right));
    }
}
