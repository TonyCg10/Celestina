//! Glance: a temporary view over the page; Esc closes it, promote makes a tab.

use berilo_core::{Profile, Tab, TabId, TabState};
use berilo_engine::{Engine, ViewId};

use super::{lifecycle::all_tabs, Lifecycle, TabsError};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glance {
    pub view: ViewId,
    pub url: String,
    pub title: String,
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
            title: String::new(),
        });
        Ok(view)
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
        tab.state = TabState::Live;
        tab.last_active = now;
        if let Some(target) = profile.spaces.get_mut(space) {
            target.tabs.push(tab);
        }
        self.views.insert(id, glance.view);
        self.by_view.insert(glance.view, id);
        self.show(engine, profile, &[id], now)?;
        Ok(id)
    }
}
