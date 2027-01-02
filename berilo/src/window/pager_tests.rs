//! The page turner in the window's own order, over the fake engine: what a gesture sends to the page and what is said when there is none.

use std::time::Instant;

use berilo_engine::{
    world::{Feature, FrameId, Said, WorldFrame},
    EngineEvent, ViewId,
};

use super::bench::*;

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

#[test]
fn the_gesture_asks_the_front_page_for_its_next_or_previous() {
    let mut b = Bench::new();
    let view = front(&b);
    b.browser.arm_pager();
    assert!(b
        .browser
        .engine
        .scripts
        .contains(&(view, Feature::Pager, true)));
    pump(&mut b, vec![says(view, "ready", true)]);
    b.browser.engine.sends.clear();
    b.browser.turn_page(true);
    b.browser.turn_page(false);
    let sent: Vec<_> = b
        .browser
        .engine
        .sends
        .iter()
        .map(|(_, t)| t.as_str())
        .collect();
    assert_eq!(sent, ["next", "prev"]);
}

#[test]
fn a_frame_inside_the_page_cannot_take_the_page_turner() {
    let mut b = Bench::new();
    let view = front(&b);
    b.browser.arm_pager();
    b.browser.engine.sends.clear();
    pump(&mut b, vec![says(view, "ready", false)]);
    b.browser.turn_page(true);
    assert!(b.browser.engine.sends.is_empty());
}
