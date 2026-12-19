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
    args::{Args, ArgsError},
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
    // `--portal-bus` takes one address and nothing else.
    let bus = Args::parse(["--portal-bus", "unix:path=/tmp/x", "/tmp/a"]).unwrap_or_default();
    assert_eq!(bus.portal_bus.as_deref(), Some("unix:path=/tmp/x"));
    assert_eq!(bus.paths, paths(&["/tmp/a"]));
    assert_eq!(
        Args::parse(["--portal-bus"]),
        Err(ArgsError::PortalBusNeedsAddress)
    );
    assert_eq!(
        Args::parse(["--portal-bus", "a", "--portal-bus", "b"]),
        Err(ArgsError::PortalBusTwice)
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
    let entry = include_str!("../org.celestina.SideritaRust.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(activation::NAME.0));
    assert!(entry.contains("\nExec=siderita-rust %U\n"));
    let options = app::window_options(None, false);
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
fn no_name_claimed_before_the_switch() {
    // Without a bus given on purpose, the services request nothing.
    assert!(services::claims(None).is_empty());
    // The portal and FileManager1 names are claimed only on that bus.
    assert_eq!(
        services::claims(Some("unix:path=/tmp/x")),
        [services::PORTAL_NAME, services::FILE_MANAGER_NAME]
    );
    // The one name the app owns by itself is its own, never theirs.
    assert!(activation::NAME.0.ends_with(".SideritaRust"));
    assert_ne!(activation::NAME.0, services::PORTAL_NAME);
    assert_ne!(activation::NAME.0, services::FILE_MANAGER_NAME);
    assert_eq!(
        services::PORTAL_NAME,
        "org.freedesktop.impl.portal.desktop.celestina"
    );
    assert_eq!(services::FILE_MANAGER_NAME, "org.freedesktop.FileManager1");
    // Starting the services with no bus given connects to nothing and asks
    // for no name: the connector is never called.
    let connected = std::cell::Cell::new(0);
    let refused = |_: &str, _: services::FileManager1, _: crate::picker::service::FileChooser| {
        connected.set(connected.get() + 1);
        Err("no bus must be reached".to_owned())
    };
    let started = services::start_with(None, Box::new(|_| true), &refused);
    assert!(started.is_none());
    assert_eq!(connected.get(), 0, "no connection without a given bus");
    // Given a bus, the connector is asked once, with that address.
    let seen = std::cell::RefCell::new(Vec::new());
    let given =
        |address: &str, _: services::FileManager1, _: crate::picker::service::FileChooser| {
            seen.borrow_mut().push(address.to_owned());
            Err("a stand-in with no bus".to_owned())
        };
    assert!(services::start_with(Some("unix:path=/tmp/x"), Box::new(|_| true), &given).is_none());
    assert_eq!(*seen.borrow(), ["unix:path=/tmp/x"]);
}
