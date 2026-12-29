//! The loading line: how far each view's page has loaded, and the accent line
//! along the top of the page that shows it.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use berilo_engine::seam::ViewId;
use celestina_paint::Role;
use celestina_tokens::motion;
use celestina_ui::{view, Key, View};

/// The line's thickness (preview).
const HEIGHT: f32 = 3.0;

/// One full turn of the reload glyph, which is half a turn per spinner period.
const MIN_SPIN: Duration = Duration::from_millis(2 * motion::SPINNER_PERIOD_MS as u64);

/// The reload the person asked for, whose button turns until it is over.
struct Reload {
    tab: u64,
    view: ViewId,
    since: Instant,
    done: bool,
}

/// The views of one window that are loading, each with its progress, 0..=1.
#[derive(Default)]
pub struct Loading {
    shown: HashMap<ViewId, f32>,
    reload: Option<Reload>,
}

impl Loading {
    /// `view` started or stopped loading; true when the line changed. A second
    /// start keeps the progress.
    pub fn set(&mut self, view: ViewId, loading: bool) -> bool {
        if !loading {
            if let Some(reload) = self.reload.as_mut().filter(|r| r.view == view) {
                reload.done = true;
            }
            return self.shown.remove(&view).is_some();
        }
        let new = !self.shown.contains_key(&view);
        self.shown.entry(view).or_insert(0.0);
        new
    }

    /// The engine's progress for `view`; one that is not loading has no line.
    pub fn progress(&mut self, view: ViewId, value: f32) -> bool {
        let Some(at) = self.shown.get_mut(&view) else {
            return false;
        };
        let value = if value.is_finite() {
            value.clamp(0.0, 1.0)
        } else {
            *at
        };
        std::mem::replace(at, value) != value
    }

    /// The person reloaded `tab`, whose page is `view`.
    pub fn reload(&mut self, tab: u64, view: ViewId, now: Instant) {
        self.reload = Some(Reload {
            tab,
            view,
            since: now,
            done: false,
        });
    }

    /// Whether the reload button turns with `tab` in front: from the press
    /// until the page finishes, and never less than one full turn.
    pub fn reloading(&self, tab: u64, now: Instant) -> bool {
        self.reload.as_ref().is_some_and(|r| {
            r.tab == tab && (!r.done || now.saturating_duration_since(r.since) < MIN_SPIN)
        })
    }

    pub fn of(&self, view: ViewId) -> Option<f32> {
        self.shown.get(&view).copied()
    }
}

/// The line filled to `fraction` of the page area it is put in.
pub fn line(fraction: f32) -> View {
    let mut line = view::row(Key::named("load-line"))
        .height(HEIGHT)
        .radius(HEIGHT / 2.0)
        .fill(Role::Accent)
        .absolute(0.0, 0.0);
    line.style.size.width = taffy::Dimension::percent(fraction.clamp(0.0, 1.0));
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: ViewId = ViewId(1);
    const B: ViewId = ViewId(2);

    #[test]
    fn a_reload_turns_until_the_page_ends_and_at_least_once() {
        let mut loading = Loading::default();
        let start = Instant::now();
        assert!(!loading.reloading(1, start));
        loading.reload(1, A, start);
        assert!(loading.reloading(1, start + MIN_SPIN * 3), "still loading");
        assert!(!loading.reloading(2, start), "another tab in front");
        loading.set(A, true);
        loading.set(A, false);
        assert!(loading.reloading(1, start + MIN_SPIN / 2), "one full turn");
        assert!(!loading.reloading(1, start + MIN_SPIN));
    }

    #[test]
    fn a_line_lasts_as_long_as_its_views_load() {
        let mut loading = Loading::default();
        assert!(!loading.progress(A, 0.5), "not loading yet");
        assert_eq!(loading.of(A), None);
        assert!(loading.set(A, true));
        assert_eq!(loading.of(A), Some(0.0));
        assert!(loading.progress(A, 0.4));
        assert!(!loading.progress(A, 0.4), "nothing new to draw");
        assert!(!loading.set(A, true), "a second start keeps it");
        assert_eq!(loading.of(A), Some(0.4));
        assert!(!loading.progress(A, f32::NAN));
        assert!(loading.progress(A, 7.0));
        assert_eq!(loading.of(A), Some(1.0));
        assert_eq!(loading.of(B), None, "each view its own");
        assert!(loading.set(A, false));
        assert!(!loading.set(A, false));
        assert_eq!(loading.of(A), None);
        assert!(!loading.progress(A, 0.9), "after it ended");
    }

    #[test]
    fn the_line_is_an_accent_three_pixels_at_the_top() {
        let line = line(0.25);
        assert_eq!(line.style.size.width, taffy::Dimension::percent(0.25));
        assert_eq!(line.style.size.height, taffy::Dimension::length(3.0));
        assert_eq!(
            line.style.inset.top,
            taffy::LengthPercentageAuto::length(0.0)
        );
        assert!(matches!(
            line.kind,
            celestina_ui::ViewKind::Box {
                fill: Some(Role::Accent),
                ..
            }
        ));
    }
}
