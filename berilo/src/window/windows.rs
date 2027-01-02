//! Second browser windows in the same process: opening one with a profile, closing one or hiding
//! the main one, a tab that moves between windows of one profile, and drawing a parked window.

use berilo_core::{Profile, ProfileId, TabId};
use berilo_engine::{ViewId, ViewSize};
use celestina_app::{AppCx, SecondWindowSpec, View, ViewCx, WindowId, WindowInput};

use super::{panes::Parked, Browser, Host, MIN_SIZE, OPEN_SIZE};
use crate::{
    guard::Guard, page_input::PagePointer, prefs::WindowSize, tabs::Lifecycle, ui, ui::Ui,
};

/// What a window draws from: its interface, tabs and shown tab, and its
/// profile.
pub(super) struct Drawn<'a> {
    pub ui: &'a Ui,
    pub tabs: &'a Lifecycle,
    pub active: Option<TabId>,
    pub profile: &'a Profile,
    pub guard: &'a Guard,
}

impl<E: Host> Browser<E> {
    /// The state window `window` draws from, handled or parked.
    pub(super) fn drawn(&self, window: Option<WindowId>) -> Option<Drawn<'_>> {
        if self.window == window {
            return Some(Drawn {
                ui: &self.ui,
                tabs: &self.tabs,
                active: self.active,
                profile: &self.profile,
                guard: &self.guard,
            });
        }
        let pane = self.parked.iter().find(|p| p.window == window)?;
        let (profile, guard) = self.drawn_profile_guard(&pane.profile)?;
        Some(Drawn {
            ui: &pane.ui,
            tabs: &pane.tabs,
            active: pane.active,
            profile,
            guard,
        })
    }

    /// The whole view of window `window`.
    pub(super) fn window_frame(&self, window: Option<WindowId>, cx: &ViewCx<'_>) -> Option<View> {
        let drawn = self.drawn(window)?;
        let active = drawn.active.and_then(|t| drawn.tabs.view_of(t));
        let frame = ui::window::frame(
            drawn.ui,
            drawn.profile,
            self.page_of(active, cx),
            self.glance_over(&drawn, cx),
            cx,
        );
        Some(
            frame
                .children(self.models_card(window, cx))
                .children(self.translate_card(window, cx))
                .children(self.preview_card(window, cx)),
        )
    }

    /// The views every window shows now.
    pub(super) fn all_visible_views(&self) -> Vec<ViewId> {
        let mut views = self.tabs.visible_views();
        for pane in &self.parked {
            views.extend(pane.tabs.visible_views());
        }
        views
    }

    /// Opens a second window on `profile`.
    pub(super) fn open_window(&mut self, profile: ProfileId, cx: &mut AppCx<'_>) {
        self.open_window_with(profile, Vec::new(), cx);
    }

    /// The same, showing `urls` in front.
    pub(super) fn open_window_with(
        &mut self,
        profile: ProfileId,
        urls: Vec<String>,
        cx: &mut AppCx<'_>,
    ) {
        if !berilo_profiles::valid_profile_id(&profile.0) {
            return;
        }
        let id = cx.open_window(SecondWindowSpec {
            title: crate::copy::APP_NAME.to_owned(),
            size: berilo_session_io::window_size(
                self.last_size(),
                self.settings.window_size == WindowSize::Remember,
                OPEN_SIZE,
                MIN_SIZE,
            ),
            min_size: Some(MIN_SIZE),
            input: WindowInput::Controls,
        });
        self.add_pane(Some(id), profile, urls, cx);
    }

    /// Shows the hidden main window again, on the profile of the window
    /// handled now.
    pub(super) fn reopen_main(&mut self, cx: &mut AppCx<'_>) {
        if !self.main_hidden {
            return;
        }
        self.main_hidden = false;
        cx.show_window();
        let profile = self.profile.id.clone();
        self.add_pane(None, profile, Vec::new(), cx);
    }

    /// A new window `window` on `profile` (design flow 4: a profile open in
    /// another window shares its model, and the new window starts on a new
    /// blank tab).
    fn add_pane(
        &mut self,
        window: Option<WindowId>,
        profile: ProfileId,
        urls: Vec<String>,
        cx: &mut AppCx<'_>,
    ) {
        let session = match self
            .engine
            .data_session(&self.data.join("cef").join(&profile.0))
        {
            Ok(session) => session,
            Err(error) => {
                eprintln!("berilo: no data session for the profile: {error}");
                if let Some(id) = window {
                    cx.close_window(id);
                }
                return;
            }
        };
        let shown = self.is_shown(&profile);
        let loaded = shown || self.shelved.iter().any(|s| s.profile.id == profile);
        if !loaded {
            let shelf = self.fresh_profile(&profile);
            self.shelved.push(shelf);
        }
        let Some(mut ui) = self.drawn_profile(&profile).map(Ui::new) else {
            return;
        };
        ui.set_engine_weeks(self.ui.settings.engine_weeks);
        self.parked.push(Parked {
            window,
            profile,
            ui,
            tabs: Lifecycle::new(
                session,
                ViewSize {
                    width: 1,
                    height: 1,
                    scale: 1.0,
                },
            ),
            active: None,
            hovered: None,
            pointer: PagePointer::default(),
            page_starved: false,
            pending_name: None,
            fill: None,
            saved: None,
        });
        self.enter(window);
        self.apply_settings(self.settings.clone(), false);
        if shown {
            self.share_library();
            self.show_pagers();
        } else {
            self.load_profile_files();
        }
        self.refresh_profiles();
        if !shown {
            let effects = self.ui.adopt_profile(&self.profile);
            self.apply(effects, cx);
        } else if urls.is_empty() {
            let effects = self.ui.open_new_tab(&mut self.profile);
            self.apply(effects, cx);
        }
        for url in urls {
            let effects = self.ui.open_url_tab(&mut self.profile, &url);
            self.apply(effects, cx);
        }
    }

    /// Whether some window shows profile `id`.
    pub(super) fn is_shown(&self, id: &ProfileId) -> bool {
        self.profile.id == *id || self.parked.iter().any(|p| p.profile == *id)
    }

    fn drawn_profile(&self, id: &ProfileId) -> Option<&Profile> {
        self.drawn_profile_guard(id).map(|(profile, _)| profile)
    }

    pub(super) fn drawn_profile_guard(&self, id: &ProfileId) -> Option<(&Profile, &Guard)> {
        if self.profile.id == *id {
            return Some((&self.profile, &self.guard));
        }
        self.shelved
            .iter()
            .find(|s| s.profile.id == *id)
            .map(|s| (&s.profile, &s.guard))
    }

    /// `tab` is taken by the handled window, or left the model: every
    /// other window of the profile drops its view of it, and one that was
    /// showing it shows a new blank tab at the end of the pass.
    pub(super) fn release_elsewhere(&mut self, tab: TabId) {
        let id = self.profile.id.clone();
        for pane in self.parked.iter_mut().filter(|p| p.profile == id) {
            if pane.tabs.forget(&mut self.engine, tab) {
                pane.active = None;
                self.robbed.push(pane.window);
            }
        }
    }

    /// Each window whose shown tab moved away or closed shows a new blank tab.
    pub(super) fn refill_robbed(&mut self, cx: &mut AppCx<'_>) {
        let back = self.live_window();
        while let Some(window) = self.robbed.pop() {
            if self.enter(window) && self.active.is_none() {
                let effects = self.ui.open_new_tab(&mut self.profile);
                self.apply(effects, cx);
            }
        }
        self.enter(back);
    }

    /// Takes window `window` away: its views close (its tabs sleep unless
    /// another window shows them), its profile is saved and dropped once no
    /// window shows it. `false` when it is the last window.
    pub(super) fn drop_window(&mut self, window: Option<WindowId>) -> bool {
        let Some(next) = self.windows().into_iter().find(|w| *w != window) else {
            return false;
        };
        if !self.enter(window) {
            return true;
        }
        let entry = self.window_entry();
        let profile = self.profile.id.clone();
        let elsewhere = self
            .parked_with(&profile)
            .flat_map(|p| p.tabs.held())
            .collect();
        self.tabs
            .leave(&mut self.engine, &mut self.profile, &elsewhere, None);
        self.enter(next);
        self.parked.retain(|p| p.window != window);
        self.settle_offers();
        self.drop_unshown(&profile, Some(entry));
        self.refresh_profiles();
        true
    }
}
