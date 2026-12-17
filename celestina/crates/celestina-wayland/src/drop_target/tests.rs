//! Tests of the drop target's pure parts: which offer it takes, and the
//! reader's bound and bytes.

use std::{io::Write, time::Duration};

use calloop::channel::{channel, Channel, Event};

use super::*;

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
