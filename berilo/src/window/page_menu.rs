//! A page's right-click menu in the window: opening it, and what a picked row does.

use std::time::Instant;

use berilo_core::{omnibox, ProfileId};
use berilo_engine::{PageMenu, ViewId};
use celestina_app::AppCx;

use super::{page_key, Browser, Host};
use crate::{
    clipboard,
    guard::Task,
    ui::{page_menu::PageAction, Effect},
};

impl<E: Host> Browser<E> {
    /// Opens the menu for what the right click fell on, when its page is
    /// still the one that takes the input.
    pub(super) fn open_page_menu(&mut self, view: ViewId, under: PageMenu, cx: &mut AppCx<'_>) {
        if self.active_view() != Some(view) || self.ui.sheet().is_some_and(|s| s.blocks_page()) {
            return;
        }
        self.ui.web.pager_kept = self.pager_is_kept();
        let items = self.ui.page_menu(view, under, &self.profile, &self.phones);
        cx.open_menu_in(self.window, page_key(), items);
    }

    /// Does the picked row; the page may have gone since the menu opened.
    pub(super) fn page_action(
        &mut self,
        view: ViewId,
        action: PageAction,
        cx: &mut AppCx<'_>,
    ) -> Vec<Effect> {
        if self.active_view() != Some(view) {
            return Vec::new();
        }
        // A sheet that came up while the menu was open takes the page's input.
        if matches!(action, PageAction::Edit(_) | PageAction::Paste)
            && self.ui.sheet().is_some_and(|s| s.blocks_page())
        {
            return Vec::new();
        }
        match action {
            PageAction::Back => return vec![Effect::Back],
            PageAction::Forward => return vec![Effect::Forward],
            PageAction::Reload => return vec![Effect::Reload],
            PageAction::Print => return vec![Effect::Print],
            PageAction::Float => self.float_press(Instant::now()),
            PageAction::Images => self.open_gallery(view),
            PageAction::Capture => self.start_capture(view),
            PageAction::ForgetPager => self.forget_pager(view),
            PageAction::Open(url) => {
                return self.run_tasks(vec![Task::OpenTab {
                    view,
                    url,
                    background: true,
                }]);
            }
            PageAction::OpenInSpace(url, space) => {
                self.open_behind(space, None, &url);
            }
            PageAction::OpenInProfile(url, profile) => self.open_in_profile(profile, &url, cx),
            PageAction::Search(text) => {
                let template = self.ui.settings_values().engine_template();
                if let Some(url) = omnibox::search_url(template, &text) {
                    return self.ui.open_url_tab(&mut self.profile, url.as_str());
                }
            }
            PageAction::SearchGlance(text) => {
                let template = self.ui.settings_values().engine_template();
                if let Some(url) = omnibox::search_url(template, &text) {
                    return vec![Effect::OpenGlance(url.into())];
                }
            }
            PageAction::CopyText(text) => {
                cx.copy_typed(clipboard::copy_offers(text, String::new(), Vec::new()));
            }
            PageAction::SendAddress(url, to) => self.send_address(url, to),
            PageAction::SendImage(url, to) => self.send_image(view, &url, to),
            // The pick is the gesture the copy, the paste and the download
            // are asked to follow.
            PageAction::SaveImage(url) => {
                self.guard.input(view, Instant::now());
                self.engine.save(view, &url);
            }
            PageAction::CopyImage(url) => {
                let id = self.ask_copy(view);
                self.engine.copy_image(view, &url, id);
            }
            PageAction::Edit(command) => {
                self.guard.input(view, Instant::now());
                self.engine.edit(view, command);
            }
            PageAction::Paste => self.paste_into(view, cx),
        }
        Vec::new()
    }

    /// Opens `url` in a window of `profile`, a new one when none shows it.
    /// Nothing but the address crosses.
    fn open_in_profile(&mut self, profile: ProfileId, url: &str, cx: &mut AppCx<'_>) {
        let back = self.live_window();
        let shown = self.parked_with(&profile).map(|p| p.window).next();
        match shown {
            Some(window) => {
                self.enter(window);
                match window {
                    Some(id) => cx.raise_window(id),
                    None => cx.activate(),
                }
            }
            None => self.open_window(profile.clone(), cx),
        }
        if self.profile.id == profile {
            let effects = self.ui.open_url_tab(
                &mut self.profile,
                &crate::blocker::shorteners::cleaned(url, self.settings.clean_links),
            );
            self.apply(effects, cx);
        }
        self.enter(back);
    }
}
