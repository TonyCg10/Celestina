//! The recording line against the app's own reactions and its built view:
//! R, the record button, the notes, the sound switch, the last recording and
//! the top bar, with no window and no worker.

use std::{path::PathBuf, time::SystemTime};

use celestina_ui::{DrawShape, Key, View, ViewKind};
use selenita_core::{record::State, Entry, EntryKind};
use selenita_engine::{
    capture::Action,
    record::{Report, What},
};

use super::{clock, open_last_key, record_key, sound_key, Job, KEY_RECORD};
use crate::{
    app::{Effect, Message, Selenita},
    bus::{Publisher, Snapshot},
    copy,
    testing::{app, click, find, label_of, node, texts_of, window},
};

fn report(app: &mut Selenita, report: Report) -> Vec<Effect> {
    app.react(Message::Record(report))
}

/// The start or stop a reaction asked of the worker, if it asked one.
fn toggled(effects: &[Effect]) -> Option<&selenita_engine::record::Request> {
    effects.iter().find_map(|effect| match effect {
        Effect::Record(Job::Toggle(request)) => Some(request),
        _ => None,
    })
}

/// The corner radius of the record button's mark: half its side is a dot,
/// less is the square.
fn mark_radius(view: &View) -> f32 {
    let mark = node(view, Key::named("selenita-record-mark"));
    match &mark.kind {
        ViewKind::Draw { parts, .. } => match parts.first().map(|part| &part.shape) {
            Some(DrawShape::Plate { radius }) => *radius,
            _ => f32::NAN,
        },
        _ => f32::NAN,
    }
}

fn recording(path: &str) -> Entry {
    Entry {
        path: PathBuf::from(path),
        kind: EntryKind::Recording,
        taken_at: SystemTime::UNIX_EPOCH,
        size: 1,
    }
}

#[test]
fn r_starts_and_stops_a_recording() {
    let mut app = app();
    let effects = app.react_shortcut(KEY_RECORD);
    assert!(
        toggled(&effects).is_some_and(|request| request.what == What::Chosen
            && !request.audio
            && request.stem == copy::RECORDING_STEM),
        "R starts a recording of the chosen output, without sound: {effects:?}"
    );
    let idle = window(&app);
    assert!(label_of(node(&idle, record_key())).contains(copy::RECORD));
    assert!(
        (mark_radius(&idle) - 6.0).abs() < f32::EPSILON,
        "a dot at rest"
    );

    report(&mut app, Report::State(State::Recording));
    let running = window(&app);
    assert!(label_of(node(&running, record_key())).contains(copy::STOP));
    assert!(mark_radius(&running) < 6.0, "a square while recording");
    // The same key stops: the worker's toggle stops what records.
    assert!(toggled(&app.react_shortcut(KEY_RECORD)).is_some());
    assert!(toggled(&click(&mut app, record_key())).is_some());
}

#[test]
fn the_portal_note_shows_while_preparing() {
    let mut app = app();
    report(&mut app, Report::State(State::Preparing));
    let view = window(&app);
    assert!(texts_of(&view).iter().any(|text| text == copy::PORTAL_WAIT));
    assert!(!node(&view, record_key()).interactive);
    assert!(app.react_shortcut(KEY_RECORD).is_empty());
    report(&mut app, Report::State(State::Stopping));
    assert!(texts_of(&window(&app))
        .iter()
        .any(|text| text == copy::FINISHING));
}

#[test]
fn the_missing_muxer_turns_record_off_and_says_why() {
    let mut app = app();
    report(&mut app, Report::Missing(Some("mp4mux")));
    let view = window(&app);
    assert!(texts_of(&view)
        .iter()
        .any(|text| *text == copy::missing("mp4mux")));
    let button = node(&view, record_key());
    assert!(!button.interactive);
    assert!(label_of(button).contains(copy::CANNOT_RECORD));
    assert!(app.react_shortcut(KEY_RECORD).is_empty());
    assert!(click(&mut app, record_key()).is_empty());
    // Once the host has it, recording is on again.
    report(&mut app, Report::Missing(None));
    assert!(node(&window(&app), record_key()).interactive);
}

#[test]
fn the_sound_switch_is_fixed_while_recording() {
    let mut app = app();
    assert!(matches!(
        click(&mut app, sound_key()).as_slice(),
        [Effect::Redraw]
    ));
    assert!(app.recording().audio());
    assert!(toggled(&app.react_shortcut(KEY_RECORD)).is_some_and(|request| request.audio));

    report(&mut app, Report::State(State::Recording));
    assert!(click(&mut app, sound_key()).is_empty());
    assert!(
        app.recording().audio(),
        "the sound stays as the start chose"
    );
    let view = window(&app);
    let switch = node(&view, sound_key());
    assert!(!switch.interactive);
    assert!(label_of(switch).contains(copy::SOUND_FIXED));
}

#[test]
fn state_and_elapsed_are_published() {
    let mut app = app().publishing(Publisher::detached());
    assert_eq!(app.published(), Snapshot::default());
    report(&mut app, Report::State(State::Recording));
    report(&mut app, Report::Elapsed(7));
    assert_eq!(
        app.published(),
        Snapshot {
            state: State::Recording,
            elapsed: 7
        }
    );
    report(&mut app, Report::State(State::Paused));
    assert_eq!(app.published().state, State::Paused);
    // The failure is published as it is; the shell reads it as idle.
    report(&mut app, Report::State(State::Failed));
    assert_eq!(app.published().state, State::Failed);
}

#[test]
fn the_top_bar_shows_the_time_and_the_pause() {
    let mut app = app();
    assert!(find(&window(&app), Key::named("selenita-status-recording")).is_none());
    report(&mut app, Report::State(State::Recording));
    report(&mut app, Report::Elapsed(37));
    let view = window(&app);
    let status = node(&view, Key::named("selenita-status-recording"));
    assert!(texts_of(status).iter().any(|text| text == "0:37"));
    report(&mut app, Report::State(State::Paused));
    let view = window(&app);
    let status = node(&view, Key::named("selenita-status-recording"));
    assert!(texts_of(status)
        .iter()
        .any(|text| *text == copy::paused("0:37")));
}

#[test]
fn a_finished_recording_joins_the_history_and_names_the_last_line() {
    let mut app = app();
    assert!(find(&window(&app), open_last_key()).is_none());
    let entry = recording("/videos/recordings/Recording 2026-12-14 17.52.10.mp4");
    let effects = report(&mut app, Report::Finished(entry.clone()));
    assert!(effects
        .iter()
        .any(|effect| matches!(effect, Effect::PushEntry(pushed) if pushed.path == entry.path)));
    let view = window(&app);
    assert!(texts_of(&view)
        .iter()
        .any(|text| text == "Recording 2026-12-14 17.52.10.mp4"));
    let effects = click(&mut app, open_last_key());
    assert!(
        matches!(effects.as_slice(), [Effect::Act(Action::OpenInFluorita, id)] if *id == entry.id()),
        "{effects:?}"
    );
}

#[test]
fn a_key_launch_records_without_the_window() {
    for (launch, what) in [
        (selenita_engine::flags::Launch::Record, What::Chosen),
        (selenita_engine::flags::Launch::RecordFocused, What::Focused),
        (selenita_engine::flags::Launch::RecordWindow, What::Window),
    ] {
        let mut app = app().launched(launch.clone());
        let effects = app.react(Message::Launch(launch));
        assert!(toggled(&effects).is_some_and(|request| request.what == what));
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, Effect::ShowWindow)));
    }
}

#[test]
fn the_clock_reads_minutes_then_hours() {
    assert_eq!(clock(0), "0:00");
    assert_eq!(clock(83), "1:23");
    assert_eq!(clock(3600 + 62), "1:01:02");
}

#[test]
fn enter_on_the_focused_record_button_records_instead_of_capturing() {
    use crate::capture::{camera_key, KEY_CAPTURE};
    let mut app = app();
    let effects = app.react_key(KEY_CAPTURE, Some(record_key()));
    assert!(toggled(&effects).is_some(), "{effects:?}");
    assert!(!effects
        .iter()
        .any(|effect| matches!(effect, Effect::Capture(_))));
    // A capture under way turns the camera off: a fresh window for each.
    for focused in [None, Some(camera_key())] {
        let effects = crate::testing::app().react_key(KEY_CAPTURE, focused);
        assert!(effects
            .iter()
            .any(|effect| matches!(effect, Effect::Capture(_))));
    }
}
