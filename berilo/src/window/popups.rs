//! A page's pop-up as a tab that keeps its opener (sign-ins), and the tab
//! leaving when the page closes itself.

use berilo_core::{tab::is_restorable_url, SpaceId, TabId};
use berilo_engine::{EngineEvent, ViewId};
use celestina_app::AppCx;

use super::{Browser, Effect, Host};

/// The views these events say are gone.
pub(super) fn closed_views<'a>(events: impl IntoIterator<Item = &'a EngineEvent>) -> Vec<ViewId> {
    events
        .into_iter()
        .filter_map(|event| match event {
            EngineEvent::Closed { view } => Some(*view),
            _ => None,
        })
        .collect()
}

impl<E: Host> Browser<E> {
    /// Shows `popup` in a new tab of `space`. The page is already loading.
    pub(super) fn open_popup_tab(
        &mut self,
        space: SpaceId,
        opener: Option<TabId>,
        url: &str,
        popup: ViewId,
    ) -> Vec<Effect> {
        let url = if is_restorable_url(url) {
            url
        } else {
            "about:blank"
        };
        let effects = self.ui.open_url_tab_in(&mut self.profile, space, url);
        match effects.first() {
            Some(Effect::Show(Some(tab))) => {
                self.tabs
                    .adopt(&mut self.engine, &mut self.profile, *tab, popup);
                self.popup_views.insert(popup, opener);
            }
            _ => self.engine.close(popup),
        }
        effects
    }

    /// The tabs whose pop-up closed itself, each with the tab that opened it.
    pub(super) fn popups_gone(&mut self, closed: &[ViewId]) -> Vec<(TabId, Option<TabId>)> {
        closed
            .iter()
            .filter_map(|view| {
                let tab = self.tabs.tab_of(*view)?;
                Some((tab, self.popup_views.remove(view)?))
            })
            .collect()
    }

    pub(super) fn close_popup_tabs(
        &mut self,
        gone: Vec<(TabId, Option<TabId>)>,
        cx: &mut AppCx<'_>,
    ) {
        for (tab, opener) in gone {
            let mut effects = self.ui.close_tab(&self.profile, tab);
            // Back to the page that signed in, not to the tab beside.
            let back = opener.filter(|id| self.profile.tab(*id).is_some());
            if let (Some(back), Some(Effect::Close { next, .. })) = (back, effects.first_mut()) {
                *next = Some(back);
            }
            self.apply(effects, cx);
        }
    }
}
