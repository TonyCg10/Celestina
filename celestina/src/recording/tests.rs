//! The recording capsule's rules: when it shows, what a press asks, the
//! discard's two presses, the views of its phases and the watcher's reading
//! of hostile properties. Its place in the bar and its labels are tested
//! with the bar (`crate::island::bar_tree`).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use celestina_paint::{IconKey, Role};
use celestina_ui::{View, ViewKind};
use zbus::zvariant::{OwnedValue, Str};

use super::view::{capsule, key, CapsuleFace};
use super::watch::{method, object_path, parse};
use super::*;

fn published(phase: Phase, elapsed: u32) -> Published {
    Published {
        phase,
        elapsed,
        present: true,
    }
}

fn recording_capsule(now: Instant) -> Capsule {
    let mut capsule = Capsule::default();
    capsule.set(published(Phase::Recording, 4), now);
    capsule
}

fn find(view: &View, key: celestina_ui::Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|c| find(c, key))
}

fn icons(view: &View, out: &mut Vec<String>) {
    if let ViewKind::Icon {
        key: IconKey::Semantic(name),
        ..
    } = &view.kind
    {
        out.push((*name).to_owned());
    }
    for child in &view.children {
        icons(child, out);
    }
}

fn view_of(face: CapsuleFace) -> View {
    crate::pieces::tests_support::with_state(
        &crate::connectivity::state::ConnectivityState::default(),
        |cx| capsule(&face, cx),
    )
}

#[test]
fn the_capsule_shows_only_while_recording_paused_or_stopping() {
    let now = Instant::now();
    for (phase, shows) in [
        (Phase::Idle, false),
        (Phase::Preparing, false),
        (Phase::Recording, true),
        (Phase::Paused, true),
        (Phase::Stopping, true),
        (Phase::Failed, false),
    ] {
        let mut capsule = Capsule::default();
        capsule.set(published(phase, 3), now);
        assert_eq!(capsule.shows(), shows, "{phase:?}");
    }
}

#[test]
fn failed_hides_the_capsule() {
    let now = Instant::now();
    let mut capsule = recording_capsule(now);
    assert!(capsule.shows());
    assert!(capsule.set(published(Phase::Failed, 4), now));
    assert!(!capsule.shows());
    assert_eq!(capsule.press(Button::Stop, now), None);
    assert_eq!(Phase::parse("failed"), Phase::Failed);
}

#[test]
fn no_capsule_when_selenita_is_gone() {
    let now = Instant::now();
    let mut capsule = recording_capsule(now);
    // The name lost its owner: the watcher publishes the idle default.
    assert!(capsule.set(Published::default(), now));
    assert!(!capsule.shows());
    // A recording state with no publisher shows nothing either.
    capsule.set(
        Published {
            phase: Phase::Recording,
            elapsed: 9,
            present: false,
        },
        now,
    );
    assert!(!capsule.shows());
}

#[test]
fn a_first_press_on_discard_only_arms() {
    let t0 = Instant::now();
    let mut capsule = recording_capsule(t0);
    assert_eq!(capsule.press(Button::Discard, t0), None);
    assert!(capsule.armed(t0));
    assert_eq!(capsule.wait(t0), Some(DISCARD_ARM));
    let later = t0 + Duration::from_millis(2_999);
    assert_eq!(
        capsule.press(Button::Discard, later),
        Some(Command::Discard)
    );
    assert!(!capsule.armed(later), "a discard disarms");
}

#[test]
fn a_second_press_after_three_seconds_only_arms() {
    let t0 = Instant::now();
    let mut capsule = recording_capsule(t0);
    assert_eq!(capsule.press(Button::Discard, t0), None);
    let late = t0 + DISCARD_ARM;
    assert!(capsule.tick(late), "the arming expired");
    assert!(!capsule.armed(late));
    assert_eq!(capsule.press(Button::Discard, late), None);
    assert!(capsule.armed(late), "armed again, nothing discarded");
}

#[test]
fn the_other_buttons_ask_at_once_and_stopping_asks_nothing() {
    let now = Instant::now();
    let mut capsule = recording_capsule(now);
    assert_eq!(capsule.press(Button::Time, now), Some(Command::Raise));
    assert_eq!(
        capsule.press(Button::PauseResume, now),
        Some(Command::Pause)
    );
    capsule.set(published(Phase::Paused, 4), now);
    assert_eq!(
        capsule.press(Button::PauseResume, now),
        Some(Command::Resume)
    );
    capsule.press(Button::Discard, now);
    assert_eq!(capsule.press(Button::Stop, now), Some(Command::Stop));
    assert!(!capsule.armed(now), "stop disarms");
    capsule.set(published(Phase::Stopping, 4), now);
    for button in [
        Button::Time,
        Button::PauseResume,
        Button::Stop,
        Button::Discard,
    ] {
        assert_eq!(capsule.press(button, now), None);
    }
}

#[test]
fn paused_shows_resume_and_a_still_dot() {
    let face = CapsuleFace {
        phase: Phase::Paused,
        elapsed: 83,
        armed: false,
        spin: 0.0,
    };
    let v = view_of(face);
    let mut names = Vec::new();
    icons(&v, &mut names);
    assert_eq!(names, ["media-play", "circle-stop", "user-trash"]);
    let dot = find(&v, celestina_ui::Key::named("recording-dot")).expect("the dot");
    assert!(matches!(
        dot.kind,
        ViewKind::Box {
            fill: Some(Role::TextLo),
            ..
        }
    ));
    // Still: the same opacity on an odd second as on an even one.
    let odd = view_of(CapsuleFace {
        elapsed: 84,
        ..face
    });
    let odd_dot = find(&odd, celestina_ui::Key::named("recording-dot")).expect("the dot");
    assert_eq!(dot.opacity, odd_dot.opacity);
    let label = find(&v, key(Button::PauseResume)).and_then(|b| b.label.as_ref());
    assert_eq!(
        label.map(celestina_ui::LabelText::as_str),
        Some(crate::copy::RECORDING_RESUME)
    );
}

#[test]
fn recording_pulses_the_dot_and_an_armed_bin_takes_the_danger_fill() {
    let face = CapsuleFace {
        phase: Phase::Recording,
        elapsed: 4,
        armed: false,
        spin: 0.0,
    };
    let even = view_of(face);
    let odd = view_of(CapsuleFace { elapsed: 5, ..face });
    let dot = |v: &View| {
        find(v, celestina_ui::Key::named("recording-dot"))
            .map(|d| d.opacity)
            .expect("the dot")
    };
    assert!(dot(&even) > dot(&odd));
    let mut names = Vec::new();
    icons(&even, &mut names);
    assert_eq!(names, ["media-pause", "circle-stop", "user-trash"]);
    let armed = view_of(CapsuleFace {
        armed: true,
        ..face
    });
    let bin = find(&armed, key(Button::Discard)).expect("the bin");
    assert!(matches!(
        bin.kind,
        ViewKind::Box {
            fill: Some(Role::Danger),
            ..
        }
    ));
    assert_eq!(
        bin.label.as_ref().map(celestina_ui::LabelText::as_str),
        Some(crate::copy::RECORDING_DISCARD_ARMED)
    );
}

#[test]
fn stopping_shows_only_the_spinner() {
    let v = view_of(CapsuleFace {
        phase: Phase::Stopping,
        elapsed: 12,
        armed: false,
        spin: 90.0,
    });
    let mut names = Vec::new();
    icons(&v, &mut names);
    assert_eq!(names, ["loader-circle"]);
    for button in [
        Button::Time,
        Button::PauseResume,
        Button::Stop,
        Button::Discard,
    ] {
        assert!(find(&v, key(button)).is_none(), "{button:?}");
    }
}

#[test]
fn the_clock_reads_minutes_then_hours() {
    assert_eq!(clock(4), "0:04");
    assert_eq!(clock(83), "1:23");
    assert_eq!(clock(3_723), "1:02:03");
}

#[test]
fn the_watcher_reads_hostile_properties_safely() {
    let mut all: HashMap<String, OwnedValue> = HashMap::new();
    assert_eq!(parse(&all), None, "no State");
    all.insert("State".into(), OwnedValue::from(Str::from("recording")));
    all.insert("Elapsed".into(), OwnedValue::from(7_u32));
    assert_eq!(parse(&all), Some(published(Phase::Recording, 7)));
    all.insert("State".into(), OwnedValue::from(Str::from("exploding")));
    all.insert("Elapsed".into(), OwnedValue::from(-3_i32));
    assert_eq!(
        parse(&all),
        Some(Published {
            phase: Phase::Idle,
            elapsed: 0,
            present: true
        })
    );
    all.insert("State".into(), OwnedValue::from(5_u32));
    assert_eq!(parse(&all), None, "a State of another type");
}

#[test]
fn commands_go_to_the_publishers_object() {
    assert_eq!(
        object_path("org.celestina.Selenita"),
        "/org/celestina/Selenita"
    );
    assert_eq!(
        method(Command::Stop),
        ("org.celestina.Selenita1", "StopRecording")
    );
    assert_eq!(method(Command::Discard).1, "Discard");
    assert_eq!(
        method(Command::Raise),
        ("org.celestina.Application1", "Activate")
    );
}

#[test]
fn the_capture_menu_stops_only_a_recording_under_way() {
    for (phase, under_way) in [
        (Phase::Idle, false),
        (Phase::Preparing, true),
        (Phase::Recording, true),
        (Phase::Paused, true),
        (Phase::Stopping, false),
        (Phase::Failed, false),
    ] {
        assert_eq!(phase.is_under_way(), under_way, "{phase:?}");
    }
}
