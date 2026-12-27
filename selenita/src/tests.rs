//! The window's launch, hand-off and fake mode, with no window: the options
//! a launch opens with, what the loop does for each message, the second
//! launch's rule and the stop file.

use std::{ffi::OsString, sync::mpsc};

use celestina_app::{args::CommonArgs, mode::Mode};
use celestina_core::activation::{decide, HandOff};
use selenita_core::{record, TargetKind};
use selenita_engine::flags::Launch;

use crate::{
    app::{self, Effect, Meeting, Message, Selenita},
    args::Args,
};

fn options(launch: Launch) -> celestina_app::WindowOptions {
    app::window_options(launch, None, false)
}

/// The key launches: a capture of each target and the two recordings.
const KEY_LAUNCHES: [Launch; 5] = [
    Launch::Screenshot(TargetKind::Screen),
    Launch::Screenshot(TargetKind::Window),
    Launch::Screenshot(TargetKind::Region),
    Launch::Record,
    Launch::RecordFocused,
];

#[test]
fn a_key_launch_never_shows_the_window() {
    for launch in KEY_LAUNCHES {
        assert!(options(launch).start_hidden, "{launch:?} starts hidden");
        let mut app = Selenita::new(Mode::Fake);
        let effects = app.react(Message::Launch(launch));
        assert!(
            !effects.iter().any(|e| matches!(e, Effect::ShowWindow)),
            "{launch:?} asked to show the window: {effects:?}"
        );
    }
    assert!(!options(Launch::Window).start_hidden);
}

#[test]
fn the_window_opens_at_its_size() {
    let opened = options(Launch::Window);
    assert_eq!(opened.size, (560, 620));
    assert_eq!(opened.min_size, Some((420, 420)));
    assert_eq!(opened.app_id, app::BUS_NAME);
    assert_eq!(opened.title, crate::copy::APP_NAME);
}

#[test]
fn activate_shows_and_raises_the_window() {
    let mut app = Selenita::new(Mode::Fake);
    let effects = app.react(Message::Activate);
    assert!(
        matches!(effects.as_slice(), [Effect::ShowWindow, Effect::Raise, ..]),
        "{effects:?}"
    );
    // The hand-off's `Open` carries files Selenita never opens.
    assert!(app.react(Message::Ignored).is_empty());
}

#[test]
fn a_second_launch_forwards_and_exits() {
    // The shared rule: with an owner and nothing to open, a launch only asks
    // it to raise itself, and the process ends.
    assert_eq!(decide(true, true), HandOff::Activate);
    assert_eq!(app::meeting(Launch::Window), Meeting::Raise);
    for launch in [
        Launch::Screenshot(TargetKind::Window),
        Launch::Record,
        Launch::RecordFocused,
    ] {
        assert_eq!(app::meeting(launch), Meeting::Forward, "{launch:?}");
    }
    // What the running instance does with what the hand-off carries.
    let handoff = celestina_app::activation::Handoff::new();
    let (tx, rx) = mpsc::channel();
    handoff.connect(move |message| {
        let _ = tx.send(message);
    });
    let served = app::served(&handoff);
    served.activate();
    served.open(vec!["/tmp/a.png".into()]);
    assert!(matches!(rx.try_recv(), Ok(Message::Activate)));
    assert!(matches!(rx.try_recv(), Ok(Message::Ignored)));
}

#[test]
fn stop_without_an_instance_writes_the_stop_file() {
    let runtime = std::env::temp_dir().join(format!("selenita-stop-{}", std::process::id()));
    let written = app::request_stop_in(&runtime);
    let file = record::stop_file(&runtime);
    let present = file.is_file();
    let _ = std::fs::remove_dir_all(&runtime);
    assert_eq!(written.ok(), Some(file));
    assert!(present, "the stop file was not made");
}

#[test]
fn fake_mode_is_chosen_by_the_environment_variable() {
    assert_eq!(app::FAKE_VARIABLE, "SELENITA_FAKE");
    assert_eq!(Mode::from_value(None), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("1"))), Mode::Fake);
    assert_eq!(Mode::from_value(Some(OsString::from("0"))), Mode::Real);
    assert!(Selenita::new(Mode::Fake).is_fake());
    assert!(!Selenita::new(Mode::Real).is_fake());
}

fn parse(words: &[&str]) -> Result<Args, crate::args::ArgsError> {
    Args::parse(words.iter().map(OsString::from))
}

#[test]
fn the_command_line_reads_the_shared_words_and_the_key_grammar() {
    let parsed = parse(&["--exit-after", "30", "--log-sections", "--record-focused"]);
    assert_eq!(
        parsed.map(|a| (a.common, a.launch)),
        Ok((
            CommonArgs {
                exit_after: Some(std::time::Duration::from_secs(30)),
                metrics: false,
                log_sections: true,
            },
            Launch::RecordFocused,
        ))
    );
    assert_eq!(
        parse(&["--screenshot", "window"]).map(|a| a.launch),
        Ok(Launch::Screenshot(TargetKind::Window))
    );
    // A word nobody reads is ignored: a path handed to Selenita triggers
    // nothing.
    assert_eq!(parse(&["/tmp/a.png"]).map(|a| a.launch), Ok(Launch::Window));
    assert_eq!(parse(&["--stop"]).map(|a| a.launch), Ok(Launch::Stop));
    assert!(parse(&["--screenshot"]).is_err());
    assert!(parse(&["--exit-after", "x"]).is_err());
}

/// A picture's preview as the engine publishes it.
fn shot_preview() -> selenita_engine::preview::Preview {
    selenita_engine::preview::Preview {
        path: "/a/shot.png".into(),
        kind: selenita_core::EntryKind::Screenshot,
        poster: None,
        aspect: Some(0.5),
        length: None,
    }
}

/// Runs the preview's clock past its hold, reduced motion.
fn hold_runs_out(app: &mut Selenita) {
    let later = std::time::Instant::now() + crate::preview::HOLD * 2;
    app.preview_mut().tick(later, true);
    app.preview_mut().tick(later + crate::preview::HOLD, true);
}

#[test]
fn a_key_capture_ends_the_process_once_its_preview_went() {
    use selenita_engine::capture::Report;
    let launch = Launch::Screenshot(TargetKind::Screen);
    let mut app = Selenita::new(Mode::Fake).launched(launch);
    app.react(Message::Launch(launch));
    assert!(!app.launch_over(), "the capture runs");
    app.react(Message::Capture(Report::Captured(Some("shot".to_owned()))));
    assert!(!app.launch_over(), "the preview has not come yet");
    app.react(Message::Capture(Report::Preview(shot_preview())));
    assert!(!app.launch_over(), "the preview shows");
    hold_runs_out(&mut app);
    assert!(!app.preview().is_open());
    assert!(app.launch_over());
}

#[test]
fn a_key_recording_ends_the_process_after_its_preview() {
    use selenita_engine::{capture::Report, record::Report as RecordReport};
    let mut app = Selenita::new(Mode::Fake).launched(Launch::Record);
    app.react(Message::Launch(Launch::Record));
    app.react(Message::Record(RecordReport::State(
        record::State::Recording,
    )));
    assert!(!app.launch_over(), "the recording is under way");
    app.react(Message::Record(RecordReport::State(record::State::Idle)));
    let entry = selenita_core::Entry {
        path: "/v/clip.mp4".into(),
        kind: selenita_core::EntryKind::Recording,
        taken_at: std::time::SystemTime::UNIX_EPOCH,
        size: 0,
    };
    app.react(Message::Record(RecordReport::Finished(entry)));
    assert!(!app.launch_over(), "the recording's preview is due");
    app.react(Message::Capture(Report::Preview(shot_preview())));
    hold_runs_out(&mut app);
    assert!(app.launch_over());
}

#[test]
fn a_launch_that_showed_its_window_or_a_plain_launch_never_ends_by_itself() {
    use selenita_engine::capture::Report;
    let launch = Launch::Screenshot(TargetKind::Screen);
    let mut app = Selenita::new(Mode::Fake).launched(launch);
    app.react(Message::Launch(launch));
    app.react(Message::Activate);
    app.react(Message::Capture(Report::Captured(None)));
    assert!(!app.launch_over(), "the window showed");

    let mut plain = Selenita::new(Mode::Fake).launched(Launch::Window);
    plain.react(Message::Capture(Report::Captured(None)));
    assert!(!plain.launch_over());
}

#[test]
fn a_key_recording_is_not_over_before_it_starts_nor_between_its_stop_and_its_file() {
    use selenita_engine::record::Report as RecordReport;
    let mut app = Selenita::new(Mode::Fake).launched(Launch::Record);
    app.react(Message::Launch(Launch::Record));
    // The worker has not said Preparing yet: the state is still idle.
    app.react(Message::Pictures);
    assert!(!app.launch_over(), "the recording has not started");
    app.react(Message::Record(RecordReport::State(
        record::State::Recording,
    )));
    app.react(Message::Record(RecordReport::State(record::State::Idle)));
    assert!(!app.launch_over(), "the file has not come yet");
}

#[test]
fn a_discarded_key_recording_ends_the_process() {
    use selenita_engine::record::Report as RecordReport;
    let mut app = Selenita::new(Mode::Fake).launched(Launch::Record);
    app.react(Message::Launch(Launch::Record));
    app.react(Message::Record(RecordReport::State(
        record::State::Recording,
    )));
    app.react(Message::Record(RecordReport::State(record::State::Idle)));
    app.react(Message::Record(RecordReport::Discarded));
    assert!(app.launch_over());
}

#[test]
fn a_failed_key_recording_shows_the_window_instead_of_ending() {
    use selenita_engine::record::Report as RecordReport;
    let mut app = Selenita::new(Mode::Fake).launched(Launch::Record);
    app.react(Message::Launch(Launch::Record));
    app.react(Message::Record(RecordReport::State(record::State::Idle)));
    let effects = app.react(Message::Record(RecordReport::Failed("x".to_owned())));
    assert!(effects.iter().any(|e| matches!(e, Effect::ShowWindow)));
    assert!(!app.launch_over());
}

#[test]
fn only_a_bus_that_does_not_serve_the_interface_yet_is_asked_again() {
    use celestina_core::activation::ActivationError;
    let unknown = ActivationError::from(zbus::Error::FDO(Box::new(
        zbus::fdo::Error::UnknownObject("no object".to_owned()),
    )));
    assert!(app::not_served_yet(&unknown), "{unknown}");
    assert!(!app::not_served_yet(&ActivationError::Timeout));
    let refused = ActivationError::from(zbus::Error::FDO(Box::new(zbus::fdo::Error::Failed(
        "busy".to_owned(),
    ))));
    assert!(!app::not_served_yet(&refused));
}

#[test]
fn every_page_fits() {
    use std::{
        path::PathBuf,
        time::{Duration, Instant, SystemTime},
    };

    use celestina_app::{
        controls::testing::fit::{check_fit, dialog, FitFault},
        App, ControlSurface, SurfaceLook,
    };
    use celestina_paint::Theme;
    use celestina_ui::Tree;
    use selenita_core::{Entry, EntryKind};
    use selenita_engine::{capture::Report as CaptureReport, record::Report as RecordReport};

    use crate::{
        capture::{KEY_REGION, KEY_WINDOW},
        history::trash_key,
    };

    let entry = |name: &str, kind, taken: u64| Entry {
        path: PathBuf::from("/pictures/captures").join(name),
        kind,
        taken_at: SystemTime::UNIX_EPOCH + Duration::from_secs(taken),
        size: 2_500_000,
    };
    let history = |app: &mut Selenita| {
        let entries = (0..8)
            .map(|i| {
                if i % 3 == 0 {
                    entry(&format!("film{i}.webm"), EntryKind::Recording, i)
                } else {
                    entry(&format!("shot{i}.png"), EntryKind::Screenshot, i)
                }
            })
            .collect();
        app.react(Message::Capture(CaptureReport::History(entries)));
    };
    let recording = |app: &mut Selenita, state| {
        app.react(Message::Record(RecordReport::State(state)));
        app.react(Message::Record(RecordReport::Elapsed(37)));
    };

    let mut pages: Vec<(&str, Selenita)> = Vec::new();
    pages.push(("empty history", crate::testing::app()));
    let mut full = crate::testing::app();
    history(&mut full);
    pages.push(("history", full));
    let mut window = crate::testing::app();
    window.react_shortcut(KEY_WINDOW);
    history(&mut window);
    pages.push(("window target", window));
    let mut region = crate::testing::app();
    region.react_shortcut(KEY_REGION);
    pages.push(("region target", region));
    for (name, state) in [
        ("preparing", record::State::Preparing),
        ("recording", record::State::Recording),
        ("paused", record::State::Paused),
    ] {
        let mut app = crate::testing::app();
        history(&mut app);
        recording(&mut app, state);
        pages.push((name, app));
    }
    let mut finished = crate::testing::app();
    history(&mut finished);
    finished.react(Message::Record(RecordReport::Finished(Entry {
        path: PathBuf::from("/pictures/captures/film0.webm"),
        kind: EntryKind::Recording,
        taken_at: SystemTime::UNIX_EPOCH,
        size: 1,
    })));
    pages.push(("last recording", finished));

    // The delete dialog over a long, unbroken name.
    let mut asking = crate::testing::app();
    let long = entry(
        &format!("{}.png", "a".repeat(120)),
        EntryKind::Screenshot,
        1,
    );
    asking.react(Message::Capture(CaptureReport::History(vec![long.clone()])));
    crate::testing::click(&mut asking, trash_key(&long.id()));
    pages.push(("delete dialog", asking));

    let min = app::window_options(Launch::Window, None, false)
        .min_size
        .map(|(w, h)| (w as f32, h as f32));
    let min = min.unwrap_or_default();
    for (name, app) in &pages {
        let build = |theme: &Theme, size| {
            let tree = Tree::new(true, theme);
            let look = SurfaceLook {
                theme,
                size,
                text_scale: 1.0,
                reduced_motion: true,
            };
            ControlSurface::new().build(&look, &tree, Instant::now(), |cx| match app.modal(cx) {
                Some(content) => dialog(content, size, theme),
                None => app.view(cx),
            })
        };
        // The bar's title passes, by a pixel or two at compact density, an arc
        // wider than any window has (32 at most).
        let title =
            celestina_ui::Key::named(&format!("selenita-heading-title-{}", crate::copy::APP_NAME));
        let faults: Vec<_> = check_fit(&build, min)
            .into_iter()
            .filter(|fault| {
                !matches!(fault, FitFault::At { radius, fault, .. }
                    if *radius > 32.0
                        && matches!(**fault, FitFault::InCorner(key, _) if key == title))
            })
            .collect();
        assert_eq!(faults, vec![], "{name}");
    }
}

#[test]
fn selenita_history_fits_under_the_tools() {
    use std::{
        path::PathBuf,
        time::{Duration, SystemTime},
    };

    use celestina_app::controls::testing::{laid_out, rect_of};
    use celestina_ui::Key;
    use selenita_core::{Entry, EntryKind};
    use selenita_engine::{capture::Report as CaptureReport, record::Report as RecordReport};

    use celestina_app::{ControlSurface, SurfaceLook};
    use celestina_paint::{MaterialStyle, Theme};
    use celestina_tokens::{Density, Roundness};
    use celestina_ui::Tree;

    let mut app = crate::testing::app();
    let entries = (0..40)
        .map(|i| Entry {
            path: PathBuf::from(format!("/pictures/captures/shot{i}.png")),
            kind: EntryKind::Screenshot,
            taken_at: SystemTime::UNIX_EPOCH + Duration::from_secs(i),
            size: 1_000,
        })
        .collect();
    app.react(Message::Capture(CaptureReport::History(entries)));
    app.react(Message::Record(RecordReport::Finished(Entry {
        path: PathBuf::from("/pictures/captures/film.webm"),
        kind: EntryKind::Recording,
        taken_at: SystemTime::UNIX_EPOCH,
        size: 1,
    })));
    let size = (900.0, 620.0);
    let gap = celestina_tokens::generated::control::SECTION_GAP;
    for density in Density::ALL {
        let theme =
            Theme::with_look(&MaterialStyle::default(), density, Roundness::default()).windowed();
        let tree = Tree::new(false, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        let view = ControlSurface::new().build(&look, &tree, std::time::Instant::now(), |cx| {
            celestina_app::App::view(&app, cx)
        });
        let tree = laid_out(view, size);
        let section = rect_of(&tree, Key::named("selenita-history-section"));
        let tools = rect_of(&tree, Key::named("selenita-tools"));
        assert!(
            (section.y - (tools.y + tools.h) - gap).abs() < 0.5,
            "{density:?}: gap between the tools and the history: {tools:?} {section:?}"
        );
        assert!(
            section.y + section.h <= size.1 + 0.5,
            "{density:?}: the history ends inside the window: {section:?}"
        );
    }
}
