//! Antivirus: tests of the scan tab, its calls, the side number and the summary row, over the
//! preview's data. Nothing here reaches a socket, a portal or a file.
// language-contract: product-copy

use std::{ffi::OsString, os::unix::ffi::OsStringExt, path::PathBuf};

use calisto_client::{
    proto::{EngineItem, EngineState, Reason, ScanKind},
    Action, Area, AreaView, FakeSource, Link, ResultStatus, ScanWhat, Source,
};
use celestina_app::{controls::segment_key, App, UiEvent};

use super::{testing::*, Antivirus, Outcome, Tab, PICK_SCAN, PICK_WATCH};
use crate::{
    app::{Barita, Section},
    copy::{self, antivirus as words},
};

#[test]
fn every_state_draws_at_both_sizes_with_its_words() {
    type Case = (fn(&mut EngineItem), Vec<String>);
    let s = |text: &str| text.to_owned();
    let cases: Vec<Case> = vec![
        (
            |_| {},
            vec![
                s(words::QUICK),
                s(words::PICK_TITLE),
                s("~/Descargas · 0 archivos"),
                s("~/Documentos · 30 archivos"),
                s("appimages · todavía no existe"),
                s("3,6 millones"),
                s("ClamAV 1.5.5"),
                s("eicar.com"),
                s("1 detección"),
                s("10.137 archivos en 52 s, nada"),
                s("Análisis de ~/.config/Ryujinx"),
                s(words::CLOSING),
            ],
        ),
        (
            quick,
            vec![s("4210 de 10.137 archivos · ~/Juegos"), s(words::STOP)],
        ),
        (
            paused,
            vec![
                s(words::DAILY),
                s("Primero mira lo que acaba de llegar y después sigue solo · 4210 de 10.137"),
                s(words::STOP),
            ],
        ),
        (
            path_running,
            vec![
                s(words::RUNNING_PATH),
                s("4210 archivos ·"),
                s("~/Juegos · 3400 archivos"),
            ],
        ),
        (
            old,
            vec![
                s("Las firmas tienen"),
                s(words::OLD_COMMAND),
                s("Última actualización el"),
            ],
        ),
        (
            fail,
            vec![
                s(words::FAIL_TITLE),
                s("Calisto dice: clamd exited: no database"),
                s(words::RETRY),
            ],
        ),
        (
            late,
            vec![
                s("El repaso diario lleva"),
                s(words::RUN_NOW),
                s("Pendiente desde el 24 dic"),
            ],
        ),
        (
            |e| {
                e.unwatched = Some(2);
                e.dropped = Some(1);
            },
            vec![
                s("2 carpetas se quedan sin vigilar"),
                s("1 archivo no se analizó al llegar"),
            ],
        ),
        (
            missing,
            vec![
                s(words::MISSING_TITLE),
                s(words::MISSING_COMMANDS[0]),
                s(words::MISSING_COMMANDS[1]),
                s(words::COPY_COMMANDS),
            ],
        ),
        (off, vec![s(words::OFF_TITLE), s(words::OFF_LINE)]),
    ];
    for size in [WIDE, NARROW] {
        for (patch, expected) in &cases {
            let (env, _) = with_engine(*patch);
            let found = texts_of(&page(&Antivirus::new(), &env, size));
            for part in expected {
                assert!(shows(&found, part), "no {part:?} in {found:#?}");
            }
        }
    }
}

#[test]
fn que_mira_opens_and_closes() {
    let env = preview();
    for size in [WIDE, NARROW] {
        let mut a = Antivirus::new();
        assert!(!shows(
            &texts_of(&page(&a, &env, size)),
            words::NOT_READ_TITLE
        ));
        press(&mut a, &env, Antivirus::what_key());
        let found = texts_of(&page(&a, &env, size));
        assert_shows(&found, &[words::NOT_READ_TEXT]);
        for (_, title, _) in words::QUICK_LIST {
            assert_shows(&found, &[title]);
        }
        press(&mut a, &env, Antivirus::what_key());
        assert!(!shows(
            &texts_of(&page(&a, &env, size)),
            words::NOT_READ_TITLE
        ));
    }
}

#[test]
fn the_keyboard_reaches_every_button() {
    for size in [WIDE, NARROW] {
        let (env, _) = with_engine(added);
        let a = Antivirus::new();
        let found = keys(&page(&a, &env, size));
        for key in [
            segment_key(&Antivirus::tabs_key(), 0),
            segment_key(&Antivirus::tabs_key(), 1),
            Antivirus::quick_key(),
            Antivirus::what_key(),
            Antivirus::pick_key(),
            Antivirus::add_key(),
            Antivirus::remove_key("/home/user/Juegos"),
        ] {
            assert!(found.contains(&key), "{key:?} is out of reach");
        }
        for (patch, key) in [
            (late as fn(&mut EngineItem), Antivirus::run_now_key()),
            (fail, Antivirus::retry_key()),
            (old, Antivirus::copy_key()),
            (missing, Antivirus::copy_key()),
            (paused, Antivirus::stop_key()),
            (quick, Antivirus::stop_key()),
        ] {
            let (env, _) = with_engine(patch);
            assert!(keys(&page(&a, &env, size)).contains(&key), "{key:?}");
        }
    }
}

#[test]
fn each_button_makes_its_call() {
    let (env, spy) = spied(Spy::new());
    let mut a = Antivirus::new();
    assert_eq!(press(&mut a, &env, Antivirus::quick_key()), Outcome::Quiet);
    assert_eq!(spy.calls(), [Call::Scan(ScanWhat::Quick)]);

    for (patch, key) in [
        (fail as fn(&mut EngineItem), Antivirus::retry_key()),
        (late, Antivirus::run_now_key()),
    ] {
        let (env, spy) = with_engine(patch);
        press(&mut Antivirus::new(), &env, key);
        assert_eq!(spy.calls(), [Call::Scan(ScanWhat::Daily)]);
    }

    let (env, spy) = with_engine(quick);
    let outcome = press(&mut Antivirus::new(), &env, Antivirus::stop_key());
    assert_eq!(outcome, said(words::stopped(words::QUICK), false));
    assert_eq!(spy.calls(), [Call::Stop]);
}

#[test]
fn scan_buttons_are_off_while_a_job_runs_or_a_call_waits() {
    let scan_keys = [Antivirus::quick_key(), Antivirus::pick_key()];
    let (env, spy) = with_engine(quick);
    let mut a = Antivirus::new();
    let found = keys(&page(&a, &env, WIDE));
    for key in scan_keys {
        assert!(!found.contains(&key));
        let handled = a.handle(&UiEvent::Activate(key), &env);
        assert!(handled.job.is_none() && handled.choose.is_none());
    }
    assert!(spy.calls().is_empty());

    let env = preview();
    let mut a = Antivirus::new();
    let waiting = a.handle(&UiEvent::Click(Antivirus::quick_key()), &env);
    assert!(waiting.job.is_some());
    let found = keys(&page(&a, &env, WIDE));
    for key in [scan_keys[0], scan_keys[1], Antivirus::add_key()] {
        assert!(!found.contains(&key), "{key:?}");
    }
}

#[test]
fn a_chosen_folder_is_scanned_or_watched_and_the_watch_can_be_undone() {
    let (env, spy) = spied(Spy::new());
    let mut a = Antivirus::new();
    let asked = a.handle(&UiEvent::Click(Antivirus::pick_key()), &env);
    assert_eq!(asked.choose, Some(PICK_SCAN));
    choose(&mut a, &env, PICK_SCAN, "/home/user/Juegos");
    assert_eq!(
        spy.calls(),
        [Call::Scan(ScanWhat::Path("/home/user/Juegos".to_owned()))]
    );

    let (env, spy) = spied(Spy::new());
    let asked = a.handle(&UiEvent::Click(Antivirus::add_key()), &env);
    assert_eq!(asked.choose, Some(PICK_WATCH));
    assert_eq!(
        choose(&mut a, &env, PICK_WATCH, "/home/user/Juegos"),
        said(words::watching("Juegos"), true)
    );
    assert_eq!(
        spy.calls(),
        [Call::Act(vec![Action::ScanPathAdd {
            path: "/home/user/Juegos".to_owned()
        }])]
    );
    assert!(shows(&texts_of(&page(&a, &env, WIDE)), "~/Juegos"));
    assert_eq!(
        undo(&mut a, &env),
        said(copy::drift::UNDONE.to_owned(), false)
    );
    assert!(!shows(&texts_of(&page(&a, &env, WIDE)), "~/Juegos"));

    choose(&mut a, &env, PICK_WATCH, "/home/user/Juegos");
    assert_eq!(
        press(&mut a, &env, Antivirus::remove_key("/home/user/Juegos")),
        said(words::not_watching("Juegos"), true)
    );
    assert!(!shows(&texts_of(&page(&a, &env, WIDE)), "~/Juegos"));
    undo(&mut a, &env);
    assert!(shows(&texts_of(&page(&a, &env, WIDE)), "~/Juegos"));
}

#[test]
fn a_dismissed_chooser_or_a_name_that_is_not_utf8_sends_nothing() {
    let (env, spy) = spied(Spy::new());
    let mut a = Antivirus::new();
    assert!(a.choose_done(PICK_SCAN, &[], &env).job.is_none());
    let bad = PathBuf::from(OsString::from_vec(b"/home/user/\xff".to_vec()));
    let handled = a.choose_done(PICK_WATCH, &[bad], &env);
    assert_eq!(handled.failed.as_deref(), Some(words::BAD_NAME));
    assert!(handled.job.is_none() && spy.calls().is_empty());
}

#[test]
fn a_busy_calisto_is_told_as_a_failure() {
    // The service already scans; the page has not heard yet.
    let (env, spy) = with_engine(|engine| {
        engine.job = None;
        engine.state = EngineState::Idle;
    });
    let _ = spy.inner.scan(&ScanWhat::Quick);
    let outcome = press(&mut Antivirus::new(), &env, Antivirus::quick_key());
    assert_eq!(outcome, Outcome::Failed(words::BUSY.to_owned()));
}

#[test]
fn the_side_list_and_the_tab_count_what_waits_in_quarantine() {
    for size in [WIDE, NARROW] {
        for (env, count) in [(preview(), 1), (of_area(held), 1), (of_area(clean), 0)] {
            assert_eq!(Antivirus::count(&env), count);
            assert_eq!(Barita::new(env.clone()).badge(Section::Antivirus), count);
            let found = window(env, Section::Antivirus, size);
            assert_shows(&found, &[&words::tab_quarantine(count)]);
        }
    }
}

#[test]
fn the_window_draws_the_page_and_its_status_and_the_quarantine_tab() {
    for size in [WIDE, NARROW] {
        let mut app = Barita::new(preview());
        app.select(Section::Antivirus);
        assert!(app
            .status()
            .is_some_and(|line| line.starts_with("Vigilando 2 carpetas")));
        app.antivirus_page().show(Tab::Quarantine);
        assert_eq!(app.status(), Some(words::in_quarantine(1)));
        let view = surface(size, |cx| app.view(cx));
        assert_shows(&texts_of(&view), &["EN CUARENTENA", "eicar.com"]);
    }
    let (env, _) = with_engine(paused);
    assert_eq!(
        Antivirus::new().status(&env).as_deref(),
        Some(words::STATUS_RUNNING)
    );
}

#[test]
fn resumen_has_an_antivirus_row_with_and_without_a_detection() {
    let found = window(preview(), Section::Summary, WIDE);
    assert_shows(
        &found,
        &["eicar.com en cuarentena · «Eicar-Test-Signature»"],
    );
    let found = window(of_area(clean), Section::Summary, WIDE);
    assert_shows(&found, &["Nada encontrado · repaso "]);
    let found = window(of_area(held), Section::Summary, WIDE);
    assert_shows(&found, &["eicar.com sin mover"]);
}

#[test]
fn a_calisto_without_antivirus_has_a_board_and_no_row() {
    for size in [WIDE, NARROW] {
        let found = window(of_area(older), Section::Antivirus, size);
        assert_shows(
            &found,
            &[
                &copy::states::unreadable(copy::section::ANTIVIRUS),
                words::NEEDS_NEWER,
            ],
        );
    }
    let found = window(of_area(older), Section::Summary, WIDE);
    let named = |found: &[String]| {
        found
            .iter()
            .filter(|t| *t == copy::section::ANTIVIRUS)
            .count()
    };
    // Only the side list names it.
    assert_eq!(named(&found), 1);
    assert_eq!(named(&window(preview(), Section::Summary, WIDE)), 2);
    assert_eq!(Barita::new(of_area(older)).badge(Section::Antivirus), 0);
}

#[test]
fn a_stopped_daily_pass_is_on_hold_until_a_complete_one() {
    for size in [WIDE, NARROW] {
        for area in [on_hold as fn(Area, &mut AreaView), never_passed] {
            let (env, spy) = spied(Spy { area, ..Spy::new() });
            let mut a = Antivirus::new();
            let found = texts_of(&page(&a, &env, size));
            assert_shows(
                &found,
                &[
                    words::DAILY_PAUSED,
                    "Se paró tras mirar 412 archivos. Sigue la próxima vez desde donde se quedó.",
                    words::RESUME,
                ],
            );
            assert!(!shows(&found, "Has vuelto"));
            assert_eq!(a.status(&env).as_deref(), Some(words::STATUS_PAUSED));
            assert!(keys(&page(&a, &env, size)).contains(&Antivirus::resume_key()));
            press(&mut a, &env, Antivirus::resume_key());
            assert_eq!(spy.calls(), [Call::Scan(ScanWhat::Daily)]);
        }
        for env in [preview(), of_area(passed_since)] {
            let found = texts_of(&page(&Antivirus::new(), &env, size));
            assert!(!shows(&found, words::DAILY_PAUSED));
            assert!(!shows(&found, words::RESUME));
        }
    }
}

#[test]
fn a_paused_job_keeps_its_card_and_never_offers_to_go_on() {
    for size in [WIDE, NARROW] {
        // A stopped pass in the history does not replace the job's own card.
        let (env, _) = spied(Spy {
            engine: paused,
            area: on_hold,
            ..Spy::new()
        });
        let found = texts_of(&page(&Antivirus::new(), &env, size));
        assert_shows(
            &found,
            &[words::STOP, "Primero mira lo que acaba de llegar"],
        );
        assert!(!shows(&found, words::RESUME));
        assert!(!shows(&found, words::DAILY_PAUSED));
    }
}

#[test]
fn a_detection_sends_to_the_quarantine_and_never_claims_a_move() {
    for env in [preview(), of_area(held), of_area(unreadable_quarantine)] {
        let found = texts_of(&page(&Antivirus::new(), &env, WIDE));
        assert_shows(&found, &[words::SEE_QUARANTINE]);
        assert!(!shows(&found, "movido"));
    }
}

#[test]
fn no_protocol_word_reaches_the_history() {
    for size in [WIDE, NARROW] {
        let found = texts_of(&page(&Antivirus::new(), &of_area(worded_scopes), size));
        assert_shows(
            &found,
            &[
                words::ARRIVAL_BATCH,
                "Al llegar · Descargas, Documentos",
                "Análisis de las carpetas vigiladas",
            ],
        );
        for text in &found {
            for word in ["watched", "quick", "daily", "path"] {
                assert!(
                    !text.split(|c: char| !c.is_alphabetic()).any(|w| w == word),
                    "{word:?} in {text:?}"
                );
            }
        }
    }
}

#[test]
fn what_is_held_is_never_counted_as_in_quarantine() {
    let mut a = Antivirus::new();
    a.show(Tab::Quarantine);
    let env = of_area(held);
    assert_eq!(a.status(&env).as_deref(), Some("1 archivo sin mover"));
    assert_eq!(Antivirus::quarantined(&env), 0);
    assert_eq!(
        words::waiting(2, 1),
        "2 archivos en cuarentena · 1 archivo sin mover"
    );
    assert_eq!(words::waiting(0, 0), words::NOTHING_IN_QUARANTINE);
}

#[test]
fn what_arrives_cannot_be_stopped_and_a_scan_can() {
    let (env, spy) = with_engine(|engine| {
        engine.job = Some(job(ScanKind::Arrival, None, false));
    });
    let mut a = Antivirus::new();
    let view = page(&a, &env, NARROW);
    assert!(!keys(&view).contains(&Antivirus::stop_key()));
    assert_shows(&texts_of(&view), &[words::ARRIVAL]);
    let handled = a.handle(&UiEvent::Click(Antivirus::stop_key()), &env);
    assert!(handled.job.is_none());
    assert!(spy.calls().is_empty());
    let (env, _) = with_engine(quick);
    assert!(keys(&page(&a, &env, NARROW)).contains(&Antivirus::stop_key()));
}

#[test]
fn a_dead_engine_is_told_before_old_signatures() {
    let (env, _) = with_engine(|engine| {
        old(engine);
        fail(engine);
    });
    let view = page(&Antivirus::new(), &env, NARROW);
    assert_shows(&texts_of(&view), &[words::FAIL_TITLE]);
    assert!(keys(&view).contains(&Antivirus::retry_key()));
}

#[test]
fn the_commands_can_be_copied_whatever_tab_the_board_hides() {
    let (env, _) = spied(Spy {
        engine: missing,
        area: clean_all,
        ..Spy::new()
    });
    let mut a = Antivirus::new();
    a.show(Tab::Quarantine);
    assert!(keys(&page(&a, &env, WIDE)).contains(&Antivirus::copy_key()));
    let handled = a.handle(&UiEvent::Click(Antivirus::copy_key()), &env);
    assert_eq!(
        handled.copy,
        Some((words::MISSING_COMMANDS.join("\n"), words::COMMANDS_COPIED))
    );
}

fn clean_all(area: Area, view: &mut AreaView) {
    if area == Area::Quarantine {
        view.items.clear();
    }
}

#[test]
fn a_scan_can_be_asked_for_while_calisto_takes_no_changes() {
    let (env, spy) = spied(Spy {
        inner: FakeSource::preview().with_link(Link::ReadOnly),
        ..Spy::new()
    });
    let mut a = Antivirus::new();
    let offered = keys(&page(&a, &env, WIDE));
    assert!(offered.contains(&Antivirus::quick_key()));
    assert!(!offered.contains(&Antivirus::add_key()));
    press(&mut a, &env, Antivirus::quick_key());
    assert_eq!(spy.calls(), [Call::Scan(ScanWhat::Quick)]);
}

#[test]
fn a_folder_calisto_will_not_watch_is_not_told_as_a_scan() {
    let (env, _) = spied(Spy {
        acted: |result| {
            result.status = ResultStatus::Refused;
            result.reason = Some(Reason::InvalidTarget);
        },
        ..Spy::new()
    });
    assert_eq!(
        choose(&mut Antivirus::new(), &env, PICK_WATCH, "/opt"),
        Outcome::Failed(words::FOLDER_INVALID.to_owned())
    );
}

#[test]
fn resumen_gives_no_all_clear_for_a_quarantine_it_cannot_read() {
    fn unread(area: Area, view: &mut AreaView) {
        clean(area, view);
        unreadable_quarantine(area, view);
    }
    let found = window(of_area(unread), Section::Summary, WIDE);
    assert!(!shows(&found, words::SUMMARY_NOTHING));
    assert_shows(&found, &["Sin datos · repaso "]);
}

#[test]
fn a_scan_asked_while_files_arrive_waits_and_says_so() {
    let (env, spy) = spied(Spy::new());
    spy.inner.set_arriving(true);
    let mut a = Antivirus::new();
    let offered = keys(&page(&a, &env, NARROW));
    assert!(offered.contains(&Antivirus::quick_key()));
    assert!(offered.contains(&Antivirus::pick_key()));
    let waits = said(words::SCAN_WAITS.to_owned(), false);
    assert_eq!(press(&mut a, &env, Antivirus::quick_key()), waits);
    assert_eq!(
        press(&mut a, &env, Antivirus::quick_key()),
        Outcome::Failed(words::BUSY.to_owned())
    );
    let _ = spy.inner.scan_stop();
    assert_eq!(choose(&mut a, &env, PICK_SCAN, "/home/user/Juegos"), waits);
    spy.inner.set_arriving(false);
    assert!(!keys(&page(&a, &env, NARROW)).contains(&Antivirus::quick_key()));
}

#[test]
fn a_section_action_keeps_the_label_gap_above_its_card() {
    use celestina_app::controls::testing::{laid_out, rect_of};
    let env = preview();
    let a = Antivirus::new();
    let size = WIDE;
    let tree = laid_out(page(&a, &env, size), size);
    let button = rect_of(&tree, Antivirus::add_key());
    let card = rect_of(&tree, super::rows::key("watched-card", 0));
    let gap = celestina_tokens::generated::control::SECTION_LABEL_GAP_BELOW;
    let space = card.y - (button.y + button.h);
    assert!(space >= gap - 0.5, "{space} px under the button");
}
