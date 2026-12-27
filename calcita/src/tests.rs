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
    let entry = include_str!("../org.celestina.Calcita.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(activation::NAME.0));
    assert!(entry.contains("\nExec=calcita %U\n"));
    assert!(entry.contains("\nMimeType=application/pdf;\n"));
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

/// The empty page, a document with each of its cards, the failure cards and
/// the password dialog, at every window size and radius.
#[test]
fn every_page_fits() {
    use crate::{
        canvas,
        doc::DocState,
        edit_tests::{editing, Scratch},
        errors::{self, Failure},
        password::PasswordAsk,
    };
    use calcita_core::recent::{Recent, RecentStore};
    use celestina_app::{
        controls::testing::fit::{check_fit, dialog, FitFault},
        WindowId,
    };

    enum Face {
        Empty(Box<Calcita>),
        Doc(Box<DocState>),
        Failure(Failure),
        Blank,
        Password(PasswordAsk),
        Unsaved,
    }

    let scratch = Scratch::new("fit");
    let stored = |count: usize, name: &str| {
        let mut store = RecentStore::at(
            std::env::temp_dir().join(format!("calcita-fit-{}-{name}", std::process::id())),
        );
        for n in 1..=count {
            store.touch(Recent {
                path: PathBuf::from(format!("/docs/deep/folder/{n}.pdf")),
                page: n as u32,
                zoom: calcita_core::zoom::ZoomMode::FitWidth,
                opened_at: std::time::SystemTime::UNIX_EPOCH
                    + std::time::Duration::from_secs(n as u64),
                dark: false,
            });
        }
        Calcita::with_recents(Vec::new(), store)
    };
    let pages = vec![(612.0, 792.0); 3];
    let plain = || DocState::with_pages(PathBuf::from("informe.pdf"), &pages);
    let mut searching = plain();
    searching.search.open = true;
    let mut outlined = plain();
    outlined.outline.open = true;
    let mut asking = plain();
    asking.links.asking = Some("https://example.org/a/long/path".to_owned());
    let annotated = scratch.copy("annotated.pdf", "fit.pdf");
    let faces = [
        ("empty", Face::Empty(Box::new(stored(0, "none")))),
        ("recents", Face::Empty(Box::new(stored(8, "eight")))),
        ("document", Face::Doc(Box::new(plain()))),
        ("search", Face::Doc(Box::new(searching))),
        ("outline", Face::Doc(Box::new(outlined))),
        ("link question", Face::Doc(Box::new(asking))),
        ("editing", Face::Doc(Box::new(editing(&annotated)))),
        ("missing", Face::Failure(Failure::Missing)),
        ("unreadable", Face::Failure(Failure::Unreadable)),
        ("damaged", Face::Failure(Failure::Damaged)),
        ("stopped", Face::Failure(Failure::Stopped)),
        ("blank", Face::Blank),
        ("password", Face::Password(PasswordAsk::new(WindowId(1)))),
        ("unsaved", Face::Unsaved),
    ];
    for (name, face) in &faces {
        let build = |theme: &Theme, size: (f32, f32)| {
            let tree = Tree::new(true, theme);
            let look = SurfaceLook {
                theme,
                size,
                text_scale: 1.0,
                reduced_motion: true,
            };
            let surface = ControlSurface::new();
            surface.build(&look, &tree, Instant::now(), |cx| match face {
                Face::Empty(app) => celestina_app::App::view(app.as_ref(), cx),
                Face::Doc(doc) => canvas::document_view(doc, cx),
                Face::Failure(failure) => errors::window_view(*failure, cx),
                Face::Blank => {
                    celestina_ui::view::col(canvas::document_key()).size(cx.size.0, cx.size.1)
                }
                Face::Password(ask) => dialog(ask.view("locked.pdf", cx), cx.size, theme),
                Face::Unsaved => dialog(
                    celestina_app_pieces::unsaved(
                        "calcita-unsaved",
                        "un informe con un nombre muy largo de verdad.pdf",
                        false,
                        cx,
                    ),
                    cx.size,
                    theme,
                ),
            })
        };
        // At the smallest window the start screen scrolls as a whole: its
        // recents card runs past the window's edge at the top of the scroll,
        // and `pieces::start` leaves a margin under it for the end.
        let card = celestina_ui::Key::named("calcita-card");
        let faults: Vec<_> = check_fit(&build, (480.0, 320.0))
            .into_iter()
            .filter(|fault| {
                let whole_page = matches!(face, Face::Empty(_));
                !matches!(fault, FitFault::At { size, fault, .. }
                    if whole_page && size.0 <= 480.0 && size.1 <= 320.0
                        && matches!(**fault, FitFault::InCorner(key, _) if key == card))
            })
            .collect();
        assert_eq!(faults, vec![], "{name}");
    }
}
