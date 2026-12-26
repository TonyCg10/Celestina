//! Network blocks: tests of the window, its bar on every page, its calls and notices, over the
//! preview's data with the fake's clock. Nothing here reaches a socket or blocks anything.
// language-contract: product-copy

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Instant,
};

use calisto_client::{
    Action, ActionKind, ActionResult, Area, AreaView, CallError, ErrorCode, FakeSource, Link,
    NetDetail, NetRequest, NetResult, ProtocolError, RefusalReason, ResultStatus, RuleDest,
    RuleState, Source,
};
use celestina_app::{
    controls::testing::{laid_out, texts},
    App, ControlSurface, SurfaceLook, UiEvent,
};
use celestina_paint::Theme;
use celestina_ui::{Key, Tree};

use super::{keep_key, undo_key, Ask, Bar, Blocks, Control, Job, Outcome, UNDO};
use crate::{
    app::{Barita, Section},
    clock::Zone,
    copy::blocks as words,
    source::{Env, Workers, TEST_NOW},
};

const FLOORP: &str = "flatpak:one.ablaze.floorp";

fn setup() -> (Env, Arc<FakeSource>) {
    let fake = Arc::new(FakeSource::preview());
    fake.set_now(TEST_NOW);
    let env = Env {
        source: Arc::clone(&fake) as Arc<dyn Source>,
        workers: Workers::new(),
        zone: Zone::utc(),
    };
    (env, fake)
}

fn site() -> Option<RuleDest> {
    Some(RuleDest::Name {
        name: "example.com".to_owned(),
        subdomains: false,
    })
}

fn block_of(app: &str) -> Ask {
    Ask::Block {
        app: app.to_owned(),
        dest: site(),
    }
}

/// Runs a started call to its end, then reads the area as the loop does.
fn finish(blocks: &mut Blocks, env: &Env, started: Result<Job, Outcome>) -> Option<Outcome> {
    let told = match started {
        Ok(job) => blocks.settle(job.run()),
        Err(outcome) => Some(outcome),
    };
    let ended = blocks.sync(env);
    told.or(ended)
}

fn ask(blocks: &mut Blocks, env: &Env, ask: Ask) -> Option<Outcome> {
    let started = blocks.prepare(env, ask);
    finish(blocks, env, started)
}

fn click(blocks: &mut Blocks, env: &Env, key: Key) -> Option<Outcome> {
    let started = blocks.handle(&UiEvent::Click(key), env)?;
    finish(blocks, env, started)
}

fn failed(text: &str) -> Option<Outcome> {
    Some(Outcome::Failed(text.to_owned()))
}

fn said(text: &str) -> Option<Outcome> {
    Some(Outcome::Said {
        text: text.to_owned(),
        undoable: false,
    })
}

fn state_of(env: &Env, id: &str) -> Option<RuleState> {
    super::rule(env, id).map(|rule| rule.state)
}

fn id_of_window(env: &Env) -> String {
    super::pending(env).map_or_else(String::new, |pending| pending.change_rule)
}

fn open_bar(left: u32, control: Control) -> Bar {
    Bar::Open {
        app: Some("Floorp".to_owned()),
        dest: Some("example.com".to_owned()),
        left,
        share: left as f32 / 60.0,
        control,
    }
}

#[test]
fn keeping_the_window_keeps_the_rule_and_says_so_once() {
    let (env, _) = setup();
    let mut blocks = Blocks::new();
    assert_eq!(ask(&mut blocks, &env, block_of(FLOORP)), None);
    assert_eq!(blocks.bar(&env), Some(open_bar(60, Control::Held)));
    let id = id_of_window(&env);

    let told = click(&mut blocks, &env, keep_key());

    assert_eq!(told, said("Bloqueo mantenido: Floorp · example.com"));
    assert_eq!(state_of(&env, &id), Some(RuleState::Kept));
    assert_eq!(blocks.bar(&env), None);
    assert_eq!(blocks.sync(&env), None);
}

#[test]
fn undoing_the_window_takes_the_rule_away() {
    let (env, _) = setup();
    let mut blocks = Blocks::new();
    ask(&mut blocks, &env, block_of(FLOORP));
    let id = id_of_window(&env);

    let told = click(&mut blocks, &env, undo_key());

    assert_eq!(told, said(words::UNDONE));
    assert_eq!(state_of(&env, &id), None);
    assert_eq!(blocks.bar(&env), None);
}

#[test]
fn a_window_nobody_keeps_says_it_undid_itself() {
    let (env, fake) = setup();
    let mut blocks = Blocks::new();
    ask(&mut blocks, &env, block_of(FLOORP));

    fake.advance(60);

    assert_eq!(blocks.sync(&env), failed(words::TIMED_OUT));
    assert_eq!(blocks.bar(&env), None);
    assert_eq!(blocks.sync(&env), None);
}

#[test]
fn a_rule_id_given_again_is_told_by_its_newest_undone_change() {
    let (env, fake) = setup();
    let mut blocks = Blocks::new();
    ask(&mut blocks, &env, block_of(FLOORP));
    let first = id_of_window(&env);
    fake.advance(60);
    assert_eq!(blocks.sync(&env), failed(words::TIMED_OUT));
    fake.advance(5);

    // Calisto gives the freed id to the next rule; another client takes this window away.
    ask(&mut blocks, &env, block_of(FLOORP));
    assert_eq!(id_of_window(&env), first);
    assert!(fake.net(&NetRequest::Remove { id: first }).is_ok());

    assert_eq!(blocks.sync(&env), said(words::UNDONE));
}

#[test]
fn a_new_window_under_the_same_id_still_tells_how_the_old_one_ended() {
    let (env, fake) = setup();
    let mut blocks = Blocks::new();
    ask(&mut blocks, &env, block_of(FLOORP));
    let first = id_of_window(&env);
    fake.advance(60);

    // Another client opens a window before this one reads the area again, and gets the same id.
    let request = NetRequest::Add {
        app: FLOORP.to_owned(),
        dest: site(),
    };
    assert!(fake.net(&request).is_ok());
    assert_eq!(id_of_window(&env), first);

    assert_eq!(blocks.sync(&env), failed(words::TIMED_OUT));
    let control = Control::Elsewhere { rule: Some(first) };
    assert_eq!(blocks.bar(&env), Some(open_bar(60, control)));
}

#[test]
fn a_second_block_during_a_window_is_busy_and_keeps_the_first() {
    let (env, _) = setup();
    let mut blocks = Blocks::new();
    ask(&mut blocks, &env, block_of(FLOORP));
    assert!(blocks.busy(&env));

    let other = Ask::Block {
        app: FLOORP.to_owned(),
        dest: None,
    };

    assert_eq!(ask(&mut blocks, &env, other), failed(words::BUSY));
    assert_eq!(blocks.bar(&env), Some(open_bar(60, Control::Held)));
}

#[test]
fn another_clients_window_can_only_be_removed() {
    let (env, fake) = setup();
    let mut blocks = Blocks::new();
    let request = NetRequest::Add {
        app: FLOORP.to_owned(),
        dest: site(),
    };
    assert!(fake.net(&request).is_ok());
    assert_eq!(blocks.sync(&env), None);
    let id = id_of_window(&env);
    let control = Control::Elsewhere {
        rule: Some(id.clone()),
    };
    assert_eq!(blocks.bar(&env), Some(open_bar(60, control)));
    assert_eq!(click(&mut blocks, &env, keep_key()), None);

    let started = blocks.handle(&UiEvent::Click(undo_key()), &env);
    // Removing asks for the password.
    assert_eq!(blocks.bar(&env), Some(Bar::Waiting));
    let request = started.as_ref().and_then(|job| job.as_ref().ok());
    assert_eq!(
        request.map(Job::request),
        Some(&NetRequest::Remove { id: id.clone() })
    );
    let told = started.and_then(|job| finish(&mut blocks, &env, job));

    assert_eq!(told, said(words::UNDONE));
    assert_eq!(state_of(&env, &id), None);
}

#[test]
fn a_keep_that_cannot_be_sent_says_the_block_will_undo_itself() {
    // Each error after which the client no longer holds the change's connection.
    let lost = || {
        [
            None,
            Some(CallError::ChangeLost),
            Some(CallError::Timeout),
            Some(CallError::Dropped),
            Some(CallError::Unexpected),
        ]
    };
    for error in lost() {
        let (env, fake) = setup();
        let mut blocks = Blocks::new();
        ask(&mut blocks, &env, block_of(FLOORP));
        fake.set_outcome(Some((ResultStatus::Denied, None)));
        let started = blocks.handle(&UiEvent::Click(keep_key()), &env);
        let told = started.and_then(|job| match job {
            Ok(job) => {
                let mut done = job.run();
                if let Some(error) = error {
                    done.result = Err(error);
                }
                blocks.settle(done)
            }
            Err(outcome) => Some(outcome),
        });

        assert_eq!(told, failed(words::KEEP_LOST));
        let control = Control::Elsewhere {
            rule: Some(id_of_window(&env)),
        };
        assert_eq!(blocks.bar(&env), Some(open_bar(60, control)));
    }
}

#[test]
fn resuming_paused_rules_opens_a_window_that_is_kept_or_times_out() {
    for keep in [true, false] {
        let (env, fake) = setup();
        // A resume leaves no reverted item: its timeout is told by the deadline, which the
        // pages' still clock has to reach.
        fake.set_now(TEST_NOW - 60);
        fake.set_net_detail(Some(NetDetail::Paused));
        let mut blocks = Blocks::new();
        assert_eq!(ask(&mut blocks, &env, Ask::Resume), None);
        assert_eq!(
            blocks.bar(&env),
            Some(Bar::Open {
                app: None,
                dest: None,
                left: 0,
                share: 0.0,
                control: Control::Held,
            })
        );

        if keep {
            let told = click(&mut blocks, &env, keep_key());
            assert_eq!(told, said(words::RESUME_KEPT));
        } else {
            fake.advance(60);
            assert_eq!(blocks.sync(&env), failed(words::TIMED_OUT));
        }
        assert_eq!(blocks.bar(&env), None);
    }
}

#[test]
fn removing_a_rule_offers_to_block_it_again() {
    let (env, _) = setup();
    let mut blocks = Blocks::new();
    ask(&mut blocks, &env, block_of(FLOORP));
    let id = id_of_window(&env);
    click(&mut blocks, &env, keep_key());

    let told = ask(&mut blocks, &env, Ask::Remove { id: id.clone() });

    assert_eq!(
        told,
        Some(Outcome::Said {
            text: "Floorp: bloqueo de example.com quitado".to_owned(),
            undoable: true,
        })
    );
    assert_eq!(state_of(&env, &id), None);
    let again = blocks.handle(&UiEvent::NoticeAction(UNDO), &env);
    assert_eq!(
        again.and_then(|job| finish(&mut blocks, &env, job)),
        None,
        "a new window opens"
    );
    assert_eq!(blocks.bar(&env), Some(open_bar(60, Control::Held)));
}

#[test]
fn removing_the_pending_rule_does_not_replace_its_notice() {
    let (env, _) = setup();
    let mut blocks = Blocks::new();
    ask(&mut blocks, &env, block_of(FLOORP));
    let id = id_of_window(&env);

    let told = ask(&mut blocks, &env, Ask::Remove { id });

    assert!(matches!(told, Some(Outcome::Said { undoable: true, .. })));
    assert_eq!(blocks.sync(&env), None);
    assert_eq!(blocks.bar(&env), None);
}

#[test]
fn the_bar_waits_for_the_password_and_takes_one_call_at_a_time() {
    let (env, _) = setup();
    let mut blocks = Blocks::new();
    let started = blocks.prepare(&env, block_of(FLOORP));
    assert_eq!(blocks.bar(&env), Some(Bar::Waiting));
    assert_eq!(
        blocks.prepare(&env, Ask::Resume).err(),
        failed(words::IN_FLIGHT)
    );

    // The area shows the window before the worker answers: still not somebody else's.
    let done = started.map(Job::run);
    assert_eq!(blocks.sync(&env), None);
    assert_eq!(blocks.bar(&env), Some(Bar::Waiting));

    assert_eq!(done.ok().and_then(|done| blocks.settle(done)), None);
    assert_eq!(blocks.bar(&env), Some(open_bar(60, Control::Held)));
}

#[test]
fn every_refusal_has_its_own_words() {
    let cases = [
        (RefusalReason::Protected, words::protected("Floorp")),
        (RefusalReason::SelfApp, words::own("Floorp")),
        (RefusalReason::UnblockableKind, words::unblockable("Floorp")),
        (
            RefusalReason::NeverDestination,
            words::NEVER_DESTINATION.to_owned(),
        ),
        (RefusalReason::BadName, words::BAD_NAME.to_owned()),
        (RefusalReason::Limit, words::LIMIT.to_owned()),
        (RefusalReason::Duplicate, words::DUPLICATE.to_owned()),
    ];
    let mut errors: Vec<(ErrorCode, Option<RefusalReason>, String)> = cases
        .into_iter()
        .map(|(reason, text)| (ErrorCode::Refused, Some(reason), text))
        .collect();
    errors.push((
        ErrorCode::Unauthorized,
        None,
        words::UNAUTHORIZED.to_owned(),
    ));
    errors.push((ErrorCode::Unavailable, None, words::UNAVAILABLE.to_owned()));
    for (code, reason, text) in errors {
        let (env, _) = setup();
        let mut blocks = Blocks::new();
        let started = blocks.prepare(&env, block_of(FLOORP));
        let told = started.ok().and_then(|job| {
            let mut done = job.run();
            done.result = Err(CallError::Service(ProtocolError {
                code,
                message: String::new(),
                supported_versions: Vec::new(),
                reason,
            }));
            blocks.settle(done)
        });
        assert_eq!(told, Some(Outcome::Failed(text)));
    }
}

/// The fake, whose `net_rules` area can stay as it was while requests go through: the live
/// client's answer arrives before the change of the area.
struct Lagging {
    inner: FakeSource,
    held_back: Mutex<Option<AreaView>>,
}

impl Lagging {
    fn hold_back(&self, on: bool) {
        let view = on.then(|| self.inner.area(Area::NetRules));
        *self
            .held_back
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = view;
    }
}

impl Source for Lagging {
    fn link(&self) -> Link {
        self.inner.link()
    }

    fn actions(&self) -> Vec<ActionKind> {
        self.inner.actions()
    }

    fn area(&self, area: Area) -> AreaView {
        let held = self
            .held_back
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        match held.as_ref() {
            Some(view) if area == Area::NetRules => view.clone(),
            _ => self.inner.area(area),
        }
    }

    fn act(&self, actions: &[Action], dry_run: bool) -> Result<ActionResult, CallError> {
        self.inner.act(actions, dry_run)
    }

    fn undo(&self, id: &str) -> Result<ActionResult, CallError> {
        self.inner.undo(id)
    }

    fn net(&self, request: &NetRequest) -> Result<NetResult, CallError> {
        self.inner.net(request)
    }
}

#[test]
fn an_area_that_lags_behind_the_answer_neither_shows_nor_tells_the_ended_window_again() {
    for key in [keep_key(), undo_key()] {
        let source = Arc::new(Lagging {
            inner: FakeSource::preview(),
            held_back: Mutex::new(None),
        });
        source.inner.set_now(TEST_NOW);
        let env = Env {
            source: Arc::clone(&source) as Arc<dyn Source>,
            workers: Workers::new(),
            zone: Zone::utc(),
        };
        let mut blocks = Blocks::new();
        ask(&mut blocks, &env, block_of(FLOORP));
        source.hold_back(true);

        assert!(matches!(
            click(&mut blocks, &env, key),
            Some(Outcome::Said { .. })
        ));
        assert_eq!(blocks.bar(&env), None);

        source.hold_back(false);
        assert_eq!(blocks.sync(&env), None);
        assert_eq!(blocks.bar(&env), None);
    }
}

/// Every text of the window at `size`, laid out so a layout that cannot be solved fails here.
fn window_texts(app: &Barita, size: (f32, f32)) -> Vec<String> {
    let theme = Theme::dark();
    let tree = Tree::new(true, &theme);
    let look = SurfaceLook {
        theme: &theme,
        size,
        text_scale: 1.0,
        reduced_motion: true,
    };
    let view = ControlSurface::new().build(&look, &tree, Instant::now(), |cx| app.view(cx));
    let mut out = Vec::new();
    texts(&view, &mut out);
    let _ = laid_out(view, size);
    out
}

#[test]
fn the_bar_counts_down_over_every_page() {
    let (env, fake) = setup();
    // The pages' clock stands still in tests: a window opened 18 s ago has 42 left.
    fake.set_now(TEST_NOW - 18);
    let mut app = Barita::new(env.clone());
    let bar = [
        "Floorp: bloqueado example.com".to_owned(),
        "Se deshace solo en 0:42 si no lo mantienes".to_owned(),
        words::UNDO_NOW.to_owned(),
        words::KEEP.to_owned(),
    ];
    let shows = |app: &Barita, size| {
        let found = window_texts(app, size);
        bar.iter().all(|text| found.contains(text))
    };
    assert!(!shows(&app, (1000.0, 680.0)));
    ask(app.blocks(), &env, block_of(FLOORP));

    for section in Section::ALL {
        app.select(section);
        assert!(shows(&app, (1000.0, 680.0)), "{section:?}");
    }
    let narrow = window_texts(&app, (640.0, 420.0));
    assert!(narrow.contains(&bar[1]) && narrow.contains(&bar[3]));
}
