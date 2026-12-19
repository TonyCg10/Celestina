//! Tests of the drop target's pure parts: which offer it takes, and the
//! reader's bound and bytes.

use std::{io::Write, time::Duration};

use calloop::channel::{channel, Channel, Event};

use super::*;
use crate::dnd::{DragActions, DragEnd};

/// The one message the reader sent, waited for up to a few seconds.
fn received(rx: Channel<DropDone>) -> DropDone {
    let mut event_loop = calloop::EventLoop::<Option<DropDone>>::try_new().expect("loop");
    event_loop
        .handle()
        .insert_source(rx, |event, _, got| {
            if let Event::Msg(done) = event {
                *got = Some(done);
            }
        })
        .expect("source");
    let mut got = None;
    let until = Instant::now() + Duration::from_secs(5);
    while got.is_none() && Instant::now() < until {
        event_loop
            .dispatch(Duration::from_millis(50), &mut got)
            .expect("dispatch");
    }
    got.expect("the reader reported")
}

#[test]
fn a_drop_is_offered_only_the_declared_mime() {
    let offered = vec!["text/plain".to_owned(), "text/uri-list".to_owned()];
    assert_eq!(
        accepted_mime(&offered, Some("text/uri-list")),
        Some("text/uri-list")
    );
    assert_eq!(accepted_mime(&offered, None), None);
    let only_text = vec!["text/plain".to_owned()];
    assert_eq!(accepted_mime(&only_text, Some("text/uri-list")), None);
}

#[test]
fn an_oversize_drop_is_dropped() {
    let (reader, mut writer) = std::io::pipe().expect("pipe");
    let (tx, rx) = channel();
    let worker = spawn_reader(reader, SurfaceId(1), (0.0, 0.0), tx).expect("reader");
    let big = vec![b'a'; MAX_DROP_BYTES + 1];
    // The reader stops at the bound, so the rest of the write may fail.
    let _ = writer.write_all(&big);
    drop(writer);
    let done = received(rx);
    worker.handle.join().expect("join");
    assert!(done.bytes.is_none());
}

#[test]
fn dropped_bytes_are_exact() {
    // A file name that is not UTF-8 (`caf\xE9 \xFF.txt`), percent-encoded.
    let payload = b"file:///tmp/caf%E9%20%FF.txt\r\n\xE9".to_vec();
    let (reader, mut writer) = std::io::pipe().expect("pipe");
    let (tx, rx) = channel();
    let worker = spawn_reader(reader, SurfaceId(7), (3.0, 4.0), tx).expect("reader");
    writer.write_all(&payload).expect("write");
    drop(writer);
    let done = received(rx);
    worker.handle.join().expect("join");
    assert_eq!(done.surface, SurfaceId(7));
    assert_eq!(done.at, (3.0, 4.0));
    assert_eq!(done.bytes.as_deref(), Some(payload.as_slice()));
}

const BOTH: DndAction = DndAction::Copy.union(DndAction::Move);

#[test]
fn shift_prefers_move() {
    let (accepted, preferred) = offer_actions(true, true);
    assert_eq!(accepted, BOTH);
    assert_eq!(resolve(BOTH, accepted, preferred), Some(DropAction::Move));
    let (accepted, preferred) = offer_actions(true, false);
    assert_eq!(resolve(BOTH, accepted, preferred), Some(DropAction::Copy));
}

#[test]
fn a_drag_of_our_own_moves_unless_ctrl_is_held() {
    let (accepted, preferred) = internal_actions(false);
    assert_eq!(resolve(BOTH, accepted, preferred), Some(DropAction::Move));
    let (accepted, preferred) = internal_actions(true);
    assert_eq!(resolve(BOTH, accepted, preferred), Some(DropAction::Copy));
}

#[test]
fn a_copy_only_source_never_moves() {
    let (accepted, preferred) = offer_actions(true, true);
    assert_eq!(
        resolve(DndAction::Copy, accepted, preferred),
        Some(DropAction::Copy)
    );
    let copy_only = DragActions {
        copy: true,
        moves: false,
    };
    assert_eq!(copy_only.dnd(), DndAction::Copy);
    // A drag that names no action still copies.
    let none = DragActions {
        copy: false,
        moves: false,
    };
    assert_eq!(none.dnd(), DndAction::Copy);
    let both = DragActions {
        copy: true,
        moves: true,
    };
    assert_eq!(both.dnd(), BOTH);
    // A move-only source onto a copy-only target: no action, no drop.
    let (accepted, preferred) = offer_actions(false, true);
    assert_eq!(resolve(DndAction::Move, accepted, preferred), None);
}

#[test]
fn the_drop_reports_its_position() {
    let done = DropDone {
        surface: SurfaceId(5),
        at: (12.5, 30.0),
        bytes: Some(b"file:///a\r\n".to_vec()),
    };
    assert_eq!(
        drop_event(done, Some(DropAction::Move)),
        Some((
            SurfaceId(5),
            DropEvent {
                bytes: b"file:///a\r\n".to_vec(),
                action: DropAction::Move,
                pos: (12.5, 30.0),
            }
        ))
    );
    // Without a known action a drop is a copy; without bytes it is nothing.
    let done = DropDone {
        surface: SurfaceId(5),
        at: (1.0, 2.0),
        bytes: Some(vec![1]),
    };
    assert_eq!(
        drop_event(done, None).map(|(_, e)| e.action),
        Some(DropAction::Copy)
    );
    let empty = DropDone {
        surface: SurfaceId(5),
        at: (1.0, 2.0),
        bytes: None,
    };
    assert_eq!(drop_event(empty, Some(DropAction::Copy)), None);
    // The event keeps the position, the bytes and the action.
    let event = DropEvent {
        bytes: vec![7],
        action: DropAction::Move,
        pos: (3.0, 4.0),
    };
    assert_eq!(
        event.into_input(),
        InputEvent::Dropped {
            x: 3.0,
            y: 4.0,
            bytes: vec![7],
            action: DropAction::Move,
        }
    );
}

#[test]
fn old_single_type_drags_still_copy() {
    // A surface that never took moves offers copy only, Shift or not.
    assert_eq!(
        offer_actions(false, true),
        (DndAction::Copy, DndAction::Copy)
    );
    assert_eq!(
        offer_actions(false, false),
        (DndAction::Copy, DndAction::Copy)
    );
    let (accepted, preferred) = offer_actions(false, true);
    assert_eq!(resolve(BOTH, accepted, preferred), Some(DropAction::Copy));
    // The old start_drag offers a copy.
    assert_eq!(DragActions::default(), DragActions::COPY);
    assert_eq!(DragActions::default().dnd(), DndAction::Copy);
    // The source learns the action only of a drop.
    let flight = crate::dnd::Flight {
        origin: SurfaceId(2),
        dropped: true,
    };
    assert_eq!(
        flight.outcome(Some(DropAction::Move), true),
        DragEnd {
            dropped: true,
            action: Some(DropAction::Move),
        }
    );
    // A drop the target then cancelled (no `finish`) never moved anything.
    assert_eq!(
        flight.outcome(Some(DropAction::Move), false),
        DragEnd {
            dropped: true,
            action: None,
        }
    );
    let let_go = crate::dnd::Flight {
        origin: SurfaceId(2),
        dropped: false,
    };
    assert_eq!(
        let_go.outcome(Some(DropAction::Copy), true),
        DragEnd {
            dropped: false,
            action: None,
        }
    );
    assert_eq!(
        DragEnd {
            dropped: true,
            action: Some(DropAction::Copy),
        }
        .into_input(),
        InputEvent::DragEnded {
            dropped: true,
            action: Some(DropAction::Copy)
        }
    );
}
