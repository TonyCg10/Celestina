//! The full-page capture in the window's own order, over the fake engine: asked from the menu's action, cancelled by Esc, and what each end of it shows.

use std::time::Instant;

use berilo_engine::{
    world::{CaptureError, Captured},
    EngineEvent, ViewId,
};
use celestina_app::{App, Modifiers, UiEvent};

use super::{bench::*, capture::Kept, Message};
use crate::{
    copy,
    ui::page_menu::PageAction,
    web::capture::{k_cancel, k_close, k_discard, Card},
};

const ESCAPE: u32 = 0xff1b;

fn front(b: &Bench) -> ViewId {
    match b.browser.active_view() {
        Some(view) => view,
        None => unreachable!("no page"),
    }
}

fn pump(b: &mut Bench, events: Vec<EngineEvent>) {
    let now = Instant::now();
    b.browser.pump_window(events, now, &mut b.main.cx());
}

fn ask(b: &mut Bench) -> ViewId {
    let view = front(b);
    let effects = b
        .browser
        .page_action(view, PageAction::Capture, &mut b.main.cx());
    assert!(effects.is_empty());
    view
}

fn running(b: &Bench) -> Option<ViewId> {
    b.browser.ui.web.capture.running
}

fn ended(view: ViewId, result: Result<Captured, CaptureError>) -> Vec<EngineEvent> {
    vec![EngineEvent::Captured { view, result }]
}

fn event(b: &mut Bench, event: UiEvent) {
    b.browser.event(event, &mut b.main.cx());
}

#[test]
fn esc_and_the_button_cancel_and_the_engine_hears_it() {
    let mut b = Bench::new();
    let view = ask(&mut b);
    assert_eq!(running(&b), Some(view));
    assert!(b
        .browser
        .grab_key(ESCAPE, Modifiers::default(), &mut b.main.cx()));
    assert_eq!(running(&b), None);
    ask(&mut b);
    event(&mut b, UiEvent::Activate(k_cancel()));
    assert_eq!(running(&b), None);
    assert_eq!(b.browser.engine.cancelled, [view, view]);
}

#[test]
fn a_cut_page_waits_for_the_person() {
    let mut b = Bench::new();
    let view = ask(&mut b);
    let shot = Captured::fake(16_000, 41_200);
    pump(&mut b, ended(view, Ok(shot.clone())));
    assert_eq!(running(&b), None);
    let card = Card::Cut { shot, capped: true };
    assert_eq!(b.browser.ui.web.capture.card, Some(card));
    event(&mut b, UiEvent::Activate(k_discard()));
    assert_eq!(b.browser.ui.web.capture.card, None);
}

#[test]
fn each_failure_is_said_and_a_cancelled_one_is_not_waited_for() {
    for (error, words) in [
        (CaptureError::Failed, copy::CAPTURE_FAILED),
        (CaptureError::TooLarge, copy::CAPTURE_TOO_LARGE),
        (CaptureError::Interrupted, copy::CAPTURE_INTERRUPTED),
    ] {
        let mut b = Bench::new();
        let view = ask(&mut b);
        for event in ended(view, Err(error)) {
            b.browser.capture_heard(&event);
        }
        let said = b.browser.ui.take_notice();
        assert!(said.is_some_and(|(n, _)| n.text == words), "{error:?}");
        assert_eq!(running(&b), None);
    }
    let mut b = Bench::new();
    let view = front(&b);
    pump(&mut b, ended(view, Ok(Captured::fake(900, 2000))));
    assert_eq!(b.browser.ui.web.capture.card, None, "nobody asked");
}

#[test]
fn one_under_way_in_another_window_is_said_as_busy() {
    for (error, words) in [
        (CaptureError::Busy, copy::CAPTURE_BUSY),
        (CaptureError::Failed, copy::CAPTURE_FAILED),
    ] {
        let mut b = Bench::new();
        b.browser.engine.no_capture = Some(error);
        ask(&mut b);
        assert_eq!(running(&b), None, "nothing runs in this window");
        let said = b.browser.ui.take_notice();
        assert!(said.is_some_and(|(n, _)| n.text == words), "{error:?}");
    }
}

#[test]
fn a_selenita_that_does_not_start_leaves_a_card_with_the_folder() {
    let mut b = Bench::new();
    let view = front(&b);
    let folder = std::path::PathBuf::from("/p/Capturas");
    b.say(Message::CaptureKept(view, Kept::Unopened(folder.clone())));
    let card = Card::NoSelenita { folder };
    assert_eq!(b.browser.ui.web.capture.card, Some(card));
    event(&mut b, UiEvent::Activate(k_close()));
    assert_eq!(b.browser.ui.web.capture.card, None);
}
