//! The window's layout and navigation, laid out for real with the toolkit's
//! tree and a fixed-width measure, and the handlers that need no window.

use celestina_app::{nav::Section as _, ControlSurface, SurfaceLook, ViewCx};
use celestina_paint::Theme;
use celestina_tokens::generated::control;
use celestina_ui::{UiEvent, View};

use crate::{
    app::Cuprita,
    fake::Mode,
    section::{placeholder_page, Section},
};

/// The window's smallest size, as `main` asks for it.
const MIN_SIZE: (f32, f32) = (560.0, 420.0);

/// The toolkit's side list as this application builds it: its key prefix and
/// its sections, so a test names only the section.
pub(crate) mod nav {
    pub use celestina_app::nav::{mode, plate_width, width, NavMode};
    use celestina_paint::Theme;
    use celestina_ui::{Key, View};

    use crate::section::Section;

    pub(crate) fn root_key() -> Key {
        celestina_app::nav::root_key("cuprita")
    }

    pub(crate) fn item_key(section: Section) -> Key {
        celestina_app::nav::item_key("cuprita", &Section::ALL, section)
    }

    pub(crate) fn view(theme: &Theme, width: f32, current: Section) -> View {
        celestina_app::nav::side_list(theme, "cuprita", &Section::ALL, current, width)
    }
}
use celestina_app::controls::testing::{laid_out, rect_of, texts};
use nav::NavMode;

fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

/// `build` with the context a frame of `size` gives the window.
fn built(size: (f32, f32), build: impl FnOnce(&ViewCx<'_>) -> View) -> View {
    let theme = Theme::dark();
    let probe = celestina_ui::Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &probe, std::time::Instant::now(), build)
}

fn window(app: &Cuprita, width: f32) -> View {
    let page = placeholder_page(app.section(), &Theme::dark());
    built((width, 640.0), |cx| app.frame(page, None, cx))
}

#[test]
fn nav_lists_the_six_sections_in_order() {
    assert_eq!(
        Section::ALL,
        [
            Section::Network,
            Section::Bluetooth,
            Section::Audio,
            Section::Appearance,
            Section::Material,
            Section::Boot
        ]
    );
    let list = nav::view(&Theme::dark(), 880.0, Section::Network);
    let titles = texts_of(&list);
    let wanted: Vec<String> = Section::ALL
        .iter()
        .map(|section| section.title().to_owned())
        .collect();
    assert_eq!(titles, wanted);
}

#[test]
fn a_click_on_a_nav_item_selects_its_section() {
    let mut app = Cuprita::new();
    assert_eq!(app.section(), Section::Network);
    let changed = app.handle(UiEvent::Click(nav::item_key(Section::Audio)));
    assert!(changed, "a new section asks for a frame");
    assert_eq!(app.section(), Section::Audio);
    // The same item again changes nothing.
    assert!(!app.handle(UiEvent::Click(nav::item_key(Section::Audio))));
    // Enter on the focused item selects it too.
    assert!(app.handle(UiEvent::Activate(nav::item_key(Section::Bluetooth))));
    assert_eq!(app.section(), Section::Bluetooth);
}

#[test]
fn ctrl_1_to_6_select_sections() {
    let mut app = Cuprita::new();
    for (index, section) in Section::ALL.into_iter().enumerate() {
        let id = u16::try_from(index + 1).unwrap_or_default();
        // The id the window option declares for Ctrl+<digit>.
        assert_eq!(Section::from_shortcut(id), Some(section));
        app.shortcut_selects(id);
        assert_eq!(app.section(), section);
    }
    assert_eq!(Section::from_shortcut(0), None);
    assert_eq!(Section::from_shortcut(7), None);
    // Six section keys, then the two context menu keys (R3).
    let table = crate::app::shortcuts();
    assert_eq!(table.len(), 8);
    assert!(table[..6].iter().all(|s| s.ctrl));
}

#[test]
fn width_under_720_shows_the_rail_not_the_list() {
    assert_eq!(nav::mode(719.0), NavMode::Rail);
    assert_eq!(nav::mode(720.0), NavMode::List);
    let app = Cuprita::new();

    let wide = window(&app, 880.0);
    let tree = laid_out(wide.clone(), (880.0, 640.0));
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        nav::plate_width(&Theme::dark(), NavMode::List)
    );
    assert!(texts_of(&wide).contains(&Section::Audio.title().to_owned()));

    let narrow = window(&app, 622.0);
    let tree = laid_out(narrow.clone(), (622.0, 640.0));
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        nav::plate_width(&Theme::dark(), NavMode::Rail)
    );
    // The rail draws icons only: no title is in its view.
    assert!(texts_of(&nav::view(&Theme::dark(), 622.0, Section::Audio)).is_empty());
}

/// A page of `count` equal sections as `cards::page` lays it out in a window
/// of `width`, inside the frame the window gives it.
fn cards_in(width: f32, count: usize) -> celestina_ui::Tree {
    let app = Cuprita::new();
    let view = built((width, 900.0), |cx| {
        let sections = (0..count as u64)
            .map(|index| {
                crate::cards::section(
                    index,
                    "Titulo",
                    vec![celestina_ui::view::col(celestina_ui::Key::indexed(
                        "cuprita-test-row",
                        index,
                    ))
                    .height(40.0)],
                    cx,
                )
            })
            .collect();
        app.frame(crate::cards::page(sections, cx), None, cx)
    });
    laid_out(view, (width, 900.0))
}

#[test]
fn page_starts_at_the_title_line() {
    for width in [880.0, 1400.0, 2560.0] {
        let tree = cards_in(width, 3);
        let column = rect_of(&tree, celestina_ui::Key::indexed("cuprita-cards-column", 0));
        assert_eq!(
            column.x,
            celestina_app::page::content_start(&Theme::dark(), width),
            "{width}"
        );
    }
}

#[test]
fn cards_take_as_many_columns_as_fit() {
    let theme = Theme::dark();
    let one = cards_in(1000.0, 4);
    assert!(one
        .node_by_key(celestina_ui::Key::indexed("cuprita-cards-column", 1))
        .is_none());
    let content = crate::cards::content_width(&theme, 1000.0);
    let column = rect_of(&one, celestina_ui::Key::indexed("cuprita-cards-column", 0));
    assert_eq!(column.w, content);

    let many = cards_in(2560.0, 4);
    let content = crate::cards::content_width(&theme, 2560.0);
    let width = celestina_app::page::column_width(content, 4);
    let mut previous: Option<celestina_wayland::Rect> = None;
    for index in 0..4 {
        let column = rect_of(
            &many,
            celestina_ui::Key::indexed("cuprita-cards-column", index),
        );
        assert!((column.w - width).abs() <= 1.0, "{} {width}", column.w);
        if let Some(left) = previous {
            let gap = column.x - (left.x + left.w);
            assert!((gap - control::CONTENT_COLUMN_GAP).abs() <= 1.0, "{gap}");
        }
        previous = Some(column);
    }
}

#[test]
fn the_top_bar_shows_the_sections_title() {
    let mut app = Cuprita::new();
    for section in Section::ALL {
        app.select(section);
        let view = window(&app, 880.0);
        let bar = view.children.first();
        let bar_texts = bar.map(texts_of).unwrap_or_default();
        assert!(
            bar_texts.contains(&section.title().to_owned()),
            "{}: {bar_texts:?}",
            section.title()
        );
        // The section's page carries its title too, as its marker.
        let page = laid_out(view, (880.0, 640.0));
        assert!(page.node_by_key(Section::marker_key(section)).is_some());
    }
}

#[test]
fn fake_mode_is_chosen_by_the_environment_variable() {
    use std::ffi::OsString;
    assert_eq!(Mode::from_value(None), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("1"))), Mode::Fake);
    assert_eq!(Mode::from_value(Some(OsString::from("0"))), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from(""))), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("yes"))), Mode::Real);
}

#[test]
fn the_app_id_is_the_one_the_desktop_entry_matches() {
    let entry = include_str!("../org.celestina.Cuprita.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(crate::activation::NAME.0));
    assert!(entry.contains(&format!("Icon={}\n", crate::activation::NAME.0)));
}

#[test]
fn a_worker_s_result_is_posted_wrapped() {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let handle = celestina_app::worker::run_worker(
        "cuprita-worker",
        || 20 + 22,
        |value: i32| value * 2,
        move |message| {
            let _ = tx.send(message);
        },
    );
    assert!(handle.is_ok());
    assert_eq!(rx.recv_timeout(std::time::Duration::from_secs(5)), Ok(84));
}

#[test]
fn the_arguments_are_read_and_a_bad_one_is_refused() {
    use celestina_app::args::CommonArgs as Args;
    use std::ffi::OsString;
    let words = |list: &[&str]| {
        list.iter()
            .map(OsString::from)
            .collect::<Vec<_>>()
            .into_iter()
    };
    let ok = Args::take(&mut words(&[
        "--exit-after",
        "6",
        "--metrics",
        "--log-sections",
    ]));
    assert_eq!(
        ok.map(|a| (a.exit_after, a.metrics, a.log_sections)),
        Ok((Some(std::time::Duration::from_secs(6)), true, true))
    );
    assert!(Args::take(&mut words(&["--exit-after"])).is_err());
    assert!(Args::take(&mut words(&["--exit-after", "x"])).is_err());
    assert!(Args::take(&mut words(&["--nope"])).is_err());
}

#[test]
fn the_content_area_never_outgrows_the_window() {
    let app = Cuprita::new();
    for width in [560.0, 622.0, 880.0, 1400.0] {
        let tree = laid_out(window(&app, width), (width, 640.0));
        let main = rect_of(&tree, celestina_ui::Key::named("cuprita/content"));
        let list = nav::width(nav::mode(width));
        assert_eq!(main.x, list, "{width}");
        assert_eq!(main.w, width - list, "{width}");
    }
}

#[test]
fn every_icon_control_of_cuprita_has_a_label() {
    // The rail under 720 px: each item is an icon alone and names its section.
    let theme = Theme::dark();
    for section in Section::ALL {
        let rail = nav::view(&theme, 622.0, section);
        let celestina_app::controls::IconLabels {
            labelled: found,
            unlabelled: missing,
        } = celestina_app::controls::icon_labels(&rail);
        assert!(missing.is_empty(), "unlabelled rail items: {missing:?}");
        assert_eq!(found, Section::ALL.len());
        let tree = laid_out(rail, (56.0, 640.0));
        for other in Section::ALL {
            let label = tree.label_of(nav::item_key(other));
            assert_eq!(label.map(|l| l.as_str()), Some(other.title()));
        }
    }
    // The whole window at both widths, and the list with its titles.
    let app = Cuprita::new();
    for width in [622.0, 880.0] {
        let missing = celestina_app::controls::icon_labels(&window(&app, width)).unlabelled;
        assert!(missing.is_empty(), "unlabelled at {width}: {missing:?}");
    }
}

/// The window on `section` with the fake backends' first answers applied.
fn loaded(section: Section) -> Cuprita {
    use std::{sync::mpsc::channel, time::Duration};
    let workers = crate::worker::Workers::new();
    let (posts, inbox) = channel();
    workers.connect_with(move || {
        let posts = posts.clone();
        Box::new(move |message| {
            let _ = posts.send(message);
        })
    });
    let mut app = Cuprita::with_workers(Mode::Fake, workers);
    app.select(section);
    app.on_tick(std::time::Instant::now());
    let mut wait = Duration::from_secs(3);
    while let Ok(message) = inbox.recv_timeout(wait) {
        if let crate::app::Message::Section(msg) = message {
            app.on_section_message(msg);
        }
        wait = Duration::from_millis(300);
    }
    app
}

/// `app`'s window, or its dialog in the modal layer, built for `size`.
fn fit_view(app: &Cuprita, theme: &Theme, size: (f32, f32), modal: bool) -> View {
    use celestina_app::App;
    let seed = celestina_ui::Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    ControlSurface::new().build(&look, &seed, std::time::Instant::now(), |cx| {
        if modal {
            let content = app.modal_view(cx);
            assert!(content.is_some(), "the dialog is not open");
            let content = content
                .unwrap_or_else(|| celestina_ui::view::col(celestina_ui::Key::named("no-dialog")));
            celestina_app::controls::testing::fit::dialog(content, size, theme)
        } else {
            app.view(cx)
        }
    })
}

#[test]
fn every_page_fits() {
    use celestina_app::controls::testing::fit::{check_fit, starts_at_title, FIT_SIZES};
    let mut windows: Vec<(String, Cuprita, bool)> = Section::ALL
        .into_iter()
        .map(|section| (section.slug().to_owned(), loaded(section), false))
        .collect();

    // The password dialog of a secured network.
    let mut join = loaded(Section::Network);
    join.on_event(UiEvent::Click(crate::network::join_key("guest-wifi")));
    windows.push(("network-password".to_owned(), join, true));

    let mut forget = loaded(Section::Network);
    forget.on_event(UiEvent::Click(crate::network::forget_key("home-wifi")));
    windows.push(("network-forget".to_owned(), forget, true));

    for (name, key) in [
        (
            "boot-delete",
            crate::boot::delete_key("niri.pre-u12-20261220"),
        ),
        (
            "boot-use",
            crate::boot::use_key("niri.pre-popup-glass-20261227"),
        ),
        ("boot-save", crate::boot::save_key()),
    ] {
        let mut boot = loaded(Section::Boot);
        boot.on_event(UiEvent::Click(key));
        windows.push((name.to_owned(), boot, true));
    }

    for (name, app, modal) in &windows {
        let build = |theme: &Theme, size| fit_view(app, theme, size, *modal);
        let faults = check_fit(&build, MIN_SIZE);
        assert_eq!(faults, vec![], "{name}");
        if !modal {
            for size in FIT_SIZES {
                let tree = laid_out(fit_view(app, &Theme::dark(), size, false), size);
                let column = celestina_ui::Key::indexed("cuprita-cards-column", 0);
                assert_eq!(
                    starts_at_title(&tree, column, size.0),
                    None,
                    "{name} at {size:?}"
                );
            }
        }
    }
}
