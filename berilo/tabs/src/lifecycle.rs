//! Tab to view bookkeeping: sleep, wake, crash, visibility and engine events.

use std::collections::{HashMap, HashSet};

use berilo_core::tab::clamp_title;
use berilo_core::{Profile, Tab, TabId, TabState};
use berilo_engine::{DataSession, Engine, EngineEvent, ViewId, ViewSize};

use super::{Glance, Split, TabsError};

/// The map from tab to view of one window and its profile; the engine is
/// passed in, shared by every window. Time comes
/// in as seconds since the Unix epoch so the caller (and tests) own the clock.
pub struct Lifecycle {
    pub(super) session: DataSession,
    pub(super) size: ViewSize,
    pub(super) views: HashMap<TabId, ViewId>,
    pub(super) by_view: HashMap<ViewId, TabId>,
    rules: SleepRules,
    /// Views that may not close now: recording, sharing the screen,
    /// downloading or with a form not sent.
    busy: HashSet<ViewId>,
    /// The view whose video floats: a hidden page freezes it.
    floating: Option<ViewId>,
    /// The same view, when it is itself what the floating window shows: its
    /// size is that window's.
    filling: Option<ViewId>,
    /// Views still to be pictured: `sleep` leaves them for `close_pictured`.
    pictured: HashSet<ViewId>,
    pub(super) closing: Vec<ViewId>,
    pub(super) shown: Vec<TabId>,
    pub(super) glance: Option<Glance>,
    pub(super) split: Option<Split>,
}

/// What the person set about sleeping tabs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SleepRules {
    /// The idle timer also sleeps pinned tabs.
    pub pinned: bool,
    /// Hosts whose tabs, and those of their subdomains, never sleep.
    pub never: Vec<String>,
}

impl SleepRules {
    fn keeps_awake(&self, url: &str) -> bool {
        let Some(host) = url::Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_owned))
        else {
            return false;
        };
        self.never.iter().any(|never| {
            host.strip_suffix(never.as_str())
                .is_some_and(|head| head.is_empty() || head.ends_with('.'))
        })
    }
}

pub(super) fn all_tabs(profile: &Profile) -> impl Iterator<Item = &Tab> {
    profile
        .pinned
        .iter()
        .chain(profile.spaces.iter().flat_map(|space| space.tabs.iter()))
}

pub(super) fn find(profile: &Profile, id: TabId) -> Option<&Tab> {
    all_tabs(profile).find(|tab| tab.id == id)
}

pub(super) fn find_mut(profile: &mut Profile, id: TabId) -> Option<&mut Tab> {
    profile
        .pinned
        .iter_mut()
        .chain(
            profile
                .spaces
                .iter_mut()
                .flat_map(|space| space.tabs.iter_mut()),
        )
        .find(|tab| tab.id == id)
}

fn all_tabs_mut(profile: &mut Profile) -> impl Iterator<Item = &mut Tab> {
    profile.pinned.iter_mut().chain(
        profile
            .spaces
            .iter_mut()
            .flat_map(|space| space.tabs.iter_mut()),
    )
}

impl Lifecycle {
    pub fn new(session: DataSession, size: ViewSize) -> Self {
        Self {
            session,
            size,
            views: HashMap::new(),
            by_view: HashMap::new(),
            rules: SleepRules::default(),
            busy: HashSet::new(),
            floating: None,
            filling: None,
            pictured: HashSet::new(),
            closing: Vec::new(),
            shown: Vec::new(),
            glance: None,
            split: None,
        }
    }

    pub fn set_sleep_rules(&mut self, rules: SleepRules) {
        self.rules = rules;
    }

    pub fn set_busy(&mut self, views: HashSet<ViewId>) {
        self.busy = views;
    }

    /// The scale the pages are drawn at.
    pub fn scale(&self) -> f32 {
        self.size.scale
    }

    /// The view that neither hides nor sleeps while its video floats.
    pub fn set_floating(&mut self, view: Option<ViewId>) {
        self.floating = view;
    }

    /// The view the floating window shows itself. The one it was, if of this
    /// window, takes the page's size back.
    pub fn set_filling<E: Engine>(&mut self, engine: &mut E, view: Option<ViewId>) {
        let was = std::mem::replace(&mut self.filling, view);
        if let Some(back) = was.filter(|v| view != was && self.by_view.contains_key(v)) {
            engine.resize(back, self.size);
        }
    }

    /// The views whose page is still to be pictured: one that sleeps stays
    /// open until `close_pictured`.
    pub fn picture_first(&mut self, views: HashSet<ViewId>) {
        self.pictured = views;
    }

    /// Closes the views that slept waiting for their picture, but those
    /// `owed` one still.
    pub fn close_pictured<E: Engine>(&mut self, engine: &mut E, owed: impl Fn(ViewId) -> bool) {
        self.closing.retain(|view| {
            let keep = owed(*view);
            if !keep {
                engine.close(*view);
            }
            keep
        });
        self.pictured.clear();
    }

    pub fn view_of(&self, tab: TabId) -> Option<ViewId> {
        self.views.get(&tab).copied()
    }

    /// Tabs on screen now, in the order they were shown.
    pub fn shown(&self) -> &[TabId] {
        &self.shown
    }

    /// Views a window should draw: the shown tabs' and the glance's.
    pub fn visible_views(&self) -> Vec<ViewId> {
        self.shown
            .iter()
            .filter_map(|tab| self.views.get(tab).copied())
            .chain(self.glance.as_ref().map(|glance| glance.view))
            .collect()
    }

    /// Every view this window has, the glance's included.
    pub fn live_views(&self) -> impl Iterator<Item = ViewId> + '_ {
        let glance = self.glance.as_ref().map(|glance| glance.view);
        self.by_view.keys().copied().chain(glance)
    }

    /// The page area changed size: every live tab view is drawn at `size`
    /// now, and views made later start at it.
    pub fn resize<E: Engine>(&mut self, engine: &mut E, size: ViewSize) {
        if self.size == size {
            return;
        }
        self.size = size;
        for view in self.views.values().filter(|v| self.filling != Some(**v)) {
            engine.resize(*view, size);
        }
    }

    /// The tab a view shows.
    pub fn tab_of(&self, view: ViewId) -> Option<TabId> {
        self.by_view.get(&view).copied()
    }

    /// Puts `tabs` on screen: wakes or reloads each as needed, and hides every
    /// other view so the engine stops drawing it.
    pub fn show<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        tabs: &[TabId],
        now: u64,
    ) -> Result<(), TabsError> {
        for &id in tabs {
            find(profile, id).ok_or(TabsError::NoTab(id))?;
        }
        for &id in tabs {
            self.wake(engine, profile, id, now)?;
        }
        // The timer counts from when a tab left the screen, not from when it
        // came: one read for longer than the limit would sleep on leaving.
        for id in std::mem::replace(&mut self.shown, tabs.to_vec()) {
            if let Some(tab) = find_mut(profile, id) {
                tab.last_active = now;
            }
        }
        for (tab, view) in &self.views {
            let hidden = !self.shown.contains(tab) && self.floating != Some(*view);
            engine.set_hidden(*view, hidden);
        }
        Ok(())
    }

    /// Gives `id` a view that already exists: a pop-up the engine made.
    pub fn adopt<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        id: TabId,
        view: ViewId,
    ) {
        if let Some(tab) = find_mut(profile, id) {
            tab.state = TabState::Live;
            self.views.insert(id, view);
            self.by_view.insert(view, id);
            // It was made at its opener's size.
            engine.resize(view, self.size);
        }
    }

    /// Makes `id` live: a sleeping tab gets a new view loading its URL, a
    /// crashed one reloads. Counts as activity.
    pub fn wake<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        id: TabId,
        now: u64,
    ) -> Result<(), TabsError> {
        let tab = find_mut(profile, id).ok_or(TabsError::NoTab(id))?;
        match self.views.get(&id).copied() {
            Some(view) if tab.state == TabState::Crashed => engine.reload(view),
            Some(_) => {}
            None => {
                let view = engine.create_view(&self.session, &tab.url, self.size)?;
                self.views.insert(id, view);
                self.by_view.insert(view, id);
            }
        }
        tab.state = TabState::Live;
        tab.last_active = now;
        Ok(())
    }

    /// Loads `id` without putting it on screen: a tab opened behind.
    pub fn load_hidden<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        id: TabId,
        now: u64,
    ) -> Result<(), TabsError> {
        self.wake(engine, profile, id, now)?;
        let kept = self.floating;
        if let Some(view) = self.views.get(&id).filter(|_| !self.shown.contains(&id)) {
            engine.set_hidden(*view, kept != Some(*view));
        }
        Ok(())
    }

    /// Closes the tab's view and keeps the tab. Returns false when the tab
    /// may not sleep: it is on screen, plays sound, is busy or has
    /// no view.
    pub fn sleep<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        id: TabId,
    ) -> Result<bool, TabsError> {
        let tab = find_mut(profile, id).ok_or(TabsError::NoTab(id))?;
        let blocked = self.shown.contains(&id)
            || tab.audio
            || self.rules.keeps_awake(&tab.url)
            || self
                .views
                .get(&id)
                .is_some_and(|v| self.busy.contains(v) || self.floating == Some(*v));
        let Some(view) = self.views.get(&id).copied().filter(|_| !blocked) else {
            return Ok(false);
        };
        self.views.remove(&id);
        self.by_view.remove(&view);
        if self.pictured.remove(&view) {
            self.closing.push(view);
        } else {
            engine.close(view);
        }
        tab.state = TabState::Sleeping;
        Ok(true)
    }

    /// Closes the tab for good: its view goes and the model drops it.
    pub fn close<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        id: TabId,
    ) -> Result<(), TabsError> {
        find(profile, id).ok_or(TabsError::NoTab(id))?;
        if let Some(view) = self.views.remove(&id) {
            self.by_view.remove(&view);
            engine.close(view);
        }
        self.shown.retain(|t| *t != id);
        profile.remove_tab(id);
        Ok(())
    }

    /// Sleeps every tab idle for the profile's `sleep_minutes` (0 turns the
    /// timer off) that may sleep. Returns the tabs that slept.
    pub fn tick<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        now: u64,
    ) -> Vec<TabId> {
        let limit = u64::from(profile.settings.sleep_minutes) * 60;
        if limit == 0 {
            return Vec::new();
        }
        let idle: Vec<TabId> = all_tabs(profile)
            .filter(|tab| tab.state == TabState::Live)
            .filter(|tab| now.saturating_sub(tab.last_active) >= limit)
            .filter(|tab| self.rules.pinned || !profile.pinned.iter().any(|p| p.id == tab.id))
            .filter(|tab| {
                self.split
                    .is_none_or(|s| tab.id != s.left && tab.id != s.right)
            })
            .map(|tab| tab.id)
            .collect();
        idle.into_iter()
            .filter(|&id| matches!(self.sleep(engine, profile, id), Ok(true)))
            .collect()
    }

    /// Applies what the engine reported since the last call to the model and
    /// returns it for the window (frames, requests …).
    pub fn pump<E: Engine>(&mut self, engine: &mut E, profile: &mut Profile) -> Vec<EngineEvent> {
        let events = engine.drain();
        for event in &events {
            self.apply(profile, event);
        }
        events
    }

    pub fn apply(&mut self, profile: &mut Profile, event: &EngineEvent) {
        let view = match event {
            EngineEvent::Title { view, .. }
            | EngineEvent::Url { view, .. }
            | EngineEvent::Audio { view, .. }
            | EngineEvent::Crashed { view }
            | EngineEvent::Closed { view } => *view,
            _ => return,
        };
        if let Some(glance) = self.glance.as_mut().filter(|glance| glance.view == view) {
            match event {
                EngineEvent::Title { title, .. } => {
                    glance.title.clone_from(title);
                    clamp_title(&mut glance.title);
                }
                EngineEvent::Url { url, .. } => {
                    glance.url.clone_from(url);
                    glance.committed = true;
                }
                EngineEvent::Audio { playing, .. } => glance.audio = *playing,
                EngineEvent::Closed { .. } => self.glance = None,
                _ => {}
            }
            return;
        }
        let Some(&id) = self.by_view.get(&view) else {
            return;
        };
        if let EngineEvent::Closed { .. } = event {
            self.by_view.remove(&view);
            self.views.remove(&id);
        }
        let Some(tab) = all_tabs_mut(profile).find(|tab| tab.id == id) else {
            return;
        };
        match event {
            EngineEvent::Title { title, .. } => {
                tab.title.clone_from(title);
                clamp_title(&mut tab.title);
            }
            EngineEvent::Url { url, .. } => tab.url.clone_from(url),
            EngineEvent::Audio { playing, .. } => tab.audio = *playing,
            EngineEvent::Crashed { .. } => tab.state = TabState::Crashed,
            EngineEvent::Closed { .. } => tab.state = TabState::Sleeping,
            _ => {}
        }
    }
}
