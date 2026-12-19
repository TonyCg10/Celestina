//! The window's launch: the documents of the command line, the hand-off to a
//! running window, the desktop entry and the labels of its icon controls.

use std::{path::PathBuf, sync::mpsc, time::Instant};

use celestina_app::{controls::icon_labels, ControlSurface, SurfaceLook, ViewCx};
use celestina_core::activation::{decide, HandOff};
use celestina_paint::Theme;
use celestina_ui::{Tree, View};

use crate::{
    activation,
    app::{self, Calcita, Message},
    args::Args,
};

/// `build`'s view of a window `size`, through the real control surface.
pub(crate) fn surface_view(size: (f32, f32), build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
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
fn paths_on_the_command_line_open_documents() {
    let args = Args::parse([
        "--metrics",
        "/tmp/a.pdf",
        "file:///tmp/b%20c.pdf",
        "rel.pdf",
    ]);
    assert_eq!(
        args.as_ref().map(|a| a.paths.clone()),
        Ok(paths(&["/tmp/a.pdf", "/tmp/b c.pdf", "rel.pdf"]))
    );
    assert_eq!(args.map(|a| a.common.metrics), Ok(true));
    let app = Calcita::new(paths(&["/tmp/a.pdf", "/tmp/b c.pdf"]));
    assert_eq!(app.requested(), paths(&["/tmp/a.pdf", "/tmp/b c.pdf"]));
    assert!(Calcita::new(Vec::new()).requested().is_empty());
    assert!(Args::parse(["--nope"]).is_err());
    assert!(Args::parse(["--exit-after"]).is_err());
    assert!(Args::parse(["file://elsewhere/x"]).is_err());
}

#[test]
fn a_second_launch_hands_its_paths_over() {
    // With an owner and nothing to open, a launch only asks it to raise itself.
    assert_eq!(decide(true, true), HandOff::Activate);
    let handoff = celestina_app::activation::Handoff::new();
    let (tx, rx) = mpsc::channel();
    handoff.connect(move |message| {
        let _ = tx.send(message);
    });
    let served = activation::served(&handoff);
    served.activate();
    served.open(paths(&["/tmp/a.pdf", "/tmp/b.pdf"]));
    assert!(matches!(rx.try_recv(), Ok(Message::Activate)));
    let opened = paths(&["/tmp/a.pdf", "/tmp/b.pdf"]);
    assert!(matches!(rx.try_recv(), Ok(Message::Open(got)) if got == opened));
    // A path already asked for is not asked twice.
    let mut app = Calcita::new(paths(&["/tmp/a.pdf"]));
    assert!(app.open(opened));
    assert_eq!(app.requested(), paths(&["/tmp/a.pdf", "/tmp/b.pdf"]));
    assert!(!app.open(Vec::new()));
}

#[test]
fn the_desktop_entry_names_the_app_id() {
    let entry = include_str!("../org.celestina.CalcitaRust.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(activation::NAME.0));
    assert!(entry.contains("\nExec=calcita-rust %U\n"));
    // Until the switch the entry must not claim PDFs from the Qt build.
    assert!(!entry.contains("MimeType="));
    let options = app::window_options(None, false);
    assert_eq!(options.app_id, activation::NAME.0);
    assert_eq!(options.size, (480, 420));
}

#[test]
fn every_icon_control_has_a_label() {
    let app = Calcita::new(Vec::new());
    for width in [480.0, 900.0] {
        let view = surface_view((width, 420.0), |cx| celestina_app::App::view(&app, cx));
        let found = icon_labels(&view);
        assert!(
            found.unlabelled.is_empty(),
            "icon controls with no label at {width} px: {:?}",
            found.unlabelled
        );
    }
}
