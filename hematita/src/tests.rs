//! The window's layout and navigation, laid out for real with the toolkit's
//! tree and a fixed-width measure; the snapshot rule, the scripted machine
//! and the fake actions, with no window.

use std::{sync::Arc, time::Instant};

use celestina_app::{controls::icon_labels, App, ControlSurface, SurfaceLook};
use celestina_paint::Theme;
use celestina_ui::{Tree, UiEvent, View};
use hematita_engine::{
    sampler::{Section as Reading, Snapshot, PROCESS_TICKS, SERVICE_TICKS},
    scan::AnalysisEvent,
    signal::{Refusal, Signal, SignalOutcome},
    units::{Action, Outcome, Scope},
};

use crate::{
    actions::{Actions, Request, Target},
    app::{self, Hematita},
    fake::{self, Mode, Script},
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
        celestina_app::nav::root_key("hematita")
    }

    pub(crate) fn item_key(section: Section) -> Key {
        celestina_app::nav::item_key("hematita", &Section::ALL, section)
    }

    pub(crate) fn view(theme: &Theme, width: f32, current: Section) -> View {
        celestina_app::nav::side_list(theme, "hematita", &Section::ALL, current, width)
    }
}
pub(crate) use celestina_app::controls::testing::{label_in, laid_out, measure, rect_of, texts};
use celestina_app::nav::Section as NavSection;
use nav::NavMode;

/// `build`'s view of a window `size` wide, through the real control surface.
pub(crate) fn surface_view(
    size: (f32, f32),
    build: impl FnOnce(&celestina_app::ViewCx<'_>) -> View,
) -> View {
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

fn texts_of(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    texts(view, &mut out);
    out
}

fn window(app: &Hematita, width: f32) -> View {
    let page = placeholder_page(app.section(), &Theme::dark());
    surface_view((width, 680.0), |cx| app.frame(page, None, None, cx))
}

/// The script's snapshot with the generation `generation`.
fn scripted(generation: u64) -> Snapshot {
    let mut script = Script::new();
    let mut snapshot = script.next_snapshot();
    while snapshot.generation < generation {
        snapshot = script.next_snapshot();
    }
    snapshot
}

#[test]
fn nav_lists_the_six_sections_in_order() {
    assert_eq!(
        Section::ALL,
        [
            Section::Performance,
            Section::Processes,
            Section::Applications,
            Section::Sensors,
            Section::Services,
            Section::Storage,
        ]
    );
    let titles = texts_of(&nav::view(&Theme::dark(), 1000.0, Section::Performance));
    assert_eq!(
        titles,
        [
            "Rendimiento",
            "Procesos",
            "Aplicaciones",
            "Sensores",
            "Servicios",
            "Almacenamiento"
        ]
    );
    let glyphs: Vec<&str> = Section::ALL
        .iter()
        .map(|section| NavSection::icon(*section))
        .collect();
    assert_eq!(
        glyphs,
        [
            "gauge",
            "view-list",
            "app-window",
            "zap",
            "toolbox",
            "hard-drive"
        ]
    );
}

#[test]
fn a_click_on_a_nav_item_selects_its_section() {
    let mut app = Hematita::new(Mode::Fake);
    assert_eq!(app.section(), Section::Performance);
    let changed = app.handle(&UiEvent::Click(nav::item_key(Section::Sensors)));
    assert!(changed, "a new section asks for a frame");
    assert_eq!(app.section(), Section::Sensors);
    // The same item again changes nothing.
    assert!(!app.handle(&UiEvent::Click(nav::item_key(Section::Sensors))));
    // Enter on the focused item selects it too.
    assert!(app.handle(&UiEvent::Activate(nav::item_key(Section::Storage))));
    assert_eq!(app.section(), Section::Storage);
}

#[test]
fn ctrl_1_to_6_select_sections() {
    let mut app = Hematita::new(Mode::Fake);
    for (index, section) in Section::ALL.into_iter().enumerate() {
        let id = u16::try_from(index + 1).unwrap_or_default();
        assert_eq!(Section::from_shortcut(id), Some(section));
        app.shortcut_selects(id);
        assert_eq!(app.section(), section);
    }
    assert_eq!(Section::from_shortcut(0), None);
    assert_eq!(Section::from_shortcut(7), None);
    let shortcuts = app::shortcuts();
    assert_eq!(shortcuts.len(), 7);
    assert_eq!(shortcuts[6], celestina_app_pieces::search_shortcut(7));
    // Ctrl alone, on the digits 1 to 6.
    for (index, shortcut) in shortcuts.iter().take(6).enumerate() {
        assert!(shortcut.ctrl && !shortcut.alt && !shortcut.shift);
        assert_eq!(shortcut.keysym, 0x31 + u32::try_from(index).unwrap_or(0));
    }
}

#[test]
fn width_under_720_shows_the_rail() {
    assert_eq!(nav::mode(719.0), NavMode::Rail);
    assert_eq!(nav::mode(720.0), NavMode::List);
    let app = Hematita::new(Mode::Fake);

    let wide = window(&app, 1000.0);
    let tree = laid_out(wide.clone(), (1000.0, 680.0));
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        nav::plate_width(&Theme::dark(), NavMode::List)
    );
    assert!(texts_of(&wide).contains(&"Almacenamiento".to_owned()));

    let narrow = window(&app, 700.0);
    let tree = laid_out(narrow, (700.0, 680.0));
    assert_eq!(
        rect_of(&tree, nav::root_key()).w,
        nav::plate_width(&Theme::dark(), NavMode::Rail)
    );
    // The rail draws icons only: no title is in its view.
    assert!(texts_of(&nav::view(&Theme::dark(), 700.0, Section::Storage)).is_empty());
}

#[test]
fn the_page_fills_the_room_beside_the_list() {
    let app = Hematita::new(Mode::Fake);
    for width in [640.0, 700.0, 1000.0, 2560.0] {
        let tree = laid_out(window(&app, width), (width, 680.0));
        let main = rect_of(&tree, app::main_key());
        let list = nav::width(nav::mode(width));
        assert_eq!(main.x, list, "{width}");
        assert_eq!(main.w, width - list, "{width}");
    }
}

#[test]
fn the_top_bar_shows_the_sections_title() {
    let mut app = Hematita::new(Mode::Fake);
    for section in Section::ALL {
        app.select(section);
        let view = window(&app, 1000.0);
        let bar_texts = view.children.first().map(texts_of).unwrap_or_default();
        assert!(
            bar_texts.contains(&section.title().to_owned()),
            "{}: {bar_texts:?}",
            section.title()
        );
        // The section's page carries its title too, as its marker.
        let page = laid_out(view, (1000.0, 680.0));
        assert!(page.node_by_key(Section::marker_key(section)).is_some());
    }
    // The application's name is over the list, not over the rail.
    let wide = window(&app, 1000.0);
    assert!(wide
        .children
        .first()
        .map(texts_of)
        .unwrap_or_default()
        .contains(&"Hematita".to_owned()));
    let narrow = window(&app, 700.0);
    assert!(!narrow
        .children
        .first()
        .map(texts_of)
        .unwrap_or_default()
        .contains(&"Hematita".to_owned()));
}

#[test]
fn fake_mode_is_chosen_by_the_environment_variable() {
    use std::ffi::OsString;
    assert_eq!(fake::VARIABLE, "HEMATITA_FAKE");
    assert_eq!(Mode::from_value(None), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("1"))), Mode::Fake);
    assert_eq!(Mode::from_value(Some(OsString::from("0"))), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from(""))), Mode::Real);
    assert_eq!(Mode::from_value(Some(OsString::from("yes"))), Mode::Real);
    assert!(matches!(Actions::of(Mode::Fake), Actions::Fake(_)));
    assert!(matches!(Actions::of(Mode::Real), Actions::Real));
}

#[test]
fn a_stale_snapshot_is_dropped() {
    let mut app = Hematita::new(Mode::Fake);
    assert!(app.snapshot().is_none());
    app.apply(Arc::new(scripted(3)));
    assert_eq!(app.snapshot().map(|held| held.generation), Some(3));
    // An older one that the queue delivered late is not applied.
    app.apply(Arc::new(scripted(2)));
    assert_eq!(app.snapshot().map(|held| held.generation), Some(3));
    // Nor is the same one twice.
    app.apply(Arc::new(scripted(3)));
    assert_eq!(app.snapshot().map(|held| held.generation), Some(3));
    app.apply(Arc::new(scripted(4)));
    assert_eq!(app.snapshot().map(|held| held.generation), Some(4));
}

#[test]
fn the_script_follows_the_samplers_cadence_and_loops() {
    let mut script = Script::new();
    let snapshots: Vec<Snapshot> = (0..fake::STEPS * 2)
        .map(|_| script.next_snapshot())
        .collect();
    for (index, snapshot) in snapshots.iter().enumerate() {
        let generation = snapshot.generation;
        assert_eq!(generation, index as u64 + 1, "generations keep growing");
        assert_eq!(
            snapshot.processes.is_some(),
            generation.is_multiple_of(PROCESS_TICKS)
        );
        assert_eq!(
            snapshot.services.is_some(),
            generation == 1 || generation.is_multiple_of(SERVICE_TICKS)
        );
        assert_eq!(snapshot.identity.is_some(), generation == 1);
    }
    let first = &snapshots[0];
    let cores = first
        .identity
        .as_ref()
        .map_or(0, |identity| identity.cpu_cores);
    assert!(cores > 0, "the fixture's cores");
    assert!(!first.disks.is_empty() && !first.interfaces.is_empty());
    assert!(first.interfaces.iter().all(|net| net.info.name != "lo"));
    let chips = match &first.sensors {
        Reading::Available(sensors) => sensors.chips.len(),
        Reading::Unavailable(_) => 0,
    };
    assert_eq!(chips, 3, "the fixture's three chips");
    // The loop: step 61 reads as step 1 (bar the counters' first reading).
    let cpu = |snapshot: &Snapshot| match &snapshot.cpu {
        Reading::Available(Some(cpu)) => cpu.core_percents.clone(),
        _ => Vec::new(),
    };
    assert_eq!(cpu(&snapshots[1]), cpu(&snapshots[fake::STEPS + 1]));
    assert_eq!(cpu(&snapshots[1]).len(), cores);
    // Every wave divides the loop: the last step leads into the first as any
    // step leads into the next, and only the very first snapshot lacks rates.
    assert!(fake::PERIODS
        .iter()
        .all(|period| fake::STEPS.is_multiple_of(*period)));
    let has_rate = |snapshot: &Snapshot| {
        snapshot
            .disks
            .iter()
            .all(|disk| matches!(disk.rate, Reading::Available(Some(_))))
    };
    assert!(!has_rate(&snapshots[0]));
    assert!(
        snapshots[1..].iter().all(has_rate),
        "no gap when the script loops"
    );
}

#[test]
fn fake_actions_never_reach_the_engine() {
    let actions = Actions::of(Mode::Fake);
    let recorder = match &actions {
        Actions::Fake(recorder) => recorder.clone(),
        Actions::Real => crate::actions::Recorder::default(),
    };
    let snapshot = scripted(PROCESS_TICKS);
    let processes = match &snapshot.processes {
        Some(Reading::Available(processes)) => processes.clone(),
        _ => hematita_engine::sampler::ProcessSnapshot {
            own_uid: 0,
            readings: Vec::new(),
            users: Arc::default(),
            applications: Arc::default(),
        },
    };
    assert!(
        !processes.readings.is_empty(),
        "the script lists processes on a process tick"
    );
    let processes = &processes;

    // Signals: the listing rule holds, and a listed process is only recorded.
    assert_eq!(actions.gate(processes, 1), Err(Refusal::NotAllowed));
    assert_eq!(actions.gate(processes, 999_999), Err(Refusal::NotAllowed));
    let own = processes
        .readings
        .iter()
        .find(|reading| reading.uid == processes.own_uid && reading.pid > 1)
        .map_or(0, |reading| reading.pid);
    let target = actions.gate(processes, i32::try_from(own).unwrap_or(0));
    assert_eq!(
        target,
        Ok(Target::Fake {
            pid: own,
            foreign: false
        })
    );
    let foreign = processes
        .readings
        .iter()
        .find(|reading| reading.uid != processes.own_uid && reading.pid > 1)
        .map_or(0, |reading| reading.pid);
    assert!(actions
        .gate(processes, i32::try_from(foreign).unwrap_or(0))
        .is_ok_and(Target::is_foreign));
    if let Ok(target) = target {
        assert_eq!(actions.send(target, Signal::Kill), SignalOutcome::Done);
    }

    // Units: a listed one is recorded, an unlisted one refused.
    let listing = fake::listing();
    assert_eq!(
        actions.unit(&listing, "bluetooth.service", Scope::System, Action::Stop),
        Outcome::Done
    );
    assert_eq!(
        actions.unit(&listing, "nothing.service", Scope::System, Action::Stop),
        Outcome::Refused
    );

    // Storage: the file is still there after the trash and the deletion.
    let folder = std::env::temp_dir().join(format!("hematita-rust-fake-{}", std::process::id()));
    let file = folder.join("kept.txt");
    assert!(std::fs::create_dir_all(&folder).is_ok());
    assert!(std::fs::write(&file, b"kept").is_ok());
    let item = hematita_engine::storage_actions::Item {
        id: hematita_core::usage::tree::NodeId(1),
        path: file.clone(),
        allocated: 4096,
        dev: 0,
        ino: 0,
        kind: hematita_core::usage::tree::Kind::File,
    };
    let (sink, events) = std::sync::mpsc::channel();
    let trash_sink = sink.clone();
    assert!(actions
        .trash(vec![item.clone()], 1, 1, move |event| {
            let _ = trash_sink.send(event);
        })
        .is_ok());
    assert!(actions
        .delete(vec![item], folder.clone(), 1, 2, move |event| {
            let _ = sink.send(event);
        })
        .is_ok());
    assert!(file.is_file(), "a fake action touches nothing");
    let reports: Vec<AnalysisEvent> = events.try_iter().collect();
    assert_eq!(reports.len(), 2);
    assert!(reports.iter().all(|event| matches!(
        event,
        AnalysisEvent::Action { report, .. } if report.outcome == "done"
    )));
    let _ = std::fs::remove_dir_all(&folder);

    let requests = recorder.requests();
    assert_eq!(
        requests,
        vec![
            Request::Signal {
                pid: own,
                signal: Signal::Kill
            },
            Request::Unit {
                name: "bluetooth.service".to_owned(),
                scope: Scope::System,
                action: Action::Stop
            },
            Request::Trash {
                paths: vec![file.clone()]
            },
            Request::Delete {
                paths: vec![file],
                within: folder
            },
        ]
    );
    // A fake target given to the real door is refused, never sent.
    assert_eq!(
        Actions::Real.send(
            Target::Fake {
                pid: own,
                foreign: false
            },
            Signal::Kill
        ),
        SignalOutcome::Refused
    );
}

#[test]
fn the_app_id_is_the_one_the_desktop_entry_matches() {
    let entry = include_str!("../org.celestina.Hematita.desktop");
    let class = entry
        .lines()
        .find_map(|line| line.strip_prefix("StartupWMClass="));
    assert_eq!(class, Some(crate::activation::NAME.0));
    assert!(entry.contains(&format!("Icon={}\n", crate::activation::NAME.0)));
    assert!(entry.contains("\nExec=hematita %f\n"));
}

#[test]
fn the_window_looks_application_icons_up_in_the_user_s_theme() {
    // Aplicaciones names each application's icon from its desktop entry
    // (`IconKey::Theme`); a window that looks at the suite's icons alone
    // draws an empty tile for every one of them.
    let options = crate::app::window_options(None, false);
    assert_eq!(options.icon_themes, celestina_paint::IconThemes::System);
    assert_eq!(options.app_id, crate::activation::NAME.0);
}

#[test]
fn a_worker_s_result_is_posted_wrapped() {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let handle = celestina_app::worker::run_worker(
        "hematita-worker",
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
fn the_fake_source_posts_growing_generations() {
    use std::sync::mpsc;
    let (tx, rx) = mpsc::channel();
    let started = crate::worker::subscribe(Mode::Fake, move |snapshot| {
        tx.send(snapshot.generation).is_ok()
    });
    assert!(started.is_ok());
    let wait = std::time::Duration::from_secs(5);
    assert_eq!(rx.recv_timeout(wait), Ok(1));
    assert_eq!(rx.recv_timeout(wait), Ok(2));
}

#[test]
fn the_arguments_are_read_and_a_bad_one_is_refused() {
    use crate::args::Args;
    let ok = Args::parse(["--exit-after", "6", "--metrics", "--log-sections"].map(String::from));
    assert_eq!(
        ok.map(|a| (a.common.exit_after, a.common.metrics, a.common.log_sections)),
        Ok((Some(std::time::Duration::from_secs(6)), true, true))
    );
    assert!(Args::parse(["--exit-after".to_owned()]).is_err());
    assert!(Args::parse(["--exit-after".to_owned(), "x".to_owned()]).is_err());
    assert!(Args::parse(["--nope".to_owned()]).is_err());
}

#[test]
fn every_icon_control_of_hematita_has_a_label() {
    let mut app = Hematita::new(Mode::Fake);
    assert!(app.apply(Arc::new(scripted(1))));
    let mut labelled = 0;
    for width in [1000.0, 700.0] {
        for section in Section::ALL {
            app.select(section);
            let view = surface_view((width, 680.0), |cx| app.view(cx));
            let found = icon_labels(&view);
            assert!(
                found.unlabelled.is_empty(),
                "{section:?} at {width} px has icon controls with no label: {:?}",
                found.unlabelled
            );
            labelled += found.labelled;
        }
    }
    assert!(labelled > 0, "the walk saw no label at all");
}

#[test]
fn the_rail_labels_each_item_with_its_section_title() {
    let theme = Theme::dark();
    for section in Section::ALL {
        let rail = nav::view(&theme, 700.0, Section::Storage);
        assert_eq!(
            label_in(&rail, nav::item_key(section)).as_deref(),
            Some(section.title()),
            "{section:?}"
        );
        // The list shows the title as text and needs no label.
        let list = nav::view(&theme, 1000.0, Section::Storage);
        assert_eq!(label_in(&list, nav::item_key(section)), None);
    }
}

/// The window `page` on `section` of `app`, or its dialog in the modal layer,
/// built for `size`.
fn fit_view(
    section: Section,
    page: &dyn crate::section::SectionView,
    theme: &Theme,
    size: (f32, f32),
    modal: bool,
) -> View {
    let seed = Tree::new(true, theme);
    let look = SurfaceLook {
        theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let mut app = Hematita::new(Mode::Fake);
    app.select(section);
    ControlSurface::new().build(&look, &seed, Instant::now(), |cx| {
        if modal {
            let content = page.modal(cx);
            assert!(content.is_some(), "the dialog is not open");
            let content = content
                .unwrap_or_else(|| celestina_ui::view::col(celestina_ui::Key::named("no-dialog")));
            celestina_app::controls::testing::fit::dialog(content, size, theme)
        } else {
            app.frame(page.view(cx), page.search(cx), page.status().as_deref(), cx)
        }
    })
}

#[test]
fn every_page_fits() {
    use crate::{
        performance::Performance, processes::tests as processes, section::SectionView,
        sensors::Sensors, services::tests as services,
    };
    use celestina_app_kit::fit::check_fit;

    let (storage, _guard) = crate::storage::tests::fit_pages();
    type Fit = (String, Section, Box<dyn SectionView>, bool);
    let mut pages: Vec<Fit> = vec![
        (
            "performance".into(),
            Section::Performance,
            Box::new(Performance::new()),
            false,
        ),
        (
            "sensors".into(),
            Section::Sensors,
            Box::new(Sensors::new()),
            false,
        ),
        (
            "processes".into(),
            Section::Processes,
            Box::new(processes::table_loaded()),
            false,
        ),
        (
            "processes-terminate".into(),
            Section::Processes,
            Box::new(processes::table_asking()),
            true,
        ),
        (
            "applications".into(),
            Section::Applications,
            Box::new(crate::applications::page(
                Actions::of(Mode::Fake),
                crate::worker::Workers::new(),
            )),
            false,
        ),
        (
            "services".into(),
            Section::Services,
            Box::new(services::page_loaded()),
            false,
        ),
        (
            "services-confirm".into(),
            Section::Services,
            Box::new(services::page_asking()),
            true,
        ),
    ];
    for (name, page) in storage {
        let modal = name == "storage-delete";
        pages.push((name.to_owned(), Section::Storage, Box::new(page), modal));
    }
    for (_, _, page, _) in &mut pages {
        for generation in 1..=4 {
            page.snapshot(&Arc::new(scripted(generation)));
        }
    }

    let min = crate::app::window_options(None, false).min_size;
    let min = min.map_or((0.0, 0.0), |(w, h)| (w as f32, h as f32));
    for (name, section, page, modal) in &pages {
        let build = |theme: &Theme, size| fit_view(*section, &**page, theme, size, *modal);
        assert_eq!(check_fit(&build, min), vec![], "{name}");
    }
}

/// The open dialog of `page`, its title among its texts.
pub(crate) fn title_of(page: &dyn crate::section::SectionView) -> String {
    let mut shown = Vec::new();
    let view = surface_view((1000.0, 680.0), |cx| {
        page.modal(cx)
            .unwrap_or_else(|| celestina_ui::view::col(celestina_ui::Key::named("no-dialog")))
    });
    texts(&view, &mut shown);
    shown.first().cloned().unwrap_or_default()
}

/// Storage's two dialogs are checked beside its own tests.
#[test]
fn every_dialog_has_a_title() {
    use crate::{processes::tests as processes, services::tests as services};

    let signal = processes::table_asking();
    let title = title_of(&signal);
    assert!(
        title.starts_with('\u{bf}') && title.ends_with('?'),
        "{title:?}"
    );
    let unit = services::page_asking();
    let title = title_of(&unit);
    assert!(
        title.starts_with('\u{bf}') && title.ends_with('?'),
        "{title:?}"
    );
}

#[test]
fn the_searching_sections_put_their_field_in_the_title_band() {
    let mut app = Hematita::new(Mode::Fake);
    for section in Section::ALL {
        app.select(section);
        let view = surface_view((1000.0, 680.0), |cx| app.view(cx));
        let fields = [
            "hematita-processes-search",
            "hematita-applications-search",
            "hematita-services-search",
        ];
        let tree = laid_out(view, (1000.0, 680.0));
        let found = fields
            .iter()
            .filter(|name| tree.node_by_key(celestina_ui::Key::named(name)).is_some())
            .count();
        let searches = matches!(
            section,
            Section::Processes | Section::Applications | Section::Services
        );
        assert_eq!(found, usize::from(searches), "{section:?}");
    }
}
