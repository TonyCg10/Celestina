//! Mouse gestures with the right button held over a page: the path, the gesture it spells, and which button events the page gets. The page takes no part (design, function 8).

/// Travel from the press that makes it a gesture, in px of the page area.
pub const ARM_TRAVEL: f32 = 16.0;
/// Travel between two readings of the direction.
const STEP: f32 = 16.0;
/// How much the longer axis must beat the other: a reading near 45 degrees
/// says nothing, so a rounded corner adds no turn of its own.
const DOMINANCE: f32 = 1.5;
/// The least reach of each arm of a chevron towards its tip, and its least run.
const CHEVRON: f32 = 32.0;
/// The least height of an arm for its width: a flat there-and-back is no `>`.
const SLANT: f32 = 0.35;
/// The most: a long downward stroke that bows is no `>`.
const STEEP: f32 = 2.5;
/// The most one arm may reach beyond the other.
const LOPSIDED: f32 = 2.0;
/// The least travel between two points kept of the trail, and the most kept.
const TRAIL_STEP: f32 = 3.0;
const TRAIL_MAX: usize = 512;
/// One more direction than the longest gesture: enough to spell none.
const DIRECTIONS: usize = 3;
/// Linux button codes: `BTN_LEFT` is the first mouse button.
const BTN_FIRST: u32 = 0x110;
pub const BTN_RIGHT: u32 = 0x111;

/// What a gesture asks of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Back,
    Forward,
    Reload,
    NewTab,
    CloseTab,
    /// `>`: the page's own next page.
    NextPage,
    /// `<`: the page's own previous page.
    PrevPage,
    /// `v`: the page's own "load more".
    LoadMore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Direction {
    Left,
    Right,
    Up,
    Down,
}

/// The path of one held right press.
#[derive(Clone, Debug)]
pub struct Stroke {
    origin: (f32, f32),
    /// Where the direction was last read.
    anchor: (f32, f32),
    trail: Vec<(f32, f32)>,
    directions: Vec<Direction>,
    armed: bool,
}

fn apart(a: (f32, f32), b: (f32, f32)) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}

impl Stroke {
    pub fn new(x: f32, y: f32) -> Self {
        Self {
            origin: (x, y),
            anchor: (x, y),
            trail: vec![(x, y)],
            directions: Vec::new(),
            armed: false,
        }
    }

    pub fn move_to(&mut self, x: f32, y: f32) {
        let to = (x, y);
        self.armed |= apart(self.origin, to) >= ARM_TRAVEL;
        if self
            .trail
            .last()
            .is_none_or(|at| apart(*at, to) >= TRAIL_STEP)
        {
            // Full: every other point goes, so the whole path stays drawn.
            if self.trail.len() >= TRAIL_MAX {
                let mut at = 0;
                self.trail.retain(|_| {
                    at += 1;
                    at % 2 == 1
                });
            }
            self.trail.push(to);
        }
        let (dx, dy) = (x - self.anchor.0, y - self.anchor.1);
        if dx.abs().max(dy.abs()) < STEP {
            return;
        }
        self.anchor = to;
        let read = if dx.abs() >= DOMINANCE * dy.abs() {
            if dx < 0.0 {
                Direction::Left
            } else {
                Direction::Right
            }
        } else if dy.abs() >= DOMINANCE * dx.abs() {
            if dy < 0.0 {
                Direction::Up
            } else {
                Direction::Down
            }
        } else {
            return;
        };
        if self.directions.len() < DIRECTIONS && self.directions.last() != Some(&read) {
            self.directions.push(read);
        }
    }

    /// Out to a tip half way and back: `>` or `<` sideways, drawn down or
    /// up, and `v`, drawn either way across.
    fn chevron(&self) -> Option<Gesture> {
        [
            (false, 1.0, Gesture::NextPage),
            (false, -1.0, Gesture::PrevPage),
            (true, 1.0, Gesture::LoadMore),
        ]
        .into_iter()
        .find_map(|(turned, side, gesture)| self.tipped(turned, side).then_some(gesture))
    }

    /// Whether the path's tip points towards `side` of x, or of y when
    /// `turned`, the run going along the other axis.
    fn tipped(&self, turned: bool, side: f32) -> bool {
        // `.0` is the axis of the tip, `.1` that of the run.
        let axes = |(x, y): (f32, f32)| if turned { (y, x) } else { (x, y) };
        let mut points = self.trail.iter().copied().map(axes);
        let (Some(first), Some(&last)) = (points.next(), self.trail.last()) else {
            return false;
        };
        let last = axes(last);
        let run = last.1 - first.1;
        if run.abs() < CHEVRON {
            return false;
        }
        let Some(tip) = self
            .trail
            .iter()
            .copied()
            .map(axes)
            .max_by(|a, b| (a.0 * side).total_cmp(&(b.0 * side)))
        else {
            return false;
        };
        let half = (tip.1 - first.1) / run;
        let reach = |from: (f32, f32)| (tip.0 - from.0) * side;
        let arm = |from: (f32, f32)| {
            let (deep, along) = (reach(from), (tip.1 - from.1).abs());
            deep >= CHEVRON && (SLANT * deep..=STEEP * deep).contains(&along)
        };
        let even = reach(first).max(reach(last)) <= LOPSIDED * reach(first).min(reach(last));
        (0.25..=0.75).contains(&half) && even && arm(first) && arm(last)
    }

    /// Whether it travelled far enough to be a gesture and no click.
    pub fn armed(&self) -> bool {
        self.armed
    }

    /// Where the button was pressed.
    pub fn origin(&self) -> (f32, f32) {
        self.origin
    }

    /// The points of the path so far, the press first.
    pub fn trail(&self) -> &[(f32, f32)] {
        &self.trail
    }

    /// What the path spells now; `None` for a path with no action.
    pub fn gesture(&self) -> Option<Gesture> {
        use Direction::{Down, Left, Right, Up};
        // Its slants read as no direction, or as one: the shape goes first.
        if let Some(chevron) = self.chevron() {
            return Some(chevron);
        }
        Some(match self.directions.as_slice() {
            [Left] => Gesture::Back,
            [Right] => Gesture::Forward,
            [Up, Down] => Gesture::Reload,
            [Down] => Gesture::NewTab,
            [Down, Right] => Gesture::CloseTab,
            _ => return None,
        })
    }
}

/// What the window does with one button event of the page area.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Verdict {
    /// It is the page's.
    Page,
    /// The page does not get it.
    Held,
    /// The held press was a click after all: the page gets the press and the
    /// release now, both where it was pressed.
    Click { x: f32, y: f32 },
    /// A gesture ended; `None`: a path with no action.
    Gesture(Option<Gesture>),
}

/// The right button over one window's page, from press to release.
#[derive(Debug, Default)]
pub struct Gestures {
    stroke: Option<Stroke>,
    /// A held press was given up: its release is not the page's.
    void: bool,
    /// The buttons the page has down, and those taken while a gesture was
    /// drawn, as bits from `BTN_FIRST`.
    down: u8,
    eaten: u8,
    /// Escape gave a press up: its repeats and release are not the page's.
    escaped: bool,
}

fn bit(button: u32) -> u8 {
    match button.checked_sub(BTN_FIRST) {
        Some(at @ 0..=7) => 1 << at,
        _ => 0,
    }
}

impl Gestures {
    /// A button went down at `(x, y)`. `may_start`: a right press here and
    /// now may become a gesture.
    pub fn press(&mut self, button: u32, x: f32, y: f32, may_start: bool) -> Verdict {
        let bit = bit(button);
        self.eaten &= !bit;
        if button == BTN_RIGHT {
            self.void = false;
            // With another button down this is a chord or a drag, the page's.
            self.stroke = (may_start && self.down == 0).then(|| Stroke::new(x, y));
            return match self.stroke {
                Some(_) => Verdict::Held,
                None => Verdict::Page,
            };
        }
        // Another button gives the held press up. Over a drawn gesture it
        // only does that; before one it works as ever.
        if let Some(stroke) = self.stroke.take() {
            self.void = true;
            if stroke.armed() {
                self.eaten |= bit;
                return Verdict::Held;
            }
        }
        self.down |= bit;
        Verdict::Page
    }

    pub fn release(&mut self, button: u32, x: f32, y: f32) -> Verdict {
        let bit = bit(button);
        if button == BTN_RIGHT {
            if std::mem::take(&mut self.void) {
                return Verdict::Held;
            }
            let Some(mut stroke) = self.stroke.take() else {
                return Verdict::Page;
            };
            stroke.move_to(x, y);
            let (x, y) = stroke.origin();
            return if stroke.armed() {
                Verdict::Gesture(stroke.gesture())
            } else {
                Verdict::Click { x, y }
            };
        }
        if self.eaten & bit != 0 {
            self.eaten &= !bit;
            return Verdict::Held;
        }
        self.down &= !bit;
        Verdict::Page
    }

    /// The pointer moved; `true` while a press is held, whose page sees no
    /// movement either.
    pub fn motion(&mut self, x: f32, y: f32) -> bool {
        let Some(stroke) = &mut self.stroke else {
            return false;
        };
        stroke.move_to(x, y);
        true
    }

    /// The path of the held press, once it is a gesture.
    pub fn drawing(&self) -> Option<&Stroke> {
        self.stroke.as_ref().filter(|stroke| stroke.armed())
    }

    pub fn holding(&self) -> bool {
        self.stroke.is_some()
    }

    /// Gives the held press up: nothing happens and its release is not the
    /// page's. `true` when there was one.
    pub fn cancel(&mut self) -> bool {
        let held = self.stroke.take().is_some();
        self.void |= held;
        held
    }

    /// Escape, which the page does not get when it gave a press up.
    pub fn escape(&mut self) -> bool {
        let held = self.cancel();
        self.escaped |= held;
        held
    }

    /// Whether this Escape event is what is left of one [`Self::escape`] took.
    pub fn takes_escape(&mut self, pressed: bool, repeat: bool) -> bool {
        if !self.escaped {
            return false;
        }
        // A new press is a new Escape: the release of the other was lost.
        self.escaped = pressed && repeat;
        !pressed || repeat
    }

    /// The keyboard left the page: releases may never come.
    pub fn lost(&mut self) -> bool {
        self.down = 0;
        self.eaten = 0;
        self.escaped = false;
        self.cancel()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: u32 = 0x110;

    /// A right press at (100, 100) taken through `legs`, a few px at a time.
    fn drawn(legs: &[(f32, f32)]) -> Verdict {
        let mut gestures = Gestures::default();
        assert_eq!(gestures.press(BTN_RIGHT, 100.0, 100.0, true), Verdict::Held);
        let mut at = (100.0, 100.0);
        for (dx, dy) in legs {
            for _ in 0..20 {
                at = (at.0 + dx / 20.0, at.1 + dy / 20.0);
                assert!(gestures.motion(at.0, at.1));
            }
        }
        gestures.release(BTN_RIGHT, at.0, at.1)
    }

    #[test]
    fn short_travel_is_a_click() {
        assert_eq!(drawn(&[]), Verdict::Click { x: 100.0, y: 100.0 });
        assert_eq!(
            drawn(&[(-11.0, 11.0)]),
            Verdict::Click { x: 100.0, y: 100.0 }
        );
        // Back and forth adds no travel.
        assert_eq!(
            drawn(&[(10.0, 0.0), (-20.0, 0.0), (10.0, 0.0)]),
            Verdict::Click { x: 100.0, y: 100.0 }
        );
        assert_eq!(
            drawn(&[(0.0, 16.0)]),
            Verdict::Gesture(Some(Gesture::NewTab))
        );
        // A release far off with no movement heard is no click either.
        let mut gestures = Gestures::default();
        gestures.press(BTN_RIGHT, 0.0, 0.0, true);
        assert_eq!(
            gestures.release(BTN_RIGHT, 80.0, 0.0),
            Verdict::Gesture(Some(Gesture::Forward))
        );
    }

    #[test]
    fn the_five_gestures() {
        let cases = [
            (vec![(-200.0, 8.0)], Some(Gesture::Back)),
            (vec![(200.0, -20.0)], Some(Gesture::Forward)),
            (vec![(0.0, -120.0), (4.0, 120.0)], Some(Gesture::Reload)),
            (vec![(6.0, 120.0)], Some(Gesture::NewTab)),
            // Bowed or leaning strokes are no `>`.
            (vec![(35.0, 125.0), (-35.0, 125.0)], Some(Gesture::NewTab)),
            (vec![(-40.0, 200.0), (40.0, 200.0)], Some(Gesture::NewTab)),
            (vec![(-35.0, 70.0), (150.0, 60.0)], Some(Gesture::CloseTab)),
            (vec![(-35.0, 90.0), (130.0, 48.0)], Some(Gesture::CloseTab)),
            (vec![(0.0, 120.0), (120.0, 0.0)], Some(Gesture::CloseTab)),
            // A rounded corner adds no turn.
            (
                vec![(0.0, 90.0), (20.0, 20.0), (90.0, 0.0)],
                Some(Gesture::CloseTab),
            ),
            // Bowed sideways strokes are no `v`.
            (vec![(-100.0, 35.0), (-100.0, -35.0)], Some(Gesture::Back)),
            (vec![(100.0, 35.0), (100.0, -35.0)], Some(Gesture::Forward)),
            (vec![(0.0, -120.0)], None),
            (vec![(120.0, 120.0)], None),
            (vec![(0.0, 120.0), (-120.0, 0.0)], None),
            (vec![(0.0, 120.0), (120.0, 0.0), (0.0, -120.0)], None),
        ];
        for (legs, gesture) in cases {
            assert_eq!(drawn(&legs), Verdict::Gesture(gesture), "{legs:?}");
        }
    }

    #[test]
    fn a_chevron_turns_the_page() {
        let cases = [
            (vec![(80.0, 80.0), (-80.0, 80.0)], Some(Gesture::NextPage)),
            (vec![(-80.0, 80.0), (80.0, 80.0)], Some(Gesture::PrevPage)),
            // `v`, either way.
            (vec![(80.0, 80.0), (80.0, -80.0)], Some(Gesture::LoadMore)),
            (vec![(-80.0, 80.0), (-80.0, -80.0)], Some(Gesture::LoadMore)),
            // Drawn upwards, and wide or tall ones.
            (vec![(80.0, -80.0), (-80.0, -80.0)], Some(Gesture::NextPage)),
            (vec![(100.0, 50.0), (-100.0, 50.0)], Some(Gesture::NextPage)),
            (vec![(-50.0, 110.0), (50.0, 110.0)], Some(Gesture::PrevPage)),
            // There and back flat, and a straight slant, are none.
            (vec![(120.0, 8.0), (-120.0, 8.0)], None),
            (vec![(90.0, 90.0)], None),
        ];
        for (legs, gesture) in cases {
            assert_eq!(drawn(&legs), Verdict::Gesture(gesture), "{legs:?}");
        }
    }

    #[test]
    fn a_right_press_that_may_not_start_is_the_pages() {
        let mut gestures = Gestures::default();
        assert_eq!(gestures.press(BTN_RIGHT, 0.0, 0.0, false), Verdict::Page);
        assert!(!gestures.motion(50.0, 0.0));
        assert_eq!(gestures.release(BTN_RIGHT, 50.0, 0.0), Verdict::Page);
        // With the left button down: a drag or a chord.
        assert_eq!(gestures.press(LEFT, 0.0, 0.0, true), Verdict::Page);
        assert_eq!(gestures.press(BTN_RIGHT, 0.0, 0.0, true), Verdict::Page);
        assert_eq!(gestures.release(BTN_RIGHT, 0.0, 0.0), Verdict::Page);
        assert_eq!(gestures.release(LEFT, 0.0, 0.0), Verdict::Page);
        assert_eq!(gestures.press(BTN_RIGHT, 0.0, 0.0, true), Verdict::Held);
    }

    #[test]
    fn another_button_gives_the_press_up() {
        // Before it is a gesture the other button is the page's.
        let mut gestures = Gestures::default();
        gestures.press(BTN_RIGHT, 0.0, 0.0, true);
        assert_eq!(gestures.press(LEFT, 0.0, 0.0, true), Verdict::Page);
        assert_eq!(gestures.release(LEFT, 0.0, 0.0), Verdict::Page);
        assert_eq!(gestures.release(BTN_RIGHT, 0.0, 0.0), Verdict::Held);
        // Over a drawn one it only cancels.
        gestures.press(BTN_RIGHT, 0.0, 0.0, true);
        gestures.motion(-80.0, 0.0);
        assert_eq!(gestures.press(LEFT, -80.0, 0.0, true), Verdict::Held);
        assert!(gestures.drawing().is_none());
        assert_eq!(gestures.release(BTN_RIGHT, -80.0, 0.0), Verdict::Held);
        assert_eq!(gestures.release(LEFT, -80.0, 0.0), Verdict::Held);
        // A release that never came does not swallow the next one.
        gestures.press(BTN_RIGHT, 0.0, 0.0, true);
        gestures.motion(-80.0, 0.0);
        gestures.press(LEFT, -80.0, 0.0, true);
        assert_eq!(gestures.press(LEFT, 0.0, 0.0, true), Verdict::Page);
        assert_eq!(gestures.release(LEFT, 0.0, 0.0), Verdict::Page);
    }

    #[test]
    fn a_given_up_press_does_nothing_and_escape_stays_berilos() {
        let mut gestures = Gestures::default();
        gestures.press(BTN_RIGHT, 0.0, 0.0, true);
        gestures.motion(-80.0, 0.0);
        assert!(gestures.escape());
        assert!(!gestures.escape());
        assert!(gestures.takes_escape(true, true));
        assert!(gestures.takes_escape(false, false));
        assert!(!gestures.takes_escape(false, false));
        assert!(!gestures.motion(-90.0, 0.0), "the page hovers again");
        assert_eq!(gestures.release(BTN_RIGHT, -90.0, 0.0), Verdict::Held);
        // A release that never came: the next press starts afresh.
        gestures.press(BTN_RIGHT, 0.0, 0.0, true);
        assert!(gestures.lost());
        assert_eq!(gestures.press(BTN_RIGHT, 0.0, 0.0, true), Verdict::Held);
        assert_eq!(
            gestures.release(BTN_RIGHT, 0.0, 0.0),
            Verdict::Click { x: 0.0, y: 0.0 }
        );
    }

    #[test]
    fn a_long_trail_stays_bounded_and_keeps_its_ends() {
        let mut stroke = Stroke::new(0.0, 0.0);
        for at in 1..5000 {
            stroke.move_to(at as f32 * 4.0, 0.0);
        }
        assert!(stroke.trail().len() <= TRAIL_MAX);
        assert_eq!(stroke.trail().first(), Some(&(0.0, 0.0)));
        assert_eq!(stroke.trail().last(), Some(&(4999.0 * 4.0, 0.0)));
        assert_eq!(stroke.gesture(), Some(Gesture::Forward));
    }
}
