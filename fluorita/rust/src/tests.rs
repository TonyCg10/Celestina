//! The window's launch: the command line, the hand-off to a running window,
//! the desktop entry and the labels of its icon controls.

use std::{path::PathBuf, sync::mpsc, time::Instant};

use celestina_app::{controls::icon_labels, ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::Theme;
use celestina_ui::{Tree, View};

use crate::{
    activation,
    app::{self, Fluorita, Message},
    args::{Args, ArgsError},
};

/// `build`'s view of a window `size`, through the real control surface.
fn surface_view(size: (f32, f32), build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &tree, Instant::now(), build)
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn the_desktop_entry_names_the_app_id() {
    let entry = include_str!("../org.celestina.FluoritaRust.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(activation::NAME.0));
    assert!(entry.contains("\nExec=fluorita-rust %f\n"));
    let options = app::window_options(None, false);
    assert_eq!(options.app_id, activation::NAME.0);
    assert_eq!(options.size, (960, 640));
    assert_eq!(options.min_size, Some((420, 320)));
    assert_eq!(options.drop_mime, Some("text/uri-list"));
}

#[test]
fn every_icon_control_has_a_label() {
    let app = Fluorita::new(Vec::new(), None);
    for width in [960.0, 420.0] {
        let view = surface_view((width, 640.0), |cx| celestina_app::App::view(&app, cx));
        let found = icon_labels(&view);
        assert!(
            found.unlabelled.is_empty(),
            "icon controls with no label at {width} px: {:?}",
            found.unlabelled
        );
    }
}

#[test]
fn edit_flag_takes_one_path() {
    let args = Args::parse(["--metrics", "--edit", "/tmp/a.png"]).unwrap_or_default();
    assert_eq!(args.edit, Some(PathBuf::from("/tmp/a.png")));
    assert!(args.paths.is_empty());
    assert!(args.common.metrics);
    // A `file://` URI is decoded, as a desktop hands it over.
    let uri = Args::parse(["--edit", "file:///tmp/b%20c.png"]).unwrap_or_default();
    assert_eq!(uri.edit, Some(PathBuf::from("/tmp/b c.png")));
    // No path, a second path, a second flag or a file beside it are refused.
    assert_eq!(Args::parse(["--edit"]), Err(ArgsError::EditNeedsPath));
    assert_eq!(
        Args::parse(["--edit", "a.png", "b.png"]),
        Err(ArgsError::EditWithOthers)
    );
    assert_eq!(
        Args::parse(["--edit", "a.png", "--edit", "b.png"]),
        Err(ArgsError::EditWithOthers)
    );
    assert_eq!(
        Args::parse(["b.png", "--edit", "a.png"]),
        Err(ArgsError::EditWithOthers)
    );
}

#[test]
fn paths_on_the_command_line_are_kept_in_order() {
    let args = Args::parse(["/tmp/a.mp4", "file:///tmp/b%20c.flac", "rel.png"]);
    assert_eq!(
        args.map(|a| a.paths),
        Ok(paths(&["/tmp/a.mp4", "/tmp/b c.flac", "rel.png"]))
    );
    assert!(Args::parse(["--nope"]).is_err());
    assert!(Args::parse(["--exit-after"]).is_err());
    assert!(Args::parse(["file://elsewhere/x"]).is_err());
}

#[test]
fn a_second_launch_hands_its_paths_over() {
    let handoff = celestina_app::activation::Handoff::new();
    let (tx, rx) = mpsc::channel();
    handoff.connect(move |message| {
        let _ = tx.send(message);
    });
    let served = activation::served(&handoff);
    served.activate();
    served.open(paths(&["/tmp/a.mp4"]));
    assert!(matches!(rx.try_recv(), Ok(Message::Activate)));
    assert!(matches!(rx.try_recv(), Ok(Message::Open(got)) if got == paths(&["/tmp/a.mp4"])));
}
