//! The glance in the window: opening it, its card over the page, and what closes it or turns it
//! into a tab. Its state and views are `web::glance`; its view lives with the tabs.

use berilo_core::{omnibox, SpaceId, TabId};
use berilo_engine::ViewId;
use celestina_app::{AppCx, AreaInput, UiEvent, ViewCx};
use celestina_ui::View;

use super::{now_secs, page_key, windows::Drawn, Browser, Host};
use crate::{
    blocker::shorteners,
    prefs_ui::Shortcut,
    ui,
    web::glance::{self, Gesture, Head},
};

impl<E: Host> Browser<E> {
    /// The view the person is looking at: the glance's, else the tab's.
    pub(super) fn front_view(&self) -> Option<ViewId> {
        let glance = self.tabs.glance().map(|g| g.view);
        glance.or_else(|| self.active_view())
    }

    /// Back, forward and reload act on a glance in front, never on the page
    /// it covers. True when `action` was one of them and a glance took it.
    pub(super) fn glance_navigates(&mut self, action: Shortcut) -> bool {
        let Some(view) = self.tabs.glance().map(|g| g.view) else {
            return false;
        };
        let (back, forward) = self.history.get(&view).copied().unwrap_or_default();
        match action {
            Shortcut::Back if back => self.engine.back(view),
            Shortcut::Forward if forward => self.engine.forward(view),
            Shortcut::Reload => self.engine.reload(view),
            Shortcut::Back | Shortcut::Forward => {}
            _ => return false,
        }
        true
    }

    /// Whether the tab's page is covered, by Berilo or by a glance.
    pub(super) fn covered(&self) -> bool {
        self.tabs.glance().is_some() || self.ui.covers_page(&self.profile)
    }

    fn glance_front(&self) -> (Option<TabId>, SpaceId) {
        (self.active, self.ui.space())
    }

    /// The glance views of every window of the handled profile.
    pub(super) fn glance_views(&self) -> Vec<ViewId> {
        std::iter::once(&self.tabs)
            .chain(self.parked_with(&self.profile.id).map(|p| &p.tabs))
            .filter_map(|tabs| Some(tabs.glance()?.view))
            .collect()
    }

    /// Opens `url` over the page; only a web address does.
    pub(super) fn open_glance(&mut self, url: &str, cx: &mut AppCx<'_>) {
        let url = shorteners::cleaned(url, self.settings.clean_links);
        if self.stopped || !glance::openable(&url) {
            return;
        }
        if self.tabs.open_glance(&mut self.engine, &url).is_ok() {
            // A panel is about the page underneath.
            self.ui.close_panel();
            self.sync_vault_panel();
            self.ui.web.glance.opened(self.glance_front());
            cx.focus(glance::k_area());
            self.forget_viewer_behind();
        }
    }

    pub(super) fn close_glance(&mut self, cx: &mut AppCx<'_>) {
        self.tabs.close_glance(&mut self.engine);
        self.ui.web.glance.closed();
        self.back_to_page(cx);
        self.redraw_here(cx);
    }

    /// The page takes the keys back, unless the person moved on: a glance
    /// that closes itself must not take what is being typed elsewhere.
    fn back_to_page(&mut self, cx: &mut AppCx<'_>) {
        if self.active_view().is_none() {
            return;
        }
        let holders = glance::focus_holders();
        match self.window {
            // `cx` reads the tree of the window its handler runs for.
            window if window == cx.window() => {
                if cx.focused().is_none_or(|key| holders.contains(&key)) {
                    cx.focus(page_key());
                }
            }
            Some(id) => cx.refocus_window(id, holders.to_vec(), page_key()),
            None => {}
        }
    }

    /// F6 reaches the header's buttons from the glance's page.
    pub(super) fn glance_header(&mut self, keysym: u32, cx: &mut AppCx<'_>) -> bool {
        let open = self.tabs.glance().is_some() && !self.ui.over_page();
        let to = open.then(|| glance::to_header(keysym, cx.focused()));
        let Some(key) = to.flatten() else {
            return false;
        };
        cx.focus(key);
        true
    }

    /// The glance becomes a tab of the shown space, in front.
    fn promote_glance(&mut self, cx: &mut AppCx<'_>) {
        let space = self.ui.space();
        let Some(at) = self.profile.spaces.iter().position(|s| s.id == space) else {
            return;
        };
        let Some((view, committed)) = self.tabs.glance().map(|g| (g.view, g.committed)) else {
            return;
        };
        let promoted =
            self.tabs
                .promote_glance(&mut self.engine, &mut self.profile, at, now_secs());
        let Ok(tab) = promoted else { return };
        if let Some((rgba, size)) = self.ui.web.glance.take_icon(view) {
            self.keep_icon(tab, &rgba, size);
            self.ui.favicons.arrived(tab, rgba, size);
        }
        self.ui.web.glance.closed();
        self.active = Some(tab);
        self.ui.note_active(&self.profile, Some(tab));
        // Only a page that got there is a visit.
        let visited = self.profile.tab(tab).filter(|_| committed);
        if let Some(title) = visited.map(|t| t.title.clone()) {
            self.record_visit(view, &title);
        }
        cx.focus(page_key());
        self.redraw_here(cx);
    }

    /// The card's buttons and the scrim; true when `ev` was one of them.
    pub(super) fn glance_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
            return false;
        };
        if *key == glance::k_scrim() || *key == glance::k_close() {
            self.close_glance(cx);
        } else if *key == glance::k_promote() {
            self.promote_glance(cx);
        } else {
            return false;
        }
        true
    }

    /// Escape closes the glance unless something of Berilo's sits over it,
    /// which Escape closes first.
    pub(super) fn glance_escape(&mut self, cx: &mut AppCx<'_>) -> bool {
        let takes = self.tabs.glance().is_some() && !self.ui.over_page();
        if takes {
            self.close_glance(cx);
        }
        takes
    }

    /// Closes a glance that what is in front left behind.
    pub(super) fn reconcile_glance(&mut self, cx: &mut AppCx<'_>) {
        if self.tabs.glance().is_none() {
            // Its page closed it: the keys go back to the page underneath.
            if self.ui.web.glance.closed() {
                self.back_to_page(cx);
            }
        } else if self.stopped
            || self.ui.settings_page().is_some()
            || self.ui.panel() == Some(ui::safety::Panel::Vault)
            || self.ui.web.glance.stale(self.glance_front())
        {
            self.close_glance(cx);
        }
    }

    /// Takes the press or key that opens a glance over `view`, so the page
    /// does not get it.
    pub(super) fn glance_gesture(
        &mut self,
        view: ViewId,
        ev: &AreaInput,
        cx: &mut AppCx<'_>,
    ) -> bool {
        let url = match self.ui.web.glance.gesture(view, ev, cx.modifiers()) {
            None => return false,
            Some(Gesture::Taken) => return true,
            Some(Gesture::Link(url)) => Some(url),
            Some(Gesture::Search(text)) => {
                let template = self.ui.settings_values().engine_template();
                omnibox::search_url(template, &text).map(String::from)
            }
        };
        if let Some(url) = url {
            self.open_glance(&url, cx);
            self.redraw_here(cx);
        }
        true
    }

    /// The card over the page area of window `drawn`, while it has a glance.
    pub(super) fn glance_over(&self, drawn: &Drawn<'_>, cx: &ViewCx<'_>) -> Option<View> {
        let shown = drawn.tabs.glance()?;
        let (view, web) = (shown.view, &drawn.ui.web);
        let head = shown.committed.then(|| {
            Head::of(
                &shown.url,
                drawn.ui.address().known(),
                drawn.ui.settings_values().lookalike,
                drawn.guard.on_cert_exception(view),
            )
        });
        let head = head.flatten();
        let mut page = Vec::new();
        if let Some(adopted) = self.pictures.get(&(view, false)) {
            let image = &adopted.image;
            let picture = celestina_ui::view::picture(
                celestina_ui::Key::named("glance-picture"),
                image.id,
                image.size,
                0.0,
            );
            page.push(picture.grow());
        }
        if let Some((adopted, rect)) = self.pictures.get(&(view, true)).zip(self.popups.get(&view))
        {
            let image = &adopted.image;
            page.push(ui::window::popup_picture(image.id, image.size, *rect));
        }
        page.extend(crate::web::veil::veil(
            drawn.guard.dimmed(view),
            false,
            cx.theme,
        ));
        let over = glance::view(head.as_ref(), page, cx);
        // The link's address and the tooltip, over the card too.
        Some(over.children(web.hover.views(Some(view), cx.theme)))
    }
}
