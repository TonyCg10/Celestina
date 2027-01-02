//! What the passing capsules over a page share (cookie notice, skipped sponsor): the few seconds they stay, their fade and their frosted pill.

use std::time::{Duration, Instant};

use berilo_engine::seam::ViewId;
use celestina_app::{Glide, ViewCx};
use celestina_ui::{view, Key, View};

use crate::kit::{centred, liquid_card};

const FADE: Duration = Duration::from_millis(120);
/// The approved preview's measures.
pub const HEIGHT: f32 = 40.0;
pub const PADDING: f32 = 16.0;
/// Between the button and the capsule's round end.
pub const END: f32 = 8.0;
const GAP: f32 = 10.0;
pub const ICON: f32 = 16.0;

/// One capsule over one page, for a while.
pub struct Timed<T> {
    view: ViewId,
    until: Instant,
    over: bool,
    what: T,
}

/// The state of a capsule: nothing, or one being shown.
pub struct Slot<T>(Option<Timed<T>>);

impl<T> Default for Slot<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T> Slot<T> {
    pub fn show(&mut self, view: ViewId, what: T, until: Instant) {
        self.0 = Some(Timed {
            view,
            until,
            over: false,
            what,
        });
    }

    /// The view it is of.
    pub fn of(&self) -> Option<ViewId> {
        self.0.as_ref().map(|shown| shown.view)
    }

    /// True once, when its time is over: the window draws it go.
    pub fn ripen(&mut self, now: Instant) -> bool {
        match &mut self.0 {
            Some(shown) if !shown.over && now >= shown.until => {
                shown.over = true;
                true
            }
            _ => false,
        }
    }

    pub fn close(&mut self) {
        self.0 = None;
    }

    /// The page it was of is another one now, or gone.
    pub fn forget(&mut self, view: ViewId) {
        self.0.take_if(|shown| shown.view == view);
    }

    /// What is drawn over the page of `front`: its content, whether it still
    /// answers a click, and its opacity. It fades out, at once under reduced
    /// motion.
    pub fn drawn(
        &self,
        front: Option<ViewId>,
        now: Instant,
        fade: Key,
        cx: &ViewCx<'_>,
    ) -> Option<(&T, bool, f32)> {
        let shown = self.0.as_ref().filter(|s| Some(s.view) == front)?;
        let up = !shown.over && now < shown.until;
        let to = f32::from(u8::from(up));
        let at = cx.glide(fade, 0, to, Glide::standard(FADE));
        (at > 0.0).then_some((&shown.what, up, at))
    }
}

/// The pill holding `parts`, at opacity `at`.
pub fn pill(
    key: Key,
    catcher: Key,
    at: f32,
    parts: impl IntoIterator<Item = View>,
    cx: &ViewCx<'_>,
) -> View {
    let mut capsule = centred(liquid_card(view::row(key), catcher, cx))
        .haze(HEIGHT / 2.0)
        .height(HEIGHT)
        .gap(GAP)
        .opacity_now(at)
        .children(parts);
    // Or its pointer catcher would cover the whole band.
    capsule.style.position = taffy::Position::Relative;
    capsule
}
