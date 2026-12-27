//! The loading line: how far each view's page has loaded, and the accent line
//! along the top of the page that shows it.

use std::collections::HashMap;

use berilo_engine::seam::ViewId;
use celestina_paint::Role;
use celestina_ui::{view, Key, View};

/// The line's thickness (preview).
const HEIGHT: f32 = 3.0;

/// The views of one window that are loading, each with its progress, 0..=1.
#[derive(Default)]
pub struct Loading {
    shown: HashMap<ViewId, f32>,
}

impl Loading {
    /// `view` started or stopped loading; true when the line changed. A second
    /// start keeps the progress.
    pub fn set(&mut self, view: ViewId, loading: bool) -> bool {
        if !loading {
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
