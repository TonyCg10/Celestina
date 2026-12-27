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
    let entry = include_str!("../org.celestina.Fluorita.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(activation::NAME.0));
    assert!(entry.contains("\nExec=fluorita %f\n"));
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

/// Every library state the side list reaches (pictures only, music only, both,
/// no folder, still scanning) and both dialogs, at every window size and radius.
#[test]
fn every_page_fits() {
    use std::path::Path;

    use celestina_app::controls::testing::fit::{
        check_fit, dialog, starts_at_title, FitFault, FIT_SIZES,
    };
    use celestina_app::App;

    use crate::library::Library;
    use crate::library_tests::{app_with, both, loaded, MUSIC, PICTURES};

    let mut properties = app_with(both());
    properties.open_properties(Path::new("/mnt/pictures/a.png"));
    let mut data = app_with(both());
    data.open_data(Path::new("/mnt/music/one.flac"));
    // The batch bar, the drop plate and the playing row's mark.
    let mut busy = app_with(both());
    busy.library_mut().toggle(0);
    busy.library_mut()
        .set_playing(Some("/mnt/music/one.flac".into()));
    busy.drop_hovered(Some(celestina_ui::Key::named("fluorita-root")));
    let apps = [
        ("both", app_with(both()), false),
        (
            "pictures",
            app_with(loaded(&[("/mnt/pictures", PICTURES)])),
            false,
        ),
        ("music", app_with(loaded(&[("/mnt/music", MUSIC)])), false),
        ("no folder", app_with(loaded(&[])), false),
        ("scanning", app_with(Library::new()), false),
        ("properties", properties, true),
        ("file data", data, true),
        ("selection, drop and playing", busy, false),
    ];
    let min = app::window_options(None, false)
        .min_size
        .map_or((0.0, 0.0), |(w, h)| (w as f32, h as f32));
    for (name, app, modal) in &apps {
        let build = |theme: &Theme, size: (f32, f32)| {
            let tree = Tree::new(true, theme);
            let look = SurfaceLook {
                theme,
                size,
                text_scale: 1.0,
                reduced_motion: true,
            };
            let surface = ControlSurface::new();
            if *modal {
                let content = surface.build(&look, &tree, Instant::now(), |cx| {
                    App::modal(app, cx).unwrap_or_else(|| {
                        celestina_ui::view::col(celestina_ui::Key::named("none"))
                    })
                });
                dialog(content, size, theme)
            } else {
                surface.build(&look, &tree, Instant::now(), |cx| App::view(app, cx))
            }
        };
        let start = match *name {
            "pictures" | "both" => Some(crate::gallery::grid_key()),
            "music" => Some(crate::music::area_key()),
            _ => None,
        };
        if let Some(key) = start {
            for size in FIT_SIZES {
                let theme = Theme::dark();
                let mut tree = Tree::new(false, &theme);
                tree.apply(build(&theme, size), Instant::now());
                tree.layout_measured(size, |_, _, _| (7.0, 16.0));
                assert_eq!(starts_at_title(&tree, key, size.0), None, "{name} {size:?}");
            }
        }
        // The file data dialog, four fields tall, is taller than the smallest
        // window and the modal layer does not scroll: its smallest size here
        // is one that holds it at the roomy density and large text.
        let smallest = if *name == "file data" {
            (960.0, 720.0)
        } else {
            min
        };
        let mut faults = check_fit(&build, smallest);
        // A grid with less than one row of pictures ends where they end.
        if matches!(*name, "pictures" | "both") {
            faults.retain(|f| !matches!(f, FitFault::At { fault, .. } if matches!(**fault, FitFault::EmptySide { .. })));
        }
        assert_eq!(faults, vec![], "{name}");
    }
}

#[test]
fn ctrl_f_is_a_window_shortcut_and_a_question_opens_on_its_main_answer() {
    use celestina_app::App;

    let options = app::window_options(None, false);
    let search = celestina_app_pieces::search_shortcut(0);
    assert!(options
        .shortcuts
        .iter()
        .any(|s| s.keysym == search.keysym && s.ctrl && !s.shift && !s.alt));
    let app = Fluorita::new(Vec::new(), None);
    assert_eq!(
        app.modal_focus(),
        Some(crate::edit::tools::Control::SaveBoth.key())
    );
}
