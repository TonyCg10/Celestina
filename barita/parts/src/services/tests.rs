//! Inicio's unit card and row marks, on the preview's data in the real control surface.

use std::{sync::Arc, time::Instant};

use calisto_client::{Action, FakeSource, Scope};
use celestina_app::{
    controls::testing::{laid_out, texts},
    ControlSurface, SurfaceLook,
};
use celestina_paint::Theme;
use celestina_ui::{Key, Tree, View};

use super::{card, Services};
use crate::{
    clock::Zone,
    copy,
    source::{self, Env, Workers},
};

const WIDE: (f32, f32) = (1000.0, 680.0);
const NARROW: (f32, f32) = (640.0, 420.0);

fn env_of(source: FakeSource) -> Env {
    Env {
        source: Arc::new(source),
        workers: Workers::new(),
        zone: Zone::utc(),
    }
}

fn preview() -> Env {
    env_of(FakeSource::preview())
}

fn built(svc: &Services, env: &Env, size: (f32, f32)) -> View {
    let theme = Theme::dark();
    let make = || {
        let tree = Tree::new(true, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &tree, Instant::now(), |cx| svc.view(env, cx))
    };
    let _ = laid_out(make(), size);
    make()
}

fn page(svc: &Services, env: &Env, size: (f32, f32)) -> (View, Vec<String>) {
    let view = built(svc, env, size);
    let mut found = Vec::new();
    texts(&view, &mut found);
    (view, found)
}

fn on(key: &str) -> Services {
    let mut svc = Services::new();
    svc.selected = Some(key.to_owned());
    svc
}

fn find(view: &View, key: Key) -> Option<&View> {
    if view.key == key {
        return Some(view);
    }
    view.children.iter().find_map(|child| find(child, key))
}

fn focusable(view: &View, out: &mut Vec<Key>) {
    if view.focusable {
        out.push(view.key);
    }
    for child in &view.children {
        focusable(child, out);
    }
}

fn has(found: &[String], text: &str) -> bool {
    found.iter().any(|shown| shown == text)
}

#[track_caller]
fn assert_has(found: &[String], text: &str) {
    assert!(has(found, text), "no {text:?} in {found:#?}");
}

/// The buttons of the card that are there and on.
fn buttons(view: &View) -> (Vec<&'static str>, Vec<&'static str>) {
    let all = [
        ("disable", Services::disable_key()),
        ("mask", Services::mask_key()),
        ("stop", Services::stop_key()),
        ("undo", Services::undo_key()),
        ("hematita", Services::hematita_key()),
    ];
    let mut on = Vec::new();
    focusable(view, &mut Vec::new());
    let mut keys = Vec::new();
    focusable(view, &mut keys);
    let mut there = Vec::new();
    for (name, key) in all {
        if find(view, key).is_some() {
            there.push(name);
            if keys.contains(&key) {
                on.push(name);
            }
        }
    }
    (there, on)
}

const AVAHI: &str = "system:avahi-daemon.service";

fn disable_avahi(env: &Env) {
    let act = |unit: &str, stop: bool| {
        let (scope, unit) = (Scope::System, unit.to_owned());
        if stop {
            Action::UnitStop { scope, unit }
        } else {
            Action::UnitDisable { scope, unit }
        }
    };
    let result = env.source.act(
        &[
            act("avahi-daemon.service", false),
            act("avahi-daemon.socket", false),
            act("avahi-daemon.service", true),
        ],
        false,
    );
    assert!(result.is_ok_and(|r| r.undo_id.is_some()));
}

#[test]
fn avahi_card_shows_chips_facts_and_the_three_buttons() {
    let env = preview();
    for size in [WIDE, NARROW] {
        let (view, found) = page(&on(AVAHI), &env, size);
        assert_has(&found, "Avahi mDNS/DNS-SD Stack");
        assert_has(&found, "avahi-daemon.service · avahi");
        for chip in [
            copy::services::SYSTEM.to_owned(),
            copy::services::enabled("enabled"),
            copy::services::RUNNING.to_owned(),
        ] {
            assert_has(&found, &chip);
        }
        let asks = copy::services::required_by(&["multi-user.target".to_owned()], 0);
        let starts = copy::services::triggered_by(&["avahi-daemon.socket".to_owned()]);
        if size == WIDE {
            assert_has(&found, &asks);
            assert_has(&found, &starts);
        } else {
            // A short window joins the facts in one line.
            assert_has(&found, &format!("{asks} · {starts}"));
        }
        let (there, on) = buttons(&view);
        assert_eq!(there, ["disable", "mask", "stop", "hematita"], "{size:?}");
        assert_eq!(on, there);
    }
}

#[test]
fn a_unit_that_cannot_start_by_itself_has_desactivar_off() {
    let env = preview();
    let (view, found) = page(&on("system:ModemManager.service"), &env, WIDE);
    let (there, on) = buttons(&view);
    assert!(there.contains(&"disable") && !on.contains(&"disable"));
    assert!(on.contains(&"mask") && on.contains(&"hematita"));
    assert!(!there.contains(&"stop"));
    assert_has(&found, copy::services::NOTHING_TO_DISABLE);
}

#[test]
fn a_static_timer_says_why_it_cannot_be_disabled() {
    let env = preview();
    let (view, found) = page(&on("system:plocate-updatedb.timer"), &env, WIDE);
    assert_has(&found, copy::services::STATIC_NOTE);
    assert_has(&found, &copy::services::enabled("static"));
    let (_, on) = buttons(&view);
    assert!(!on.contains(&"disable") && on.contains(&"mask"));
}

#[test]
fn a_unit_on_the_list_is_protected_by_name_with_no_buttons() {
    let env = preview();
    for size in [WIDE, NARROW] {
        let (view, found) = page(&on("system:greetd.service"), &env, size);
        assert_has(&found, copy::services::PROTECTED_BY_NAME);
        assert_eq!(buttons(&view).0, ["hematita"]);
    }
}

#[test]
fn a_unit_protected_units_need_names_them() {
    let env = preview();
    let (view, found) = page(&on("system:dbus.socket"), &env, WIDE);
    let names = [
        "NetworkManager.service",
        "dbus-broker.service",
        "wpa_supplicant.service",
    ];
    let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
    assert_has(&found, &copy::services::protected_by_rule(&names, 0));
    assert_eq!(buttons(&view).0, ["hematita"]);
}

#[test]
fn without_unit_actions_the_card_only_looks() {
    let env = env_of(FakeSource::preview().without_unit_actions());
    assert!(!Services::can_act(&env));
    for size in [WIDE, NARROW] {
        let (view, found) = page(&on(AVAHI), &env, size);
        assert_has(&found, copy::services::LOOK_ONLY);
        assert_eq!(buttons(&view).0, ["hematita"]);
    }
}

#[test]
fn a_pending_call_turns_every_button_off_but_hematita() {
    let env = preview();
    let mut svc = on(AVAHI);
    svc.pending = true;
    let (view, _) = page(&svc, &env, WIDE);
    assert_eq!(buttons(&view).1, ["hematita"]);
}

#[test]
fn a_record_marks_the_row_and_the_card() {
    let env = preview();
    disable_avahi(&env);
    let journal = env.source.area(calisto_client::Area::Journal);
    let marks = card::marks(&source::journal(&journal), |_, _| true);
    let mine = marks
        .get(AVAHI)
        .unwrap_or_else(|| unreachable!("avahi is marked"));
    assert_eq!((mine.op, mine.and_stop), (card::Op::Disable, true));
    assert_eq!(mine.also, ["avahi-daemon.socket"]);
    let socket = marks
        .get("system:avahi-daemon.socket")
        .unwrap_or_else(|| unreachable!("socket"));
    assert_eq!(socket.via.as_deref(), Some("avahi-daemon.service"));

    let svc = on(AVAHI);
    assert_eq!(svc.undo_target(&env).as_deref(), Some(mine.id.as_str()));
    let (view, found) = page(&svc, &env, WIDE);
    let at = Zone::utc().day_time(crate::clock::parse_iso(&mine.at).unwrap_or(0));
    let also = ["avahi-daemon.socket".to_owned()];
    assert_has(
        &found,
        &copy::services::mine("disable", true, &at, None, &also),
    );
    assert_has(
        &found,
        &copy::services::changed("avahi-daemon.service", "disable"),
    );
    let (there, on) = buttons(&view);
    assert_eq!(there, ["undo", "hematita"]);
    assert_eq!(on, there);
}

#[test]
fn a_unit_taken_along_says_with_which() {
    assert!(card::marks(&[], |_, _| true).is_empty());
    let at = copy::date_time(24, 12, 22, 10);
    let text = copy::services::mine("disable", false, &at, Some("a.service"), &[]);
    assert!(
        text.ends_with(&format!("{at} · junto con a.service")),
        "{text}"
    );
}

#[test]
fn the_keys_of_the_card_are_reachable_by_keyboard() {
    let env = preview();
    let mut keys = Vec::new();
    focusable(&built(&on(AVAHI), &env, WIDE), &mut keys);
    for key in [
        Services::disable_key(),
        Services::mask_key(),
        Services::stop_key(),
        Services::hematita_key(),
    ] {
        assert!(keys.contains(&key), "{key:?} not focusable");
    }
}

#[test]
fn the_table_keeps_three_rows_beside_the_tallest_card() {
    let env = preview();
    disable_avahi(&env);
    let area = env.source.area(calisto_client::Area::Services);
    let all = source::services(&area);
    for key in [AVAHI, "system:dbus.socket"] {
        let svc = on(key);
        let first: Vec<_> = svc.shown(&env).into_iter().take(3).collect();
        let (view, _) = page(&svc, &env, NARROW);
        for shown in first {
            let item = all
                .iter()
                .find(|item| item.key == shown)
                .unwrap_or_else(|| unreachable!("item"));
            assert!(find(&view, Services::row_key(item)).is_some(), "{shown}");
        }
    }
}

// ---- The dialogs, the calls and the outcomes ----

use calisto_client::{ActionKind, Area, Reason, ResultStatus};
use celestina_app::UiEvent;

use super::{
    calls::{Handled, Outcome},
    card::Op,
    dialog::{self, Answer, Dialog},
    UNDO,
};

const SOCKET: &str = "avahi-daemon.socket";

/// An environment over a fake the test can steer.
fn steered() -> (Env, Arc<FakeSource>) {
    let fake = Arc::new(FakeSource::preview());
    let env = Env {
        source: fake.clone(),
        workers: Workers::new(),
        zone: Zone::utc(),
    };
    (env, fake)
}

/// The event, the call it starts run on the spot, and what its answer means.
fn drive(svc: &mut Services, env: &Env, ev: &UiEvent) -> (Handled, Outcome) {
    let mut handled = svc.handle(ev, env);
    let outcome = match handled.job.take() {
        Some(job) => svc.settle(job.run()),
        None => Outcome::Quiet,
    };
    (handled, outcome)
}

fn click(key: Key) -> UiEvent {
    UiEvent::Click(key)
}

fn dialog_view(svc: &Services, env: &Env, size: (f32, f32)) -> (View, Vec<String>) {
    let theme = Theme::dark();
    let make = || {
        let tree = Tree::new(true, &theme);
        let look = SurfaceLook {
            theme: &theme,
            size,
            text_scale: 1.0,
            reduced_motion: true,
        };
        ControlSurface::new().build(&look, &tree, Instant::now(), |cx| {
            svc.modal(env, cx)
                .unwrap_or_else(|| unreachable!("no dialog"))
        })
    };
    let _ = laid_out(make(), size);
    let view = make();
    let mut found = Vec::new();
    texts(&view, &mut found);
    (view, found)
}

fn plan(svc: &Services) -> &dialog::Plan {
    match &svc.dialog {
        Some(Dialog::Batch(plan)) => plan,
        other => unreachable!("not the batch dialog: {other:?}"),
    }
}

/// `avahi-daemon.service`'s dialog open and its dry run answered.
fn asked(op: Op, key: &str, env: &Env) -> Services {
    let mut svc = on(key);
    let job = svc
        .open(op, env)
        .unwrap_or_else(|| unreachable!("a dry run"));
    let outcome = svc.settle(job.run());
    assert_eq!(outcome, Outcome::Quiet);
    svc
}

fn unit_of(action: &Action) -> (&str, &str) {
    match action {
        Action::UnitDisable { unit, .. } => ("disable", unit),
        Action::UnitMask { unit, .. } => ("mask", unit),
        Action::UnitStop { unit, .. } => ("stop", unit),
        _ => ("other", ""),
    }
}

fn kinds(actions: &[Action]) -> Vec<(&str, &str)> {
    actions.iter().map(unit_of).collect()
}

fn notice(text: String, undo: bool) -> Outcome {
    Outcome::Notice {
        text,
        error: false,
        undo,
    }
}

#[test]
fn disabling_avahi_sends_four_actions_and_the_dialog_shows_what_the_dry_run_says() {
    let (env, _) = steered();
    let mut svc = on(AVAHI);
    let handled = svc.handle(&click(Services::disable_key()), &env);
    assert!(handled.job.is_some());
    assert_eq!(
        kinds(&plan(&svc).sent),
        [
            ("disable", "avahi-daemon.service"),
            ("stop", "avahi-daemon.service"),
            ("disable", SOCKET),
            ("stop", SOCKET),
        ]
    );
    // Before the answer: the lists wait and the confirmation is off.
    let (view, found) = dialog_view(&svc, &env, WIDE);
    assert_has(&found, copy::services::CALCULATING);
    assert!(find(&view, dialog::ok_key()).is_some());
    let mut keys = Vec::new();
    focusable(&view, &mut keys);
    assert!(!keys.contains(&dialog::ok_key()));

    let outcome = svc.settle(handled.job.unwrap_or_else(|| unreachable!("job")).run());
    assert_eq!(outcome, Outcome::Quiet);
    for size in [WIDE, NARROW] {
        let (view, found) = dialog_view(&svc, &env, size);
        assert_has(
            &found,
            &copy::services::dialog_title("disable", "avahi-daemon.service"),
        );
        assert_has(&found, copy::services::LEAD_DISABLE);
        assert_has(&found, SOCKET);
        assert_has(
            &found,
            &copy::services::boot_line(
                &["multi-user.target".to_owned(), "sockets.target".to_owned()],
                0,
            ),
        );
        assert_has(&found, copy::services::PASSWORD_SYSTEM);
        assert_has(&found, copy::services::NOW);
        let mut keys = Vec::new();
        focusable(&view, &mut keys);
        for key in [
            dialog::ok_key(),
            dialog::cancel_key(),
            dialog::now_key(),
            dialog::trigger_key(0),
        ] {
            assert!(keys.contains(&key), "{key:?} not focusable at {size:?}");
        }
    }
}

#[test]
fn turning_the_socket_off_sends_a_new_dry_run_and_shows_the_warning() {
    let (env, _) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    let handled = svc.handle(&click(dialog::trigger_key(0)), &env);
    assert!(handled.taken);
    assert_eq!(plan(&svc).answer, Answer::Pending);
    assert_eq!(
        kinds(&plan(&svc).sent),
        [
            ("disable", "avahi-daemon.service"),
            ("stop", "avahi-daemon.service")
        ]
    );
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert!(!has(
        &found,
        &copy::services::boot_line(&["multi-user.target".to_owned()], 0)
    ));
    svc.settle(handled.job.unwrap_or_else(|| unreachable!("job")).run());
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert_has(
        &found,
        &copy::services::without_triggers(&[SOCKET.to_owned()], 0),
    );
}

#[test]
fn an_old_dry_run_answer_is_dropped_and_the_confirmed_batch_is_the_newest() {
    let (env, _) = steered();
    let mut svc = on(AVAHI);
    let first = svc
        .open(Op::Disable, &env)
        .unwrap_or_else(|| unreachable!("first"));
    let second = svc
        .handle(&click(dialog::now_key()), &env)
        .job
        .unwrap_or_else(|| unreachable!("second"));
    assert_eq!(kinds(&plan(&svc).sent).len(), 2);
    // The newer answer arrives first; the older one must not replace it.
    svc.settle(second.run());
    let answered = plan(&svc).answer.clone();
    assert!(matches!(answered, Answer::Ready(_)));
    svc.settle(first.run());
    assert_eq!(plan(&svc).answer, answered);

    // A dialog closed and reopened drops what the old one sent.
    let old = svc.handle(&click(dialog::cancel_key()), &env);
    assert!(old.taken && svc.dialog.is_none());
    let mut svc = on(AVAHI);
    let stale = svc
        .open(Op::Disable, &env)
        .unwrap_or_else(|| unreachable!("stale"));
    svc.handle(&click(dialog::cancel_key()), &env);
    let _fresh = svc
        .open(Op::Mask, &env)
        .unwrap_or_else(|| unreachable!("fresh"));
    svc.settle(stale.run());
    assert_eq!(plan(&svc).answer, Answer::Pending);
    // Pending: the confirmation sends nothing.
    assert!(svc.handle(&click(dialog::ok_key()), &env).job.is_none());
}

#[test]
fn confirming_sends_the_batch_of_the_last_dry_run_and_marks_the_row() {
    let (env, _) = steered();
    let mut svc = on(AVAHI);
    let job = svc
        .open(Op::Disable, &env)
        .unwrap_or_else(|| unreachable!("dry run"));
    svc.settle(job.run());
    let off = svc
        .handle(&click(dialog::trigger_key(0)), &env)
        .job
        .unwrap_or_else(|| unreachable!("dry run"));
    svc.settle(off.run());
    let (_, outcome) = drive(&mut svc, &env, &click(dialog::ok_key()));
    assert_eq!(
        outcome,
        notice(
            copy::services::applied("avahi-daemon.service", "disable", true),
            true
        )
    );
    let journal = env.source.area(Area::Journal);
    let newest = source::journal(&journal)
        .into_iter()
        .max_by_key(|record| record.key.clone())
        .unwrap_or_else(|| unreachable!("a record"))
        .summary
        .iter()
        .map(|s| s.kind.clone())
        .collect::<Vec<_>>();
    assert_eq!(newest, [ActionKind::UnitDisable, ActionKind::UnitStop]);
}

#[test]
fn a_system_unit_waits_for_the_password_and_undo_restores_it() {
    let (env, _) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    let handled = svc.handle(&click(dialog::ok_key()), &env);
    assert!(svc.pending);
    let job = handled.job.unwrap_or_else(|| unreachable!("the real call"));
    let wait = copy::services::wait_title("disable", "avahi-daemon.service");
    match &svc.dialog {
        Some(Dialog::Wait { title }) => assert_eq!(*title, wait),
        other => unreachable!("{other:?}"),
    }
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert_has(&found, copy::services::WAITING);
    assert_has(&found, &wait);
    let outcome = svc.settle(job.run());
    assert_eq!(
        outcome,
        notice(
            copy::services::applied("avahi-daemon.service", "disable", true),
            true
        )
    );
    assert!(svc.dialog.is_none() && !svc.pending);
    assert!(Services::marks(&env).contains_key(AVAHI));
    let (view, found) = page(&svc, &env, WIDE);
    assert_has(
        &found,
        &copy::services::changed("avahi-daemon.service", "disable"),
    );
    assert_eq!(buttons(&view).0, ["undo", "hematita"]);

    // «Deshacer» of the notice: the wait names the unit, then the row is as before.
    let handled = svc.handle(&UiEvent::NoticeAction(UNDO), &env);
    match &svc.dialog {
        Some(Dialog::Wait { title }) => {
            assert_eq!(
                *title,
                copy::services::undoing_title("avahi-daemon.service")
            );
        }
        other => unreachable!("{other:?}"),
    }
    let outcome = svc.settle(handled.job.unwrap_or_else(|| unreachable!("undo")).run());
    assert_eq!(
        outcome,
        notice(copy::services::undone("avahi-daemon.service"), false)
    );
    assert!(Services::marks(&env).is_empty());
    let area = env.source.area(Area::Services);
    let item = source::services(&area)
        .into_iter()
        .find(|item| item.key == AVAHI)
        .unwrap_or_else(|| unreachable!("avahi"))
        .clone();
    assert_eq!(
        (item.enabled.as_str(), item.active.as_str()),
        ("enabled", "active")
    );
}

#[test]
fn the_card_s_deshacer_undoes_the_record() {
    let (env, _) = steered();
    disable_avahi(&env);
    let mut svc = on(AVAHI);
    let (_, outcome) = drive(&mut svc, &env, &click(Services::undo_key()));
    assert_eq!(
        outcome,
        notice(copy::services::undone("avahi-daemon.service"), false)
    );
    assert!(Services::marks(&env).is_empty());
}

#[test]
fn cancel_in_the_wait_closes_it_and_the_late_answer_still_lands() {
    let (env, _) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    let job = svc
        .handle(&click(dialog::ok_key()), &env)
        .job
        .unwrap_or_else(|| unreachable!("call"));
    assert!(svc.handle(&click(dialog::cancel_key()), &env).taken);
    assert!(svc.dialog.is_none());
    assert!(svc.pending, "the call goes on");
    // The card's buttons stay off until it answers.
    assert_eq!(buttons(&page(&svc, &env, WIDE).0).1, ["hematita"]);
    let outcome = svc.settle(job.run());
    assert!(matches!(outcome, Outcome::Notice { undo: true, .. }));
    assert!(!svc.pending && Services::marks(&env).contains_key(AVAHI));
}

#[test]
fn escape_closes_the_dialog_with_the_card_underneath() {
    let (env, _) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    assert!(svc.dialog_open() && svc.dismiss());
    assert!(!svc.dismiss());
    let (view, _) = page(&svc, &env, WIDE);
    let mut keys = Vec::new();
    focusable(&view, &mut keys);
    assert!(
        keys.contains(&Services::disable_key()),
        "focus has a button to return to"
    );
}

#[test]
fn a_user_unit_stops_with_no_wait_and_lists_what_stops_with_it() {
    let (env, _) = steered();
    let key = "user:pipewire.service";
    let mut svc = asked(Op::Stop, key, &env);
    assert_eq!(
        kinds(&plan(&svc).sent),
        [("stop", "pipewire.service"), ("stop", "pipewire.socket")]
    );
    let (view, found) = dialog_view(&svc, &env, WIDE);
    assert_has(
        &found,
        &copy::services::dialog_title("stop", "pipewire.service"),
    );
    assert_has(&found, copy::services::LEAD_STOP);
    assert_has(&found, copy::services::STOPS_WITH);
    assert_has(&found, "wireplumber.service");
    assert_has(&found, copy::services::PASSWORD_USER);
    // Stopping has no "stop it now too" switch.
    assert!(find(&view, dialog::now_key()).is_none());
    let handled = svc.handle(&click(dialog::ok_key()), &env);
    assert!(svc.dialog.is_none(), "no wait for a unit of the user");
    let outcome = svc.settle(handled.job.unwrap_or_else(|| unreachable!("call")).run());
    assert_eq!(
        outcome,
        notice(
            copy::services::applied("pipewire.service", "stop", false),
            true
        )
    );
}

#[test]
fn a_protected_trigger_is_off_disabled_and_never_in_the_batch() {
    let (env, _) = steered();
    // No unit of the preview has a protected trigger and is not protected itself: make one.
    let area = env.source.area(Area::Services);
    let all = source::services(&area);
    let pick = |key: &str| {
        all.iter()
            .find(|item| item.key == key)
            .map(|item| (*item).clone())
    };
    let unit = pick(AVAHI).unwrap_or_else(|| unreachable!("avahi"));
    let mut socket = pick("system:avahi-daemon.socket").unwrap_or_else(|| unreachable!("socket"));
    socket.protected_by = Some(vec!["systemd-logind.service".to_owned()]);
    let everything = [&unit, &socket];
    let mut made = dialog::Plan::new(Op::Mask, &unit, &everything);
    made.resend(1);
    let trigger = &made.triggers[0];
    assert_eq!(trigger.unit, SOCKET);
    assert!(!trigger.on && trigger.lock.is_some());
    assert_eq!(
        kinds(&made.sent),
        [
            ("mask", "avahi-daemon.service"),
            ("stop", "avahi-daemon.service")
        ]
    );
    let mut svc = on(AVAHI);
    svc.dialog = Some(Dialog::Batch(made));
    let (view, found) = dialog_view(&svc, &env, WIDE);
    assert_has(
        &found,
        &copy::services::protected_by_rule(&["systemd-logind.service".to_owned()], 0),
    );
    let mut keys = Vec::new();
    focusable(&view, &mut keys);
    assert!(find(&view, dialog::trigger_key(0)).is_some());
    assert!(!keys.contains(&dialog::trigger_key(0)));
    // A click on it changes nothing and sends nothing.
    let handled = svc.handle(&click(dialog::trigger_key(0)), &env);
    assert!(handled.job.is_none());
    assert!(!plan(&svc).triggers[0].on);
}

#[test]
fn a_trigger_that_is_not_a_service_socket_or_timer_never_leaves_the_client() {
    let (env, _) = steered();
    let svc = asked(Op::Mask, "system:cachyos-iw-set-regdomain.service", &env);
    assert_eq!(plan(&svc).triggers.len(), 1);
    assert!(!plan(&svc).triggers[0].fit);
    assert_eq!(
        kinds(&plan(&svc).sent),
        [("mask", "cachyos-iw-set-regdomain.service")]
    );
    let area = env.source.area(Area::Services);
    let mut item = source::services(&area)
        .into_iter()
        .find(|item| item.key == AVAHI)
        .unwrap_or_else(|| unreachable!("avahi"))
        .clone();
    item.unit = "avahi.path".to_owned();
    assert!(!card::allows(Op::Disable, &item));
}

#[test]
fn a_refused_dry_run_shows_why_and_cannot_be_confirmed() {
    let (env, _) = steered();
    let mut svc = asked(Op::Stop, AVAHI, &env);
    if let Some(Dialog::Batch(plan)) = &mut svc.dialog {
        plan.answer = Answer::Refused("Calisto no acepta ese cambio.".to_owned());
    }
    match &plan(&svc).answer {
        Answer::Refused(text) => assert_eq!(text, "Calisto no acepta ese cambio."),
        other => unreachable!("{other:?}"),
    }
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert_has(&found, "Calisto no acepta ese cambio.");
    assert!(svc.handle(&click(dialog::ok_key()), &env).job.is_none());
    assert!(svc.dialog.is_some());
}

#[test]
fn the_mask_dialog_says_what_cannot_start() {
    let (env, _) = steered();
    let svc = asked(Op::Mask, "user:pipewire.service", &env);
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert_has(&found, copy::services::LEAD_MASK);
    assert_has(&found, copy::services::CANNOT_START);
}

#[test]
fn an_unstarted_unit_says_it_is_already_stopped_and_sends_no_stop() {
    let (env, _) = steered();
    let svc = asked(Op::Mask, "system:ModemManager.service", &env);
    assert_eq!(kinds(&plan(&svc).sent), [("mask", "ModemManager.service")]);
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert_has(&found, copy::services::NOW_STOPPED);
}

#[test]
fn a_denied_answer_is_a_notice_that_nothing_changed() {
    let (env, fake) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    fake.set_outcome(Some((ResultStatus::Denied, None)));
    let (_, outcome) = drive(&mut svc, &env, &click(dialog::ok_key()));
    assert_eq!(
        outcome,
        Outcome::Notice {
            text: copy::services::DENIED.to_owned(),
            error: true,
            undo: false
        }
    );
    assert!(svc.dialog.is_none() && !svc.pending);
    assert!(Services::marks(&env).is_empty());
}

#[test]
fn no_agent_offers_the_command_to_copy() {
    let (env, fake) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    fake.set_outcome(Some((ResultStatus::NoAgent, None)));
    let (_, outcome) = drive(&mut svc, &env, &click(dialog::ok_key()));
    assert_eq!(outcome, Outcome::Quiet);
    let command = "calisto services disable avahi-daemon.service --now";
    let (view, found) = dialog_view(&svc, &env, NARROW);
    assert_has(&found, copy::services::NO_AGENT_TITLE);
    assert_has(&found, command);
    assert!(find(&view, dialog::copy_key()).is_some());
    let copied = svc.handle(&click(dialog::copy_key()), &env);
    assert_eq!(copied.copy.as_deref(), Some(command));
    assert!(svc.dialog_open(), "copying keeps the dialog");
    assert!(svc.handle(&click(dialog::ok_key()), &env).taken && svc.dialog.is_none());
}

#[test]
fn a_failed_change_says_failed_with_the_reason() {
    let (env, fake) = steered();
    let mut svc = asked(Op::Mask, AVAHI, &env);
    fake.set_outcome(Some((ResultStatus::Failed, Some(Reason::Bus))));
    let (_, outcome) = drive(&mut svc, &env, &click(dialog::ok_key()));
    assert_eq!(outcome, Outcome::Quiet);
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert_has(
        &found,
        &copy::services::failed_title("mask", "avahi-daemon.service"),
    );
    assert_has(&found, copy::services::FAILED_TEXT);
    assert_has(&found, "failed (bus)");
    assert!(Services::marks(&env).is_empty());
}

#[test]
fn a_refused_real_call_opens_the_failure_dialog_with_the_reason() {
    let (env, fake) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    fake.set_outcome(Some((ResultStatus::Refused, Some(Reason::InvalidTarget))));
    drive(&mut svc, &env, &click(dialog::ok_key()));
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert_has(&found, "Calisto no acepta ese cambio.");
    assert_has(&found, "refused: invalid_target");
}

#[test]
fn an_answer_that_already_holds_is_a_notice_of_no_change() {
    let (env, fake) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    fake.set_outcome(Some((ResultStatus::Already, None)));
    let (_, outcome) = drive(&mut svc, &env, &click(dialog::ok_key()));
    assert_eq!(
        outcome,
        notice(copy::services::already("avahi-daemon.service"), false)
    );
}

#[test]
fn an_undo_after_a_change_by_someone_else_gives_the_commands_by_hand_and_writes_nothing() {
    let (env, fake) = steered();
    disable_avahi(&env);
    let before = source::journal(&env.source.area(Area::Journal)).len();
    let mut svc = on(AVAHI);
    fake.set_outcome(Some((ResultStatus::Refused, Some(Reason::ChangedSince))));
    let (_, outcome) = drive(&mut svc, &env, &click(Services::undo_key()));
    assert_eq!(outcome, Outcome::Quiet);
    let (_, found) = dialog_view(&svc, &env, WIDE);
    assert_has(&found, copy::services::UNDO_FAILED_TITLE);
    assert_has(&found, copy::services::CHANGED_SINCE_TEXT);
    assert_has(&found, copy::services::MANUAL_HINT);
    assert_has(
        &found,
        "sudo systemctl enable avahi-daemon.socket avahi-daemon.service",
    );
    match &svc.dialog {
        Some(Dialog::Failed { manual, .. }) => assert_eq!(
            manual.as_deref(),
            Some("sudo systemctl enable avahi-daemon.socket avahi-daemon.service\nsudo systemctl start avahi-daemon.service")
        ),
        other => unreachable!("{other:?}"),
    }
    assert_eq!(
        source::journal(&env.source.area(Area::Journal)).len(),
        before
    );
    assert!(
        Services::marks(&env).contains_key(AVAHI),
        "the record stays applied"
    );
}

#[test]
fn a_manual_undo_of_a_user_unit_uses_systemctl_user() {
    use calisto_client::{JournalItem, JournalState, JournalSummary};
    let record = JournalItem {
        key: "j-000001".to_owned(),
        at: "2026-12-25T10:00:00Z".to_owned(),
        summary: ["unit_mask", "unit_stop"]
            .iter()
            .map(|kind| JournalSummary {
                kind: ActionKind::from_word(kind),
                app: None,
                unit: Some("user:pipewire.service".to_owned()),
            })
            .collect(),
        state: JournalState::Applied,
        undoable: true,
    };
    assert_eq!(
        super::calls::manual_undo(&record),
        "systemctl --user unmask pipewire.service\nsystemctl --user start pipewire.service"
    );
}

#[test]
fn a_v3_calisto_opens_no_dialog() {
    let env = env_of(FakeSource::preview().without_unit_actions());
    let mut svc = on(AVAHI);
    let handled = svc.handle(&click(Services::disable_key()), &env);
    assert!(handled.job.is_none() && svc.dialog.is_none());
}

#[test]
fn a_pending_call_blocks_a_second_one() {
    let (env, _) = steered();
    let mut svc = asked(Op::Disable, AVAHI, &env);
    let _job = svc
        .handle(&click(dialog::ok_key()), &env)
        .job
        .unwrap_or_else(|| unreachable!("call"));
    assert!(svc.open(Op::Mask, &env).is_none());
    assert!(svc
        .start_undo(
            &env,
            "j-000001".to_owned(),
            "x".to_owned(),
            &calisto_client::Scope::User
        )
        .is_none());
}

fn record_of(
    key: &str,
    state: calisto_client::JournalState,
    entries: &[(&str, &str)],
) -> calisto_client::JournalItem {
    calisto_client::JournalItem {
        key: key.to_owned(),
        at: "2026-12-25T10:00:00Z".to_owned(),
        summary: entries
            .iter()
            .map(|(kind, unit)| calisto_client::JournalSummary {
                kind: ActionKind::from_word(kind),
                app: None,
                unit: Some((*unit).to_owned()),
            })
            .collect(),
        state,
        undoable: true,
    }
}

#[test]
fn manual_undo_quotes_backslashes_and_skips_names_and_scopes_it_cannot_say() {
    use calisto_client::JournalState;
    let record = record_of(
        "j-000001",
        JournalState::Applied,
        &[
            (
                "unit_disable",
                "system:systemd-cryptsetup@luks\\x2dabc.service",
            ),
            ("unit_disable", "system:-x.service"),
            ("unit_disable", "system:bad name.service"),
            ("unit_disable", "other:a.service"),
            ("unit_disable", "user:b.service"),
        ],
    );
    assert_eq!(
        super::calls::manual_undo(&record),
        "systemctl --user enable b.service\nsudo systemctl enable 'systemd-cryptsetup@luks\\x2dabc.service'"
    );
}

#[test]
fn shell_word_refuses_options_and_bad_names() {
    use super::calls::shell_word;
    assert_eq!(shell_word("a.service").as_deref(), Some("a.service"));
    assert_eq!(shell_word("-x.service"), None);
    assert_eq!(shell_word("a b.service"), None);
    assert_eq!(
        shell_word("a\\x2db.service").as_deref(),
        Some("'a\\x2db.service'")
    );
}

fn svc_item(
    unit: &str,
    scope: Scope,
    enabled: &str,
    active: &str,
    by: &[&str],
) -> calisto_client::ServiceItem {
    let word = match scope {
        Scope::User => "user",
        _ => "system",
    };
    calisto_client::ServiceItem {
        key: format!("{word}:{unit}"),
        unit: unit.to_owned(),
        scope,
        description: String::new(),
        package: None,
        enabled: enabled.to_owned(),
        active: active.to_owned(),
        at_boot: true,
        required_by: Vec::new(),
        required_by_more: 0,
        listens: Vec::new(),
        listens_more: 0,
        protected: false,
        protected_by: Some(Vec::new()),
        protected_by_more: 0,
        triggered_by: Some(by.iter().map(|s| (*s).to_owned()).collect()),
        triggered_by_more: 0,
    }
}

/// A plan on `a.service` with a socket and a timer, `on` of them in the batch.
fn plan_of(op: Op, scope: Scope, on: [bool; 2]) -> dialog::Plan {
    let main = svc_item(
        "a.service",
        scope.clone(),
        "enabled",
        "active",
        &["a.socket", "a.timer"],
    );
    let socket = svc_item("a.socket", scope.clone(), "enabled", "active", &[]);
    let timer = svc_item("a.timer", scope, "enabled", "active", &[]);
    let mut plan = dialog::Plan::new(op, &main, &[&main, &socket, &timer]);
    plan.triggers[0].on = on[0];
    plan.triggers[1].on = on[1];
    plan.resend(1);
    plan
}

#[test]
fn the_command_to_copy_matches_the_batch() {
    use super::calls::command_of;
    let sys = || Scope::System;
    assert_eq!(
        command_of(&plan_of(Op::Disable, sys(), [true, true])),
        "calisto services disable a.service --now"
    );
    assert_eq!(
        command_of(&plan_of(Op::Disable, sys(), [false, false])),
        "calisto services disable a.service --only --now"
    );
    assert_eq!(
        command_of(&plan_of(Op::Mask, Scope::User, [false, true])),
        "calisto services mask a.timer --user --only --now\ncalisto services mask a.service --user --only --now"
    );
    assert_eq!(
        command_of(&plan_of(Op::Stop, sys(), [true, true])),
        "calisto services stop a.service"
    );
    assert_eq!(
        command_of(&plan_of(Op::Stop, Scope::User, [false, false])),
        "calisto services stop a.service --user --only"
    );
    let mut plan = plan_of(Op::Disable, sys(), [true, true]);
    plan.now = false;
    plan.resend(2);
    assert_eq!(command_of(&plan), "calisto services disable a.service");
}

/// «Desactivar» on a static unit that an enabled socket starts: the unit is only stopped, so its
/// line says `stop`, and the socket comes first.
#[test]
fn a_unit_the_batch_only_stops_gets_a_stop_line_after_its_triggers() {
    use super::calls::command_of;
    let main = svc_item(
        "a.service",
        Scope::System,
        "static",
        "active",
        &["a.socket"],
    );
    let socket = svc_item("a.socket", Scope::System, "enabled", "active", &[]);
    let mut plan = dialog::Plan::new(Op::Disable, &main, &[&main, &socket]);
    plan.resend(1);
    assert_eq!(
        command_of(&plan),
        "calisto services disable a.socket --only --now\ncalisto services stop a.service --only"
    );
}

fn left_view(plan: dialog::Plan, effects: Vec<calisto_client::Effect>) -> Vec<String> {
    let (env, _) = steered();
    let mut svc = on(AVAHI);
    let mut plan = plan;
    plan.answer = Answer::Ready(effects);
    svc.dialog = Some(Dialog::Batch(plan));
    dialog_view(&svc, &env, WIDE).1
}

fn effect_with_triggers(names: &[&str]) -> calisto_client::Effect {
    let state = calisto_client::UnitState {
        enabled: "enabled".to_owned(),
        active: "active".to_owned(),
    };
    calisto_client::Effect::Unit {
        scope: Scope::System,
        unit: "a.service".to_owned(),
        ops: vec![calisto_client::UnitOp::Disable],
        before: state.clone(),
        after: state,
        stops_with: Vec::new(),
        stops_with_more: 0,
        cannot_start: Vec::new(),
        cannot_start_more: 0,
        wanted_by: Vec::new(),
        wanted_by_more: 0,
        triggered_by: names.iter().map(|s| (*s).to_owned()).collect(),
        triggered_by_more: 0,
    }
}

#[test]
fn the_warning_names_every_trigger_left_out_that_can_still_start_the_unit() {
    let main = svc_item(
        "a.service",
        Scope::System,
        "enabled",
        "active",
        &["a.socket", "a.path", "a.timer"],
    );
    // A static socket that runs, a path unit Calisto never touches, a timer that is off.
    let socket = svc_item("a.socket", Scope::System, "static", "active", &[]);
    let path = svc_item("a.path", Scope::System, "enabled", "active", &[]);
    let timer = svc_item("a.timer", Scope::System, "disabled", "inactive", &[]);
    let mut plan = dialog::Plan::new(Op::Disable, &main, &[&main, &socket, &path, &timer]);
    plan.resend(1);
    let found = left_view(
        plan,
        vec![effect_with_triggers(&["a.socket", "a.path", "a.timer"])],
    );
    assert_has(
        &found,
        &copy::services::without_triggers(&["a.socket".to_owned(), "a.path".to_owned()], 0),
    );
}

#[test]
fn the_newest_record_that_still_holds_marks_the_unit() {
    use calisto_client::JournalState::Applied;
    let a = "system:a.service";
    let one = record_of("j-000001", Applied, &[("unit_disable", a)]);
    let three = record_of("j-000003", Applied, &[("unit_stop", a)]);
    // Numeric order: j-000010 is newer than j-000009 even by text it sorts before j-00001x.
    let nine = record_of("j-000009", Applied, &[("unit_stop", a)]);
    let ten = record_of("j-000010", Applied, &[("unit_stop", a)]);
    let item = svc_item("a.service", Scope::System, "disabled", "active", &[]);
    let holds = |_: &str, op: card::Op| card::holds(op, &item);
    let marks = card::marks(&[&one, &three], holds);
    assert_eq!(marks.get(a).map(|m| m.id.as_str()), Some("j-000001"));
    let quiet = svc_item("a.service", Scope::System, "disabled", "inactive", &[]);
    let marks = card::marks(&[&one, &nine, &ten], |_, op| card::holds(op, &quiet));
    assert_eq!(marks.get(a).map(|m| m.id.as_str()), Some("j-000010"));
    let numbered = record_of("j-9", Applied, &[("unit_stop", a)]);
    let longer = record_of("j-10", Applied, &[("unit_stop", a)]);
    let marks = card::marks(&[&numbered, &longer], |_, op| card::holds(op, &quiet));
    assert_eq!(marks.get(a).map(|m| m.id.as_str()), Some("j-10"));
}

#[test]
fn a_dialog_opens_only_for_a_change_that_applies_and_that_calisto_lists() {
    let (env, _) = steered();
    // Avahi runs and is enabled: all three apply.
    assert!(on(AVAHI).open(Op::Mask, &env).is_some());
    // A marked unit offers no new change.
    disable_avahi(&env);
    assert!(on(AVAHI).open(Op::Mask, &env).is_none());
    // A stop on a unit that does not run does not apply.
    let area = env.source.area(calisto_client::Area::Services);
    let idle = source::services(&area)
        .into_iter()
        .find(|item| item.active != "active" && !item.protected)
        .unwrap_or_else(|| unreachable!("the preview has an idle unit"))
        .key
        .clone();
    assert!(on(&idle).open(Op::Stop, &env).is_none());
    // Calisto lists no unit action (v3): nothing opens.
    let v3 = env_of(FakeSource::preview().without_unit_actions());
    assert!(!Services::can_act_op(Op::Stop, &v3));
    assert!(on(AVAHI).open(Op::Stop, &v3).is_none());
}

#[test]
fn stopping_a_service_is_danger() {
    fn dangerous(view: &View) -> bool {
        matches!(
            &view.kind,
            celestina_ui::ViewKind::Draw { parts, .. }
                if parts.iter().any(|part| part.ink.role == celestina_paint::Role::Danger)
        ) || view.children.iter().any(dangerous)
    }
    let view = built(&on(AVAHI), &preview(), WIDE);
    let stop = find(&view, Services::stop_key());
    assert!(stop.is_some_and(dangerous), "{stop:?}");
}
