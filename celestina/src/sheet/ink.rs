//! The ink of an opening menu's bare text, dark over a light background and
//! the theme's white over a dark one: what was asked, awaited and answered.

use std::time::{Duration, Instant};

use celestina_paint::{ratio, Color, Rect};
use celestina_tokens::material::bare::INK_ON_LIGHT;

use super::shots::next_opening;
use crate::capture::ink::LumaGrid;

/// How long bare text waits for its grid before it shows white. It covers
/// the capture's own deadline and ends well inside the growth of a menu
/// (290 ms) and of the page (220 ms) at the normal speed.
pub const INK_WAIT: Duration = Duration::from_millis(120);

/// The ink of one opening of a menu or of the Island's page. It belongs to
/// what it colours and goes with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MenuInk(State);

#[derive(Clone, Debug, Default, PartialEq)]
enum State {
    /// No bare text has shown yet.
    #[default]
    Unasked,
    Waiting {
        opening: u64,
        until: Instant,
    },
    /// The grid, and the share of its light the text's shadow takes away.
    Known(LumaGrid, f32),
    /// No grid came: white, so the text never stays invisible.
    White,
}

impl MenuInk {
    #[must_use]
    pub fn is_unasked(&self) -> bool {
        self.0 == State::Unasked
    }

    #[must_use]
    pub fn is_waiting(&self) -> bool {
        matches!(self.0, State::Waiting { .. })
    }

    /// Starts the wait at `now`; the number the answer must carry.
    pub fn ask(&mut self, now: Instant) -> u64 {
        let opening = next_opening();
        self.0 = State::Waiting {
            opening,
            until: now + INK_WAIT,
        };
        opening
    }

    /// Takes the answer to `opening`, `None` for a failure, with the
    /// strength of the shadow the material's halo casts. `false`, and
    /// nothing changes, when it is not the one awaited.
    pub fn answer(&mut self, opening: u64, grid: Option<&LumaGrid>, shadow: f32) -> bool {
        let awaited = matches!(self.0, State::Waiting { opening: of, .. } if of == opening);
        if awaited {
            self.0 = grid.map_or(State::White, |grid| State::Known(grid.clone(), shadow));
        }
        awaited
    }

    /// Gives up a wait that is over at `now`.
    pub fn expire(&mut self, now: Instant) {
        if matches!(self.0, State::Waiting { until, .. } if now >= until) {
            self.0 = State::White;
        }
    }

    /// The menu starts to close: text still waiting does not show any more,
    /// text already shown keeps its ink until it has gone.
    pub fn close(&mut self) {
        if self.is_waiting() {
            self.0 = State::Unasked;
        }
    }

    /// The ink over the text at `rect`, in the output's logical px: `None`
    /// while the text does not show, else the colour that replaces the
    /// theme's own, if any.
    #[must_use]
    pub fn over(&self, rect: Rect) -> Option<Option<Color>> {
        let light = match &self.0 {
            State::Unasked | State::Waiting { .. } => return None,
            State::Known(grid, shadow) => dark_reads_better(grid.mean(rect), *shadow),
            State::White => false,
        };
        let dark = INK_ON_LIGHT;
        Some(light.then_some(Color(dark.r, dark.g, dark.b, dark.a)))
    }
}

/// Whether the dark ink stands out more than white, by WCAG contrast, over a
/// background of `mean` luminance darkened by the text's shadow; a tie is
/// white.
fn dark_reads_better(mean: f32, shadow: f32) -> bool {
    // The cast saturates.
    let grey = (mean * (1.0 - shadow.clamp(0.0, 1.0))).round() as u8;
    let under = [grey; 3];
    let dark = [INK_ON_LIGHT.r, INK_ON_LIGHT.g, INK_ON_LIGHT.b];
    ratio(under, dark) > ratio(under, [u8::MAX; 3])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::ink::InkRegion;
    use celestina_paint::{Role, Theme};

    const AT: Rect = Rect {
        x: 10.0,
        y: 10.0,
        w: 40.0,
        h: 16.0,
    };

    fn grid(luma: u8) -> LumaGrid {
        let region = InkRegion {
            x: 0,
            y: 0,
            w: 80,
            h: 80,
        };
        LumaGrid::of(region, |_, _| luma)
    }

    #[test]
    fn text_shows_only_once_its_ink_is_known() {
        let now = Instant::now();
        let mut ink = MenuInk::default();
        assert_eq!(ink.over(AT), None);
        let opening = ink.ask(now);
        assert_eq!(ink.over(AT), None);
        assert!(ink.answer(opening, Some(&grid(250)), 0.0));
        assert_eq!(ink.over(AT), Some(Some(Color(16, 18, 24, 1.0))));
        let opening = ink.ask(now);
        assert!(ink.answer(opening, Some(&grid(10)), 0.0));
        assert_eq!(ink.over(AT), Some(None));
    }

    #[test]
    fn a_failure_or_a_wait_that_ends_is_white() {
        let now = Instant::now();
        let mut ink = MenuInk::default();
        let opening = ink.ask(now);
        assert!(ink.answer(opening, None, 0.0));
        assert_eq!(ink.over(AT), Some(None));
        let opening = ink.ask(now);
        ink.expire(now + INK_WAIT - Duration::from_millis(1));
        assert!(ink.is_waiting());
        ink.expire(now + INK_WAIT);
        assert_eq!(ink.over(AT), Some(None));
        assert!(!ink.answer(opening, Some(&grid(250)), 0.0), "too late");
        assert_eq!(ink.over(AT), Some(None));
    }

    #[test]
    fn only_the_awaited_opening_is_answered() {
        let now = Instant::now();
        let mut ink = MenuInk::default();
        let old = ink.ask(now);
        let new = ink.ask(now);
        assert!(!ink.answer(old, Some(&grid(250)), 0.0));
        assert!(ink.is_waiting());
        ink.close();
        assert!(
            !ink.answer(new, Some(&grid(250)), 0.0),
            "it closed meanwhile"
        );
        assert_eq!(ink.over(AT), None);
    }

    #[test]
    fn the_wait_outlasts_the_capture_and_ends_inside_the_opening() {
        use celestina_tokens::generated::motion::{MENU_OPEN_MS, SLOW_MS};
        assert!(INK_WAIT > crate::capture::ink::INK_TIMEOUT);
        let growth = u64::from(MENU_OPEN_MS.min(SLOW_MS));
        assert!(INK_WAIT < Duration::from_millis(growth * 2 / 3));
    }

    #[test]
    fn the_ink_is_the_one_with_the_higher_contrast() {
        assert!(!dark_reads_better(10.0, 0.0), "dark ground: white");
        assert!(dark_reads_better(240.0, 0.0), "light ground: dark");
        let first = (0..=255u8)
            .find(|&l| dark_reads_better(f32::from(l), 0.0))
            .expect("a crossover");
        assert!((110..=130).contains(&first), "{first}");
        let dark = [INK_ON_LIGHT.r, INK_ON_LIGHT.g, INK_ON_LIGHT.b];
        let white = [u8::MAX; 3];
        assert!(ratio([first - 1; 3], white) >= ratio([first - 1; 3], dark));
        assert!(ratio([first; 3], dark) > ratio([first; 3], white));
        // A strong shadow keeps a light ground white.
        assert!(!dark_reads_better(250.0, 0.6));
    }

    /// The roles bare text is written in (labels and notes included) read
    /// over black in the theme's ink and over white in the dark one, which
    /// keeps each role's alpha.
    #[test]
    fn every_bare_role_reads_in_both_inks() {
        let theme = Theme::dark();
        let dark = [INK_ON_LIGHT.r, INK_ON_LIGHT.g, INK_ON_LIGHT.b];
        let over = |ink: [u8; 3], alpha: f32, ground: u8| {
            ink.map(|c| {
                let v = f32::from(c) * alpha + f32::from(ground) * (1.0 - alpha);
                v.round() as u8
            })
        };
        for role in [Role::TextHi, Role::TextLo, Role::TextFaint, Role::Danger] {
            let Color(r, g, b, a) = theme.color(role);
            let own = ratio(over([r, g, b], a, 0), [0; 3]);
            let swapped = ratio(over(dark, a, u8::MAX), [u8::MAX; 3]);
            assert!(own >= 4.5 && swapped >= 4.5, "{role:?}: {own} {swapped}");
        }
    }
}
