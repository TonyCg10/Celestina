//! Glance: a temporary view over the page; Esc closes it, promote makes a tab.

use berilo_core::{Profile, Tab, TabId, TabState};
use berilo_engine::{Engine, ViewId, ViewSize};

use super::{lifecycle::all_tabs, Lifecycle, TabsError};

#[derive(Clone, Debug, PartialEq)]
pub struct Glance {
    pub view: ViewId,
    /// The address asked for, then the top frame's committed one.
    pub url: String,
    /// `url` is committed, so it may be named to the person.
    pub committed: bool,
    pub title: String,
    pub audio: bool,
    /// The card's, once it has been laid out.
    size: Option<ViewSize>,
}

impl Lifecycle {
    pub fn glance(&self) -> Option<&Glance> {
        self.glance.as_ref()
    }

    /// Opens `url` over the page, replacing any glance already open.
    pub fn open_glance<E: Engine>(
        &mut self,
        engine: &mut E,
        url: &str,
    ) -> Result<ViewId, TabsError> {
        self.close_glance(engine);
        let view = engine.create_view(&self.session, url, self.size)?;
        self.glance = Some(Glance {
            view,
            url: url.to_owned(),
            committed: false,
            title: String::new(),
            audio: false,
            size: None,
        });
        Ok(view)
    }

    /// Draws the glance at its card's size, not the page area's.
    pub fn resize_glance<E: Engine>(&mut self, engine: &mut E, size: ViewSize) {
        if let Some(glance) = self.glance.as_mut().filter(|g| g.size != Some(size)) {
            glance.size = Some(size);
            engine.resize(glance.view, size);
        }
    }

    pub fn close_glance<E: Engine>(&mut self, engine: &mut E) {
        if let Some(glance) = self.glance.take() {
            engine.close(glance.view);
        }
    }

    /// Turns the glance into a tab at the end of space `space`, keeping its
    /// view and what it loaded.
    pub fn promote_glance<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        space: usize,
        now: u64,
    ) -> Result<TabId, TabsError> {
        let glance = self.glance.take().ok_or(TabsError::NoGlance)?;
        if space >= profile.spaces.len() {
            self.glance = Some(glance);
            return Err(TabsError::NoSpace(space));
        }
        let id = TabId(
            all_tabs(profile)
                .map(|tab| tab.id.0)
                .max()
                .map_or(1, |max| max + 1),
        );
        let mut tab = Tab::new(id, glance.url);
        tab.title = glance.title;
        tab.audio = glance.audio;
        tab.state = TabState::Live;
        tab.last_active = now;
        if let Some(target) = profile.spaces.get_mut(space) {
            target.tabs.push(tab);
        }
        self.views.insert(id, glance.view);
        self.by_view.insert(glance.view, id);
        engine.resize(glance.view, self.size);
        self.show(engine, profile, &[id], now)?;
        Ok(id)
    }
}
