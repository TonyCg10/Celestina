//! The window's side of the cookie notices: which pages the rejecting script may touch, when what a site stored is read, and what the person is shown and can do (threat model 6.8).

use std::{
    collections::HashMap,
    sync::LazyLock,
    time::{Duration, Instant},
};

use berilo_engine::{
    consent::{self, Hint, Page, READY},
    world::{Feature, FrameId, Script},
    EngineEvent, ViewId,
};
use berilo_settings::{ActionId, Settings};
use celestina_app::AppCx;

use super::{Browser, Host};
use crate::{ui::shield, web::cookie_capsule::SHOWN_FOR};

/// Long enough to keep built: some 600 KB.
static SCRIPT: LazyLock<Script> = LazyLock::new(consent::in_world);

/// One page's notice, and whether its view runs the script.
#[derive(Default)]
struct Watched {
    page: Page<FrameId>,
    armed: bool,
}

/// The notices of every window's pages: a view is in one window only.
#[derive(Default)]
pub(super) struct Cookies {
    pages: HashMap<ViewId, Watched>,
    /// Storage reads asked for so far; each has its number.
    reads: u32,
    /// When the timer on its way fires.
    wake: Option<Instant>,
}

impl<E: Host> Browser<E> {
    /// Gives the script to every view that has none yet, before the engine
    /// works on. It touches nothing until [`Self::direct_cookies`] says so.
    pub(super) fn arm_cookies(&mut self) {
        if !self.settings.reject_cookies {
            return;
        }
        let tabs = std::iter::once(&self.tabs).chain(self.parked.iter().map(|p| &p.tabs));
        for view in tabs.flat_map(|tabs| tabs.live_views()) {
            let watched = self.cookies.pages.entry(view).or_default();
            if !std::mem::replace(&mut watched.armed, true) {
                self.engine.world(view, &SCRIPT);
            }
        }
    }

    /// Tells the scripts of `view` to go or to stop, by the person's rule for
    /// the site the engine says it is on.
    fn direct_cookies(&mut self, view: ViewId) {
        let Some(watched) = self.cookies.pages.get_mut(&view) else {
            return;
        };
        let page = &mut watched.page;
        let wanted = page
            .host()
            .is_some_and(|host| self.settings.rejects_cookies_on(host));
        for (frame, word) in page.direct(wanted) {
            if !self.engine.world_send(view, frame, Feature::Cookies, word) {
                page.gone(frame);
            }
        }
        if !self.settings.reject_cookies && std::mem::take(&mut watched.armed) {
            self.engine.world_off(view, Feature::Cookies);
        }
    }

    /// The settings changed: every page follows them now.
    pub(super) fn follow_cookie_settings(&mut self) {
        for view in Vec::from_iter(self.cookies.pages.keys().copied()) {
            self.direct_cookies(view);
        }
    }

    /// True when `event` may change what the window shows.
    pub(super) fn cookies_heard(&mut self, event: &EngineEvent, now: Instant) -> bool {
        match event {
            EngineEvent::Url { view, url } => {
                self.cookie_page(*view).committed(url);
                self.direct_cookies(*view);
                false
            }
            EngineEvent::CertState { view, .. } => {
                self.cookie_page(*view).new_document();
                self.ui.web.cookies.forget(*view);
                self.direct_cookies(*view);
                false
            }
            EngineEvent::World { view, said } if said.feature == Feature::Cookies => {
                let frame = &said.frame;
                let page = self.cookie_page(*view);
                if said.text == READY {
                    page.ready(frame.id, frame.top.then_some(frame.url.as_str()));
                    self.direct_cookies(*view);
                } else if let Some(hint) = Hint::parse(&said.text) {
                    page.hint(frame.id, hint, now);
                }
                self.time_cookies(now);
                true
            }
            EngineEvent::Consent { view, id, stored } => {
                self.cookie_page(*view).stored(*id, *stored, now);
                self.time_cookies(now);
                true
            }
            EngineEvent::Closed { view } => {
                self.cookies.pages.remove(view);
                self.ui.web.cookies.forget(*view);
                false
            }
            _ => false,
        }
    }

    fn cookie_page(&mut self, view: ViewId) -> &mut Page<FrameId> {
        &mut self.cookies.pages.entry(view).or_default().page
    }

    /// Asks the engine for the reads that are due, and starts the timer of
    /// the next one.
    pub(super) fn time_cookies(&mut self, now: Instant) {
        let cookies = &mut self.cookies;
        for (view, watched) in &mut cookies.pages {
            let id = cookies.reads.wrapping_add(1);
            if watched.page.due(id, now) {
                cookies.reads = id;
                self.engine.read_consent(*view, id);
            }
        }
        cookies.wake.take_if(|at| now >= *at);
        let next = cookies.pages.values().filter_map(|w| w.page.next()).min();
        if let Some(at) = next.filter(|at| cookies.wake.is_none_or(|wake| *at < wake)) {
            cookies.wake = Some(at);
            self.wake_after(at.saturating_duration_since(now));
        }
    }

    /// What the shield of the tab in front shows.
    pub(super) fn cookies_shown(&self) -> Option<shield::Cookies> {
        let page = &self.cookies.pages.get(&self.active_view()?)?.page;
        Some(shield::Cookies {
            site: page.site()?,
            notice: page.shown()?,
        })
    }

    /// Puts the capsule up once the person is looking at the page whose site
    /// stored an acceptance, and draws it go once its time is over.
    pub(super) fn reconcile_cookies(&mut self, now: Instant, cx: &mut AppCx<'_>) {
        let front = self.active_view().filter(|view| {
            self.front_view() == Some(*view)
                && self.ui.web.fullscreen.view().is_none()
                && !self.covered()
        });
        let due = front.filter(|view| {
            let watched = self.cookies.pages.get_mut(view);
            watched.is_some_and(|w| w.page.take_capsule())
        });
        if let Some(view) = due {
            self.ui.web.cookies.show(view, now);
            // A little over, or the capsule is not yet done as it fires.
            self.wake_after(SHOWN_FOR + Duration::from_millis(20));
        }
        if due.is_some() || self.ui.web.cookies.ripen(now) {
            self.redraw_here(cx);
        }
    }

    /// Whether the tab in front is still on `site`, which the card named.
    fn cookie_site_in_front(&self, site: &str) -> bool {
        self.cookies_shown().is_some_and(|shown| shown.site == site)
    }

    /// The settings with `site` among those the person
    /// answers.
    pub(super) fn cookies_by_hand(&self, site: String) -> Option<Settings> {
        let front = self.cookie_site_in_front(&site);
        let add = || crate::prefs_ui::lists::add(ActionId::CookieSites, &self.settings, &[site]);
        front.then(add)?
    }

    /// Deletes what `site` stored. What was said of it goes only once its
    /// storage did; the page stays as it is.
    pub(super) fn clear_cookie_site(&mut self, site: &str) {
        if !self.cookie_site_in_front(site) || !self.clear_site(site) {
            return;
        }
        let tabs = std::iter::once(&self.tabs);
        let tabs = tabs.chain(self.parked_with(&self.profile.id).map(|p| &p.tabs));
        for view in Vec::from_iter(tabs.flat_map(|tabs| tabs.live_views())) {
            if let Some(watched) = self.cookies.pages.get_mut(&view) {
                if watched.page.site().as_deref() == Some(site) {
                    watched.page.forget_result();
                }
            }
        }
        self.ui.web.cookies.close();
    }
}
