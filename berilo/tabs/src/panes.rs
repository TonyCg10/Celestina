//! Several windows over one engine: which window owns a view, a window leaving its profile, and
//! a tab that moves between two windows of the same profile.

use std::collections::HashSet;

use berilo_core::{Profile, TabId, TabState};
use berilo_engine::{DataSession, Engine, EngineEvent, ViewId};

use super::{lifecycle::find_mut, Lifecycle};

/// The view an engine event is about; `None` for the engine's own events.
pub fn event_view(event: &EngineEvent) -> Option<ViewId> {
    match event {
        EngineEvent::Frame { view, .. }
        | EngineEvent::Popup { view, .. }
        | EngineEvent::Title { view, .. }
        | EngineEvent::Favicon { view, .. }
        | EngineEvent::FaviconGone { view }
        | EngineEvent::Url { view, .. }
        | EngineEvent::Loading { view, .. }
        | EngineEvent::Progress { view, .. }
        | EngineEvent::Audio { view, .. }
        | EngineEvent::Cursor { view, .. }
        | EngineEvent::Status { view, .. }
        | EngineEvent::Tooltip { view, .. }
        | EngineEvent::Selection { view, .. }
        | EngineEvent::Fullscreen { view, .. }
        | EngineEvent::DragStarted { view, .. }
        | EngineEvent::DragCursor { view, .. }
        | EngineEvent::DragEnded { view }
        | EngineEvent::Crashed { view }
        | EngineEvent::Cdp { view, .. }
        | EngineEvent::Request { view, .. }
        | EngineEvent::Closed { view }
        | EngineEvent::Download { view, .. }
        | EngineEvent::Bridge { view, .. }
        | EngineEvent::FrameReady { view, .. }
        | EngineEvent::World { view, .. }
        | EngineEvent::Consent { view, .. }
        | EngineEvent::CertState { view, .. }
        | EngineEvent::Capturing { view, .. }
        | EngineEvent::FrameBlocked { view, .. }
        | EngineEvent::DownloadRefused { view, .. }
        | EngineEvent::Thumbnail { view, .. }
        | EngineEvent::ImagePng { view, .. } => Some(*view),
        _ => None,
    }
}

impl Lifecycle {
    /// Whether `view` is one of this window's (a tab's or the glance's).
    pub fn owns(&self, view: ViewId) -> bool {
        self.by_view.contains_key(&view) || self.glance.as_ref().is_some_and(|g| g.view == view)
    }

    /// Whether this window has a view for `tab`.
    pub fn holds(&self, tab: TabId) -> bool {
        self.views.contains_key(&tab)
    }

    /// The data session new views are made in.
    pub fn session(&self) -> &DataSession {
        &self.session
    }

    /// Drops this window's view of `tab` and leaves the model alone: the tab
    /// moved to another window of the same profile, or another window closed
    /// it. Whether the tab was on screen here.
    pub fn forget<E: Engine>(&mut self, engine: &mut E, tab: TabId) -> bool {
        if let Some(view) = self.views.remove(&tab) {
            self.by_view.remove(&view);
            engine.close(view);
        }
        if self.split.is_some_and(|s| s.left == tab || s.right == tab) {
            self.split = None;
        }
        let shown = self.shown.contains(&tab);
        self.shown.retain(|t| *t != tab);
        shown
    }

    /// Closes every view of this window, its glance and split; its tabs go
    /// to sleep except those in `live_elsewhere` (another window shows them).
    /// Then views are made in `session`: the window shows another profile,
    /// or closes when `session` is `None`.
    pub fn leave<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        live_elsewhere: &HashSet<TabId>,
        session: Option<DataSession>,
    ) {
        self.close_glance(engine);
        self.close_pictured(engine, |_| false);
        if let Some(split) = self.split.take() {
            for id in [split.left, split.right] {
                if let Some(tab) = find_mut(profile, id) {
                    tab.split_partner = None;
                }
            }
        }
        for (tab, view) in self.views.drain() {
            engine.close(view);
            if live_elsewhere.contains(&tab) {
                continue;
            }
            if let Some(tab) = find_mut(profile, tab) {
                tab.state = TabState::Sleeping;
            }
        }
        self.by_view.clear();
        self.shown.clear();
        if let Some(session) = session {
            self.session = session;
        }
    }

    /// The tabs this window has a view for.
    pub fn held(&self) -> impl Iterator<Item = TabId> + '_ {
        self.views.keys().copied()
    }
}
