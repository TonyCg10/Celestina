//! `org.celestina.Selenita1` without the bus: what each method hands the
//! loop, what the properties read, the wait before the loop runs, and the
//! window's answer to the recording's requests.

use std::{
    path::Path,
    sync::{Arc, Mutex, PoisonError},
    time::SystemTime,
};

use celestina_core::pathkey;
use selenita_core::{
    history::{adopted, FolderPaths},
    record::State,
    TargetKind,
};
use selenita_engine::{flags::Launch, record::Report};

use super::{Inbox, Publisher, Request, Selenita1, Snapshot, WAITING_LIMIT};
use crate::{
    app::{Effect, Message},
    record::Job,
    testing::app,
};

/// An inbox connected to a tally, and the tally.
fn tallied() -> (Inbox, Arc<Mutex<Vec<Request>>>) {
    let inbox = Inbox::default();
    let tally = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&tally);
    inbox.connect(move |request| {
        seen.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request)
    });
    (inbox, tally)
}

fn seen(tally: &Arc<Mutex<Vec<Request>>>) -> Vec<Request> {
    tally.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[test]
fn pause_and_resume_through_the_bus() {
    let (inbox, tally) = tallied();
    let served = Selenita1::new(inbox, &Publisher::detached());
    served.pause();
    served.resume();
    assert_eq!(seen(&tally), [Request::Pause, Request::Resume]);

    let mut app = app();
    assert!(matches!(
        app.react(Message::Bus(Request::Pause)).as_slice(),
        [Effect::Record(Job::Pause)]
    ));
    assert!(matches!(
        app.react(Message::Bus(Request::Resume)).as_slice(),
        [Effect::Record(Job::Resume)]
    ));
}

#[test]
fn discard_through_the_bus_adds_nothing_to_the_history() {
    let (inbox, tally) = tallied();
    Selenita1::new(inbox, &Publisher::detached()).discard();
    assert_eq!(seen(&tally), [Request::Discard]);

    let mut app = app();
    assert!(matches!(
        app.react(Message::Bus(Request::Discard)).as_slice(),
        [Effect::Record(Job::Discard)]
    ));
    for report in [
        Report::State(State::Stopping),
        Report::Discarded,
        Report::Elapsed(0),
        Report::State(State::Idle),
    ] {
        let effects = app.react(Message::Record(report));
        assert!(
            !effects
                .iter()
                .any(|effect| matches!(effect, Effect::PushEntry(_))),
            "{effects:?}"
        );
    }
    assert!(app.recording().last().is_none());
}

#[test]
fn adopt_takes_only_a_direct_file_of_the_two_folders() -> std::io::Result<()> {
    // The bus hands on only a key that names a path.
    let (inbox, tally) = tallied();
    let served = Selenita1::new(inbox, &Publisher::detached());
    served.adopt("not a key");
    assert!(seen(&tally).is_empty());

    let dir = std::env::temp_dir().join(format!("selenita-adopt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let paths = FolderPaths::inside(&dir.join("Pictures"), &dir.join("Videos"));
    let folders = paths.folders();
    std::fs::create_dir_all(folders.captures.join("deeper"))?;
    std::fs::create_dir_all(folders.recordings)?;
    let write = |path: &Path| std::fs::write(path, b"x");
    let capture = folders.captures.join("edited.png");
    let film = folders.recordings.join("film.mp4");
    let nested = folders.captures.join("deeper").join("capture.png");
    let text = folders.captures.join("notes.txt");
    let elsewhere = dir.join("capture.png");
    for path in [&capture, &film, &nested, &text, &elsewhere] {
        write(path)?;
    }

    let key = pathkey::encode(&capture);
    served.adopt(&key);
    assert_eq!(seen(&tally), [Request::Adopt(key.clone())]);
    let mut app = app();
    assert!(matches!(
        app.react(Message::Bus(Request::Adopt(key.clone()))).as_slice(),
        [Effect::Adopt(handed)] if *handed == key
    ));

    // The capture worker keeps it under the one rule.
    let now = SystemTime::now();
    assert!(adopted(&capture, folders, now).is_some());
    assert!(adopted(&film, folders, now).is_some());
    for refused in [&nested, &text, &elsewhere] {
        assert!(adopted(refused, folders, now).is_none(), "{refused:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
    Ok(())
}

#[test]
fn the_properties_read_what_the_window_published() {
    let publisher = Publisher::detached();
    let served = Selenita1::new(Inbox::default(), &publisher);
    assert_eq!(served.state(), "idle");
    assert_eq!(served.elapsed(), 0);
    assert!(publisher.publish(Snapshot {
        state: State::Recording,
        elapsed: 12,
    }));
    assert_eq!(served.state(), "recording");
    assert_eq!(served.elapsed(), 12);
    // The same snapshot again changes nothing.
    assert!(!publisher.publish(publisher.snapshot()));
}

#[test]
fn requests_before_the_loop_wait_a_few() {
    let inbox = Inbox::default();
    let served = Selenita1::new(inbox.clone(), &Publisher::detached());
    for _ in 0..WAITING_LIMIT + 3 {
        served.toggle_recording();
    }
    let tally = Arc::new(Mutex::new(Vec::new()));
    let seen_now = Arc::clone(&tally);
    inbox.connect(move |request| {
        seen_now
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request)
    });
    assert_eq!(seen(&tally).len(), WAITING_LIMIT);
    served.stop_recording();
    assert_eq!(seen(&tally).last(), Some(&Request::StopRecording));
}

#[test]
fn a_capture_word_is_a_target_or_an_error() {
    let (inbox, tally) = tallied();
    let served = Selenita1::new(inbox, &Publisher::detached());
    assert!(served.capture("window").is_ok());
    assert!(served.capture("everything").is_err());
    assert_eq!(seen(&tally), [Request::Capture(TargetKind::Window)]);
}

#[test]
fn a_key_launch_asks_the_running_instance_for_its_own_request() {
    assert_eq!(
        Request::of_launch(Launch::Screenshot(TargetKind::Region)),
        Some(Request::Capture(TargetKind::Region))
    );
    assert_eq!(
        Request::of_launch(Launch::Record),
        Some(Request::ToggleRecording)
    );
    assert_eq!(
        Request::of_launch(Launch::RecordFocused),
        Some(Request::RecordFocused)
    );
    assert_eq!(
        Request::of_launch(Launch::RecordWindow),
        Some(Request::RecordWindow)
    );
    assert_eq!(
        Request::of_launch(Launch::RecordRegion),
        Some(Request::RecordRegion)
    );
    assert_eq!(
        Request::of_launch(Launch::Stop),
        Some(Request::StopRecording)
    );
    assert_eq!(Request::of_launch(Launch::Window), None);
}
