//! The page turner in the window's own order, over the fake engine: what a gesture sends to the page and what is said when there is none.

use std::time::Instant;

use berilo_engine::{
    world::{Feature, FrameId, Said, WorldFrame},
    EngineEvent, ViewId,
};
use celestina_app::Modifiers;
use serde_json::Value;

use super::{bench::*, pager::Want};
use crate::copy;

fn front(b: &Bench) -> ViewId {
    match b.browser.active_view() {
        Some(view) => view,
        None => unreachable!("no page"),
    }
}

fn says(view: ViewId, word: &str, top: bool) -> EngineEvent {
    let frame = WorldFrame {
        id: FrameId::fake(9),
        top,
        url: URL.into(),
    };
    let (feature, text) = (Feature::Pager, word.into());
    let said = Said {
        frame,
        feature,
        text,
    };
    EngineEvent::World { view, said }
}

fn pump(b: &mut Bench, events: Vec<EngineEvent>) {
    b.browser
        .pump_window(events, Instant::now(), &mut b.main.cx());
}

/// A bench whose page script has said it is there.
fn armed() -> (Bench, ViewId) {
    let mut b = Bench::new();
    let view = front(&b);
    b.browser.arm_pager();
    pump(&mut b, vec![says(view, "ready", true)]);
    b.browser.engine.sends.clear();
    (b, view)
}

/// What the page was sent, each `go` as its word and remembered signature.
fn sent(b: &Bench) -> Vec<String> {
    let words = b.browser.engine.sends.iter().map(|(_, text)| {
        let value: Value = serde_json::from_str(text).unwrap_or_default();
        match value["go"].as_str() {
            Some(go) => format!("{go} {}", value["sig"].as_str().unwrap_or("-")),
            None => text.clone(),
        }
    });
    words.collect()
}

fn hears(b: &mut Bench, view: ViewId, word: &str) {
    pump(b, vec![says(view, word, true)]);
}

fn kept(b: &Bench) -> usize {
    b.browser.pager_memory.values().map(|m| m.len()).sum()
}

const ONE: u32 = 0x31;
const TWO: u32 = 0x32;

fn key(b: &mut Bench, keysym: u32) -> bool {
    b.browser.pager_takes(keysym, Modifiers::default())
}

#[test]
fn a_gesture_asks_the_front_page_for_its_next_previous_or_more() {
    let (mut b, view) = armed();
    assert!(b
        .browser
        .engine
        .scripts
        .contains(&(view, Feature::Pager, true)));
    b.browser.turn_page(Want::Next);
    b.browser.turn_page(Want::Prev);
    b.browser.turn_page(Want::More);
    assert_eq!(sent(&b), ["next -", "prev -", "more -"]);
}

#[test]
fn a_frame_inside_the_page_cannot_take_the_page_turner() {
    let mut b = Bench::new();
    let view = front(&b);
    b.browser.arm_pager();
    b.browser.engine.sends.clear();
    pump(&mut b, vec![says(view, "ready", false)]);
    b.browser.turn_page(Want::Next);
    assert!(b.browser.engine.sends.is_empty());
}

#[test]
fn a_digit_picks_and_the_pick_goes_with_the_next_gesture() {
    let (mut b, view) = armed();
    b.browser.turn_page(Want::Next);
    hears(&mut b, view, "ask 2");
    assert!(b.browser.ui.web.video.asks(view));
    b.browser.engine.sends.clear();
    assert!(key(&mut b, TWO));
    assert_eq!(sent(&b), [r#"{"pick":2}"#]);
    hears(&mut b, view, "picked div>nav.pages|pager");
    assert!(!b.browser.ui.web.video.asks(view));
    assert!(!key(&mut b, ONE), "the question is over");
    b.browser.engine.sends.clear();
    b.browser.turn_page(Want::Prev);
    b.browser.turn_page(Want::More);
    assert_eq!(sent(&b), ["prev div>nav.pages|pager", "more -"]);
    assert!(b.browser.pager_is_kept());
    b.browser.forget_pager(view);
    assert_eq!(kept(&b), 0);
}

#[test]
fn escape_another_key_or_a_second_gesture_closes_the_question() {
    let (mut b, view) = armed();
    for (keysym, taken) in [(0xff1b, true), (0x61, false), (0x33, false)] {
        b.browser.turn_page(Want::Next);
        hears(&mut b, view, "ask 2");
        assert!(!key(&mut b, 0xffe1), "a modifier alone");
        b.browser.engine.sends.clear();
        assert_eq!(key(&mut b, keysym), taken, "{keysym:#x}");
        assert_eq!(sent(&b), ["cancel"]);
        assert!(!b.browser.ui.web.video.asks(view));
    }
    b.browser.turn_page(Want::Next);
    hears(&mut b, view, "ask 2");
    assert!(b.browser.pager_cancel());
    assert!(!b.browser.pager_cancel());
}

#[test]
fn no_key_is_taken_once_something_else_covers_the_question() {
    let (mut b, view) = armed();
    b.browser.turn_page(Want::Next);
    hears(&mut b, view, "ask 2");
    let other = copy::LOADING_MORE;
    b.browser
        .ui
        .web
        .video
        .say(view, "info", other, Instant::now());
    assert!(!key(&mut b, ONE));
}

#[test]
fn words_nobody_asked_for_change_nothing() {
    let (mut b, view) = armed();
    for word in ["ask 3", "picked nav|pager", "lost", "none", "more"] {
        hears(&mut b, view, word);
    }
    assert!(!b.browser.ui.web.video.asks(view));
    assert_eq!(kept(&b), 0);
    // One control alone is asked about only when the remembered one went.
    b.browser.turn_page(Want::Next);
    hears(&mut b, view, "ask 1");
    assert!(!b.browser.ui.web.video.asks(view));
    b.browser.turn_page(Want::Next);
    hears(&mut b, view, "lost");
    hears(&mut b, view, "ask 1");
    assert!(b.browser.ui.web.video.asks(view));
    hears(&mut b, view, "picked a\"b");
    assert_eq!(kept(&b), 0);
    hears(&mut b, view, "closed");
    assert!(!b.browser.ui.web.video.asks(view));
}

#[test]
fn another_document_closes_the_question() {
    let (mut b, view) = armed();
    b.browser.turn_page(Want::More);
    hears(&mut b, view, "ask 2");
    hears(&mut b, view, "ready");
    assert!(!b.browser.ui.web.video.asks(view));
    hears(&mut b, view, "picked div|more:load more");
    assert_eq!(kept(&b), 0);
}
