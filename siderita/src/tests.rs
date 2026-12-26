//! The window's launch: the command line, the hand-off to a running window,
//! the desktop entry, the names it may claim and the labels of its icon
//! controls.

use std::{os::unix::ffi::OsStringExt, path::PathBuf, sync::mpsc, time::Instant};

use celestina_app::{controls::icon_labels, ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::Theme;
use celestina_ui::{Tree, View};

use crate::{
    activation,
    app::{self, Message, Siderita},
    args::{Args, ArgsError, Mode},
    services,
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
fn paths_on_the_command_line_open_tabs() {
    let args = Args::parse(["/tmp/a", "file:///tmp/b%20c", "rel"]);
    assert_eq!(
        args.as_ref().map(|a| a.paths.clone()),
        Ok(paths(&["/tmp/a", "/tmp/b c", "rel"]))
    );
    // A name that is not UTF-8 is kept byte for byte.
    let raw = std::ffi::OsString::from_vec(b"/tmp/\xff".to_vec());
    assert_eq!(
        Args::parse([raw]).map(|a| a.paths),
        Ok(vec![PathBuf::from(std::ffi::OsString::from_vec(
            b"/tmp/\xff".to_vec()
        ))])
    );
    assert!(Args::parse(["--nope"]).is_err());
    assert!(Args::parse(["--exit-after"]).is_err());
    assert!(Args::parse(["file://elsewhere/x"]).is_err());
    // The window keeps them, in order, for the tabs later chunks open.
    let app = Siderita::new(paths(&["/tmp/a", "/tmp/b"]));
    assert_eq!(app.requested(), paths(&["/tmp/a", "/tmp/b"]).as_slice());
    // The service files' words pick the mode; both together make no sense.
    assert_eq!(Args::parse(["/tmp/a"]).map(|a| a.mode), Ok(Mode::Window));
    assert_eq!(Args::parse(["--portal"]).map(|a| a.mode), Ok(Mode::Portal));
    let manager = Args::parse(["--file-manager", "/tmp/a"]).unwrap_or_default();
    assert_eq!(manager.mode, Mode::FileManager);
    assert_eq!(manager.paths, paths(&["/tmp/a"]));
    assert_eq!(
        Args::parse(["--portal", "--file-manager"]),
        Err(ArgsError::TwoModes)
    );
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
    served.open(paths(&["/tmp/a"]));
    assert!(matches!(rx.try_recv(), Ok(Message::Activate)));
    assert!(matches!(rx.try_recv(), Ok(Message::Open(got)) if got == paths(&["/tmp/a"])));
    // The running window takes the paths and ignores an empty list.
    let mut app = Siderita::new(Vec::new());
    assert!(!app.open(Vec::new()));
    assert!(app.open(paths(&["/tmp/a"])));
    assert_eq!(app.requested(), paths(&["/tmp/a"]).as_slice());
}

#[test]
fn the_desktop_entry_names_the_app_id() {
    let entry = include_str!("../org.celestina.Siderita.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(activation::NAME.0));
    assert!(entry.contains("\nExec=siderita %U\n"));
    assert!(entry.contains("\nMimeType=inode/directory;x-scheme-handler/file;\n"));
    let options = app::window_options(None, false, false);
    assert_eq!(options.app_id, activation::NAME.0);
    assert_eq!(options.size, (1120, 720));
    assert_eq!(options.min_size, Some((680, 480)));
    assert_eq!(options.drop_mime, Some("text/uri-list"));
}

#[test]
fn every_icon_control_has_a_label() {
    let app = Siderita::new(Vec::new());
    for width in [1120.0, 680.0] {
        let view = surface_view((width, 720.0), |cx| celestina_app::App::view(&app, cx));
        let found = icon_labels(&view);
        assert!(
            found.unlabelled.is_empty(),
            "icon controls with no label at {width} px: {:?}",
            found.unlabelled
        );
    }
}

#[test]
fn the_names_belong_to_the_services_and_not_to_the_app() {
    // A launch and the `FileManager1` activation serve both names; the portal
    // activation serves the chooser only, as the Qt build did.
    let both = [services::PORTAL_NAME, services::FILE_MANAGER_NAME];
    assert_eq!(services::claims(Mode::Window), both);
    assert_eq!(services::claims(Mode::FileManager), both);
    assert_eq!(services::claims(Mode::Portal), [services::PORTAL_NAME]);
    // The one name the app owns by itself is its own, never theirs.
    assert_eq!(activation::NAME.0, celestina_core::activation::SIDERITA.0);
    assert_ne!(activation::NAME.0, services::PORTAL_NAME);
    assert_ne!(activation::NAME.0, services::FILE_MANAGER_NAME);
    assert_eq!(
        services::PORTAL_NAME,
        "org.freedesktop.impl.portal.desktop.celestina"
    );
    assert_eq!(services::FILE_MANAGER_NAME, "org.freedesktop.FileManager1");
    // Only the name a process was started for must be won.
    assert!(services::required(Mode::Window).is_empty());
    assert_eq!(services::required(Mode::Portal), [services::PORTAL_NAME]);
    assert_eq!(
        services::required(Mode::FileManager),
        [services::FILE_MANAGER_NAME]
    );
    // A bus that cannot be reached leaves no services.
    let seen = std::cell::RefCell::new(Vec::new());
    let refused = |mode: Mode,
                   _: services::FileManager1,
                   _: crate::picker::service::FileChooser,
                   _: crate::chooser::service::AppChooser| {
        seen.borrow_mut().push(mode);
        Err("a stand-in with no bus".to_owned())
    };
    assert!(services::start_with(Mode::Portal, Box::new(|_| true), &refused).is_none());
    assert!(services::start_with(Mode::Window, Box::new(|_| true), &refused).is_none());
    assert_eq!(*seen.borrow(), [Mode::Portal, Mode::Window]);
}

#[test]
fn the_first_request_of_a_hidden_window_takes_its_start_tab() {
    let home = std::env::temp_dir();
    let mut hidden = Siderita::detached(home.clone()).hidden_until_shown();
    hidden.show(vec![home.clone()], Vec::new(), Instant::now());
    assert_eq!(hidden.window().tabs.len(), 1);
    let mut shown = Siderita::detached(home.clone());
    shown.show(vec![home], Vec::new(), Instant::now());
    assert_eq!(shown.window().tabs.len(), 2);
}
