//! The window's side of the offer to save a new account (BER-24, threat model 7.6): which sign-ups reach the vault's model, when its card is drawn, and the clicks on it. The model is `vault::save_offer`, the card `web::save_offer`.

use std::time::Instant;

use berilo_engine::{bridge::Typed, EngineEvent, ViewId};
use celestina_app::{AppCx, TickCx, UiEvent, ViewCx, WindowId};
use celestina_ui::View;

use super::{page_key, Browser, Host, Message};
use crate::{
    vault::{menu::Text, save_offer::OfferShown, secret::Secret},
    web::{focus_list::TabSite, save_offer},
};

impl<E: Host> Browser<E> {
    /// The guard let a sign-up through. Only a tab's page is offered: a
    /// glance leaves no trace, and its card would have no tab to stand over.
    pub(super) fn signed_up(
        &mut self,
        view: ViewId,
        frame: &str,
        origin: &str,
        user: &Typed,
        password: &Typed,
    ) {
        if !self.is_tab(view) || !self.vault.wants_signup(origin) {
            return;
        }
        let mut secret = Secret::new();
        if !secret.push(password.as_str().as_bytes()) {
            return;
        }
        let user = Text::new(user.as_str());
        let now = Instant::now();
        let outs = self.vault.signup(view, frame, origin, user, secret, now);
        self.vault_outs(outs);
    }

    pub(super) fn signup_gone(&mut self, view: ViewId, frame: &str) {
        let outs = self.vault.signup_gone(view, frame, Instant::now());
        self.vault_outs(outs);
        // On a locked vault the card is up at once, and nothing else draws it.
        if self.vault.offer_shown(view).is_some() {
            if let Some(sender) = &self.sender {
                let _ = sender.send(Message::Wake);
            }
        }
    }

    /// Whether `view` is a tab of some window, asleep ones and glances out.
    fn is_tab(&self, view: ViewId) -> bool {
        self.owner_of(view)
            .and_then(|window| self.drawn(window))
            .is_some_and(|drawn| drawn.tabs.tab_of(view).is_some())
    }

    /// Wipes the offers whose tab, window or engine is gone.
    pub(super) fn settle_offers(&mut self) {
        let gone: Vec<ViewId> = self
            .vault
            .offer_views()
            .filter(|view| self.stopped || !self.is_tab(*view))
            .collect();
        if !gone.is_empty() {
            self.vault.retain_offers(|view| !gone.contains(&view));
        }
    }

    pub(super) fn offer_heard(&mut self, event: &EngineEvent) {
        if let EngineEvent::Closed { view } | EngineEvent::Crashed { view } = event {
            self.vault.retain_offers(|v| v != *view);
        }
    }

    /// The card of `window` as it would be drawn now: of the tab in front,
    /// with nothing of Berilo over the page. The vault menu and the list
    /// under a field go first, and the card waits for them.
    fn offer_in(&self, window: Option<WindowId>) -> Option<OfferShown> {
        let drawn = self.drawn(window)?;
        let view = drawn.active.and_then(|tab| drawn.tabs.view_of(tab))?;
        let free = !self.stopped
            && drawn.tabs.glance().is_none()
            && !drawn.ui.covers_undimmed(drawn.profile)
            && !drawn.ui.finder_open()
            && drawn.ui.web.fullscreen.view().is_none()
            && !self.focus_list_up(window);
        self.vault.offer_shown(view).filter(|_| free)
    }

    /// Whether the window's card must be drawn again: it is up, or was.
    pub(super) fn flush_offer(&mut self) -> bool {
        self.offer_in(self.window).is_some() || self.ui.web.save_offer.up()
    }

    pub(super) fn offer_card(&self, window: Option<WindowId>, cx: &ViewCx<'_>) -> Option<View> {
        let shown = self.offer_in(window)?;
        let drawn = self.drawn(window)?;
        let page = drawn.ui.web.save_offer.page();
        if page <= 0.0 {
            return None;
        }
        let tab = drawn.active.and_then(|id| {
            Some(TabSite {
                url: &drawn.profile.tab(id)?.url,
                icon: drawn.ui.favicons.of(id)?,
            })
        });
        Some(save_offer::view(&shown, tab, page, cx))
    }

    /// Reads the last layout: a card that appeared, moved or changed what it
    /// asks counts its half second again.
    pub(super) fn offer_tick(&mut self, cx: &mut TickCx<'_>) {
        self.settle_offers();
        let page = cx.rect_of(page_key()).map(|rect| rect.w);
        if page.is_some_and(|page| self.ui.web.save_offer.set_page(page)) {
            cx.redraw();
        }
        match self.offer_in(self.window) {
            Some(shown) => {
                if self.ui.web.save_offer.tick(&shown, cx) {
                    self.vault.offer_moved(shown.view, cx.now());
                }
            }
            None => self.ui.web.save_offer.clear(),
        }
    }

    /// A click or a scroll on the card; `true` when `ev` was the card's.
    pub(super) fn offer_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                let Some(click) = save_offer::clicked(*key) else {
                    return false;
                };
                let shown = self
                    .offer_in(self.window)
                    .filter(|shown| self.ui.web.save_offer.seen(shown));
                if let Some(shown) = shown {
                    let outs = self.vault.offer_click(shown.view, click, Instant::now());
                    self.vault_outs(outs);
                    self.flush_vault(cx);
                }
                true
            }
            UiEvent::Scroll(key, ..) => {
                save_offer::is_ground(*key) || save_offer::clicked(*key).is_some()
            }
            _ => false,
        }
    }

    /// Settings: every site may be asked about again.
    pub(super) fn forget_never(&mut self) {
        let outs = self.vault.forget_never();
        self.vault_outs(outs);
        self.show_never();
    }

    /// The count of the never list, for the settings page of every window.
    pub(super) fn show_never(&mut self) -> bool {
        let count = self.vault.never().len();
        for pane in &mut self.parked {
            pane.ui.set_vault_never(count);
        }
        self.ui.set_vault_never(count)
    }
}
