//! Cookie notices in the window's own order, over the fake engine: who is told to go, what is read and what the person sees and can do.

use std::time::{Duration, Instant};

use berilo_engine::{
    consent::{Notice, Stored, GO, READY, STOP},
    world::{Feature, FrameId, Said, WorldFrame},
    EngineEvent, ViewId,
};
use celestina_app::{App, UiEvent};
use celestina_ui::Key;

use super::{bench::*, page_key};
use crate::{
    ui::{address::k_shield, safety, shield},
    web::cookie_capsule::{k_see, SHOWN_FOR},
};

const SITE: &str = "banco.example";

fn front(b: &Bench) -> ViewId {
    match b.browser.active_view() {
        Some(view) => view,
        None => unreachable!("no page"),
    }
}

fn says(view: ViewId, text: &str) -> EngineEvent {
    let frame = WorldFrame {
        id: FrameId::fake(1),
        top: true,
        url: URL.into(),
    };
    EngineEvent::World {
        view,
        said: Said {
            frame,
            feature: Feature::Cookies,
            text: text.into(),
        },
    }
}

fn pump(b: &mut Bench, events: Vec<EngineEvent>, now: Instant) {
    b.browser.pump_window(events, now, &mut b.main.cx());
    b.browser.sync_safety(now);
}

/// The page commits and its script waits for Berilo's word.
fn arrive(b: &mut Bench, now: Instant) -> ViewId {
    let view = front(b);
    b.browser.arm_cookies();
    let (url, error) = (URL.to_owned(), false);
    let events = vec![
        EngineEvent::Url { view, url },
        EngineEvent::CertState { view, error },
        says(view, READY),
    ];
    pump(b, events, now);
    view
}

/// The script says it is done, and the site has `stored`.
fn settle(b: &mut Bench, view: ViewId, stored: Stored) -> Instant {
    let mut now = Instant::now();
    let hints = ["rejecting", "sent"].map(|word| says(view, word));
    pump(b, hints.into(), now);
    for _ in 0..20 {
        now += Duration::from_secs(1);
        b.browser.time_cookies(now);
        for (view, id) in std::mem::take(&mut b.browser.engine.consent_reads) {
            pump(b, vec![EngineEvent::Consent { view, id, stored }], now);
        }
    }
    now
}

fn words(b: &mut Bench) -> Vec<String> {
    std::mem::take(&mut b.browser.engine.words)
}

fn click(b: &mut Bench, key: Key) {
    b.browser
        .window_event_here(UiEvent::Click(key), &mut b.main.cx());
}

fn shown(b: &Bench) -> Option<Notice> {
    b.browser.cookies_shown().map(|shown| shown.notice)
}

#[test]
fn a_site_left_to_the_person_is_never_told_to_go() {
    let mut b = Bench::new();
    let mut values = b.browser.settings.clone();
    values.cookie_sites.push(SITE.into());
    b.browser.apply_settings(values.clone(), false);
    let view = arrive(&mut b, Instant::now());
    settle(&mut b, view, Stored::Accepted);
    assert_eq!((words(&mut b), shown(&b)), (vec![], None));
    assert!(b.browser.engine.consent_reads.is_empty());
    // Taken off the list, the page that waited is told.
    values.cookie_sites.clear();
    b.browser.apply_settings(values, false);
    assert_eq!(words(&mut b), [GO]);
}

#[test]
fn turned_off_in_the_settings_it_stops_at_once() {
    let mut b = Bench::new();
    let view = arrive(&mut b, Instant::now());
    assert_eq!(b.browser.engine.worlds, [(view, true)]);
    pump(&mut b, vec![says(view, "rejecting")], Instant::now());
    assert_eq!(shown(&b), Some(Notice::Rejecting));
    let mut values = b.browser.settings.clone();
    values.reject_cookies = false;
    b.browser.apply_settings(values, false);
    assert_eq!(
        (words(&mut b), shown(&b)),
        (vec![GO.into(), STOP.into()], None)
    );
    b.browser.arm_cookies();
    assert_eq!(b.browser.engine.worlds, [(view, true), (view, false)]);
}

#[test]
fn rejected_is_said_only_after_the_storage_was_read() {
    for (stored, notice) in [
        (Stored::Rejected, Notice::Rejected),
        (Stored::Nothing, Notice::NotChecked),
        (Stored::Unclear, Notice::NotChecked),
        (Stored::Accepted, Notice::Failed { accepted: true }),
    ] {
        let mut b = Bench::new();
        let view = arrive(&mut b, Instant::now());
        let hints = ["rejecting", "sent"].map(|word| says(view, word));
        pump(&mut b, hints.into(), Instant::now());
        assert_eq!(shown(&b), Some(Notice::Rejecting), "{stored:?}");
        settle(&mut b, view, stored);
        assert_eq!(shown(&b), Some(notice), "{stored:?}");
        // The next document starts from nothing.
        pump(
            &mut b,
            vec![EngineEvent::CertState { view, error: false }],
            Instant::now(),
        );
        assert_eq!(shown(&b), None);
    }
}

#[test]
fn the_capsule_says_a_stored_acceptance_once_and_leads_to_the_card() {
    let mut b = Bench::new();
    b.browser.ui.web.cookies.set_page(SIZE.0);
    let view = arrive(&mut b, Instant::now());
    settle(&mut b, view, Stored::Accepted);
    let now = Instant::now();
    pump(&mut b, Vec::new(), now);
    b.main.draw(&b.browser);
    assert!(b.main.tree.node_by_key(k_see()).is_some());
    // Beside it the page keeps the pointer.
    let Some(page) = b.main.tree.node_by_key(page_key()) else {
        unreachable!("no page area");
    };
    let page = b.main.tree.rect(page);
    let soon = Instant::now() + Duration::from_secs(1);
    let beside = b.main.tree.raw_area_at(page.x + 5.0, page.y + 30.0, soon);
    assert_eq!(beside, Some(page_key()));
    click(&mut b, k_see());
    assert_eq!(b.browser.ui.panel(), Some(safety::Panel::Shield));
    assert_eq!(b.main.asks.focus, Some(shield::k_blocking()));
    b.main.draw(&b.browser);
    assert!(b.main.tree.node_by_key(k_see()).is_none(), "once");
    let Some(card) = b.main.tree.node_by_key(safety::k_panel()) else {
        unreachable!("no card");
    };
    // The card takes the pointer, and the page under it keeps its own.
    let card = b.main.tree.rect(card);
    let later = Instant::now() + Duration::from_secs(1);
    let x = card.x + card.w - 3.0;
    let over = |y| b.main.tree.raw_area_at(x, y, later);
    assert_eq!(over(card.y + 3.0), None);
    assert_eq!(over(card.y + card.h + 20.0), Some(page_key()));
    // A press on the button does not count as one outside the card.
    b.browser
        .pressed_outside(safety::k_panel(), &[k_shield()], &mut b.main.cx());
    assert!(b.browser.ui.panel().is_some());
}

#[test]
fn a_refused_click_shows_no_capsule() {
    let mut b = Bench::new();
    b.browser.ui.web.cookies.set_page(SIZE.0);
    let view = arrive(&mut b, Instant::now());
    let hints = ["rejecting", "refused"].map(|word| says(view, word));
    pump(&mut b, hints.into(), Instant::now());
    let now = settle(&mut b, view, Stored::Nothing);
    assert_eq!(shown(&b), Some(Notice::Failed { accepted: false }));
    pump(&mut b, Vec::new(), now + SHOWN_FOR);
    b.main.draw(&b.browser);
    assert!(b.main.tree.node_by_key(k_see()).is_none());
}

#[test]
fn not_here_leaves_the_site_to_the_person() {
    let mut b = Bench::new();
    let view = arrive(&mut b, Instant::now());
    settle(&mut b, view, Stored::Accepted);
    b.browser.sync_safety(Instant::now());
    click(&mut b, k_shield());
    words(&mut b);
    click(&mut b, shield::k_not_here());
    assert_eq!(b.browser.settings.cookie_sites, [SITE]);
    assert_eq!((words(&mut b), shown(&b)), (vec![STOP.into()], None));
}

#[test]
fn a_failure_stays_until_the_storage_is_gone() {
    let mut b = Bench::new();
    let view = arrive(&mut b, Instant::now());
    settle(&mut b, view, Stored::Accepted);
    b.browser.sync_safety(Instant::now());
    // The engine cannot read the profile's cookies.
    click(&mut b, shield::k_clear());
    assert_eq!(shown(&b), Some(Notice::Failed { accepted: true }));
    b.browser.engine.domains = Some(vec![(format!(".{SITE}"), 1), (".otro.example".into(), 1)]);
    click(&mut b, shield::k_clear());
    assert_eq!(b.browser.engine.cleared, [[SITE]]);
    assert_eq!(shown(&b), None);
}
