//! The location's heading and how it retires: wheel travel with a late
//! return (`siderita-qt-main-window.md` §2).

use std::time::{Duration, Instant};

use celestina_app::{Key, Rect, ViewCx};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, View};

use super::Frame;

/// Wheel travel that retires the heading (1.5 notches; token candidate).
pub const RETIRE_SPAN: f32 = 120.0;
/// Travel past the span, which the person must scroll back before the
/// heading returns (token candidate).
pub const RETURN_DELAY: f32 = 160.0;
/// Time constant of the easing of the shown travel (token candidate): 80 ms
/// settles a flick in about a quarter second, so the heading and the bar
/// glide rather than jump (25 ms read as a cut).
pub const EASE: Duration = Duration::from_millis(80);
/// The heading counts as retired, for the crumb, past this share.
const RETIRED_FROM: f32 = 0.5;
/// Under this distance the easing lands.
const SETTLED: f32 = 0.05;

/// How far the wheel has travelled and how far the heading shows it.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeadingTravel {
    travel: f32,
    shown: f32,
    last: Option<Instant>,
}

impl HeadingTravel {
    /// Feeds a vertical scroll of `dy` px (down is positive); true when the
    /// travel moved. The ceiling is the span plus the return delay.
    pub fn wheel(&mut self, dy: f32) -> bool {
        let before = self.travel;
        self.travel = (self.travel + dy).clamp(0.0, RETIRE_SPAN + RETURN_DELAY);
        self.travel != before
    }

    /// A new folder: the heading is back at once.
    pub fn reset(&mut self) {
        *self = HeadingTravel::default();
    }

    /// Eases the shown travel over `dt` (or lands it with `reduced`); true
    /// while it still moves.
    pub fn step(&mut self, dt: Duration, reduced: bool) -> bool {
        let gap = self.travel - self.shown;
        if reduced || gap.abs() < SETTLED {
            self.shown = self.travel;
            return false;
        }
        let share = 1.0 - (-dt.as_secs_f32() / EASE.as_secs_f32()).exp();
        self.shown += gap * share;
        true
    }

    /// [`HeadingTravel::step`] from the clock of the last tick.
    pub fn tick(&mut self, now: Instant, reduced: bool) -> bool {
        let dt = self.last.map_or(Duration::ZERO, |last| now - last);
        self.last = Some(now);
        self.step(dt, reduced)
    }

    /// 0 (title shown) to 1 (retired), as drawn.
    pub fn progress(&self) -> f32 {
        (self.shown / RETIRE_SPAN).clamp(0.0, 1.0)
    }

    /// Where the easing is going.
    pub fn target(&self) -> f32 {
        (self.travel / RETIRE_SPAN).clamp(0.0, 1.0)
    }

    /// The current crumb acts as the title once this holds.
    pub fn retired(&self) -> bool {
        self.progress() > RETIRED_FROM
    }
}

pub fn key() -> Key {
    Key::named("siderita-heading")
}

/// The heading `title` in `rect`, upper-case 20 px, fading as it retires.
pub fn heading(frame: &Frame<'_, '_>, title: &str, rect: Rect, progress: f32) -> View {
    let cx: &ViewCx<'_> = frame.cx;
    let style = TextStyle {
        size: cx.theme.type_scale.header_collapsed,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    // Keyed by its words: another folder's title fades in while the old
    // one fades out, with the folder's entries.
    let text = view::text(
        Key::named(&format!("siderita-heading-text-{title}")),
        &title.to_uppercase(),
        style,
    );
    frame
        .centre(view::col(key()).size(rect.w, rect.h).clip())
        .opacity(1.0 - progress)
        .absolute(rect.x, rect.y)
        .child(text)
}
