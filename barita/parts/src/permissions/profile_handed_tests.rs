//! Permisos: tests of what a profile's application was handed: the section's states, «Retirar»,
//! its notices and the refresh.
// language-contract: product-copy

use celestina_ui::{TextFit, View, ViewKind};
use std::sync::{Arc, Mutex, PoisonError};

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaView, CallError, Effect, FakeSource, Handed,
    HandedItem, HandedKind, Link, PathMode, Reason, ResultStatus, Source,
};
use celestina_ui::{Key, UiEvent};

use super::{
    list::Target,
    profile_handed::{
        said as notice, withdraw_all_key, withdraw_key, Sent, NOTICE_CHARS, REFRESH_EVERY,
        SLOW_AFTER,
    },
    tests::{
        click, dialog_texts, drive, env_of, find, focusable, has, page, page_texts, select, WIDE,
    },
    Outcome, Permissions,
};
use crate::{copy_profiles as words, source::Env};

/// The preview's fake, which the test keeps a hand on and whose calls it can see or replace.
#[derive(Clone)]
struct Portal {
    fake: Arc<FakeSource>,
    acts: Arc<Mutex<Vec<Vec<Action>>>>,
    answer: Option<ActionResult>,
    old: bool,
    broken: bool,
}

impl Portal {
    fn new() -> Portal {
        Portal {
            fake: Arc::new(FakeSource::preview()),
            acts: Arc::default(),
            answer: None,
            old: false,
            broken: false,
        }
    }

    fn sent(&self) -> Vec<Vec<Action>> {
        self.acts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Source for Portal {
    fn link(&self) -> Link {
        self.fake.link()
    }

    fn actions(&self) -> Vec<ActionKind> {
        self.fake.actions()
    }

    fn area(&self, area: Area) -> AreaView {
        self.fake.area(area)
    }

    fn handed(&self, name: &str) -> Result<Handed, CallError> {
        if self.old {
            return Err(CallError::Incompatible);
        }
        if self.broken {
            return Err(CallError::Unexpected);
        }
        self.fake.handed(name)
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.acts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(actions.to_vec());
        match &self.answer {
            Some(answer) => Ok(answer.clone()),
            None => self.fake.act(actions, dry_run),
        }
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.fake.undo(id)
    }
}

fn shown(env: &Env, name: &str) -> Permissions {
    let mut p = Permissions::new();
    select(&mut p, env, Target::Profile(name.to_owned()));
    p
}

/// A frame and the workers it starts, answered at once.
fn frame(p: &mut Permissions, env: &Env) {
    p.watch_handed(env, false);
    if let Some(job) = p.take_handed() {
        p.handed(job.run());
    }
}

fn read(env: &Env, name: &str) -> Permissions {
    let mut p = shown(env, name);
    frame(&mut p, env);
    p
}

fn title() -> String {
    words::HANDED.to_uppercase()
}

/// The sizes of the plan: the approved preview's and the narrow window.
const SIZES: [(f32, f32); 2] = [(1000.0, 680.0), (640.0, 420.0)];
const PDF: &str = "~/Descargas/factura-2026-11.pdf";
const NOTES: &str = "Qm_7-bZ2";

fn item(id: &str, path: &str) -> HandedItem {
    HandedItem {
        id: id.to_owned(),
        path: path.to_owned(),
        kind: HandedKind::File,
        mode: PathMode::Ro,
        missing: false,
    }
}

fn said(outcome: Outcome) -> String {
    match outcome {
        Outcome::Said { text, undoable } => {
            assert!(!undoable, "a withdrawal cannot be undone");
            text
        }
        Outcome::Quiet => unreachable!("the withdrawal said nothing"),
    }
}

#[test]
fn the_list_has_its_rows_and_buttons_at_both_sizes() {
    let env = env_of(Portal::new());
    let p = read(&env, "obsidian");
    for size in SIZES {
        let view = page(&p, &env, size);
        let mut keys = Vec::new();
        focusable(&view, &mut keys);
        for key in [withdraw_key(NOTES), withdraw_all_key()] {
            assert!(keys.contains(&key), "{key:?} at {size:?}");
        }
        let notes = find(&view, withdraw_key(NOTES)).and_then(|b| b.label.clone());
        assert!(
            format!("{notes:?}").contains("Retirar ~/Notas"),
            "{notes:?}"
        );
    }
    let found = page_texts(&p, &env);
    for text in [
        title().as_str(),
        words::HANDED_WHEN,
        "~/Notas",
        "carpeta · lectura y escritura",
        "archivo · lectura y escritura",
    ] {
        assert!(has(&found, text), "{text:?} {found:#?}");
    }
}

#[test]
fn a_very_long_path_loses_its_middle_and_keeps_its_name_whole() {
    let portal = Portal::new();
    let long = format!("/home/user/{}/final.pdf", "carpeta/".repeat(40));
    portal.fake.set_handed("obsidian", vec![item("a", &long)]);
    let env = env_of(portal);
    let p = read(&env, "obsidian");
    let view = page(&p, &env, SIZES[0]);
    let label = find(&view, withdraw_key("a")).and_then(|b| b.label.clone());
    assert!(format!("{label:?}").contains(&"carpeta/".repeat(40)));
    // The whole path reaches the view; the layout cuts its middle at two lines.
    assert_eq!(
        fit_of(&view, "/final.pdf"),
        Some(TextFit::WrapMiddle { max_lines: 2 })
    );
}

/// The fit of the first text of `view` that ends in `end`.
fn fit_of(view: &View, end: &str) -> Option<TextFit> {
    match &view.kind {
        ViewKind::Text { text, fit, .. } if text.ends_with(end) => Some(*fit),
        _ => view.children.iter().find_map(|child| fit_of(child, end)),
    }
}

#[test]
fn a_file_says_read_only_and_a_lost_one_that_it_is_gone() {
    let portal = Portal::new();
    let mut lost = item("b", "/home/user/viejo\n.txt");
    lost.missing = true;
    portal
        .fake
        .set_handed("obsidian", vec![item("a", "/home/user/a.pdf"), lost]);
    let env = env_of(portal);
    let found = page_texts(&read(&env, "obsidian"), &env);
    assert!(has(&found, "archivo · solo lectura"), "{found:#?}");
    assert!(has(&found, words::HANDED_GONE));
    assert!(has(&found, "~/viejo\u{fffd}.txt"), "{found:#?}");
}

#[test]
fn one_document_has_no_withdraw_all_and_the_rest_are_counted() {
    let portal = Portal::new();
    portal
        .fake
        .set_handed("obsidian", vec![item("a", "/home/user/a")]);
    let env = env_of(portal.clone());
    let view = page(&read(&env, "obsidian"), &env, WIDE);
    assert!(find(&view, withdraw_all_key()).is_none());
    let many = (0..258)
        .map(|n| item(&format!("d{n}"), &format!("/home/user/{n:03}")))
        .collect();
    portal.fake.set_handed("obsidian", many);
    let found = page_texts(&read(&env, "obsidian"), &env);
    assert!(has(&found, &words::handed_more(2)));
}

#[test]
fn none_silent_old_and_broken_read_as_they_are() {
    let portal = Portal::new();
    let env = env_of(portal.clone());
    for size in SIZES {
        let view = page(&read(&env, "mpv"), &env, size);
        assert!(super::tests::texts_of(&view).contains(&words::HANDED_NONE.to_owned()));
    }
    portal.fake.set_portal_silent(true);
    for size in SIZES {
        let view = page(&read(&env, "obsidian"), &env, size);
        assert!(super::tests::texts_of(&view).contains(&words::HANDED_SILENT.to_owned()));
    }
    let older = env_of(Portal {
        old: true,
        ..Portal::new()
    });
    let mut p = read(&older, "obsidian");
    assert!(!has(&page_texts(&p, &older), &title()));
    let _ = p.take_handed_timer();
    frame(&mut p, &older);
    assert_eq!(p.take_handed_timer(), None, "an old Calisto is not polled");

    let mut p = shown(&env, "gimp");
    p.watch_handed(&env, false);
    assert!(
        p.take_handed().is_none(),
        "a broken file is not asked about"
    );
}

#[test]
fn the_first_read_draws_nothing_until_it_is_slow() {
    let env = env_of(Portal::new());
    let mut p = shown(&env, "obsidian");
    p.watch_handed(&env, false);
    let (timer, after) = p.take_handed_timer().expect("a timer");
    assert_eq!(after, SLOW_AFTER);
    let job = p.take_handed().expect("a question");
    assert!(!has(&page_texts(&p, &env), &title()));
    p.handed_timer(timer);
    for size in SIZES {
        let view = page(&p, &env, size);
        assert!(super::tests::texts_of(&view).contains(&words::HANDED_LOADING.to_owned()));
    }
    p.handed(job.run());
    assert!(has(&page_texts(&p, &env), "~/Notas"));
    assert_eq!(
        p.take_handed_timer().map(|(_, after)| after),
        Some(REFRESH_EVERY)
    );
}

#[test]
fn a_late_answer_for_another_profile_is_dropped() {
    let env = env_of(Portal::new());
    let mut p = shown(&env, "obsidian");
    p.watch_handed(&env, false);
    let late = p.take_handed().expect("a question");
    select(&mut p, &env, Target::Profile("mpv".to_owned()));
    p.watch_handed(&env, false);
    assert!(p.take_handed().is_none(), "one question in flight");
    p.handed(late.run());
    assert!(!has(&page_texts(&p, &env), "~/Notas"));
    frame(&mut p, &env);
    assert!(has(&page_texts(&p, &env), words::HANDED_NONE));
}

#[test]
fn the_timer_alone_asks_again_and_an_old_one_does_not() {
    let env = env_of(Portal::new());
    let mut p = read(&env, "obsidian");
    let (timer, _) = p.take_handed_timer().expect("a timer");
    p.handed_timer(timer - 1);
    p.watch_handed(&env, false);
    assert!(p.take_handed().is_none(), "an old timer");
    p.handed_timer(timer);
    p.watch_handed(&env, false);
    assert!(p.take_handed().is_some(), "the refresh");
}

#[test]
fn a_calisto_that_comes_back_newer_is_asked_again() {
    let older = env_of(Portal {
        old: true,
        ..Portal::new()
    });
    let mut p = read(&older, "obsidian");
    assert!(!has(&page_texts(&p, &older), &title()));
    p.link_changed(&env_of(FakeSource::preview().with_link(Link::Absent)));
    let newer = env_of(Portal::new());
    frame(&mut p, &newer);
    assert!(has(&page_texts(&p, &newer), "~/Notas"));
}

#[test]
fn a_list_read_before_the_withdrawal_does_not_bring_the_row_back() {
    let portal = Portal::new();
    let env = env_of(portal.clone());
    let mut p = read(&env, "obsidian");
    let (timer, _) = p.take_handed_timer().expect("a timer");
    p.handed_timer(timer);
    p.watch_handed(&env, false);
    portal
        .fake
        .set_handed("obsidian", vec![item("early", "/home/user/antes")]);
    let before = p.take_handed().expect("a refresh").run();
    drive(&mut p, &env, &click(withdraw_key(NOTES)));
    p.handed(before);
    assert!(
        find(&page(&p, &env, WIDE), withdraw_key("early")).is_none(),
        "the answer is older than the withdrawal"
    );
}

#[test]
fn a_first_read_that_fails_says_so_and_a_later_one_keeps_the_list() {
    let broken = env_of(Portal {
        broken: true,
        ..Portal::new()
    });
    let mut p = read(&broken, "obsidian");
    assert!(has(&page_texts(&p, &broken), words::HANDED_UNREAD));
    let (timer, after) = p.take_handed_timer().expect("another try");
    assert_eq!(after, REFRESH_EVERY);
    let env = env_of(Portal::new());
    p.handed_timer(timer);
    frame(&mut p, &env);
    assert!(has(&page_texts(&p, &env), PDF));
    let (timer, _) = p.take_handed_timer().expect("a timer");
    p.handed_timer(timer);
    frame(&mut p, &broken);
    assert!(has(&page_texts(&p, &env), PDF));
}

#[test]
fn the_notice_of_an_open_app_fits_whole() {
    let effect = |path: &str| Effect::Handed {
        profile: "x".to_owned(),
        path: path.to_owned(),
        mode: PathMode::Rw,
    };
    let sent = Sent {
        running: true,
        home: Some("/home/user".to_owned()),
    };
    let long = effect("/home/user/Documentos/Trabajo y otras cosas/Un nombre bastante largo.pdf");
    let many = vec![long.clone(); 256];
    for name in ["mpv", "Un cuaderno con un nombre muy largo"] {
        for effects in [&many[..1], &many] {
            let text = notice(name, effects, &sent);
            assert!(text.ends_with(words::HANDED_STILL_OPEN), "{text}");
            assert!(text.chars().count() <= NOTICE_CHARS, "{text}");
        }
    }
    assert!(notice("mpv", &[long], &sent).contains(".pdf."));
}

#[test]
fn the_notice_writes_only_the_persons_home_as_a_tilde() {
    let sent = Sent {
        running: false,
        home: Some("/home/user".to_owned()),
    };
    let of = |path: &str| {
        let effect = Effect::Handed {
            profile: "mpv".to_owned(),
            path: path.to_owned(),
            mode: PathMode::Ro,
        };
        notice("mpv", &[effect], &sent)
    };
    assert_eq!(of("/home/user/x"), "mpv: ya no ve ~/x");
    assert_eq!(of("/home/otra/x"), "mpv: ya no ve /home/otra/x");
}

#[test]
fn a_refresh_keeps_the_rows_and_stops_off_screen() {
    let portal = Portal::new();
    let env = env_of(portal.clone());
    let mut p = read(&env, "obsidian");
    let keys = |p: &Permissions| {
        let mut out: Vec<Key> = Vec::new();
        focusable(&page(p, &env, WIDE), &mut out);
        out
    };
    let before = keys(&p);
    let (timer, _) = p.take_handed_timer().expect("a timer");
    frame(&mut p, &env);
    assert_eq!(p.take_handed_timer(), None, "nothing until the timer");
    p.handed_timer(timer);

    // The narrow window back on the list, then a dialog: nothing is asked.
    select(&mut p, &env, Target::Profile("obsidian".to_owned()));
    p.handle(&click(super::editor::back_key()), &env, None);
    p.watch_handed(&env, false);
    assert!(p.take_handed().is_none());
    select(&mut p, &env, Target::Profile("obsidian".to_owned()));
    p.handle(&click(super::profile::remove_key()), &env, None);
    p.watch_handed(&env, true);
    assert!(p.take_handed().is_none());
    p.handle(&click(super::dialogs::cancel_key()), &env, None);

    p.watch_handed(&env, true);
    let job = p.take_handed().expect("a refresh");
    assert_eq!(keys(&p), before, "the rows stay while it asks");
    p.handed(job.run());
    assert_eq!(keys(&p), before);
}

#[test]
fn withdrawing_one_sends_that_id_and_reads_again() {
    let portal = Portal::new();
    let env = env_of(portal.clone());
    let mut p = read(&env, "obsidian");
    let outcome = drive(&mut p, &env, &UiEvent::Activate(withdraw_key(NOTES)));
    assert_eq!(said(outcome), "Obsidian: ya no ve ~/Notas");
    assert_eq!(
        portal.sent(),
        vec![vec![Action::HandedWithdraw {
            name: "obsidian".to_owned(),
            ids: Some(vec![NOTES.to_owned()]),
        }]]
    );
    assert!(p.dialog().is_none());
    frame(&mut p, &env);
    // «~/Notas» is also a folder of the profile, so the row is looked for by its button.
    assert!(find(&page(&p, &env, WIDE), withdraw_key(NOTES)).is_none());
    let found = page_texts(&p, &env);
    assert!(has(&found, PDF), "{found:#?}");
}

#[test]
fn withdrawing_all_sends_no_ids_and_an_open_app_is_said() {
    let portal = Portal::new();
    portal.fake.set_handed(
        "mpv",
        vec![item("a", "/home/user/a"), item("b", "/home/user/b")],
    );
    let env = env_of(portal.clone());
    let mut p = read(&env, "mpv");
    let outcome = drive(&mut p, &env, &click(withdraw_all_key()));
    assert_eq!(
        said(outcome),
        format!("mpv: retirados 2 accesos{}", words::HANDED_STILL_OPEN)
    );
    assert!(matches!(
        portal.sent()[0].as_slice(),
        [Action::HandedWithdraw { ids: None, .. }]
    ));
}

#[test]
fn a_withdrawal_that_stops_halfway_says_how_far_it_got() {
    let mut portal = Portal::new();
    portal.answer = Some(ActionResult {
        status: ResultStatus::Failed,
        dry_run: false,
        undo_id: None,
        reason: Some(Reason::Bus),
        protected_by: Vec::new(),
        warnings: Vec::new(),
        effects: vec![Effect::Handed {
            profile: "obsidian".to_owned(),
            path: "/home/user/Notas".to_owned(),
            mode: PathMode::Rw,
        }],
        job: None,
    });
    let env = env_of(portal);
    let mut p = read(&env, "obsidian");
    assert_eq!(
        drive(&mut p, &env, &click(withdraw_all_key())),
        Outcome::Quiet
    );
    let found = dialog_texts(&p, &env);
    assert!(
        has(&found, &words::handed_partial("Obsidian", 1)),
        "{found:#?}"
    );
}

#[test]
fn a_withdrawal_the_portal_does_not_answer_is_unconfirmed() {
    let portal = Portal::new();
    let env = env_of(portal.clone());
    let mut p = read(&env, "obsidian");
    portal.fake.set_portal_silent(true);
    drive(&mut p, &env, &click(withdraw_key(NOTES)));
    assert!(has(
        &dialog_texts(&p, &env),
        &words::handed_partial("Obsidian", 0)
    ));
}

#[test]
fn a_read_only_link_lists_with_the_buttons_off() {
    let env = env_of(FakeSource::preview().with_link(Link::ReadOnly));
    let p = read(&env, "obsidian");
    let view = page(&p, &env, WIDE);
    let mut keys = Vec::new();
    focusable(&view, &mut keys);
    assert!(has(&page_texts(&p, &env), "~/Notas"));
    assert!(!keys.contains(&withdraw_key(NOTES)));
    assert!(find(&view, withdraw_key(NOTES)).is_some());
}

#[test]
fn an_unconfirmed_withdrawal_claims_neither_outcome() {
    let mut portal = Portal::new();
    portal.answer = Some(ActionResult {
        status: ResultStatus::Failed,
        dry_run: false,
        undo_id: None,
        reason: Some(Reason::Bus),
        protected_by: Vec::new(),
        warnings: Vec::new(),
        effects: Vec::new(),
        job: None,
    });
    let env = env_of(portal);
    let mut p = read(&env, "obsidian");
    drive(&mut p, &env, &click(withdraw_key(NOTES)));
    let text = dialog_texts(&p, &env).join("\n");
    assert!(text.contains("no se pudo confirmar"), "{text}");
    assert!(!text.contains("no se retiró"), "{text}");
}
