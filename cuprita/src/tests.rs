//! The window's layout and navigation, laid out for real with the toolkit's
//! tree and a fixed-width measure, and the handlers that need no window.

use celestina_app::nav::Section as _;
use celestina_paint::Theme;
use celestina_tokens::generated::control;
use celestina_ui::{UiEvent, View};

use crate::{
    app::Cuprita,
    fake::Mode,
    section::{placeholder_page, Section},
};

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

fn window(app: &Cuprita, width: f32) -> View {
    let theme = Theme::dark();
    let page = placeholder_page(app.section(), &theme);
    app.frame(&theme, (width, 640.0), page, None)
}

#[test]
fn nav_lists_the_five_sections_in_order() {
    assert_eq!(
        Section::ALL,
        [
            Section::Network,
            Section::Bluetooth,
            Section::Audio,
            Section::Appearance,
            Section::Material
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
fn ctrl_1_to_5_select_sections() {
    let mut app = Cuprita::new();
    for (index, section) in Section::ALL.into_iter().enumerate() {
        let id = u16::try_from(index + 1).unwrap_or_default();
        // The id the window option declares for Ctrl+<digit>.
        assert_eq!(Section::from_shortcut(id), Some(section));
        app.shortcut_selects(id);
        assert_eq!(app.section(), section);
    }
    assert_eq!(Section::from_shortcut(0), None);
    assert_eq!(Section::from_shortcut(6), None);
    // Five section keys, then the two context menu keys (R3).
    let table = crate::app::shortcuts();
    assert_eq!(table.len(), 7);
    assert!(table[..5].iter().all(|s| s.ctrl));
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
        nav::plate_width(NavMode::List)
    );
    assert!(texts_of(&wide).contains(&Section::Audio.title().to_owned()));

    let narrow = window(&app, 622.0);
    let tree = laid_out(narrow.clone(), (622.0, 640.0));
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        nav::plate_width(NavMode::Rail)
    );
    // The rail draws icons only: no title is in its view.
    assert!(texts_of(&nav::view(&Theme::dark(), 622.0, Section::Audio)).is_empty());
}

/// A page of `count` equal sections as `cards::page` lays it out in a window
/// of `width`, inside the frame the window gives it.
fn cards_in(width: f32, count: usize) -> celestina_ui::Tree {
    use celestina_app::{ControlSurface, SurfaceLook};
    let theme = Theme::dark();
    let surface = ControlSurface::new();
    let probe = celestina_ui::Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size: (width, 900.0),
        text_scale: 1.0,
        reduced_motion: true,
    };
    let app = Cuprita::new();
    let view = surface.build(&look, &probe, std::time::Instant::now(), |cx| {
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
        app.frame(
            &theme,
            (width, 900.0),
            crate::cards::page(sections, cx),
            None,
        )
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
            celestina_app::page::content_start(width),
            "{width}"
        );
    }
}

#[test]
fn cards_are_one_column_below_the_split_and_two_above() {
    let one = cards_in(1000.0, 4);
    assert!(one
        .node_by_key(celestina_ui::Key::indexed("cuprita-cards-column", 1))
        .is_none());
    let column = rect_of(&one, celestina_ui::Key::indexed("cuprita-cards-column", 0));
    assert!(column.w <= control::CONTENT_COLUMN_MAX);

    let two = cards_in(2560.0, 4);
    let left = rect_of(&two, celestina_ui::Key::indexed("cuprita-cards-column", 0));
    let right = rect_of(&two, celestina_ui::Key::indexed("cuprita-cards-column", 1));
    assert_eq!(left.w, control::CONTENT_COLUMN_MAX);
    assert_eq!(right.w, control::CONTENT_COLUMN_MAX);
    assert_eq!(right.x - (left.x + left.w), control::CONTENT_COLUMN_GAP);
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
        let main = rect_of(&tree, celestina_ui::Key::named("cuprita-main"));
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
    use celestina_app::{App, ControlSurface, SurfaceLook};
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
    use celestina_app::controls::testing::fit::{check_fit, starts_at_title, FIT_RADII, FIT_SIZES};
    let mut windows: Vec<(String, Cuprita, bool)> = Section::ALL
        .into_iter()
        .map(|section| (section.slug().to_owned(), loaded(section), false))
        .collect();

    // The password dialog of a secured network.
    let mut join = loaded(Section::Network);
    join.on_event(UiEvent::Click(crate::network::join_key("guest-wifi")));
    windows.push(("network-password".to_owned(), join, true));

    // The pairing dialogs of Bluetooth.
    for (name, request) in [
        (
            "bluetooth-confirm",
            cuprita_core::agent::AgentRequest::Confirm {
                device: "Pixel 8".to_owned(),
                passkey: 482_913,
            },
        ),
        (
            "bluetooth-pin",
            cuprita_core::agent::AgentRequest::Pin {
                device: "K380".to_owned(),
            },
        ),
    ] {
        let mut app = loaded(Section::Bluetooth);
        app.on_section_message(crate::section::SectionMessage::Bluetooth(
            crate::bluetooth::Msg::Agent {
                epoch: 1,
                request: crate::bluetooth::worker::Request(request),
            },
        ));
        windows.push((name.to_owned(), app, true));
    }

    for (name, app, modal) in &windows {
        for size in FIT_SIZES {
            for radius in FIT_RADII {
                let build = |theme: &Theme, size| fit_view(app, theme, size, *modal);
                let faults = check_fit(&build, size, radius);
                assert_eq!(faults, vec![], "{name} at {size:?} r{radius}");
            }
            if !modal {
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
