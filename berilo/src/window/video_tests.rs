//! The video keys' messages in the window's own order: what they are answered, and that no setting moves.

use std::time::Instant;

use berilo_engine::{
    bridge::{BridgeMessage, FieldRect, FrameRef, VideoCue, VideoMessage},
    EngineEvent,
};

use super::bench::*;
use crate::guard::Loaded;

#[test]
fn a_video_message_changes_no_setting() {
    let mut b = Bench::new();
    b.browser.guard.loaded(Loaded::default(), Instant::now());
    let Some(view) = b.browser.active_view() else {
        unreachable!("no page");
    };
    let before = b.browser.settings.clone();
    let Some(rect) = FieldRect::clamped(0.1, 0.1, 0.5, 0.5) else {
        unreachable!("a sane rectangle");
    };
    let says = |message| EngineEvent::Bridge {
        view,
        frame: FrameRef {
            id: "f".into(),
            url: URL.into(),
            main: true,
        },
        message: BridgeMessage::Video(message),
    };
    let mut events = vec![says(VideoMessage::Ask)];
    for cue in [VideoCue::Rate(16), VideoCue::Normal, VideoCue::Back(30)] {
        b.browser.guard.typed(view, Instant::now());
        events.push(says(VideoMessage::Cue { cue, rect }));
    }
    let mut cx = b.main.cx();
    b.browser.pump_window(events, Instant::now(), &mut cx);
    assert_eq!(b.browser.settings, before);
    let answers: Vec<&str> = b
        .browser
        .engine
        .sent
        .iter()
        .filter(|sent| sent.2.starts_with("video"))
        .map(|sent| sent.3.as_str())
        .collect();
    assert_eq!(
        answers,
        [
            r#"{"back":"z","back_seconds":5,"faster":"d","forward":"x","forward_seconds":5,"normal":"r","on":true,"slower":"s"}"#
        ]
    );
}
