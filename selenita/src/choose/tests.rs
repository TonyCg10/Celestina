//! The output chooser with no window and no niri: what it prints for each way
//! of ending it, its layout and its arrows.

use std::time::{Instant, SystemTime};

use celestina_app::{
    controls::{
        testing::{fit::check_fit, laid_out, rect_of},
        ThumbState,
    },
    pictures::Loader,
    ControlSurface, SurfaceLook, UiEvent, View, ViewCx,
};
use celestina_app_pieces::cancel_key;
use celestina_paint::Theme;
use celestina_tokens::{Density, Roundness};
use celestina_ui::{Key, KeyMods, ListKey, Tree};
use selenita_core::{niri::Output, pick::PickRequest, Geometry};

use super::{
    answer, ask, layout, share_key, shoot, tile_key, view, window_options, Choice, Chooser,
    Message, Step, PREFIX,
};
use crate::testing::{find, node, texts_of};

fn output(name: &str, model: &str, x: i32, y: i32, w: u32, h: u32) -> Output {
    Output {
        name: name.to_owned(),
        make: "HP Inc.".to_owned(),
        model: model.to_owned(),
        logical: Geometry { x, y, w, h },
        mode: (w, h),
        scale120: 120,
        transformed: false,
    }
}

fn desk() -> Vec<Output> {
    vec![
        output("HDMI-A-1", "HP M27h", 0, 180, 1920, 1080),
        output("DP-1", "LG Ultragear+", 1920, 0, 2560, 1440),
    ]
}

fn chooser(outputs: Vec<Output>) -> Chooser {
    Chooser::new(outputs, Vec::new(), Loader::new(1))
}

fn built(chooser: &Chooser, theme: &Theme, size: (f32, f32)) -> View {
    let tree = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let build = |cx: &ViewCx<'_>| view::window(chooser, cx);
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

fn shown(chooser: &Chooser) -> View {
    built(chooser, &Theme::dark(), (560.0, 420.0))
}

/// The line `ask` answers with for what `person` does in the window, niri
/// listing [`desk`] before and after.
fn line_after(person: impl FnOnce(&mut Chooser)) -> Option<String> {
    ask(
        || Ok(desk()),
        |_| Vec::new(),
        |mut chooser| {
            person(&mut chooser);
            Ok(())
        },
    )
}

#[test]
fn nothing_is_preselected() {
    for outputs in [desk(), vec![desk().remove(0)]] {
        let mut chooser = chooser(outputs);
        assert_eq!(chooser.chosen(), None);
        let seen = shown(&chooser);
        let share = node(&seen, share_key());
        assert!(!share.interactive && !share.focusable);
        assert_eq!(chooser.react(&UiEvent::Activate(share_key())), Step::None);
        assert_eq!(*chooser.choice().borrow(), Choice::Cancelled);
        assert_eq!(
            Chooser::on_message(&Message::Shown),
            Step::Focus(cancel_key(PREFIX))
        );
    }
}

#[test]
fn cancel_close_and_errors_print_nothing() {
    // Closed with nothing done, and closed with a monitor chosen.
    assert_eq!(line_after(|_| {}), None);
    assert_eq!(
        line_after(|chooser| {
            chooser.react(&UiEvent::Click(tile_key(1)));
            chooser.react(&UiEvent::Activate(tile_key(1)));
        }),
        None
    );
    for way_out in [UiEvent::Click(cancel_key(PREFIX)), UiEvent::Escape] {
        let line = line_after(|chooser| {
            chooser.react(&UiEvent::Click(tile_key(0)));
            assert_eq!(chooser.react(&way_out), Step::Close);
        });
        assert_eq!(line, None);
    }

    let share = |mut chooser: Chooser| {
        chooser.react(&UiEvent::Click(tile_key(1)));
        chooser.react(&UiEvent::Click(share_key()));
    };
    // The window fails, even after the button.
    let failed = ask(
        || Ok(desk()),
        |_| Vec::new(),
        |chooser| {
            share(chooser);
            Err("lost".to_owned())
        },
    );
    assert_eq!(failed, None);
    // niri fails or has nothing before the window, which then never opens.
    for before in [Err("no socket".to_owned()), Ok(Vec::new())] {
        let mut opened = false;
        let line = ask(
            || before.clone(),
            |_| Vec::new(),
            |_| {
                opened = true;
                Ok(())
            },
        );
        assert_eq!(line, None);
        assert!(!opened);
    }
    // After the button: niri fails, or the chosen monitor is gone.
    for after in [
        Err("no socket".to_owned()),
        Ok(vec![desk().remove(0)]),
        Ok(Vec::new()),
    ] {
        let mut lists = vec![after, Ok(desk())];
        let line = ask(
            || lists.pop().unwrap_or_else(|| Ok(Vec::new())),
            |_| Vec::new(),
            |chooser| {
                share(chooser);
                Ok(())
            },
        );
        assert_eq!(line, None);
    }
}

#[test]
fn only_share_prints_the_line() {
    let line = line_after(|chooser| {
        assert_eq!(chooser.react(&UiEvent::Click(tile_key(0))), Step::Redraw);
        // A second choice replaces the first.
        chooser.react(&UiEvent::Activate(tile_key(1)));
        assert_eq!(chooser.react(&UiEvent::Activate(share_key())), Step::Close);
    });
    assert_eq!(line.as_deref(), Some("Monitor: DP-1"));
}

#[test]
fn arrows_move_between_monitors_by_position() {
    // Two side by side over a third, under the left one.
    let mut outputs = desk();
    outputs.push(output("DP-2", "LG Ultragear", 0, 1440, 1920, 1080));
    let mut chooser = chooser(outputs);
    let mut press = |from, arrow| chooser.react(&UiEvent::Key(from, arrow, KeyMods::default()));
    let at = |place| Step::Focus(tile_key(place));
    assert_eq!(press(cancel_key(PREFIX), ListKey::Right), at(0));
    assert_eq!(press(tile_key(0), ListKey::Right), at(1));
    assert_eq!(press(tile_key(1), ListKey::Left), at(0));
    assert_eq!(press(tile_key(0), ListKey::Down), at(2));
    assert_eq!(press(tile_key(2), ListKey::Up), at(0));
    assert_eq!(press(tile_key(2), ListKey::Down), Step::None);
    assert_eq!(press(tile_key(0), ListKey::Home), Step::None);
    // From a button, back to the chosen one.
    assert_eq!(press(share_key(), ListKey::Left), at(0));
    assert_eq!(*chooser.choice().borrow(), Choice::Cancelled);
}

#[test]
fn monitors_keep_their_places() {
    let outputs = [
        output("DP-1", "A", 0, 0, 2560, 1440),
        output("DP-2", "B", 2560, 180, 1920, 1080),
    ];
    let area = (500.0, 170.0);
    let rects = layout::placed(&outputs, area, 20.0);
    let (a, b) = (rects[0], rects[1]);
    let near = |x: f32, y: f32| (x - y).abs() < 0.01;
    let scale = a.w / 2560.0;
    assert!(near(a.h, 1440.0 * scale));
    assert!(near(b.w, 1920.0 * scale) && near(b.h, 1080.0 * scale));
    assert!(near(b.x, a.x + a.w + 20.0));
    assert!(near(b.y - a.y, 180.0 * scale));
    assert!(near(a.x, area.0 - (b.x + b.w)));
    assert!(near(a.y, area.1 - (a.y + a.h).max(b.y + b.h)));
    assert_eq!(layout::rows(&outputs), [0, 0]);

    let stacked = [
        output("DP-1", "A", 0, 0, 1920, 1080),
        output("DP-2", "B", 0, 1080, 1920, 1080),
    ];
    let rects = layout::placed(&stacked, area, 20.0);
    assert!(near(rects[1].y, rects[0].y + rects[0].h + 20.0));
    assert!(near(rects[0].x, rects[1].x));
    assert_eq!(layout::rows(&stacked), [0, 1]);
}

#[test]
fn a_failed_thumbnail_still_offers_the_monitor() {
    let folder =
        std::env::temp_dir().join(format!("selenita-choose-absent-{}", std::process::id()));
    let shots = shoot(&desk(), &folder, true);
    assert_eq!(shots, [None, None]);
    let mut chooser = Chooser::new(desk(), shots, Loader::new(1));
    assert_eq!(chooser.screens()[0].thumb, ThumbState::Failed);
    let seen = shown(&chooser);
    let tile = node(&seen, tile_key(0));
    assert!(tile.interactive && tile.focusable);
    let words = texts_of(tile);
    assert_eq!(words, ["HP M27h", "HDMI-A-1"]);
    chooser.react(&UiEvent::Click(tile_key(0)));
    let seen = shown(&chooser);
    assert!(node(&seen, share_key()).interactive);
    assert!(find(&seen, tile_key(1)).is_some());
}

#[test]
fn a_fresh_request_skips_the_window() {
    let mut asked = false;
    let request = PickRequest::new("DP-1", SystemTime::now()).ok();
    assert!(request.is_some());
    let line = answer(request, || {
        asked = true;
        None
    });
    assert_eq!(line.as_deref(), Some("Monitor: DP-1"));
    assert!(!asked);
    assert_eq!(answer(None, || None), None);
}

#[test]
fn it_fits_with_four_monitors() {
    let row: Vec<Output> = (0..4)
        .map(|at| {
            let name = format!("DP-{at}");
            output(&name, "LG Ultragear+", at * 1920, 0, 1920, 1080)
        })
        .collect();
    let square: Vec<Output> = (0..4)
        .map(|at| {
            let name = format!("DP-{at}");
            let (x, y) = ((at % 2) * 2560, (at / 2) * 1440);
            output(&name, "LG Ultragear+", x, y, 2560, 1440)
        })
        .collect();
    for outputs in [row, square] {
        let (w, h) = window_options(&outputs, None, false).size;
        let mut chooser = chooser(outputs);
        chooser.react(&UiEvent::Click(tile_key(3)));
        let build = |theme: &Theme, size| built(&chooser, theme, size);
        assert_eq!(check_fit(&build, (w as f32, h as f32)), []);
        // The pictures keep a size a monitor can be told apart at, with the
        // largest density and text.
        let roomy = Theme::with_look(&Default::default(), Density::Roomy, Roundness::Current)
            .windowed()
            .scaled(1.3);
        let tree = laid_out(build(&roomy, (w as f32, h as f32)), (w as f32, h as f32));
        for at in 0..4 {
            let picture = rect_of(&tree, Key::indexed("selenita-share-thumb", at));
            assert!(picture.w >= 60.0 && picture.h >= 30.0, "{picture:?}");
        }
    }
}

#[test]
fn folders_of_dead_choosers_are_swept() -> std::io::Result<()> {
    let root = std::env::temp_dir().join(format!("selenita-sweep-{}", std::process::id()));
    let parent = root.join("selenita");
    let outside = root.join("outside");
    for folder in [
        "choose-11",
        "choose-22",
        "choose-",
        "choose-33x",
        "choose-+44",
        "other-11",
    ] {
        std::fs::create_dir_all(parent.join(folder))?;
    }
    std::fs::write(parent.join("choose-11/0.png"), b"picture")?;
    std::fs::create_dir_all(&outside)?;
    std::fs::write(outside.join("kept"), b"kept")?;
    std::os::unix::fs::symlink(&outside, parent.join("choose-55"))?;
    std::os::unix::fs::symlink(&outside, parent.join("choose-11/link"))?;
    std::fs::write(parent.join("choose-66"), b"a file")?;

    super::sweep(&parent, |pid| pid == 22);

    assert!(!parent.join("choose-11").exists(), "the dead one stays");
    for kept in [
        "choose-22",
        "choose-",
        "choose-33x",
        "choose-+44",
        "other-11",
        "choose-55",
        "choose-66",
    ] {
        assert!(parent.join(kept).symlink_metadata().is_ok(), "{kept}");
    }
    assert!(outside.join("kept").exists(), "a link was followed");
    std::fs::remove_dir_all(root)
}
