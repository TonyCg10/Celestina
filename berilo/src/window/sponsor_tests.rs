//! SponsorBlock in the window's own order, over the fake engine: nothing with the switch off, one request for the committed video, and what the page is told.

use std::time::Instant;

use berilo_engine::{
    world::{Feature, FrameId, Said, WorldFrame},
    EngineEvent, FetchId, ViewId,
};
use berilo_sponsor::{text, Command};
use celestina_app::UiEvent;

use super::bench::*;
use crate::web::sponsor_capsule::k_undo;

const WATCH: &str = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

fn front(b: &Bench) -> ViewId {
    match b.browser.active_view() {
        Some(view) => view,
        None => unreachable!("no page"),
    }
}

fn says(view: ViewId, word: &str) -> EngineEvent {
    let frame = WorldFrame {
        id: FrameId::fake(3),
        top: true,
        url: WATCH.into(),
    };
    EngineEvent::World {
        view,
        said: Said {
            frame,
            feature: Feature::Sponsor,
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

fn turn(b: &mut Bench, on: bool) {
    let mut values = b.browser.settings.clone();
    values.skip_sponsors = on;
    b.browser.apply_settings(values, false);
}

fn sent(b: &mut Bench) -> Vec<String> {
    let sends = std::mem::take(&mut b.browser.engine.sends);
    let ours = sends.into_iter().filter(|(f, _)| *f == Feature::Sponsor);
    ours.map(|(_, text)| text).collect()
}

fn armed(b: &Bench) -> Vec<bool> {
    let scripts = b.browser.engine.scripts.iter();
    let ours = scripts.filter(|(_, f, _)| *f == Feature::Sponsor);
    ours.map(|(_, _, on)| *on).collect()
}

fn answer() -> EngineEvent {
    let body = r#"[{"videoID":"dQw4w9WgXcQ","segments":[{"category":"sponsor","actionType":"skip","segment":[10,48]}]}]"#;
    EngineEvent::Fetched {
        id: FetchId(1),
        result: Ok(body.as_bytes().to_vec()),
    }
}

#[test]
fn off_there_is_no_script_and_no_request() {
    let mut b = Bench::new();
    let view = front(&b);
    b.browser.arm_sponsor();
    let word = "video dQw4w9WgXcQ 200";
    pump(&mut b, vec![commits(view, WATCH), says(view, word)]);
    assert_eq!(armed(&b), [false; 0]);
    assert!(b.browser.engine.pinned.is_empty());
}

#[test]
fn the_committed_video_is_asked_once_skipped_and_undone() {
    let mut b = Bench::new();
    let view = front(&b);
    turn(&mut b, true);
    b.browser.arm_sponsor();
    assert_eq!(armed(&b), [true]);
    // Another video than the address's is not asked about.
    let other = says(view, "video aaaaaaaaaaa 200");
    pump(&mut b, vec![commits(view, WATCH), other]);
    assert!(b.browser.engine.pinned.is_empty());
    let word = "video dQw4w9WgXcQ 200";
    pump(&mut b, vec![says(view, word), says(view, word)]);
    assert_eq!(b.browser.engine.pinned.len(), 1);
    assert!(b.browser.engine.pinned[0].starts_with("https://sponsor.ajay.app/"));
    sent(&mut b);
    pump(&mut b, vec![answer()]);
    let skip = sent(&mut b);
    assert!(skip[0].contains("[[10.0,48.0]]"), "{skip:?}");
    // Asked again, it comes from memory.
    pump(&mut b, vec![says(view, word)]);
    assert_eq!(b.browser.engine.pinned.len(), 1);
    assert_eq!(sent(&mut b).len(), 1);

    pump(&mut b, vec![says(view, "skipped 38 0 0 1 1")]);
    assert_eq!(b.browser.ui.web.sponsor.of(), Some(view));
    b.browser
        .window_event_here(UiEvent::Click(k_undo()), &mut b.main.cx());
    assert_eq!(sent(&mut b), [text(Command::Undo)]);
    assert_eq!(b.browser.ui.web.sponsor.of(), None);

    // Another video in the same document starts over.
    let next = "https://www.youtube.com/watch?v=aaaaaaaaaaa";
    pump(&mut b, vec![commits(view, next)]);
    assert_eq!(sent(&mut b), [text(Command::Stop), text(Command::Check)]);
    turn(&mut b, false);
    assert_eq!(sent(&mut b), [text(Command::Stop)]);
    assert_eq!(armed(&b), [true, false]);
}
