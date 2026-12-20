//! The location's heading and how it retires with the list's own scroll.

use celestina_app::{Key, Rect, ViewCx};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, View};

use super::{layout::HEADING_HEIGHT, Frame};

/// The list scroll that retires the heading: its own height, so the title
/// goes at the pace of the content under it.
pub const RETIRE_SPAN: f32 = HEADING_HEIGHT;
/// The heading counts as retired, for the crumb, past this share.
const RETIRED_FROM: f32 = 0.5;

/// How far the heading is retired: the list's shown offset over
/// [`RETIRE_SPAN`], with no clock of its own.
#[derive(Clone, Copy, Debug, Default)]
pub struct HeadingTravel {
    progress: f32,
}

impl HeadingTravel {
    /// Follows the list's shown `offset`; `cap` is the most progress the
    /// list can hold up (retiring grows the list's viewport, which shortens
    /// what it can scroll). True when the progress moved.
    pub fn follow(&mut self, offset: f32, cap: f32) -> bool {
        let next = (offset / RETIRE_SPAN).clamp(0.0, 1.0).min(cap.max(0.0));
        let moved = (next - self.progress).abs() > f32::EPSILON;
        self.progress = next;
        moved
    }

    /// A new folder: the heading is back at once.
    pub fn reset(&mut self) {
        *self = HeadingTravel::default();
    }

    /// 0 (title shown) to 1 (retired), as drawn.
    pub fn progress(&self) -> f32 {
        self.progress
    }

    /// The current crumb acts as the title once this holds.
    pub fn retired(&self) -> bool {
        self.progress > RETIRED_FROM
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
        .opacity_now(1.0 - progress)
        .absolute(rect.x, rect.y)
        .child(text)
}
