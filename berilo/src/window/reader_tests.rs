//! Reading mode in the window's own order, over the fake engine: the button, the shortcut, Escape, the card and what the page is sent.

use std::time::Instant;

use berilo_engine::{
    world::{Feature, FrameId, Said, WorldFrame},
    EngineEvent, ViewId,
};
use berilo_reader::{text, Command};
use celestina_app::{App, UiEvent};
use celestina_ui::Key;

use super::bench::*;
use crate::ui::{reader, reader::ReaderClick, safety};

fn front(b: &Bench) -> ViewId {
    match b.browser.active_view() {
        Some(view) => view,
        None => unreachable!("no page"),
    }
}

fn says(view: ViewId, word: &str) -> EngineEvent {
    let frame = WorldFrame {
        id: FrameId::fake(7),
        top: true,
        url: URL.into(),
    };
    EngineEvent::World {
        view,
        said: Said {
            frame,
            feature: Feature::Reader,
            text: word.into(),
        },
    }
}

fn pump(b: &mut Bench, events: Vec<EngineEvent>) {
    let now = Instant::now();
    b.browser.pump_window(events, now, &mut b.main.cx());
    b.browser.sync_safety(now);
}

fn commits(view: ViewId, url: &str) -> EngineEvent {
    let url = url.to_owned();
    EngineEvent::Url { view, url }
}

/// The page commits and its script says there is an article.
fn arrive(b: &mut Bench) -> ViewId {
    let view = front(b);
    b.browser.arm_reader();
    pump(b, vec![commits(view, URL), says(view, "readable")]);
    view
}

fn sent(b: &mut Bench) -> Vec<String> {
    let sends = std::mem::take(&mut b.browser.engine.sends);
    sends.into_iter().map(|(_, text)| text).collect()
}

fn click(b: &mut Bench, key: Key) {
    b.browser
        .window_event_here(UiEvent::Click(key), &mut b.main.cx());
}

#[test]
fn button_only_with_an_article() {
    let mut b = Bench::new();
    let view = front(&b);
    b.browser.arm_reader();
    assert_eq!(b.browser.engine.scripts, [(view, Feature::Reader, true)]);
    pump(&mut b, vec![commits(view, URL)]);
    assert_eq!(b.browser.reader_shown(), None);
    pump(&mut b, vec![says(view, "unreadable")]);
    assert_eq!(b.browser.reader_shown(), None);
    pump(&mut b, vec![says(view, "readable")]);
    assert_eq!(b.browser.reader_shown(), Some(false));
    // A page the engine says is no web page has no button, whatever is said.
    pump(&mut b, vec![commits(view, "about:blank")]);
    pump(&mut b, vec![says(view, "readable")]);
    assert_eq!(b.browser.reader_shown(), None);
}

#[test]
fn the_book_goes_in_and_out_with_the_saved_look() {
    let mut b = Bench::new();
    let view = arrive(&mut b);
    sent(&mut b);
    let look = b.browser.settings.reader_look;
    click(&mut b, reader::k_book());
    assert_eq!(sent(&mut b), [text(Command::Enter(look))]);
    pump(&mut b, vec![says(view, "reading")]);
    assert_eq!(b.browser.reader_shown(), Some(true));

    // The card: a change is kept and the drawn article follows it.
    click(&mut b, reader::k_look());
    assert_eq!(b.browser.ui.panel(), Some(safety::Panel::Reader));
    click(&mut b, reader::k_larger());
    assert_eq!(b.browser.settings.reader_look, look.larger());
    assert_eq!(sent(&mut b), [text(Command::Look(look.larger()))]);

    // Escape closes the card first, then the article.
    assert!(!b.browser.reader_escape());
    click(&mut b, reader::k_look());
    assert!(b.browser.reader_escape());
    assert_eq!(sent(&mut b), [text(Command::Leave)]);
    pump(&mut b, vec![says(view, "left")]);
    assert_eq!(b.browser.reader_shown(), Some(false));
    assert!(!b.browser.reader_escape());
}

#[test]
fn a_change_of_address_leaves_and_asks_again() {
    let mut b = Bench::new();
    let view = arrive(&mut b);
    sent(&mut b);
    // The same page by another fragment is the same page.
    pump(&mut b, vec![commits(view, &format!("{URL}#nota"))]);
    assert_eq!(sent(&mut b), [""; 0]);
    pump(&mut b, vec![commits(view, "https://banco.example/otra")]);
    let asked = [text(Command::Leave), text(Command::Check)];
    assert_eq!(sent(&mut b), asked);
    assert_eq!(b.browser.reader_shown(), None);
    // A document that is gone is not asked twice.
    b.browser.engine.gone = true;
    let error = false;
    pump(&mut b, vec![EngineEvent::CertState { view, error }]);
    assert_eq!(sent(&mut b), [text(Command::Leave)]);
}

#[test]
fn without_an_article_the_shortcut_says_so() {
    let mut b = Bench::new();
    let view = front(&b);
    b.browser.arm_reader();
    pump(&mut b, vec![commits(view, URL), says(view, "unreadable")]);
    sent(&mut b);
    assert_eq!(b.browser.reader_asks(ReaderClick::Toggle), None);
    assert!(b
        .browser
        .ui
        .take_notice()
        .is_some_and(|(n, _)| n.text == crate::copy::READER_NONE));
    // The registered combination asks the same.
    let toggle = crate::prefs_ui::Shortcut::Reader.id();
    assert!(b.browser.keys.iter().any(|s| s.id == toggle));
    b.browser.shortcut(toggle, &mut b.main.cx());
    assert_eq!(sent(&mut b), [""; 0]);
}
