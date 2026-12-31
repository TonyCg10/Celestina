//! The offer to save a new account in the window's own order: the page's report, the frame that draws the card, the clicks on it, and every tab, window and card it gives way to.

use std::time::{Duration, Instant};

use berilo_core::{SidebarMode, Tab, TabId};
use berilo_engine::{
    bridge::{BridgeMessage, FieldKind},
    EngineEvent, ViewId,
};
use berilo_vault_io::{
    control::{Done, Job},
    focus::{FocusAnswer, Found},
    items::{ItemAnswer, ItemJob},
    menu::Status,
    save_offer::{OfferClick, OfferPage},
};
use celestina_app::WindowId;

use super::{bench::BANK, focus_list_tests::Desk, Message};
use crate::{
    prompts::ARM_AFTER,
    web::save_offer::{k_card, k_never, k_not_now, k_save},
};

const ORIGIN: &str = "https://banco.example";

impl Desk {
    /// The window's page reports a sign-up and then that its form went.
    fn signs_up(&mut self, window: Option<WindowId>) {
        self.b.answer(ItemJob::Suite, ItemAnswer::Suite(true));
        self.press_at(window, self.page_point(window));
        let (user, password) = ("ana".to_owned().into(), "cl4ve".to_owned().into());
        self.bridge(window, BridgeMessage::Signup { user, password });
        self.bridge(window, BridgeMessage::SignupGone);
    }

    /// Answers the last read of the vault: no login in it.
    fn nothing_listed(&mut self) {
        let Some(token) = self.jobs.try_iter().find_map(|job| match job {
            Job::Focus { token, .. } => Some(token),
            _ => None,
        }) else {
            unreachable!("the vault was not read");
        };
        let result = Ok(FocusAnswer::List(Found::new(Vec::new())));
        self.b.say(Message::Vault(Done::Focus { token, result }));
    }

    /// The card on show in `window`, not armed yet.
    fn offered(&mut self, window: Option<WindowId>) -> ViewId {
        self.signs_up(window);
        self.nothing_listed();
        self.frames(window);
        assert!(self.drawn(window, k_card()));
        self.view(window)
    }

    fn arm_card(&mut self, view: ViewId) {
        let before = Instant::now() - ARM_AFTER - Duration::from_millis(1);
        self.b.browser.vault.offer_moved(view, before);
    }

    fn page_of_card(&self, view: ViewId) -> Option<OfferPage> {
        self.b.browser.vault.offer_shown(view).map(|s| s.page)
    }

    fn held(&self) -> usize {
        self.b.browser.vault.offer_views().count()
    }
}

#[test]
fn a_sign_up_is_saved_by_a_click_on_its_card() {
    let mut d = Desk::new(SidebarMode::Full);
    let view = d.offered(None);
    d.page_got();
    d.click(None, k_save());
    assert_eq!(d.page_of_card(view), Some(OfferPage::Ask), "not armed");
    d.arm_card(view);
    d.click(None, k_save());
    assert_eq!(d.page_of_card(view), Some(OfferPage::Busy));
    d.nothing_listed();
    let job = d.jobs.try_iter().find_map(|job| match job {
        Job::Items(job @ ItemJob::Save(_)) => Some(job),
        _ => None,
    });
    let Some(job) = job else {
        unreachable!("nothing was saved");
    };
    let id = BANK.into();
    d.b.answer(job, ItemAnswer::Saved { id, synced: true });
    d.frames(None);
    assert_eq!(d.page_of_card(view), Some(OfferPage::Saved));
    assert!(d.drawn(None, k_card()) && !d.drawn(None, k_save()));
    // The clicks were the card's alone, and the page kept the keyboard.
    assert_eq!(d.page_got(), []);
    assert!(d.page_has_keys());
    assert!(d.b.browser.engine.sent.is_empty(), "the page hears nothing");
}

#[test]
fn not_now_and_never_take_the_card_away() {
    for (key, never) in [(k_not_now(), 0), (k_never(), 1)] {
        let mut d = Desk::new(SidebarMode::Rail);
        let view = d.offered(None);
        d.arm_card(view);
        d.click(None, key);
        d.frames(None);
        assert!(!d.drawn(None, k_card()));
        assert_eq!(d.held(), 0);
        assert_eq!(d.b.browser.vault.never().len(), never);
    }
}

#[test]
fn a_locked_vault_brings_the_card_up_at_once() {
    let mut d = Desk::new(SidebarMode::Full);
    d.b.browser.vault.status = Status::Locked;
    d.signs_up(None);
    d.frames(None);
    assert!(d.drawn(None, k_card()));
}

/// Berilo has no private windows; a glance is the page that leaves nothing.
#[test]
fn a_private_window_offers_nothing() {
    let mut d = Desk::new(SidebarMode::Full);
    d.b.browser
        .open_glance("https://otra.example/", &mut d.b.main.cx());
    let Some(glance) = d.b.browser.tabs.glance().map(|g| g.view) else {
        unreachable!("no glance");
    };
    let typed = |text: &str| text.to_owned().into();
    let (user, password) = (typed("ana"), typed("cl4ve"));
    d.b.browser.signed_up(glance, "f", ORIGIN, &user, &password);
    d.b.browser
        .signed_up(ViewId(99), "f", ORIGIN, &user, &password);
    assert_eq!(d.held(), 0);
}

#[test]
fn the_card_waits_for_the_vault_menu_and_the_account_list() {
    let mut d = Desk::new(SidebarMode::Full);
    let view = d.offered(None);
    d.b.open_menu(None);
    d.frames(None);
    assert!(!d.drawn(None, k_card()), "under the menu");
    d.b.browser.close_vault_panel();
    d.arm_card(view);
    d.frames(None);
    assert!(d.drawn(None, k_card()));
    d.click(None, k_save());
    assert_eq!(d.page_of_card(view), Some(OfferPage::Ask), "it arms again");

    d.focus_field(None, FieldKind::Login);
    d.read(Vec::new());
    d.frames(None);
    assert!(!d.drawn(None, k_card()), "with the list");
    d.b.browser.vault.close_focus();
    d.frames(None);
    assert!(d.drawn(None, k_card()));
}

#[test]
fn a_shared_screen_hides_the_card() {
    let mut d = Desk::new(SidebarMode::Full);
    let view = d.offered(None);
    d.b.share(view);
    d.b.say(Message::Wake);
    d.frames(None);
    assert!(!d.drawn(None, k_card()));
    assert_eq!(d.held(), 1, "the offer stays");
}

#[test]
fn only_the_tab_in_front_shows_its_card_and_a_closed_one_is_wiped() {
    let mut d = Desk::new(SidebarMode::Full);
    d.offered(None);
    let other = TabId(77);
    let tab = Tab::new(other, "https://otra.example/");
    d.b.browser.profile.spaces[0].tabs.push(tab);
    d.b.browser.show(Some(other));
    d.frames(None);
    assert!(!d.drawn(None, k_card()));
    assert_eq!(d.held(), 1);
    d.b.browser.show(Some(TabId(1)));
    d.frames(None);
    assert!(d.drawn(None, k_card()));
    let b = &mut d.b.browser;
    let _ = b.tabs.close(&mut b.engine, &mut b.profile, TabId(1));
    d.frames(None);
    assert_eq!(d.held(), 0);
}

/// Both cards stand in the same place and ask the same.
#[test]
fn the_card_of_another_tab_is_a_new_card() {
    let mut d = Desk::new(SidebarMode::Full);
    d.b.browser.vault.status = Status::Locked;
    d.signs_up(None);
    d.frames(None);
    let other = TabId(77);
    let tab = Tab::new(other, "https://otra.example/");
    d.b.browser.profile.spaces[0].tabs.push(tab);
    d.b.browser.show(Some(other));
    let view = d.view(None);
    let (user, password) = ("eva".to_owned().into(), "0tr4".to_owned().into());
    let origin = "https://otra.example";
    d.b.browser.signed_up(view, "f", origin, &user, &password);
    d.b.browser.signup_gone(view, "f");
    d.b.browser.show(Some(TabId(1)));
    d.frames(None);
    d.arm_card(view);
    d.b.browser.show(Some(other));
    d.frames(None);
    assert!(d.drawn(None, k_card()));
    d.click(None, k_never());
    assert_eq!(d.b.browser.vault.never().len(), 0, "it arms again");
    assert_eq!(d.page_of_card(view), Some(OfferPage::Ask));
}

#[test]
fn a_closed_window_and_a_crash_wipe_the_offer() {
    let (mut d, window) = Desk::with_other(SidebarMode::Full);
    let view = d.offered(window);
    assert!(!d.drawn(None, k_card()), "only in its window");
    d.b.browser.drop_window(window);
    assert_eq!(d.held(), 0);
    assert_eq!(d.page_of_card(view), None);

    let mut d = Desk::new(SidebarMode::Full);
    let view = d.offered(None);
    let crash = vec![EngineEvent::Crashed { view }];
    d.b.browser
        .pump_window(crash, Instant::now(), &mut d.b.main.cx());
    assert_eq!(d.held(), 0);
}

#[test]
fn another_profile_in_the_window_wipes_the_offer() {
    let mut d = Desk::new(SidebarMode::Full);
    d.offered(None);
    d.b.browser.create_profile("Otro", "blue");
    d.b.say(Message::Wake);
    assert_eq!(d.held(), 0);
}

#[test]
fn a_stopped_engine_wipes_the_offer() {
    let mut d = Desk::new(SidebarMode::Full);
    d.offered(None);
    d.b.browser.engine_stopped();
    assert_eq!(d.held(), 0);
}

#[test]
fn the_settings_empty_the_never_list() {
    let mut d = Desk::new(SidebarMode::Full);
    let view = d.offered(None);
    d.arm_card(view);
    let outs =
        d.b.browser
            .vault
            .offer_click(view, OfferClick::NeverHere, Instant::now());
    d.b.browser.vault_outs(outs);
    d.jobs.try_iter().for_each(drop);
    d.b.browser.forget_never();
    assert!(d.b.browser.vault.never().is_empty());
    assert!(matches!(d.jobs.try_iter().last(), Some(Job::SaveNever(never)) if never.is_empty()));
}
