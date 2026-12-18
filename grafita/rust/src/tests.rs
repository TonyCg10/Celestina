//! The window's launch: the files of the command line, the hand-off to a
//! running window, the desktop entry and the labels of its icon controls.

use std::{path::PathBuf, sync::mpsc, time::Instant};

use celestina_app::{controls::icon_labels, ControlSurface, SurfaceLook, ViewCx};
use celestina_core::activation::{decide, HandOff};
use celestina_paint::Theme;
use celestina_ui::{Tree, View};

use crate::{
    activation,
    app::{self, Grafita, Message},
    args::Args,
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

fn tab_paths(app: &Grafita) -> Vec<Option<&str>> {
    app.tabs()
        .iter()
        .map(|tab| tab.path.as_deref().and_then(|path| path.to_str()))
        .collect()
}

fn paths(names: &[&str]) -> Vec<PathBuf> {
    names.iter().map(PathBuf::from).collect()
}

#[test]
fn paths_on_the_command_line_open_tabs() {
    let args = Args::parse(["--metrics", "/tmp/a.txt", "file:///tmp/b%20c.md", "rel.rs"]);
    assert_eq!(
        args.as_ref().map(|a| a.paths.clone()),
        Ok(paths(&["/tmp/a.txt", "/tmp/b c.md", "rel.rs"]))
    );
    assert_eq!(args.map(|a| a.common.metrics), Ok(true));
    let app = Grafita::new(paths(&["/tmp/a.txt", "/tmp/b c.md"]));
    assert_eq!(tab_paths(&app), [Some("/tmp/a.txt"), Some("/tmp/b c.md")]);
    assert_eq!(app.active(), 1);
    // No path: one new-tab page.
    let blank = Grafita::new(Vec::new());
    assert_eq!(tab_paths(&blank), [None]);
    assert!(!blank.tabs().iter().any(|tab| tab.document));
    // A bad word is refused, and so is a URI of another host.
    assert!(Args::parse(["--nope"]).is_err());
    assert!(Args::parse(["--exit-after"]).is_err());
    assert!(Args::parse(["file://elsewhere/x"]).is_err());
}

#[test]
fn a_second_launch_hands_its_paths_over() {
    // The shared rule: with an owner and nothing to open, a launch only asks
    // it to raise itself.
    assert_eq!(decide(true, true), HandOff::Activate);
    let handoff = celestina_app::activation::Handoff::new();
    let (tx, rx) = mpsc::channel();
    handoff.connect(move |message| {
        let _ = tx.send(message);
    });
    let served = activation::served(&handoff);
    served.activate();
    served.open(paths(&["/tmp/a.txt", "/tmp/b.txt"]));
    assert!(matches!(rx.try_recv(), Ok(Message::Activate)));
    let opened = paths(&["/tmp/a.txt", "/tmp/b.txt"]);
    assert!(matches!(rx.try_recv(), Ok(Message::Open(got)) if got == opened));
    // The live window gains one tab per path and shows the last; a path it
    // already holds is only focused.
    let mut app = Grafita::new(paths(&["/tmp/a.txt"]));
    assert!(app.open(opened));
    assert_eq!(app.tabs().len(), 2);
    assert_eq!(app.active(), 1);
    assert!(app.open(paths(&["/tmp/a.txt"])));
    assert_eq!((app.tabs().len(), app.active()), (2, 0));
    assert!(!app.open(Vec::new()));
}

#[test]
fn the_desktop_entry_names_the_app_id() {
    let entry = include_str!("../org.celestina.GrafitaRust.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(activation::NAME.0));
    assert!(entry.contains("\nExec=grafita-rust %U\n"));
    let options = app::window_options(None, false);
    assert_eq!(options.app_id, activation::NAME.0);
    assert_eq!(options.size, (900, 640));
    assert_eq!(options.min_size, Some((480, 320)));
    assert_eq!(options.drop_mime, Some("text/uri-list"));
}

#[test]
fn every_icon_control_has_a_label() {
    let app = Grafita::new(Vec::new());
    for width in [900.0, 480.0] {
        let view = surface_view((width, 640.0), |cx| celestina_app::App::view(&app, cx));
        let found = icon_labels(&view);
        assert!(
            found.unlabelled.is_empty(),
            "icon controls with no label at {width} px: {:?}",
            found.unlabelled
        );
    }
}
