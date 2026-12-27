//! The window and its read-only pages, laid out through the toolkit's real control surface over the
//! preview's data, and the link and area states that stand in for a page.

use std::{sync::Arc, time::Instant};

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaState, AreaView, CallError, FakeSource, Link,
    SensorKind, Source,
};
use celestina_app::{
    controls::testing::{laid_out, rect_of, texts},
    nav::{self, NavMode, Section as NavSection},
    App, ControlSurface, SurfaceLook,
};
use celestina_paint::Theme;
use celestina_tokens::generated::{size, spacing};
use celestina_ui::{Tree, UiEvent, View};

use crate::{
    app::{shortcuts, window_options, Barita, Section},
    args::{Args, ArgsError, Open, MAX_KEY},
    clock::Zone,
    copy, copy_profiles,
    drift::{Call, Drift, Feedback},
    listeners::groups,
    services::Services,
    source::{self, Env, Workers},
    vulnerabilities::Vulnerabilities,
};

const WIDE: (f32, f32) = (960.0, 640.0);
const MINIMUM: (f32, f32) = (640.0, 420.0);

fn env_of(source: impl Source + 'static) -> Env {
    Env {
        source: Arc::new(source),
        workers: Workers::new(),
        zone: Zone::utc(),
    }
}

fn preview() -> Env {
    env_of(FakeSource::preview())
}

fn surface_view(size: (f32, f32), build: impl FnOnce(&celestina_app::ViewCx<'_>) -> View) -> View {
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

/// Every text of the window `app` draws at `size`, laid out too, so a layout that cannot be solved
/// fails here.
fn window_texts(app: &Barita, size: (f32, f32)) -> Vec<String> {
    let view = surface_view(size, |cx| app.view(cx));
    let mut out = Vec::new();
    texts(&view, &mut out);
    let _ = laid_out(view, size);
    out
}

fn on(section: Section, env: Env) -> Barita {
    let mut app = Barita::new(env);
    app.select(section);
    app
}

fn has(found: &[String], text: &str) -> bool {
    found.iter().any(|shown| shown == text)
}

#[track_caller]
fn assert_has(found: &[String], text: &str) {
    assert!(has(found, text), "no {text:?} in {found:#?}");
}

#[test]
fn the_side_list_names_the_eleven_sections_in_the_previews_order() {
    let titles: Vec<&str> = Section::ALL.iter().map(|s| NavSection::title(*s)).collect();
    assert_eq!(
        titles,
        [
            copy::section::SUMMARY,
            copy::section::VULNERABILITIES,
            copy::section::SENSORS,
            copy::section::PERMISSIONS,
            copy::section::REVIEWS,
            copy::section::CONNECTIONS,
            copy::section::LISTENERS,
            copy::section::BLOCKS,
            copy::section::ANTIVIRUS,
            copy::section::SERVICES,
            copy::section::DRIFT,
        ]
    );
    let icons: Vec<&str> = Section::ALL.iter().map(|s| NavSection::icon(*s)).collect();
    assert_eq!(
        icons,
        [
            "shield",
            "circle-alert",
            "camera",
            "key",
            "package",
            "wifi",
            "globe",
            "circle-stop",
            "search",
            "power",
            "clock-arrow-up"
        ]
    );
    let found = window_texts(&Barita::new(preview()), WIDE);
    for title in titles {
        assert_has(&found, title);
    }
}

#[test]
fn the_side_list_is_a_rail_under_720_px() {
    assert_eq!(nav::mode(719.0), NavMode::Rail);
    assert_eq!(nav::mode(720.0), NavMode::List);
    let count = |found: &[String], word: &str| found.iter().filter(|t| *t == word).count();
    let wide = window_texts(&Barita::new(preview()), WIDE);
    let rail = window_texts(&Barita::new(preview()), MINIMUM);
    // The list and the bar both say it; the rail leaves the bar.
    assert_eq!(count(&wide, "Resumen"), 2);
    assert_eq!(count(&rail, "Resumen"), 1);
    assert!(
        !has(&rail, "Barita"),
        "the brand goes with the titles: {rail:?}"
    );
}

#[test]
fn the_window_opens_at_1000_by_680_and_never_under_640_by_420() {
    let options = window_options(None, false);
    assert_eq!(options.size, (1000, 680));
    assert_eq!(options.min_size, Some((640, 420)));
    assert_eq!(options.app_id, crate::activation::NAME.0);
    // Ten sections and Ctrl+F.
    assert_eq!(options.shortcuts.len(), 11);
    assert_eq!(shortcuts().len(), 11);
}

#[test]
fn a_click_on_a_nav_item_and_ctrl_n_select_a_section() {
    let mut app = Barita::new(preview());
    let key = nav::item_key("barita", &Section::ALL, Section::Drift);
    assert!(app.handle(&UiEvent::Click(key)));
    assert_eq!(app.section(), Section::Drift);
    assert!(!app.handle(&UiEvent::Click(key)));
    assert!(app.shortcut_selects(3));
    assert_eq!(app.section(), Section::Sensors);
    assert!(app.shortcut_selects(6));
    assert_eq!(app.section(), Section::Connections);
    assert!(app.shortcut_selects(8));
    assert_eq!(app.section(), Section::Blocks);
    assert!(app.shortcut_selects(10));
    assert_eq!(app.section(), Section::Services);
    // Cambios is the eleventh: there is no digit left for it.
    assert_eq!(Section::Drift.shortcut_id(), None);
    assert!(!app.shortcut_selects(11));
}

#[test]
fn the_command_line_takes_the_common_words_only() {
    assert!(Args::parse(["--exit-after", "2", "--metrics"]).is_ok());
    assert!(Args::parse(["somewhere"]).is_err());
}

#[test]
fn the_command_line_takes_one_bounded_app_key() {
    let parsed = Args::parse(["--app", "user:a@b.service", "--metrics"]);
    assert_eq!(
        parsed.map(|args| args.app),
        Ok(Some("user:a@b.service".to_owned()))
    );
    assert_eq!(Args::parse(["--exit-after", "1"]).map(|a| a.app), Ok(None));
    let long = "x".repeat(MAX_KEY + 1);
    for bad in [
        vec!["--app"],
        vec!["--app", ""],
        vec!["--app", "a\nb"],
        vec!["--app", "a\u{7f}"],
        vec!["--app", long.as_str()],
        vec!["--app", "a", "--app", "b"],
    ] {
        assert!(
            matches!(Args::parse(bad.clone()), Err(ArgsError::BadApp(_))),
            "{bad:?}"
        );
    }
    let longest = "y".repeat(MAX_KEY);
    assert!(Args::parse(["--app", longest.as_str()]).is_ok());
}

#[test]
fn the_command_line_opens_an_isolation_profile_on_permisos() {
    for key in ["calisto:mpv", "org.calisto.run.mpv"] {
        for words in [vec!["--app", key], vec!["--page", "permisos", "--app", key]] {
            let parsed = Args::parse(words).ok().and_then(|args| args.target());
            assert_eq!(parsed, Some(Open::Profile("mpv".to_owned())), "{key}");
        }
    }
    assert!(Args::parse(["--page", "connections", "--app", "calisto:mpv"]).is_err());
    let not_a_name = Args::parse(["--app", "calisto:Not A Name"]).ok();
    assert!(matches!(
        not_a_name.and_then(|args| args.target()),
        Some(Open::App(_))
    ));
    let mut app = Barita::new(preview());
    app.open(Open::Profile("zen".to_owned()));
    assert_eq!(app.section(), Section::Permissions);
    assert_has(&window_texts(&app, WIDE), copy_profiles::HAND_EDITED);
}

#[test]
fn every_page_shows_the_panic_strip_while_calisto_says_panic() {
    let source = FakeSource::preview();
    assert!(source.act(&[Action::Panic { on: true }], false).is_ok());
    let env = env_of(source);
    for size in [WIDE, MINIMUM] {
        for section in Section::ALL {
            let found = window_texts(&on(section, env.clone()), size);
            assert_has(&found, copy_profiles::PANIC_STRIP);
            assert_has(&found, copy_profiles::PANIC_LIFT);
        }
        let quiet = window_texts(&on(Section::Summary, preview()), size);
        assert!(!has(&quiet, copy_profiles::PANIC_STRIP));
    }
    let app = on(Section::Summary, env.clone());
    let view = surface_view(WIDE, |cx| app.view(cx));
    let tree = laid_out(view, WIDE);
    assert!(rect_of(&tree, crate::panic::lift_key()).w > 0.0);
}

#[test]
fn every_page_draws_from_the_fake_at_both_sizes() {
    for size in [WIDE, MINIMUM] {
        for section in Section::ALL {
            let app = on(section, preview());
            let found = window_texts(&app, size);
            assert!(!found.is_empty(), "{section:?} drew nothing");
            for blocked in [
                copy::states::ABSENT_TITLE,
                copy::states::LOADING,
                copy::states::AREA_OFF_TITLE,
            ] {
                assert!(!has(&found, blocked), "{section:?} drew a board: {blocked}");
            }
        }
    }
}

#[test]
fn resumen_has_the_rows_of_the_preview() {
    let rows = [
        format!(
            "{} · {}",
            copy::summary::vulnerabilities(0, 22),
            copy::summary::data_of(&copy::date(24, 12))
        ),
        copy::summary::SENSORS_IDLE.to_owned(),
        format!(
            "{} · {}",
            copy::summary::broad(15),
            copy::summary::orphans(7)
        ),
        copy::summary::packages(4, 0),
        format!(
            "{} · {}",
            copy::summary::services(93, 21),
            copy::summary::BOOT_NOTE
        ),
        copy::summary::drift(3),
    ];
    let wide = window_texts(&Barita::new(preview()), WIDE);
    for row in &rows {
        assert!(
            wide.iter().any(|shown| shown.starts_with(row.as_str())),
            "no {row:?} in {wide:#?}"
        );
    }
    assert_has(&wide, copy::summary::HINT);
    // At the minimum a row is cut to its room: its beginning still tells which one it is.
    let narrow = window_texts(&Barita::new(preview()), MINIMUM);
    for row in &rows {
        let start: String = row.chars().take(12).collect();
        assert!(
            narrow.iter().any(|shown| shown.starts_with(&start)),
            "no {start:?} in {narrow:#?}"
        );
    }
}

#[test]
fn vulnerabilidades_lists_the_22_advisories() {
    let env = preview();
    assert_eq!(Vulnerabilities::new().shown(&env).len(), 22);
    for size in [WIDE, MINIMUM] {
        let found = window_texts(&on(Section::Vulnerabilities, env.clone()), size);
        assert_has(&found, "22 de 22 avisos");
        assert_has(&found, "Paquete");
        assert_has(&found, "Gravedad");
        assert_has(&found, "0 con arreglo disponible · 22 sin arreglo");
    }
}

#[test]
fn camara_y_micro_names_what_nothing_uses() {
    for size in [WIDE, MINIMUM] {
        let found = window_texts(&on(Section::Sensors, preview()), size);
        for kind in [
            SensorKind::Microphone,
            SensorKind::Camera,
            SensorKind::Screen,
        ] {
            assert_has(&found, &copy::sensors::heading(&kind).to_uppercase());
            assert_has(&found, copy::sensors::idle(&kind));
        }
        assert_has(&found, copy::summary::SENSORS_IDLE);
    }
}

#[test]
fn aur_shows_the_four_approvals() {
    let env = preview();
    let area = env.source.area(Area::Reviews);
    assert_eq!(source::reviews(&area).len(), 4);
    let found = window_texts(&on(Section::Reviews, env), WIDE);
    assert_eq!(found.iter().filter(|t| *t == "aprobado").count(), 4);
    assert_has(&found, "Aceptaste");
}

#[test]
fn puertos_groups_by_reach_with_the_previews_rows() {
    let env = preview();
    let area = env.source.area(Area::Listeners);
    let items = source::listeners(&area);
    let rows: Vec<usize> = groups(&items).iter().map(|(_, rows)| rows.len()).collect();
    assert_eq!(rows, [3, 1, 4]);
    assert_eq!(crate::listeners::Listeners::counts(&env), (4, 19));
    for size in [WIDE, MINIMUM] {
        let found = window_texts(&on(Section::Listeners, env.clone()), size);
        assert_has(&found, "ABIERTOS A CUALQUIER RED");
        assert_has(&found, "SOLO DESDE ESTE EQUIPO");
        assert_has(&found, copy::listeners::HINT);
    }
}

#[test]
fn inicio_starts_on_what_boots_by_itself_93_system_and_21_user_units() {
    let env = preview();
    assert_eq!(Services::new().shown(&env).len(), 93 + 21);
    for size in [WIDE, MINIMUM] {
        let found = window_texts(&on(Section::Services, env.clone()), size);
        assert!(
            found
                .iter()
                .any(|t| t.starts_with("114 de ") && t.ends_with(" unidades")),
            "{found:#?}"
        );
        assert_has(&found, "Unidad");
        assert_has(&found, copy::services::NOTE);
    }
}

#[test]
fn cambios_has_the_three_items_of_the_preview() {
    let env = preview();
    assert_eq!(Drift::shown(&env).len(), 3);
    for size in [WIDE, MINIMUM] {
        let found = window_texts(&on(Section::Drift, env.clone()), size);
        assert_has(&found, &copy::drift::heading(3));
        assert_has(&found, copy::drift::HINT);
    }
}

#[test]
fn permisos_has_the_list_of_applications_and_the_editor_of_the_first() {
    let found = window_texts(&on(Section::Permissions, preview()), WIDE);
    assert_has(&found, copy::permissions::GLOBAL_NAME);
    assert_has(&found, copy::permissions::SCREENCAST);
    assert_has(&found, &copy::permissions::LEFTOVERS.to_uppercase());
}

#[test]
fn the_side_list_counts_only_what_is_live_or_new() {
    let app = Barita::new(preview());
    assert_eq!(app.badge(Section::Vulnerabilities), 0);
    assert_eq!(app.badge(Section::Sensors), 0);
    // Two reviews wait for the person in the preview.
    assert_eq!(app.badge(Section::Reviews), 2);
    assert_eq!(app.badge(Section::Drift), 3);
    assert_eq!(app.badge(Section::Summary), 0);
}

#[test]
fn each_link_state_shows_its_board_and_no_page() {
    let boards = [
        (Link::Absent, copy::states::ABSENT_TITLE),
        (Link::Stopped, copy::states::STOPPED_TITLE),
        (Link::Disabled, copy::states::DISABLED_TITLE),
        (Link::Incompatible, copy::states::NEWER_TITLE),
    ];
    let content = [
        copy::summary::HINT,
        copy::listeners::HINT,
        copy::drift::HINT,
        copy::services::NOTE,
        copy::sensors::HINT,
        "Unidad",
        "Paquete",
    ];
    for (link, title) in boards {
        for size in [WIDE, MINIMUM] {
            for section in Section::ALL {
                let env = env_of(FakeSource::preview().with_link(link));
                let found = window_texts(&on(section, env), size);
                assert_has(&found, title);
                for text in content {
                    assert!(
                        !has(&found, text),
                        "{link:?} {section:?} drew page content {text:?}"
                    );
                }
                assert!(
                    !found
                        .iter()
                        .any(|t| t.contains("avisos")
                            || t.contains(" de ") && t.ends_with("unidades")),
                    "{link:?} {section:?}: {found:#?}"
                );
            }
        }
    }
    let stopped = window_texts(
        &Barita::new(env_of(FakeSource::preview().with_link(Link::Stopped))),
        WIDE,
    );
    assert_has(&stopped, copy::states::STOPPED_COMMAND);
    assert_has(&stopped, copy::states::COPY_COMMAND);
    let disabled = window_texts(
        &Barita::new(env_of(FakeSource::preview().with_link(Link::Disabled))),
        WIDE,
    );
    assert_has(&disabled, copy::states::PANIC_OFF_COMMAND);
    assert_has(&disabled, copy::states::COPY_COMMAND);
}

/// The author saw this board after `calisto panic`; it told them to delete a file, which left the
/// profiles off and calistod stopped.
#[test]
fn a_link_that_is_down_shows_the_command_its_button_copies() {
    for link in [Link::Stopped, Link::Disabled] {
        let command = crate::states::command(link).expect("a command");
        for size in [WIDE, MINIMUM] {
            let app = Barita::new(env_of(FakeSource::preview().with_link(link)));
            assert_has(&window_texts(&app, size), command);
        }
    }
    assert_eq!(
        crate::states::command(Link::Disabled),
        Some("calisto panic --off")
    );
    assert_eq!(crate::states::command(Link::Ready), None);
}

/// A source whose every area is in `state`.
struct Frozen {
    state: AreaState,
}

impl Source for Frozen {
    fn link(&self) -> Link {
        Link::Ready
    }

    fn actions(&self) -> Vec<ActionKind> {
        Vec::new()
    }

    fn area(&self, _area: Area) -> AreaView {
        AreaView {
            state: self.state.clone(),
            ..AreaView::default()
        }
    }

    fn act(&self, _actions: &[Action], _dry_run: bool) -> Result<ActionResult, CallError> {
        Err(CallError::ReadOnly)
    }

    fn undo(&self, _id: &str) -> Result<ActionResult, CallError> {
        Err(CallError::ReadOnly)
    }
}

#[test]
fn an_area_that_is_starting_unavailable_or_off_shows_its_board() {
    for size in [WIDE, MINIMUM] {
        // Conexiones and Bloqueos tell their areas apart by reason: their boards are tested in
        // their own modules.
        for section in Section::ALL
            .into_iter()
            .filter(|section| !matches!(section, Section::Connections | Section::Blocks))
        {
            let starting = window_texts(
                &on(
                    section,
                    env_of(Frozen {
                        state: AreaState::Starting,
                    }),
                ),
                size,
            );
            assert_has(&starting, copy::states::LOADING);
            let unavailable = window_texts(
                &on(
                    section,
                    env_of(Frozen {
                        state: AreaState::Unavailable,
                    }),
                ),
                size,
            );
            assert_has(&unavailable, &copy::states::unreadable(section.title()));
            assert_has(&unavailable, copy::states::OTHER_AREAS);
            let off = window_texts(
                &on(
                    section,
                    env_of(Frozen {
                        state: AreaState::Disabled,
                    }),
                ),
                size,
            );
            assert_has(&off, copy::states::AREA_OFF_TITLE);
        }
    }
}

#[test]
fn marking_a_change_as_seen_removes_its_row_and_undo_brings_it_back() {
    let env = preview();
    let mut drift = Drift::new();
    let before = Drift::shown(&env);
    assert_eq!(before.len(), 3);
    let area = env.source.area(Area::Drift);
    let item = source::drift(&area)
        .into_iter()
        .find(|item| item.key == before[0])
        .cloned();
    let item = item.unwrap_or_else(|| unreachable!("the first shown change is in the area"));

    let call = drift.call_for(Drift::mark_key(&item), &env);
    assert_eq!(call, Some(Call::Ack(vec![item.key.clone()])));
    let acted = drift.job(call.unwrap_or(Call::Ack(Vec::new())), &env).run();
    let feedback = drift.acted(acted);
    assert_eq!(
        feedback,
        Feedback::Said {
            text: copy::drift::MARKED_ONE.to_owned(),
            undoable: true
        }
    );
    let after = Drift::shown(&env);
    assert_eq!(after.len(), 2);
    assert!(!after.contains(&item.key));

    let undo = drift.undo_call();
    assert!(matches!(undo, Some(Call::Undo(_))));
    let acted = drift
        .job(undo.unwrap_or(Call::Undo(String::new())), &env)
        .run();
    assert_eq!(
        drift.acted(acted),
        Feedback::Said {
            text: copy::drift::UNDONE.to_owned(),
            undoable: false
        }
    );
    assert_eq!(Drift::shown(&env), before);
    assert_eq!(drift.undo_call(), None, "an undo is offered once");
}

#[test]
fn marking_everything_as_seen_is_one_act_and_one_undo() {
    let env = preview();
    let mut drift = Drift::new();
    let call = drift.call_for(Drift::mark_all_key(), &env);
    assert!(matches!(&call, Some(Call::Ack(keys)) if keys.len() == 3));
    let acted = drift.job(call.unwrap_or(Call::Ack(Vec::new())), &env).run();
    assert_eq!(
        drift.acted(acted),
        Feedback::Said {
            text: "3 cambios marcados como visto".to_owned(),
            undoable: true
        }
    );
    assert!(Drift::shown(&env).is_empty());
    let found = window_texts(&on(Section::Drift, env.clone()), WIDE);
    assert_has(&found, copy::drift::EMPTY_TITLE);
    let undo = drift.undo_call();
    let acted = drift
        .job(undo.unwrap_or(Call::Undo(String::new())), &env)
        .run();
    drift.acted(acted);
    assert_eq!(Drift::shown(&env).len(), 3);
}

#[test]
fn with_calisto_read_only_nothing_can_be_marked() {
    let env = env_of(FakeSource::preview().with_link(Link::ReadOnly));
    let drift = Drift::new();
    assert_eq!(drift.call_for(Drift::mark_all_key(), &env), None);
    let found = window_texts(&on(Section::Drift, env), WIDE);
    assert_has(&found, copy::drift::MARK_ALL);
}

#[test]
fn a_failed_call_says_why_in_calistos_words() {
    let mut drift = Drift::new();
    let acted = crate::source::Acted {
        section: Section::Drift,
        tag: 1,
        result: Err(CallError::ReadOnly),
    };
    assert_eq!(
        drift.acted(acted),
        Feedback::Failed(copy::drift::NOT_ALLOWED.to_owned())
    );
}

#[test]
fn a_second_click_waits_for_the_ack_in_flight() {
    let env = preview();
    let mut drift = Drift::new();
    let call = drift.call_for(Drift::mark_all_key(), &env);
    assert!(call.is_some());
    let job = drift.job(call.unwrap_or(Call::Ack(Vec::new())), &env);
    assert_eq!(
        drift.call_for(Drift::mark_all_key(), &env),
        None,
        "no second act while the first waits"
    );
    drift.acted(job.run());
}

/// The preview with its overview's connections figures, its connections area and its listeners
/// replaced.
struct Patched {
    inner: FakeSource,
    figures: Option<calisto_client::proto::OverviewConnections>,
    connections: Option<AreaView>,
    full: bool,
}

impl Source for Patched {
    fn link(&self) -> Link {
        self.inner.link()
    }

    fn actions(&self) -> Vec<ActionKind> {
        self.inner.actions()
    }

    fn area(&self, area: Area) -> AreaView {
        let mut view = self.inner.area(area);
        match area {
            Area::Overview => {
                for item in &mut view.items {
                    if let calisto_client::proto::Item::Overview(overview) = item {
                        overview.connections.clone_from(&self.figures);
                    }
                }
            }
            Area::Connections => {
                if let Some(patched) = &self.connections {
                    return patched.clone();
                }
            }
            Area::Listeners if self.full => {
                for item in &mut view.items {
                    if let calisto_client::proto::Item::Listener(listener) = item {
                        listener.attribution = calisto_client::proto::Attribution::Full;
                    }
                }
                if let Some(calisto_client::proto::Item::Listener(first)) = view.items.first_mut() {
                    first.app = None;
                }
            }
            _ => {}
        }
        view
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.inner.act(actions, dry_run)
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.inner.undo(id)
    }
}

fn figures(new: u32, learning: bool) -> Option<calisto_client::proto::OverviewConnections> {
    Some(calisto_client::proto::OverviewConnections {
        apps: 7,
        destinations: 91,
        new,
        learning,
    })
}

fn summary_texts(source: Patched) -> Vec<String> {
    window_texts(&Barita::new(env_of(source)), WIDE)
}

#[test]
fn resumen_conexiones_row_says_what_is_new_or_that_calisto_learns() {
    let patched = |new, learning| Patched {
        inner: FakeSource::preview(),
        figures: figures(new, learning),
        connections: None,
        full: false,
    };
    let found = summary_texts(patched(0, true));
    assert_has(&found, "Conexiones");
    assert_has(
        &found,
        "7 aplicaciones hablaron con 91 destinos hoy · aprendiendo lo habitual",
    );
    let found = summary_texts(patched(0, false));
    assert_has(
        &found,
        "7 aplicaciones hablaron con 91 destinos hoy · ninguno nuevo",
    );
    // The preview's only application with new destinations is Floorp.
    let found = summary_texts(patched(3, false));
    assert_has(&found, "3 destinos nuevos de Floorp");
}

#[test]
fn resumen_conexiones_row_is_loading_without_figures_and_absent_for_calisto_0_3() {
    let loading = summary_texts(Patched {
        inner: FakeSource::preview(),
        figures: None,
        connections: None,
        full: false,
    });
    let named = |texts: &[String]| texts.iter().filter(|t| *t == "Conexiones").count();
    let older = summary_texts(Patched {
        inner: FakeSource::preview(),
        figures: None,
        connections: Some(AreaView {
            state: AreaState::Unavailable,
            revision: 1,
            items: Vec::new(),
            reason: Some(calisto_client::NEEDS_NEWER.to_owned()),
        }),
        full: false,
    });
    // The side list names the section either way; the row is one more.
    assert_eq!(named(&loading), named(&older) + 1, "{older:#?}");
    assert_has(&loading, copy::summary::NOT_READ);
    assert_has(&older, "Vulnerabilidades");
}

#[test]
fn puertos_with_full_attribution_calls_ownerless_ports_del_sistema() {
    let full = Patched {
        inner: FakeSource::preview(),
        figures: None,
        connections: None,
        full: true,
    };
    let found = window_texts(&on(Section::Listeners, env_of(full)), WIDE);
    assert_has(&found, "Del sistema");
    assert_has(&found, copy::listeners::HINT_FULL);
    assert!(!has(&found, "Sin identificar"), "{found:#?}");
    let own = window_texts(&on(Section::Listeners, preview()), WIDE);
    assert_has(&own, copy::listeners::HINT);
    assert!(!has(&own, "Del sistema"));
}

#[test]
fn open_app_selects_conexiones_on_that_application_and_keeps_a_key_not_there_yet() {
    let env = preview();
    let area = env.source.area(Area::Connections);
    let floorp = source::connections(&area)
        .into_iter()
        .find(|item| item.app.name == "Floorp")
        .map(|item| item.key.clone())
        .unwrap_or_default();
    assert!(!floorp.is_empty());
    let mut app = Barita::new(env.clone());
    app.open_app(floorp);
    assert_eq!(app.section(), Section::Connections);
    // Only an application with new destinations offers the button to know them all.
    assert_has(&window_texts(&app, WIDE), copy::connections::KNOW_ALL);
    let mut later = Barita::new(env);
    later.open_app("exe:/not/there/yet".to_owned());
    assert_eq!(later.section(), Section::Connections);
    assert!(!has(
        &window_texts(&later, WIDE),
        copy::connections::KNOW_ALL
    ));
}

#[test]
fn the_command_line_takes_the_quarantine_area_only() {
    use crate::args::Open;
    let target = |words: &[&str]| Args::parse(words.iter().copied()).map(|a| a.target());
    assert_eq!(
        target(&["--area", "quarantine", "--metrics"]),
        Ok(Some(Open::Quarantine))
    );
    assert_eq!(
        target(&["--page", "antivirus", "--area", "quarantine"]),
        Ok(Some(Open::Quarantine))
    );
    assert_eq!(target(&["--exit-after", "1"]), Ok(None));
    for bad in [
        vec!["--area"],
        vec!["--area", ""],
        vec!["--area", "scans"],
        vec!["--area", "Quarantine"],
        vec!["--area", "quarantine\n"],
        vec!["--area", "quarantine", "--area", "quarantine"],
    ] {
        assert!(
            matches!(Args::parse(bad.clone()), Err(ArgsError::BadArea(_))),
            "{bad:?}"
        );
    }
    for conflict in [
        vec!["--area", "quarantine", "--app", "a"],
        vec!["--area", "quarantine", "--pkg", "p"],
        vec!["--area", "quarantine", "--page", "aur"],
    ] {
        assert!(
            matches!(Args::parse(conflict.clone()), Err(ArgsError::Conflict(_))),
            "{conflict:?}"
        );
    }
}

#[test]
fn every_side_list_item_stays_inside_the_window() {
    for size in [MINIMUM, WIDE] {
        let app = Barita::new(preview());
        let tree = laid_out(surface_view(size, |cx| app.view(cx)), size);
        let list = nav::side_list(
            &Theme::dark(),
            "barita",
            &Section::ALL,
            Section::Summary,
            size.0,
        );
        assert!(!list.children.is_empty());
        let last = rect_of(&tree, nav::item_key_at("barita", Section::ALL.len() - 1));
        let room = size.1 - spacing::TOP_BAR_HEIGHT;
        assert!(
            last.y + last.h <= spacing::TOP_BAR_HEIGHT + room - size::WINDOW_MARGIN,
            "{size:?}: {last:?}"
        );
        // The marker sits under the item it marks, at the item's height.
        let mut app = Barita::new(preview());
        app.select(Section::Drift);
        let tree = laid_out(surface_view(size, |cx| app.view(cx)), size);
        let item = rect_of(&tree, nav::item_key_at("barita", Section::ALL.len() - 1));
        let marker = rect_of(&tree, nav::marker_key("barita"));
        assert!(
            (marker.y - item.y).abs() < 0.5 && (marker.h - item.h).abs() < 0.5,
            "{size:?}: {marker:?} {item:?}"
        );
    }
}

#[test]
fn the_command_line_takes_a_page_an_application_or_a_package() {
    use crate::args::{Open, MAX_PKGBASE};
    let target = |words: &[&str]| Args::parse(words.iter().copied()).map(|a| a.target());
    assert_eq!(target(&[]), Ok(None));
    assert_eq!(
        target(&["--page", "aur"]),
        Ok(Some(Open::Page(Section::Reviews)))
    );
    assert_eq!(
        target(&["--page", "connections"]),
        Ok(Some(Open::Page(Section::Connections)))
    );
    assert_eq!(
        target(&["--pkg", "it87-dkms-git"]),
        Ok(Some(Open::Pkg("it87-dkms-git".to_owned())))
    );
    assert_eq!(
        target(&["--page", "reviews", "--pkg", "a@b_c+d.e"]),
        Ok(Some(Open::Pkg("a@b_c+d.e".to_owned())))
    );
    assert_eq!(
        target(&["--page", "connections", "--app", "user:a@b.service"]),
        Ok(Some(Open::App("user:a@b.service".to_owned())))
    );
    let long = "x".repeat(MAX_PKGBASE + 1);
    for bad in [
        vec!["--page"],
        vec!["--page", "nowhere"],
        vec!["--page", "aur", "--page", "drift"],
        vec!["--pkg"],
        vec!["--pkg", ""],
        vec!["--pkg", "-rf"],
        vec!["--pkg", ".x"],
        vec!["--pkg", "a/b"],
        vec!["--pkg", "a b"],
        vec!["--pkg", long.as_str()],
        vec!["--pkg", "a", "--pkg", "b"],
    ] {
        assert!(Args::parse(bad.clone()).is_err(), "{bad:?}");
    }
    for conflict in [
        vec!["--app", "k", "--pkg", "p"],
        vec!["--page", "aur", "--app", "k"],
        vec!["--page", "drift", "--pkg", "p"],
    ] {
        assert!(
            matches!(Args::parse(conflict.clone()), Err(ArgsError::Conflict(_))),
            "{conflict:?}"
        );
    }
}

#[test]
fn every_page_s_undo_notice_has_its_own_id() {
    // The window routes a notice's «Deshacer» by this id before the selected page sees it.
    let ids = [
        crate::drift::UNDO,
        crate::permissions::UNDO,
        crate::connections::UNDO,
        crate::services::UNDO,
        crate::antivirus::UNDO,
        crate::blocks::UNDO,
        crate::reviews::UNDO,
    ];
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "{ids:?}");
}

/// The faults of `app`'s window, or of its open dialog, at every size the check covers.
fn faults(app: &Barita, dialog: bool) -> Vec<celestina_app::controls::testing::fit::FitFault> {
    use celestina_app::controls::testing::fit;
    let build = |theme: &Theme, size| {
        let look = SurfaceLook {
            theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &Tree::new(true, theme), Instant::now(), |cx| {
            if dialog {
                let content = app.modal(cx).unwrap_or_else(|| unreachable!("a dialog"));
                fit::dialog(content, size, theme)
            } else {
                app.view(cx)
            }
        })
    };
    fit::check_fit(&build, MINIMUM)
}

#[test]
fn every_page_fits() {
    for section in Section::ALL {
        let app = on(section, preview());
        assert_eq!(faults(&app, false), vec![], "{section:?}");
    }
    let mut sheet = Barita::new(preview());
    sheet.open_pkg("it87-dkms-git".to_owned());
    assert_eq!(faults(&sheet, false), vec![], "review sheet");

    let mut quarantine = Barita::new(preview());
    quarantine.open_quarantine();
    let env = preview();
    let _ = quarantine.antivirus_page().handle(
        &UiEvent::Click(crate::antivirus::Antivirus::restore_key()),
        &env,
    );
    assert_eq!(faults(&quarantine, true), vec![], "quarantine dialog");
}

#[test]
fn ctrl_f_finds_the_search_field_of_the_page_that_shows_one() {
    assert!(shortcuts().contains(&celestina_app_pieces::search_shortcut(
        crate::app::SEARCH_SHORTCUT
    )));
    let mut app = Barita::new(preview());
    let shown = |app: &Barita| {
        let _ = surface_view(WIDE, |cx| app.view(cx));
        app.search_field()
    };
    assert_eq!(shown(&app), None, "Resumen has no search");
    for section in [
        Section::Vulnerabilities,
        Section::Services,
        Section::Permissions,
        Section::Blocks,
    ] {
        app.select(section);
        let key = shown(&app);
        assert!(key.is_some(), "{section:?}");
        let tree = laid_out(surface_view(WIDE, |cx| app.view(cx)), WIDE);
        assert!(key.is_some_and(|key| tree.node_by_key(key).is_some()));
    }
    // The detail of an application with many destinations has one.
    app.open_app("flatpak:one.ablaze.floorp".to_owned());
    let found = shown(&app);
    assert_eq!(found, Some(crate::connections::detail_search_key()));
    app.select(Section::Sensors);
    assert_eq!(shown(&app), None);
}
