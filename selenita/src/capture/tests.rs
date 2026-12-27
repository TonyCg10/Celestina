//! The capture line against the app's own reactions and its built view: the
//! keys, the delay, the destinations, the camera and the outputs, with no
//! window and no tool.

use std::time::{Duration, Instant};

use celestina_app::{
    controls::{segment_key, Label},
    App, ControlSurface, SurfaceLook,
};
use celestina_paint::{Role, Theme};
use celestina_ui::Tree;
use selenita_core::TargetKind;
use selenita_engine::capture::{CaptureError, Report, ScreenOutput};

use crate::{
    app::{Effect, Message, Selenita},
    capture::{
        camera_key, copy_key, delay_key, output_key, save_key, target_key, KEY_CAPTURE,
        KEY_CAPTURE_KEYPAD, KEY_REGION, KEY_SCREEN, KEY_WINDOW,
    },
    copy,
    testing::{app, click, fill_of, find, label_of, node, texts_of, window},
};

/// The capture a reaction asked for, if it asked for one.
fn captured(effects: &[Effect]) -> Option<&selenita_engine::capture::Request> {
    effects.iter().find_map(|effect| match effect {
        Effect::Capture(request) => Some(request),
        _ => None,
    })
}

#[test]
fn keys_1_2_3_choose_the_target() {
    let mut app = app();
    assert_eq!(app.capture().kind(), TargetKind::Screen);
    for (key, kind) in [
        (KEY_WINDOW, TargetKind::Window),
        (KEY_REGION, TargetKind::Region),
        (KEY_SCREEN, TargetKind::Screen),
    ] {
        let effects = app.react_shortcut(key);
        assert_eq!(app.capture().kind(), kind);
        assert!(effects.iter().any(|e| matches!(e, Effect::Redraw)));
        assert!(captured(&effects).is_none(), "a key chose, not captured");
    }
    // The icon segments choose the same targets.
    click(&mut app, segment_key(&target_key(), 2));
    assert_eq!(app.capture().kind(), TargetKind::Region);
}

#[test]
fn enter_captures_with_the_delay() {
    let mut app = app();
    click(&mut app, segment_key(&delay_key(), 2));
    assert_eq!(app.capture().delay(), 5);
    click(&mut app, segment_key(&target_key(), 2));

    let effects = app.react_shortcut(KEY_CAPTURE);
    let request = captured(&effects);
    assert!(request.is_some(), "Enter asked for no capture: {effects:?}");
    assert_eq!(request.map(|r| r.kind), Some(TargetKind::Region));
    assert_eq!(request.map(|r| r.delay), Some(Duration::from_secs(5)));
    assert_eq!(
        request.map(|r| (r.to_file, r.to_clipboard)),
        Some((true, true))
    );
    assert_eq!(request.map(|r| r.stem.as_str()), Some(copy::FILE_STEM));
    assert_eq!(
        request.map(|r| r.output.clone()),
        Some(ScreenOutput::Chosen(String::new()))
    );

    // One capture at a time: the second Enter says so and asks for none.
    let again = app.react_shortcut(KEY_CAPTURE_KEYPAD);
    assert!(captured(&again).is_none());
    assert!(
        again.iter().any(|e| matches!(e, Effect::Notice(_))),
        "{again:?}"
    );

    // The worker's last report frees the line.
    app.react(Message::Capture(Report::Captured(None)));
    assert!(captured(&app.react_shortcut(KEY_CAPTURE)).is_some());
}

#[test]
fn the_countdown_shows_in_the_button_and_the_top_bar() {
    let mut app = app();
    let rest = window(&app);
    node(&rest, camera_key());
    assert!(!texts_of(&rest).iter().any(|t| t == "3 s"));

    click(&mut app, segment_key(&delay_key(), 1));
    app.react_shortcut(KEY_CAPTURE);
    app.react(Message::Capture(Report::Countdown(3)));
    let counting = window(&app);
    let camera = node(&counting, camera_key());
    assert_eq!(texts_of(camera), ["3"], "the number replaces the camera");
    assert!(!camera.interactive, "a capture is under way");
    assert!(
        texts_of(&counting).iter().any(|t| t == "3 s"),
        "the top bar says it too: {:?}",
        texts_of(&counting)
    );

    // The last second and the end take both away.
    app.react(Message::Capture(Report::Countdown(0)));
    app.react(Message::Capture(Report::Captured(None)));
    let done = window(&app);
    assert!(!texts_of(&done).iter().any(|t| t == "3 s"));
    assert!(find(&done, camera_key()).is_some_and(|camera| camera.interactive));
}

#[test]
fn a_window_capture_fixes_the_copy_switch_on() {
    let mut app = app();
    // The person's own choice: copy off for a picture.
    click(&mut app, copy_key());
    assert!(!app.capture().copies());
    let screen = window(&app);
    let switch = node(&screen, copy_key());
    assert!(switch.interactive);
    assert_ne!(fill_of(switch), Some(Role::SelectedWash));

    app.react_shortcut(KEY_WINDOW);
    assert!(app.capture().copies(), "niri copies a window itself");
    let window_view = window(&app);
    let switch = node(&window_view, copy_key());
    assert_eq!(fill_of(switch), Some(Role::SelectedWash));
    assert!(!switch.interactive, "fixed: it does not answer a click");
    assert_eq!(
        label_of(switch),
        Label::new(copy::COPY)
            .off_because(copy::NIRI_COPIES)
            .text(false)
    );
    assert!(label_of(switch).contains("niri copia la ventana al portapapeles"));
    assert!(
        click(&mut app, copy_key()).is_empty(),
        "a fixed switch ignores clicks"
    );

    // Back to a picture: the choice made before is still there.
    app.react_shortcut(KEY_SCREEN);
    assert!(!app.capture().copies());
}

#[test]
fn no_destination_turns_the_camera_off() {
    let mut app = app();
    app.react_shortcut(KEY_REGION);
    click(&mut app, copy_key());
    click(&mut app, save_key());
    assert!(!app.capture().copies() && !app.capture().saves());

    let view = window(&app);
    let camera = node(&view, camera_key());
    assert!(!camera.interactive);
    assert_eq!(
        label_of(camera),
        Label::new(copy::CAPTURE)
            .key(copy::KEY_ENTER)
            .off_because(copy::NO_DESTINATION)
            .text(false)
    );

    // Enter says why and asks for nothing.
    let effects = app.react_shortcut(KEY_CAPTURE);
    assert!(captured(&effects).is_none());
    assert!(
        effects
            .iter()
            .any(|e| matches!(e, Effect::Notice(text) if *text == CaptureError::NoDestination.message_es())),
        "{effects:?}"
    );

    // A window needs none: niri copies it.
    app.react_shortcut(KEY_WINDOW);
    assert!(captured(&app.react_shortcut(KEY_CAPTURE)).is_some());
}

#[test]
fn the_outputs_line_shows_only_for_the_screen() {
    let mut app = app();
    app.react(Message::Capture(Report::Outputs(vec![
        "DP-1".to_owned(),
        "HDMI-A-1".to_owned(),
    ])));
    let screen = window(&app);
    let outputs = node(&screen, output_key());
    assert_eq!(texts_of(outputs), [copy::ALL_OUTPUTS, "DP-1", "HDMI-A-1"]);

    for key in [KEY_WINDOW, KEY_REGION] {
        app.react_shortcut(key);
        assert!(find(&window(&app), output_key()).is_none());
    }

    // Choosing an output reaches the request; a key binding's capture takes
    // the focused output and falls back to that choice.
    app.react_shortcut(KEY_SCREEN);
    click(&mut app, segment_key(&output_key(), 1));
    let effects = app.react_shortcut(KEY_CAPTURE);
    assert_eq!(
        captured(&effects).map(|r| r.output.clone()),
        Some(ScreenOutput::Chosen("DP-1".to_owned()))
    );
    app.react(Message::Capture(Report::Captured(None)));
    let launched = app.react(Message::Launch(selenita_engine::flags::Launch::Screenshot(
        TargetKind::Screen,
    )));
    assert_eq!(
        captured(&launched).map(|r| r.output.clone()),
        Some(ScreenOutput::Focused {
            fallback: "DP-1".to_owned()
        })
    );
}

#[test]
fn slurp_gets_the_accent() {
    let accent = celestina_paint::Color(0xf7, 0xf8, 0xfc, 1.0);
    let request_accent = |app: &mut Selenita| {
        app.react_shortcut(KEY_REGION);
        captured(&app.react_shortcut(KEY_CAPTURE)).map(|r| r.accent.clone())
    };

    // A key binding has no frame: the stored look's accent, given at start.
    let mut launched = app().accented(accent);
    assert_eq!(request_accent(&mut launched).as_deref(), Some("#f7f8fcff"));

    // A window follows the theme its last frame was drawn with.
    let mut shown = app();
    let mut theme = Theme::dark();
    theme.accent = accent;
    let seed = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: crate::testing::WIDE,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &seed, Instant::now(), |cx| shown.view(cx));
    assert_eq!(request_accent(&mut shown).as_deref(), Some("#f7f8fcff"));
}
