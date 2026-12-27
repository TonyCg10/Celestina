//! Antivirus: tests of the quarantine tab, the restore dialog, each call's words, and the page
//! with the scanner off, missing or unreadable. Only the fake: no file is moved.
// language-contract: product-copy

use std::time::Instant;

use calisto_client::{
    proto::{EngineItem, Item, QuarantineEntry, QuarantineItem, QuarantineState, Reason},
    Action, ActionResult, Area, AreaState, AreaView, Effect, ResultStatus, Source,
};
use celestina_app::{
    controls::{segment_key, testing::rect_of},
    App, View,
};
use celestina_paint::{TextStyle, Theme};
use celestina_ui::{Key, Tree};

use super::{
    cancel_key, never_key, ok_key,
    testing::{
        assert_shows, clean, held, keys, missing, of_area, off, page, press, preview, said, shows,
        spied, surface, texts_of, undo, unreadable_quarantine, window, Call, Spy, NARROW, WIDE,
    },
    Antivirus, Job, Outcome, Tab,
};
use crate::{
    app::{Barita, Section},
    copy::{self, antivirus as words},
    source::Env,
};

const ID: &str = "q-000001";
const DEST: &str = "~/Descargas/eicar.com";

fn on_tab() -> Antivirus {
    let mut a = Antivirus::new();
    a.show(Tab::Quarantine);
    a
}

fn run(a: &mut Antivirus, job: Option<Job>) -> Outcome {
    match job {
        Some(job) => a.settle(job.run()),
        None => Outcome::Quiet,
    }
}

fn dialog(a: &Antivirus, env: &Env, size: (f32, f32)) -> View {
    surface(size, |cx| {
        a.modal(env, cx).unwrap_or_else(|| unreachable!("a dialog"))
    })
}

/// Presses «Devolver…» and hands back the dry run, not yet answered.
fn ask(a: &mut Antivirus, env: &Env) -> Option<Job> {
    let handled = a.handle(&click(Antivirus::restore_key()), env);
    assert_eq!(handled.focus, Some(cancel_key()));
    handled.job
}

fn open(a: &mut Antivirus, env: &Env) {
    let job = ask(a, env);
    assert_eq!(run(a, job), Outcome::Quiet);
}

fn click(key: Key) -> celestina_app::UiEvent {
    celestina_app::UiEvent::Click(key)
}

fn restore(allow: bool) -> Action {
    Action::QuarantineRestore {
        id: ID.to_owned(),
        allow,
    }
}

fn can_confirm(a: &Antivirus, env: &Env) -> bool {
    keys(&dialog(a, env, WIDE)).contains(&ok_key())
}

fn patch(area: Area, view: &mut AreaView, change: fn(&mut QuarantineEntry)) {
    if area == Area::Quarantine {
        for item in &mut view.items {
            if let Item::Quarantine(QuarantineItem::Entry(entry)) = item {
                change(entry);
            }
        }
    }
}

fn gone(area: Area, view: &mut AreaView) {
    patch(area, view, |e| e.state = QuarantineState::Gone);
}

fn noted(area: Area, view: &mut AreaView) {
    patch(area, view, |e| {
        e.reason = Some("copied across filesystems".to_owned());
    });
}

fn held_noted(area: Area, view: &mut AreaView) {
    held(area, view);
    noted(area, view);
}

fn other_signature(area: Area, view: &mut AreaView) {
    patch(area, view, |e| {
        e.signature = "eicar-test-signature".to_owned();
    });
}

#[test]
fn the_picked_file_shows_its_facts_at_both_sizes() {
    let env = preview();
    for size in [WIDE, NARROW] {
        let view = page(&on_tab(), &env, size);
        assert_shows(
            &texts_of(&view),
            &[
                "eicar.com · archivo de prueba",
                "Estaba en ~/Descargas/eicar.com",
                "ClamAV reconoce «Eicar-Test-Signature» · al llegar · 24 dic, 21:44",
                "68 B · SHA-256 275a021bbfb6489e…",
                "Ahora en ~/.local/share/calisto/quarantine/q-000001",
                words::RETURN_ASK,
                "«Eicar-Test-Signature» · de ~/Descargas",
                "NO VOLVER A AVISAR",
                "NX.Optimizer.3.2.0.AppImage",
                words::REVOKE,
                words::QUARANTINE_HINT,
            ],
        );
        let found = keys(&view);
        for key in [
            segment_key(&Antivirus::tabs_key(), 0),
            Antivirus::entry_key(ID),
            Antivirus::restore_key(),
        ] {
            assert!(found.contains(&key), "{key:?}");
        }
    }
    let found = texts_of(&page(&on_tab(), &of_area(other_signature), WIDE));
    assert!(!shows(&found, words::TEST_FILE));
    let found = texts_of(&page(&on_tab(), &of_area(noted), WIDE));
    assert_shows(&found, &["Calisto dice: copied across filesystems"]);
}

#[test]
fn a_held_file_says_it_is_in_place_and_moves_on_request() {
    for size in [WIDE, NARROW] {
        let view = page(&on_tab(), &of_area(held_noted), size);
        let found = texts_of(&view);
        assert_shows(
            &found,
            &[
                words::NOT_MOVED,
                words::HELD_TEXT,
                "Calisto dice: copied across filesystems",
                words::MOVE,
            ],
        );
        assert!(!shows(&found, "Ahora en"));
        assert!(!shows(&found, words::RETURN_ASK));
        assert!(keys(&view).contains(&Antivirus::move_key()));
    }
    // The fake's item is not really held, so the move is refused, in the move's words.
    let env = of_area(held);
    let mut a = on_tab();
    assert_eq!(
        press(&mut a, &env, Antivirus::move_key()),
        Outcome::Failed(words::MOVE_GONE.to_owned())
    );
    // A file that is in quarantine has no move.
    let (env, spy) = spied(Spy::new());
    assert!(a.handle(&click(Antivirus::move_key()), &env).job.is_none());
    assert!(spy.calls().is_empty());
}

/// The fake's item is not really held, so the answer of a move that works is written here.
fn moved(result: &mut ActionResult) {
    result.status = ResultStatus::Applied;
    result.reason = None;
    result.undo_id = Some("j-000099".to_owned());
}

#[test]
fn a_move_that_works_says_so_without_an_undo() {
    let (env, spy) = spied(Spy {
        area: held,
        acted: moved,
        ..Spy::new()
    });
    let mut a = on_tab();
    let outcome = press(&mut a, &env, Antivirus::move_key());
    assert_eq!(outcome, said(words::moved("eicar.com"), false));
    assert_eq!(
        spy.calls(),
        [Call::Act(vec![Action::QuarantineMove {
            id: ID.to_owned()
        }])]
    );
}

#[test]
fn a_file_that_is_gone_has_no_button_and_is_not_counted() {
    for size in [WIDE, NARROW] {
        let env = of_area(gone);
        assert_eq!(Antivirus::count(&env), 0);
        let view = page(&on_tab(), &env, size);
        let found = texts_of(&view);
        assert_shows(&found, &[words::GONE, words::GONE_TEXT]);
        assert!(!shows(&found, "Ahora en"));
        let found = keys(&view);
        assert!(!found.contains(&Antivirus::restore_key()));
        assert!(!found.contains(&Antivirus::move_key()));
    }
}

#[test]
fn an_empty_quarantine_has_its_card() {
    for size in [WIDE, NARROW] {
        let found = texts_of(&page(&on_tab(), &of_area(clean), size));
        assert_shows(
            &found,
            &[words::NOTHING_IN_QUARANTINE, words::QUARANTINE_EMPTY_TEXT],
        );
        assert!(!shows(&found, "EN CUARENTENA"));
    }
}

#[test]
fn dropping_an_exemption_sends_its_hash_and_signature() {
    let (env, spy) = spied(Spy::new());
    let mut a = on_tab();
    let sha = "9c1f5b8d2a76c0f3e91d4a68b27c5e03f9a1d84b6c27e5f0a39d1b76c82ae04a";
    let signature = "Unix.Packed.Generic-0000000";
    let key = Antivirus::revoke_key(&format!("allow:{sha}:{signature}"));
    assert!(keys(&page(&a, &env, NARROW)).contains(&key));
    assert_eq!(
        press(&mut a, &env, key),
        said(words::revoked("NX.Optimizer.3.2.0.AppImage"), false)
    );
    assert_eq!(
        spy.calls(),
        [Call::Act(vec![Action::ScanAllowRevoke {
            sha256: sha.to_owned(),
            signature: signature.to_owned(),
        }])]
    );
    assert!(!shows(
        &texts_of(&page(&a, &env, WIDE)),
        "NO VOLVER A AVISAR"
    ));
}

#[test]
fn the_dialog_waits_for_calisto_before_it_can_confirm() {
    for size in [WIDE, NARROW] {
        let (env, spy) = spied(Spy::new());
        let mut a = on_tab();
        let job = ask(&mut a, &env);
        let view = dialog(&a, &env, size);
        let found = texts_of(&view);
        assert_shows(
            &found,
            &[
                "¿Devolver eicar.com a ~/Descargas?",
                "ClamAV reconoce en él «Eicar-Test-Signature»",
                words::ASKING,
                words::NEVER_AGAIN,
                words::NEVER_AGAIN_SUB,
                words::CANCEL,
                words::RETURN,
            ],
        );
        assert!(!found.iter().any(|t| t == DEST));
        assert_eq!(keys(&view), [never_key(), cancel_key()]);
        assert!(a.handle(&click(ok_key()), &env).job.is_none());

        run(&mut a, job);
        let view = dialog(&a, &env, size);
        let found = texts_of(&view);
        assert!(found.iter().any(|t| t == DEST), "{found:#?}");
        assert!(!shows(&found, "Ya hay otro archivo"));
        assert_eq!(keys(&view), [never_key(), cancel_key(), ok_key()]);
        assert_eq!(spy.calls(), [Call::Dry(vec![restore(true)])]);
    }
}

#[test]
fn what_is_confirmed_is_the_id_and_the_switch_on_screen() {
    for flips in [0, 1, 2] {
        let allow = flips != 1;
        let (env, spy) = spied(Spy::new());
        let mut a = on_tab();
        open(&mut a, &env);
        for _ in 0..flips {
            let handled = a.handle(&click(never_key()), &env);
            assert!(!can_confirm(&a, &env), "the switch asks again");
            assert_shows(&texts_of(&dialog(&a, &env, WIDE)), &[DEST]);
            run(&mut a, handled.job);
        }
        assert_eq!(
            press(&mut a, &env, ok_key()),
            said("eicar.com devuelto a Descargas".to_owned(), true)
        );
        let mut calls: Vec<Call> = (0..=flips)
            .map(|flip| Call::Dry(vec![restore(flip % 2 == 0)]))
            .collect();
        calls.push(Call::Act(vec![restore(allow)]));
        assert_eq!(spy.calls(), calls);
        assert!(!a.dialog_open());
    }
}

#[test]
fn a_restore_is_undone_from_the_notice() {
    let env = preview();
    let mut a = on_tab();
    open(&mut a, &env);
    press(&mut a, &env, ok_key());
    assert_eq!(Antivirus::count(&env), 0);
    assert_eq!(
        undo(&mut a, &env),
        said(copy::drift::UNDONE.to_owned(), false)
    );
    assert_eq!(Antivirus::count(&env), 1);
    // Only once.
    assert_eq!(undo(&mut a, &env), Outcome::Quiet);
}

#[test]
fn a_taken_place_is_warned_of_from_the_dry_run() {
    for size in [WIDE, NARROW] {
        let (env, spy) = spied(Spy::new());
        spy.inner.set_occupied("/home/user/Descargas/eicar.com");
        let mut a = on_tab();
        open(&mut a, &env);
        assert_shows(
            &texts_of(&dialog(&a, &env, size)),
            &[
                "~/Descargas/eicar (devuelto).com",
                "Ya hay otro archivo llamado eicar.com ahí.",
            ],
        );
    }
}

#[test]
fn the_notice_names_where_the_file_really_went() {
    let (env, spy) = spied(Spy::new());
    let mut a = on_tab();
    open(&mut a, &env);
    // Another file takes the place after the dry run.
    spy.inner.set_occupied("/home/user/Descargas/eicar.com");
    assert_eq!(
        press(&mut a, &env, ok_key()),
        said("eicar (devuelto).com devuelto a Descargas".to_owned(), true)
    );
}

#[test]
fn an_older_dry_run_is_dropped() {
    let env = preview();
    let mut a = on_tab();
    let first = ask(&mut a, &env);
    a.handle(&click(cancel_key()), &env);
    let second = ask(&mut a, &env);
    run(&mut a, first);
    assert_shows(&texts_of(&dialog(&a, &env, WIDE)), &[words::ASKING]);
    assert!(!can_confirm(&a, &env));
    run(&mut a, second);
    assert!(can_confirm(&a, &env));
}

fn refused_io(result: &mut ActionResult) {
    result.status = ResultStatus::Refused;
    result.reason = Some(Reason::Io);
    result.effects.clear();
}

fn silent(result: &mut ActionResult) {
    result.effects.clear();
}

#[test]
fn a_refused_dry_run_says_why_and_cannot_be_confirmed() {
    for (dry, why) in [
        (refused_io as fn(&mut ActionResult), words::RESTORE_IO),
        (silent, words::NO_DESTINATION),
    ] {
        let (env, spy) = spied(Spy { dry, ..Spy::new() });
        let mut a = on_tab();
        open(&mut a, &env);
        assert_shows(&texts_of(&dialog(&a, &env, WIDE)), &[why]);
        assert!(!can_confirm(&a, &env));
        assert!(a.handle(&click(ok_key()), &env).job.is_none());
        assert_eq!(spy.calls().len(), 1);
    }
}

#[test]
fn a_file_that_left_while_the_dialog_was_open_cannot_be_confirmed() {
    let (env, spy) = spied(Spy::new());
    let mut a = on_tab();
    open(&mut a, &env);
    let _ = spy.inner.act(&[restore(false)], false);
    assert_shows(
        &texts_of(&dialog(&a, &env, WIDE)),
        &[words::LEFT_QUARANTINE],
    );
    assert!(!can_confirm(&a, &env));
    assert!(a.handle(&click(ok_key()), &env).job.is_none());
    let handled = a.dismiss(&env);
    assert_eq!(handled.focus, None);
}

#[test]
fn escape_and_cancel_close_and_give_the_focus_back() {
    let (env, spy) = spied(Spy::new());
    let mut a = on_tab();
    open(&mut a, &env);
    // Escape and the scrim reach the page as a dismissal.
    let handled = a.dismiss(&env);
    assert!(handled.taken && !a.dialog_open());
    assert_eq!(handled.focus, Some(Antivirus::restore_key()));
    assert!(!a.dismiss(&env).taken);
    open(&mut a, &env);
    let handled = a.handle(&click(cancel_key()), &env);
    assert!(!a.dialog_open());
    assert_eq!(handled.focus, Some(Antivirus::restore_key()));
    assert!(spy.calls().iter().all(|c| matches!(c, Call::Dry(_))));
}

#[test]
fn the_window_shows_the_dialog_and_leaving_the_page_closes_it() {
    for size in [WIDE, NARROW] {
        let env = preview();
        let mut app = Barita::new(env.clone());
        app.open_quarantine();
        assert_eq!(app.section(), Section::Antivirus);
        assert_eq!(app.antivirus_page().tab(), Tab::Quarantine);
        let _ = app
            .antivirus_page()
            .handle(&click(Antivirus::restore_key()), &env);
        let view = surface(size, |cx| {
            app.modal(cx).unwrap_or_else(|| unreachable!("a dialog"))
        });
        assert_shows(&texts_of(&view), &[words::NEVER_AGAIN]);
        app.select(Section::Summary);
        assert!(!app.antivirus_page().dialog_open());
    }
}

const FAILURES: [(ResultStatus, Option<Reason>); 7] = [
    (ResultStatus::Refused, Some(Reason::ChangedSince)),
    (ResultStatus::Refused, Some(Reason::InvalidTarget)),
    (ResultStatus::Failed, Some(Reason::Io)),
    (ResultStatus::Refused, Some(Reason::Busy)),
    (ResultStatus::Refused, Some(Reason::Disabled)),
    (ResultStatus::Denied, None),
    (ResultStatus::Failed, None),
];

#[test]
fn each_call_has_its_own_refusals_and_never_claims_it_worked() {
    let restore_words = [
        words::RESTORE_CHANGED,
        words::RESTORE_GONE,
        words::RESTORE_IO,
        words::RESTORE_BUSY,
        words::RESTORE_DISABLED,
        words::RESTORE_DENIED,
        words::RESTORE_FAILED,
    ];
    let revoke_words = [
        words::REVOKE_CHANGED,
        words::REVOKE_GONE,
        words::REVOKE_IO,
        words::REVOKE_BUSY,
        words::REVOKE_DISABLED,
        words::REVOKE_DENIED,
        words::REVOKE_FAILED,
    ];
    let undo_words = [
        words::UNDO_RESTORE_CHANGED,
        words::UNDO_RESTORE_GONE,
        words::UNDO_RESTORE_IO,
        words::UNDO_RESTORE_BUSY,
        words::UNDO_RESTORE_DISABLED,
        words::UNDO_RESTORE_DENIED,
        words::UNDO_RESTORE_FAILED,
    ];
    let allow = "allow:9c1f5b8d2a76c0f3e91d4a68b27c5e03f9a1d84b6c27e5f0a39d1b76c82ae04a:Unix.Packed.Generic-0000000";
    for (at, failure) in FAILURES.into_iter().enumerate() {
        let (env, spy) = spied(Spy::new());
        let mut a = on_tab();
        open(&mut a, &env);
        spy.inner.set_outcome(Some(failure.clone()));
        assert_eq!(
            press(&mut a, &env, ok_key()),
            Outcome::Failed(restore_words[at].to_owned())
        );
        spy.inner.set_outcome(Some(failure.clone()));
        assert_eq!(
            press(&mut a, &env, Antivirus::revoke_key(allow)),
            Outcome::Failed(revoke_words[at].to_owned())
        );

        open(&mut a, &env);
        press(&mut a, &env, ok_key());
        spy.inner.set_outcome(Some(failure));
        assert_eq!(
            undo(&mut a, &env),
            Outcome::Failed(undo_words[at].to_owned())
        );
    }
}

fn unavailable_scans(area: Area, view: &mut AreaView) {
    if area == Area::Scans {
        *view = AreaView {
            state: AreaState::Unavailable,
            revision: 1,
            items: Vec::new(),
            reason: Some("clamd socket refused".to_owned()),
        };
    }
}

#[test]
fn a_file_stays_in_reach_whatever_the_scanner_says() {
    type Case = (fn(&mut EngineItem), fn(Area, &mut AreaView), &'static str);
    let cases: [Case; 3] = [
        (off, |_, _| {}, words::OFF_TITLE),
        (missing, |_, _| {}, words::MISSING_TITLE),
        (
            |_| {},
            unavailable_scans,
            "Calisto dice: clamd socket refused",
        ),
    ];
    for size in [WIDE, NARROW] {
        for (engine, area, board) in cases {
            let (env, _) = spied(Spy {
                engine,
                area,
                ..Spy::new()
            });
            let found = window(env.clone(), Section::Antivirus, size);
            assert_shows(&found, &[board, words::TAB_SCAN, "Cuarentena · 1"]);
            let mut a = on_tab();
            assert_shows(
                &texts_of(&page(&a, &env, size)),
                &[words::RETURN_ASK, "eicar.com · archivo de prueba"],
            );
            open(&mut a, &env);
            assert!(can_confirm(&a, &env));
        }
    }
}

fn nothing_listed(area: Area, view: &mut AreaView) {
    unavailable_scans(area, view);
    if area == Area::Quarantine {
        view.items.clear();
    }
}

#[test]
fn an_unavailable_scanner_with_nothing_to_give_back_shows_calistos_reason() {
    for size in [WIDE, NARROW] {
        let found = window(of_area(nothing_listed), Section::Antivirus, size);
        assert_shows(
            &found,
            &[
                &copy::states::unreadable(copy::section::ANTIVIRUS),
                "Calisto dice: clamd socket refused",
            ],
        );
        assert!(!shows(&found, copy::states::NO_REASON));
        assert!(!shows(&found, words::TAB_SCAN));
    }
}

#[test]
fn an_unreadable_quarantine_shows_its_board_on_its_tab() {
    for size in [WIDE, NARROW] {
        for engine in [|_: &mut EngineItem| {}, off, missing] {
            let (env, _) = spied(Spy {
                engine,
                area: super::testing::unreadable_quarantine,
                ..Spy::new()
            });
            let found = texts_of(&page(&on_tab(), &env, size));
            assert_shows(&found, &["Calisto dice: cannot read the quarantine index"]);
            assert!(!shows(&found, words::NOTHING_IN_QUARANTINE));
            let mut app = Barita::new(env);
            app.select(Section::Antivirus);
            app.antivirus_page().show(Tab::Quarantine);
            let view = surface(size, |cx| app.view(cx));
            assert!(!shows(&texts_of(&view), words::NOTHING_IN_QUARANTINE));
        }
    }
}

#[test]
fn a_dialog_that_lost_calisto_says_so_and_asks_again() {
    let env = preview();
    let away = of_area(unreadable_quarantine);
    let mut a = on_tab();
    open(&mut a, &env);
    let late = a.handle(&click(never_key()), &env).job;
    assert!(a.renew(&away).job.is_none());
    let found = texts_of(&dialog(&a, &away, WIDE));
    assert_shows(&found, &[words::NO_ANSWER]);
    assert!(!shows(&found, words::LEFT_QUARANTINE));
    run(&mut a, late);
    assert!(!can_confirm(&a, &env), "the old answer is dropped");
    let again = a.renew(&env).job;
    assert!(again.is_some());
    run(&mut a, again);
    assert!(can_confirm(&a, &env));
    assert!(a.renew(&env).job.is_none(), "one question is enough");
}

#[test]
fn the_switch_moved_while_calisto_is_away_is_asked_when_it_returns() {
    let (env, spy) = spied(Spy::new());
    let away = of_area(unreadable_quarantine);
    let mut a = on_tab();
    open(&mut a, &env);
    a.renew(&away);
    assert!(a.handle(&click(never_key()), &away).job.is_none());
    assert_shows(&texts_of(&dialog(&a, &away, WIDE)), &[words::NO_ANSWER]);
    let again = a.renew(&env).job;
    run(&mut a, again);
    assert!(can_confirm(&a, &env));
    assert_eq!(spy.calls().last(), Some(&Call::Dry(vec![restore(false)])));
}

/// A glyph's width over its size in [`wrapped`].
const WIDE_GLYPH: f32 = 0.58;

/// Text that wraps in its room, a little wider than the suite's font.
fn wrapped(text: &str, style: &TextStyle, room: Option<f32>) -> (f32, f32) {
    let wide = text.chars().count() as f32 * style.size * WIDE_GLYPH;
    let room = room.unwrap_or(wide).max(1.0);
    let lines = (wide / room).ceil().max(1.0);
    (wide.min(room), lines * style.size * 1.25)
}

fn hostile(area: Area, view: &mut AreaView) {
    patch(area, view, |e| {
        e.name = format!("factura\u{202e}fdp\n{}.exe", "x".repeat(230));
        e.from = format!("/home/user/{}/{}", "carpeta larga ".repeat(40), e.name);
        e.signature = "Win.".repeat(100);
    });
}

#[test]
fn a_hostile_name_is_marked_and_leaves_the_buttons_in_the_window() {
    let (env, _) = spied(Spy {
        area: hostile,
        dry: |result| {
            for effect in &mut result.effects {
                if let Effect::Quarantine { to, .. } = effect {
                    *to = format!("/home/user/{}/\u{202e}\n.exe", "carpeta larga ".repeat(40));
                }
            }
        },
        ..Spy::new()
    });
    let mut a = on_tab();
    open(&mut a, &env);
    let found = texts_of(&dialog(&a, &env, NARROW));
    assert_shows(
        &found,
        &["factura\u{fffd}fdp\u{fffd}", ".exe", "Ya hay otro archivo"],
    );
    let drawn = texts_of(&page(&a, &env, NARROW));
    for text in found.iter().chain(&drawn) {
        assert!(!text.contains(['\u{202e}', '\n']), "{text:?}");
    }
    let mut tree = Tree::new(false, &Theme::dark());
    tree.apply(dialog(&a, &env, NARROW), Instant::now());
    tree.layout_measured(NARROW, wrapped);
    let body = rect_of(&tree, Key::indexed("barita-av-dialog", 0));
    let padding = 2.0 * Theme::dark().spacing.lg;
    assert!(body.h + padding <= NARROW.1, "{body:?}");
}
