use super::*;

const SECS: fn(u64) -> Duration = Duration::from_secs;
const MILLIS: fn(u64) -> Duration = Duration::from_millis;

fn account(name: &str, uid: u32) -> Account {
    Account {
        name: name.to_owned(),
        display: name.to_uppercase(),
        uid,
    }
}

fn session(id: &str) -> Session {
    Session {
        id: id.to_owned(),
        name: id.to_uppercase(),
        argv: vec![format!("/usr/bin/{id}"), "--session".to_owned()],
        env: vec![
            "XDG_SESSION_TYPE=wayland".to_owned(),
            format!("XDG_SESSION_DESKTOP={id}"),
        ],
    }
}

fn config() -> Config {
    Config {
        accounts: vec![account("toni", 1000), account("ana", 1001)],
        sessions: vec![session("niri"), session("sway")],
        remembered: None,
        socket_available: true,
        can: PowerCan {
            suspend: true,
            reboot: true,
            power_off: true,
        },
    }
}

fn prompt(kind: AuthMessageType, text: &str) -> Response {
    Response::AuthMessage {
        kind,
        text: text.to_owned(),
    }
}

fn secret() -> Response {
    prompt(AuthMessageType::Secret, "Password: ")
}

fn info(text: &str) -> Response {
    prompt(AuthMessageType::Info, text)
}

fn error(error_type: ErrorType) -> Response {
    Response::Error {
        error_type,
        description: "pam said no".to_owned(),
    }
}

fn reaches_greetd(action: &Action) -> bool {
    matches!(
        action,
        Action::CreateSession { .. }
            | Action::SendSecret
            | Action::SendEmptyResponse
            | Action::CancelSession
            | Action::StartSession { .. }
    )
}

struct Rig {
    machine: Machine,
    now: Instant,
}

impl Rig {
    fn new(cfg: Config) -> Self {
        let now = Instant::now();
        Self {
            machine: Machine::new(cfg, now),
            now,
        }
    }

    fn ready() -> Self {
        Self::new(config())
    }

    fn after(&mut self, time: Duration) -> &mut Self {
        self.now += time;
        self
    }

    /// Every action, wakes included.
    fn raw(&mut self, input: Input) -> Vec<Action> {
        self.machine.handle(input, self.now)
    }

    /// The actions without the wakes.
    fn send(&mut self, input: Input) -> Vec<Action> {
        let mut actions = self.raw(input);
        actions.retain(|action| !matches!(action, Action::WakeAt(_)));
        actions
    }

    fn submit(&mut self) -> Vec<Action> {
        self.send(Input::Submit { empty: false })
    }

    fn reply(&mut self, response: Response) -> Vec<Action> {
        self.send(Input::Greetd(Ok(response)))
    }

    fn tick(&mut self) -> Vec<Action> {
        self.send(Input::Tick)
    }

    fn scene(&self) -> Scene {
        self.machine.scene(self.now)
    }

    fn phase(&self) -> Phase {
        self.scene().phase
    }

    fn lines(&self) -> Vec<Line> {
        self.scene().lines
    }

    /// One whole attempt that greetd refuses.
    fn refuse(&mut self) -> Vec<Action> {
        assert_eq!(self.submit().len(), 1);
        assert_eq!(self.reply(secret()), [Action::SendSecret]);
        self.reply(error(ErrorType::AuthError))
    }

    /// Lets the running wait end.
    fn wait_out(&mut self) {
        let Phase::Waiting { seconds } = self.phase() else {
            panic!("no wait runs: {:?}", self.phase());
        };
        self.after(SECS(u64::from(seconds)));
        assert_eq!(self.tick(), []);
        assert_eq!(self.phase(), Phase::Idle);
    }

    fn create(name: &str) -> Action {
        Action::CreateSession {
            username: name.to_owned(),
        }
    }
}

const FAILED: [Action; 2] = [Action::CancelSession, Action::ClearField];

// ---- nothing reaches greetd before a submit ----

#[test]
fn idle_screen_sends_nothing() {
    let mut rig = Rig::ready();
    let mut seen = Vec::new();
    for round in 0..3 {
        for input in [
            Input::Tick,
            Input::Activity,
            Input::Navigate,
            Input::FieldEdited,
            Input::Escape,
            Input::FocusLost,
        ] {
            seen.extend(rig.after(SECS(7 * round)).raw(input));
        }
    }
    // A screen left alone for minutes.
    seen.extend(rig.after(SECS(600)).raw(Input::Tick));
    assert!(!seen.iter().any(reaches_greetd), "{seen:?}");
    assert!(!seen.contains(&Action::Exit));
}

#[test]
fn escape_and_focus_loss_clear_the_field_and_never_reach_greetd() {
    let mut rig = Rig::ready();
    assert_eq!(rig.send(Input::Escape), [Action::ClearField]);
    assert_eq!(rig.send(Input::FocusLost), [Action::ClearField]);
    // Also with an attempt in flight: it runs to its answer or deadline.
    rig.submit();
    assert_eq!(rig.send(Input::Escape), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Checking);
}

#[test]
fn empty_submit_sends_nothing() {
    let mut rig = Rig::ready();
    assert_eq!(rig.send(Input::Submit { empty: true }), []);
    assert_eq!(rig.phase(), Phase::Idle);
    assert_eq!(rig.reply(secret()), []);
}

#[test]
fn submit_creates_one_session_and_a_second_submit_is_ignored_while_checking() {
    let mut rig = Rig::ready();
    assert_eq!(rig.submit(), [Rig::create("toni")]);
    assert_eq!(rig.phase(), Phase::Checking);
    assert_eq!(rig.submit(), []);
    assert_eq!(rig.send(Input::Submit { empty: true }), []);
    assert_eq!(rig.phase(), Phase::Checking);
}

// ---- the conversation ----

#[test]
fn secret_prompt_sends_the_secret_once() {
    let mut rig = Rig::ready();
    rig.submit();
    assert_eq!(rig.reply(secret()), [Action::SendSecret]);
    assert_eq!(rig.phase(), Phase::Checking);
}

#[test]
fn second_secret_prompt_cancels_with_more_than_password() {
    let mut rig = Rig::ready();
    rig.submit();
    rig.reply(secret());
    assert_eq!(rig.reply(secret()), FAILED);
    assert_eq!(rig.lines(), [Line::MoreThanPassword]);
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
    // Not counted: the first real refusal still waits 2 s.
    rig.wait_out();
    rig.refuse();
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
}

#[test]
fn visible_prompt_cancels_with_more_than_password() {
    let mut rig = Rig::ready();
    rig.submit();
    assert_eq!(
        rig.reply(prompt(AuthMessageType::Visible, "Code: ")),
        FAILED
    );
    assert_eq!(rig.lines(), [Line::MoreThanPassword]);
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
    assert_eq!(rig.scene().shake_started, None);
}

#[test]
fn info_prompt_is_shown_and_answered_empty() {
    let mut rig = Rig::ready();
    rig.submit();
    assert_eq!(
        rig.reply(info("Last login: \u{1b}[1mMon")),
        [Action::SendEmptyResponse]
    );
    assert_eq!(rig.lines(), [Line::Info("Last login: [1mMon".to_owned())]);
    assert_eq!(
        rig.reply(prompt(AuthMessageType::Error, "Disk quota")),
        [Action::SendEmptyResponse]
    );
    assert_eq!(
        rig.lines(),
        [
            Line::Info("Last login: [1mMon".to_owned()),
            Line::Info("Disk quota".to_owned())
        ]
    );
    assert_eq!(rig.phase(), Phase::Checking);
    // The secret still goes to the first secret prompt.
    assert_eq!(rig.reply(secret()), [Action::SendSecret]);
}

#[test]
fn info_lines_keep_the_newest_four() {
    let mut rig = Rig::ready();
    rig.submit();
    for n in 1..=6 {
        rig.reply(info(&format!("line {n}")));
    }
    let expected: Vec<Line> = (3..=6).map(|n| Line::Info(format!("line {n}"))).collect();
    assert_eq!(rig.lines(), expected);
}

#[test]
fn the_ninth_info_prompt_cancels_with_more_than_password() {
    let mut rig = Rig::ready();
    rig.submit();
    for _ in 0..MAX_INFO_PROMPTS {
        assert_eq!(rig.reply(info("again")), [Action::SendEmptyResponse]);
    }
    assert_eq!(rig.reply(info("again")), FAILED);
    assert!(rig.lines().contains(&Line::MoreThanPassword));
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
}

#[test]
fn a_field_wiped_before_the_secret_prompt_cancels_instead_of_sending_it() {
    for wipe in [Input::Escape, Input::FocusLost] {
        let mut rig = Rig::ready();
        rig.submit();
        assert_eq!(rig.send(wipe.clone()), [Action::ClearField], "{wipe:?}");
        assert_eq!(rig.reply(secret()), FAILED, "{wipe:?}");
        assert_eq!(rig.lines(), [], "{wipe:?}");
        assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
        // Not counted.
        rig.wait_out();
        rig.refuse();
        assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
    }
    // Once the secret left, a wipe changes nothing of the attempt.
    let mut rig = Rig::ready();
    rig.submit();
    rig.reply(secret());
    rig.send(Input::Escape);
    assert_eq!(rig.reply(Response::Success).len(), 2);
    assert_eq!(rig.phase(), Phase::Entering);
}

#[test]
fn success_without_prompt_starts_the_session() {
    let mut rig = Rig::ready();
    rig.submit();
    let niri = session("niri");
    assert_eq!(
        rig.reply(Response::Success),
        [
            Action::ClearField,
            Action::StartSession {
                cmd: vec!["'/usr/bin/niri'".to_owned(), "'--session'".to_owned()],
                env: niri.env
            }
        ]
    );
    assert_eq!(rig.phase(), Phase::Entering);
}

#[test]
fn success_after_secret_starts_the_session_with_the_selected_session_argv_and_env() {
    let mut rig = Rig::ready();
    assert_eq!(rig.send(Input::CycleSession), []);
    assert_eq!(rig.scene().session, 1);
    rig.submit();
    // The selection cannot move under an attempt.
    rig.send(Input::CycleSession);
    assert_eq!(rig.reply(secret()), [Action::SendSecret]);
    assert_eq!(
        rig.reply(Response::Success),
        [
            Action::ClearField,
            Action::StartSession {
                cmd: vec!["'/usr/bin/sway'".to_owned(), "'--session'".to_owned()],
                env: vec![
                    "XDG_SESSION_TYPE=wayland".to_owned(),
                    "XDG_SESSION_DESKTOP=sway".to_owned()
                ],
            }
        ]
    );
    assert_eq!(rig.scene().session, 1);
    assert_eq!(rig.phase(), Phase::Entering);
}

#[test]
fn start_success_remembers_the_user_and_exits() {
    let mut rig = Rig::ready();
    rig.send(Input::SelectUser(1));
    rig.submit();
    rig.reply(secret());
    rig.reply(Response::Success);
    assert_eq!(
        rig.reply(Response::Success),
        [Action::RememberUser("ana".to_owned()), Action::Exit]
    );
    assert_eq!(rig.phase(), Phase::Entering);
    // Nothing is handled after the exit.
    for input in [
        Input::Submit { empty: false },
        Input::Greetd(Ok(secret())),
        Input::Greetd(Ok(Response::Success)),
        Input::PressPower(Power::Suspend),
        Input::Tick,
    ] {
        assert_eq!(rig.after(SECS(40)).raw(input), []);
    }
}

#[test]
fn a_refused_start_session_cancels_and_reports_unavailable() {
    for answer in [
        Ok(error(ErrorType::Error)),
        Ok(error(ErrorType::AuthError)),
        Ok(secret()),
        Err(()),
    ] {
        let mut rig = Rig::ready();
        rig.submit();
        rig.reply(Response::Success);
        assert_eq!(
            rig.send(Input::Greetd(answer.clone())),
            FAILED,
            "{answer:?}"
        );
        assert_eq!(rig.lines(), [Line::Unavailable], "{answer:?}");
        assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
        rig.wait_out();
        rig.refuse();
        assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 }, "not counted");
    }
}

#[test]
fn a_reply_nobody_waits_for_is_ignored() {
    let mut rig = Rig::ready();
    for answer in [
        Ok(Response::Success),
        Ok(secret()),
        Ok(info("hello")),
        Ok(error(ErrorType::AuthError)),
        Err(()),
    ] {
        assert_eq!(rig.send(Input::Greetd(answer)), []);
    }
    assert_eq!(rig.phase(), Phase::Idle);
    assert_eq!(rig.lines(), []);
    // After a cancel nothing of the old attempt is acted on either.
    rig.refuse();
    assert_eq!(rig.reply(Response::Success), []);
    assert_eq!(rig.reply(secret()), []);
    assert_eq!(rig.lines(), [Line::Refused]);
    rig.wait_out();
    assert_eq!(rig.reply(Response::Success), []);
    assert_eq!(rig.phase(), Phase::Idle);
}

// ---- failures and pacing ----

#[test]
fn auth_error_cancels_clears_and_waits_two_seconds() {
    let mut rig = Rig::ready();
    assert_eq!(rig.refuse(), FAILED);
    assert_eq!(rig.lines(), [Line::Refused]);
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
    assert_eq!(rig.scene().shake_started, Some(rig.now));
    rig.after(MILLIS(349));
    assert!(rig.scene().shake_started.is_some());
    rig.after(MILLIS(1));
    assert_eq!(rig.scene().shake_started, None);
    rig.after(MILLIS(649));
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
    rig.after(MILLIS(1));
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 1 });
    rig.after(MILLIS(999));
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 1 });
    rig.after(MILLIS(1));
    assert_eq!(rig.phase(), Phase::Idle);
    // The line outlives the wait, until the next edit.
    assert_eq!(rig.lines(), [Line::Refused]);
}

#[test]
fn waits_grow_2_4_8_16_30() {
    let mut rig = Rig::ready();
    for seconds in [2, 4, 8, 16, 30, 30] {
        assert_eq!(rig.refuse(), FAILED);
        assert_eq!(rig.phase(), Phase::Waiting { seconds });
        rig.wait_out();
    }
}

#[test]
fn faillock_hint_appears_from_the_second_refusal() {
    let mut rig = Rig::ready();
    rig.refuse();
    assert_eq!(rig.lines(), [Line::Refused]);
    rig.wait_out();
    rig.refuse();
    assert_eq!(rig.lines(), [Line::Refused, Line::FaillockHint]);
    rig.wait_out();
    // An attempt that proved nothing shows no hint.
    rig.submit();
    rig.reply(error(ErrorType::Error));
    assert_eq!(rig.lines(), [Line::Unavailable]);
    rig.wait_out();
    rig.refuse();
    assert_eq!(rig.lines(), [Line::Refused, Line::FaillockHint]);
}

#[test]
fn submit_while_waiting_is_ignored() {
    let mut rig = Rig::ready();
    rig.refuse();
    assert_eq!(rig.submit(), []);
    rig.after(MILLIS(1999));
    assert_eq!(rig.submit(), []);
    assert_eq!(rig.lines(), [Line::Refused]);
    rig.after(MILLIS(1));
    assert_eq!(rig.submit(), [Rig::create("toni")]);
    assert_eq!(rig.lines(), []);
}

#[test]
fn plain_error_or_broken_socket_waits_two_seconds_without_counting() {
    let mut rig = Rig::ready();
    rig.refuse();
    rig.wait_out();
    for answer in [Ok(error(ErrorType::Error)), Err(())] {
        // Before the secret prompt and after it.
        for with_secret in [false, true] {
            rig.submit();
            if with_secret {
                rig.reply(secret());
            }
            assert_eq!(rig.send(Input::Greetd(answer.clone())), FAILED);
            assert_eq!(rig.lines(), [Line::Unavailable]);
            assert_eq!(rig.scene().shake_started, None);
            assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
            rig.wait_out();
        }
    }
    // The schedule continues where the one refusal left it.
    rig.refuse();
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 4 });
}

#[test]
fn no_reply_in_30s_cancels_and_reports_unavailable() {
    let mut rig = Rig::ready();
    rig.submit();
    assert_eq!(rig.after(MILLIS(29_999)).tick(), []);
    assert_eq!(rig.phase(), Phase::Checking);
    assert_eq!(rig.after(MILLIS(1)).tick(), FAILED);
    assert_eq!(rig.lines(), [Line::Unavailable]);
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 2 });
    // The answer that comes too late is ignored.
    assert_eq!(rig.reply(secret()), []);
}

#[test]
fn the_reply_deadline_is_rearmed_at_every_request() {
    let mut rig = Rig::ready();
    let start = rig.now;
    assert_eq!(
        rig.raw(Input::Submit { empty: false }),
        [Rig::create("toni"), Action::WakeAt(start + REPLY_DEADLINE)]
    );
    rig.after(SECS(20));
    assert_eq!(
        rig.raw(Input::Greetd(Ok(info("wait")))),
        [
            Action::SendEmptyResponse,
            Action::WakeAt(rig.now + REPLY_DEADLINE)
        ]
    );
    rig.after(SECS(20));
    assert_eq!(
        rig.raw(Input::Greetd(Ok(secret()))),
        [Action::SendSecret, Action::WakeAt(rig.now + REPLY_DEADLINE)]
    );
    assert_eq!(rig.after(SECS(29)).tick(), []);
    rig.after(SECS(1));
    let entering = rig.raw(Input::Greetd(Ok(Response::Success)));
    assert_eq!(
        entering.last(),
        Some(&Action::WakeAt(rig.now + REPLY_DEADLINE))
    );
    // `start_session` has the same deadline.
    assert_eq!(rig.after(SECS(29)).tick(), []);
    assert_eq!(rig.after(SECS(1)).tick(), FAILED);
    assert_eq!(
        rig.lines(),
        [Line::Info("wait".to_owned()), Line::Unavailable]
    );
}

#[test]
fn the_countdown_wakes_at_each_second_and_at_its_end() {
    let mut rig = Rig::ready();
    rig.refuse();
    rig.wait_out();
    rig.after(SECS(1));
    let failed_at = rig.now;
    rig.submit();
    rig.reply(secret());
    let failed = rig.raw(Input::Greetd(Ok(error(ErrorType::AuthError))));
    // Four seconds: the countdown changes after one.
    assert_eq!(failed.last(), Some(&Action::WakeAt(failed_at + SECS(1))));
    for second in 1..4 {
        rig.after(SECS(1));
        assert_eq!(
            rig.raw(Input::Tick),
            [Action::WakeAt(failed_at + SECS(second + 1))]
        );
        assert_eq!(
            rig.phase(),
            Phase::Waiting {
                seconds: u32::try_from(4 - second).unwrap()
            }
        );
    }
    rig.after(SECS(1));
    // The wait is over; what is left to wake for is the dimming.
    assert_eq!(
        rig.raw(Input::Tick),
        [Action::WakeAt(failed_at + DIM_AFTER)]
    );
    assert_eq!(rig.phase(), Phase::Idle);
}

#[test]
fn an_edit_clears_the_result_lines_but_not_caps() {
    let mut rig = Rig::ready();
    rig.send(Input::CapsLock(true));
    rig.submit();
    rig.reply(info("Account locked"));
    rig.reply(secret());
    rig.reply(error(ErrorType::AuthError));
    assert_eq!(
        rig.lines(),
        [
            Line::Info("Account locked".to_owned()),
            Line::Refused,
            Line::Caps
        ]
    );
    // The field refuses input while the wait runs.
    assert_eq!(rig.send(Input::FieldEdited), []);
    assert_eq!(rig.lines().len(), 3);
    rig.wait_out();
    assert_eq!(rig.send(Input::FieldEdited), []);
    assert_eq!(rig.lines(), [Line::Caps]);
    assert!(rig.scene().caps);
    rig.send(Input::CapsLock(false));
    assert_eq!(rig.lines(), []);
    assert!(!rig.scene().caps);
}

// ---- accounts, sessions and the fatal starts ----

#[test]
fn username_always_comes_from_the_account_list() {
    let mut cfg = config();
    cfg.remembered = Some("ghost".to_owned());
    let mut rig = Rig::new(cfg);
    assert_eq!(rig.scene().user, 0);
    assert_eq!(rig.submit(), [Rig::create("toni")]);

    let mut cfg = config();
    cfg.remembered = Some("ana".to_owned());
    let mut rig = Rig::new(cfg);
    assert_eq!(rig.scene().user, 1);
    assert_eq!(rig.submit(), [Rig::create("ana")]);

    // An index outside the list selects nothing.
    let mut rig = Rig::ready();
    assert_eq!(rig.send(Input::SelectUser(2)), []);
    assert_eq!(rig.send(Input::SelectUser(usize::MAX)), []);
    assert_eq!(rig.scene().user, 0);
    assert_eq!(rig.submit(), [Rig::create("toni")]);
}

#[test]
fn no_accounts_is_fatal_with_power_still_working() {
    let mut cfg = config();
    cfg.accounts.clear();
    cfg.remembered = Some("toni".to_owned());
    let mut rig = Rig::new(cfg);
    assert_eq!(rig.phase(), Phase::Fatal(FatalKind::NoAccounts));
    assert_eq!(rig.lines(), [Line::NoAccounts]);
    assert_eq!(rig.submit(), []);
    assert_eq!(
        rig.send(Input::PressPower(Power::Suspend)),
        [Action::Power(Power::Suspend)]
    );
    assert_eq!(rig.send(Input::PressPower(Power::Reboot)), []);
    assert_eq!(rig.scene().armed, Some(Power::Reboot));
    assert_eq!(
        rig.send(Input::PressPower(Power::Reboot)),
        [Action::Power(Power::Reboot)]
    );
    assert_eq!(rig.send(Input::PowerFailed(Power::Reboot)), []);
    assert_eq!(
        rig.lines(),
        [Line::NoAccounts, Line::PowerFailed(Power::Reboot)]
    );
}

#[test]
fn missing_socket_is_fatal() {
    let mut cfg = config();
    cfg.socket_available = false;
    let mut rig = Rig::new(cfg);
    assert_eq!(rig.phase(), Phase::Fatal(FatalKind::NotStartedByGreetd));
    assert_eq!(rig.lines(), [Line::NotStartedByGreetd]);
    assert_eq!(rig.submit(), []);
    assert_eq!(rig.phase(), Phase::Fatal(FatalKind::NotStartedByGreetd));
}

#[test]
fn no_sessions_is_fatal() {
    let mut cfg = config();
    cfg.sessions.clear();
    let mut rig = Rig::new(cfg);
    assert_eq!(rig.phase(), Phase::Fatal(FatalKind::NoSessions));
    assert_eq!(rig.lines(), [Line::NoSessions]);
    assert_eq!(rig.submit(), []);
}

#[test]
fn a_fatal_start_never_emits_a_greetd_action() {
    let no_socket = Config {
        socket_available: false,
        ..config()
    };
    let no_accounts = Config {
        accounts: Vec::new(),
        ..config()
    };
    let no_sessions = Config {
        sessions: Vec::new(),
        ..config()
    };
    for cfg in [no_socket, no_accounts, no_sessions] {
        let mut rig = Rig::new(cfg.clone());
        let mut seen = Vec::new();
        for input in [
            Input::Submit { empty: false },
            Input::Submit { empty: true },
            Input::FieldEdited,
            Input::Escape,
            Input::SelectUser(0),
            Input::SelectUser(1),
            Input::CycleSession,
            Input::Greetd(Ok(Response::Success)),
            Input::Greetd(Ok(secret())),
            Input::Greetd(Ok(info("hello"))),
            Input::Greetd(Ok(error(ErrorType::AuthError))),
            Input::Greetd(Err(())),
            Input::FocusLost,
            Input::Activity,
            Input::Tick,
            Input::CapsLock(true),
            Input::PowerFailed(Power::Suspend),
        ] {
            seen.extend(rig.after(SECS(31)).raw(input));
        }
        assert!(!seen.iter().any(reaches_greetd), "{cfg:?}: {seen:?}");
        assert!(!seen.contains(&Action::Exit), "{cfg:?}");
        assert!(
            !seen.iter().any(|a| matches!(a, Action::RememberUser(_))),
            "{cfg:?}"
        );
        assert!(matches!(rig.phase(), Phase::Fatal(_) | Phase::Dimmed));
    }
}

#[test]
fn selecting_another_user_clears_the_field_and_the_lines() {
    let mut rig = Rig::ready();
    rig.send(Input::CapsLock(true));
    rig.refuse();
    rig.wait_out();
    rig.refuse();
    rig.send(Input::PowerFailed(Power::Suspend));
    assert_eq!(rig.lines().len(), 4);
    // The same user again changes nothing.
    assert_eq!(rig.send(Input::SelectUser(0)), []);
    assert_eq!(rig.lines().len(), 4);
    assert_eq!(rig.send(Input::SelectUser(1)), [Action::ClearField]);
    assert_eq!(rig.scene().user, 1);
    assert_eq!(rig.lines(), [Line::Caps]);
    // The wait and the count stay: switching user resets no backoff.
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 4 });
    rig.wait_out();
    assert_eq!(rig.submit(), [Rig::create("ana")]);
    rig.reply(secret());
    rig.reply(error(ErrorType::AuthError));
    assert_eq!(rig.phase(), Phase::Waiting { seconds: 8 });
}

#[test]
fn the_user_cannot_change_under_an_attempt() {
    let mut rig = Rig::ready();
    rig.submit();
    assert_eq!(rig.send(Input::SelectUser(1)), []);
    assert_eq!(rig.scene().user, 0);
    rig.reply(Response::Success);
    assert_eq!(rig.send(Input::SelectUser(1)), []);
    assert_eq!(
        rig.reply(Response::Success),
        [Action::RememberUser("toni".to_owned()), Action::Exit]
    );
}

#[test]
fn cycling_the_session_wraps_and_needs_two() {
    let mut rig = Rig::ready();
    rig.send(Input::CycleSession);
    assert_eq!(rig.scene().session, 1);
    rig.send(Input::CycleSession);
    assert_eq!(rig.scene().session, 0);

    let mut cfg = config();
    cfg.sessions.truncate(1);
    let mut rig = Rig::new(cfg);
    assert_eq!(rig.send(Input::CycleSession), []);
    assert_eq!(rig.scene().session, 0);
}

// ---- power ----

fn press(power: Power) -> Input {
    Input::PressPower(power)
}

#[test]
fn power_off_needs_a_second_press_within_five_seconds() {
    let mut rig = Rig::ready();
    let first = rig.raw(press(Power::PowerOff));
    assert_eq!(first, [Action::WakeAt(rig.now + ARM_TIMEOUT)]);
    assert_eq!(rig.scene().armed, Some(Power::PowerOff));
    // Too late: the press arms again.
    rig.after(ARM_TIMEOUT);
    assert_eq!(rig.scene().armed, None);
    assert_eq!(rig.send(press(Power::PowerOff)), []);
    assert_eq!(rig.scene().armed, Some(Power::PowerOff));
    rig.after(MILLIS(4999));
    assert_eq!(
        rig.send(press(Power::PowerOff)),
        [Action::Power(Power::PowerOff)]
    );
    assert_eq!(rig.scene().armed, None);
    // The same holds for a reboot, and while a wait runs.
    rig.refuse();
    assert_eq!(rig.send(press(Power::Reboot)), []);
    assert_eq!(
        rig.send(press(Power::Reboot)),
        [Action::Power(Power::Reboot)]
    );
}

#[test]
fn the_arm_timeout_disarms_on_a_tick() {
    let mut rig = Rig::ready();
    rig.send(press(Power::Reboot));
    rig.after(ARM_TIMEOUT);
    rig.tick();
    assert_eq!(rig.scene().armed, None);
    assert_eq!(rig.send(press(Power::Reboot)), []);
}

#[test]
fn anything_else_disarms() {
    for input in [
        Input::FieldEdited,
        Input::Escape,
        Input::FocusLost,
        Input::Submit { empty: true },
        Input::Submit { empty: false },
        Input::SelectUser(1),
        Input::SelectUser(0),
        Input::CycleSession,
        Input::PowerFailed(Power::Suspend),
        press(Power::Reboot),
        press(Power::Suspend),
    ] {
        let mut rig = Rig::ready();
        rig.send(press(Power::PowerOff));
        rig.send(input.clone());
        assert_ne!(rig.scene().armed, Some(Power::PowerOff), "{input:?}");
        let again = rig.send(press(Power::PowerOff));
        assert!(
            !again.contains(&Action::Power(Power::PowerOff)),
            "{input:?}"
        );
    }
    // Pressing the other armed button arms that one instead.
    let mut rig = Rig::ready();
    rig.send(press(Power::PowerOff));
    assert_eq!(rig.send(press(Power::Reboot)), []);
    assert_eq!(rig.scene().armed, Some(Power::Reboot));
    // What the user did not do leaves the button armed.
    for input in [
        Input::Tick,
        Input::CapsLock(true),
        Input::Greetd(Ok(Response::Success)),
    ] {
        let mut rig = Rig::ready();
        rig.send(press(Power::PowerOff));
        rig.send(input.clone());
        assert_eq!(rig.scene().armed, Some(Power::PowerOff), "{input:?}");
        assert_eq!(
            rig.send(press(Power::PowerOff)),
            [Action::Power(Power::PowerOff)],
            "{input:?}"
        );
    }
}

#[test]
fn navigating_disarms_power() {
    // Tab moves the ring to another control: the armed button is left.
    let mut rig = Rig::ready();
    rig.send(press(Power::PowerOff));
    assert_eq!(rig.scene().armed, Some(Power::PowerOff));
    let before = rig.scene();
    let out = rig.after(SECS(1)).send(Input::Navigate);
    assert!(!out.iter().any(reaches_greetd), "{out:?}");
    assert!(!out.contains(&Action::ClearField), "{out:?}");
    assert_eq!(rig.scene().armed, None);
    // The press after it is a first press again.
    assert_eq!(rig.send(press(Power::PowerOff)), []);
    assert_eq!(rig.scene().armed, Some(Power::PowerOff));
    // Nothing else of the scene changed.
    rig.send(Input::Navigate);
    let after = rig.scene();
    assert_eq!(
        (after.phase, after.user, after.session, &after.lines),
        (before.phase, before.user, before.session, &before.lines)
    );
    // With an attempt in flight it changes nothing and sends nothing.
    let mut rig = Rig::ready();
    rig.submit();
    assert_eq!(rig.send(Input::Navigate), []);
    assert_eq!(rig.phase(), Phase::Checking);
    // It keeps the screen lit, and on a black screen it only lights it.
    let mut rig = Rig::ready();
    rig.after(SECS(59)).send(Input::Navigate);
    assert_eq!(rig.after(SECS(59)).tick(), []);
    assert_eq!(rig.phase(), Phase::Idle);
    assert_eq!(rig.after(SECS(1)).tick(), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Dimmed);
    assert_eq!(rig.send(Input::Navigate), []);
    assert_eq!(rig.phase(), Phase::Idle);
}

#[test]
fn activity_keeps_power_armed() {
    // Pointer motion arrives as activity: the hand that moves between the two
    // presses must still be able to power off.
    let mut rig = Rig::ready();
    rig.send(press(Power::PowerOff));
    rig.after(SECS(1)).send(Input::Activity);
    assert_eq!(rig.scene().armed, Some(Power::PowerOff));
    rig.after(SECS(1)).send(Input::Activity);
    assert_eq!(
        rig.send(press(Power::PowerOff)),
        [Action::Power(Power::PowerOff)]
    );
    // It does not hold the button armed past its five seconds either.
    rig.send(press(Power::Reboot));
    rig.after(MILLIS(4999)).send(Input::Activity);
    assert_eq!(rig.scene().armed, Some(Power::Reboot));
    rig.after(MILLIS(1)).send(Input::Activity);
    assert_eq!(rig.scene().armed, None);
    assert_eq!(rig.send(press(Power::Reboot)), []);
    // It still keeps the screen lit and wakes it.
    rig.after(SECS(59)).send(Input::Activity);
    assert_eq!(rig.after(SECS(59)).tick(), []);
    assert_eq!(rig.phase(), Phase::Idle);
    assert_eq!(rig.after(SECS(1)).tick(), [Action::ClearField]);
    assert_eq!(rig.send(Input::Activity), []);
    assert_eq!(rig.phase(), Phase::Idle);
}

#[test]
fn suspend_acts_at_once() {
    let mut rig = Rig::ready();
    assert_eq!(
        rig.send(press(Power::Suspend)),
        [Action::Power(Power::Suspend)]
    );
    assert_eq!(rig.scene().armed, None);
    rig.send(Input::PowerFailed(Power::Suspend));
    assert_eq!(rig.lines(), [Line::PowerFailed(Power::Suspend)]);
    // The next press takes the old failure away.
    rig.send(press(Power::Suspend));
    assert_eq!(rig.lines(), []);
}

#[test]
fn a_power_action_logind_cannot_do_is_ignored() {
    let mut cfg = config();
    cfg.can = PowerCan {
        suspend: false,
        reboot: true,
        power_off: false,
    };
    let mut rig = Rig::new(cfg);
    assert_eq!(rig.send(press(Power::Suspend)), []);
    assert_eq!(rig.send(press(Power::PowerOff)), []);
    assert_eq!(rig.scene().armed, None);
    assert_eq!(rig.send(press(Power::PowerOff)), []);
    assert_eq!(rig.send(press(Power::Reboot)), []);
    assert_eq!(
        rig.send(press(Power::Reboot)),
        [Action::Power(Power::Reboot)]
    );

    let mut rig = Rig::new(Config {
        can: PowerCan::default(),
        ..config()
    });
    for power in [Power::Suspend, Power::Reboot, Power::PowerOff] {
        assert_eq!(rig.send(press(power)), []);
        assert_eq!(rig.send(press(power)), []);
    }
}

#[test]
fn power_is_refused_while_checking() {
    let mut rig = Rig::ready();
    rig.submit();
    for _ in 0..2 {
        for power in [Power::Suspend, Power::Reboot, Power::PowerOff] {
            assert_eq!(rig.send(press(power)), []);
            assert_eq!(rig.scene().armed, None);
        }
    }
    // And while the session starts.
    rig.reply(Response::Success);
    assert_eq!(rig.phase(), Phase::Entering);
    for power in [Power::Suspend, Power::PowerOff, Power::PowerOff] {
        assert_eq!(rig.send(press(power)), []);
    }
}

// ---- dimming and the field ----

#[test]
fn sixty_idle_seconds_dim_and_clear_the_field() {
    let mut rig = Rig::ready();
    assert_eq!(rig.raw(Input::Tick), [Action::WakeAt(rig.now + DIM_AFTER)]);
    assert_eq!(rig.after(MILLIS(59_999)).tick(), []);
    assert_eq!(rig.phase(), Phase::Idle);
    rig.after(MILLIS(1));
    assert_eq!(rig.phase(), Phase::Dimmed);
    assert_eq!(rig.tick(), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Dimmed);
    // Once.
    assert_eq!(rig.after(SECS(90)).raw(Input::Tick), []);
    assert_eq!(rig.raw(Input::CapsLock(true)), []);
    assert_eq!(rig.phase(), Phase::Dimmed);
}

#[test]
fn an_attempt_in_flight_never_dims() {
    let mut rig = Rig::ready();
    rig.after(SECS(59));
    rig.submit();
    rig.after(SECS(29));
    rig.reply(info("slow"));
    rig.after(SECS(29));
    assert_eq!(rig.tick(), []);
    assert_eq!(rig.phase(), Phase::Checking);
    rig.reply(Response::Success);
    rig.after(SECS(29));
    assert_eq!(rig.tick(), []);
    assert_eq!(rig.phase(), Phase::Entering);
    // A failure leaves its line a whole minute on screen.
    assert_eq!(rig.after(SECS(1)).tick(), FAILED);
    assert_eq!(rig.after(SECS(59)).tick(), []);
    assert_eq!(rig.phase(), Phase::Idle);
    assert_eq!(rig.after(SECS(1)).tick(), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Dimmed);
}

#[test]
fn activity_undims() {
    let mut rig = Rig::ready();
    rig.after(DIM_AFTER).tick();
    assert_eq!(rig.phase(), Phase::Dimmed);
    let woke = rig.raw(Input::Activity);
    assert_eq!(woke, [Action::WakeAt(rig.now + DIM_AFTER)]);
    assert_eq!(rig.phase(), Phase::Idle);
    // Activity keeps a lit screen lit.
    for _ in 0..5 {
        rig.after(SECS(50)).send(Input::Activity);
        assert_eq!(rig.phase(), Phase::Idle);
    }
    assert_eq!(rig.after(DIM_AFTER).tick(), [Action::ClearField]);
}

#[test]
fn the_input_that_undims_is_consumed() {
    let dimmed = || {
        let mut rig = Rig::ready();
        rig.after(DIM_AFTER).tick();
        assert_eq!(rig.phase(), Phase::Dimmed);
        rig
    };
    // A submit that wakes the screen logs nobody in, and what it typed goes.
    let mut rig = dimmed();
    assert_eq!(rig.submit(), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Idle);
    assert_eq!(rig.submit(), [Rig::create("toni")]);

    let mut rig = dimmed();
    assert_eq!(rig.send(Input::FieldEdited), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Idle);

    let mut rig = dimmed();
    assert_eq!(rig.send(press(Power::Suspend)), []);
    assert_eq!(
        rig.send(press(Power::Suspend)),
        [Action::Power(Power::Suspend)]
    );

    let mut rig = dimmed();
    assert_eq!(rig.send(press(Power::PowerOff)), []);
    assert_eq!(rig.scene().armed, None);

    let mut rig = dimmed();
    assert_eq!(rig.send(Input::SelectUser(1)), []);
    assert_eq!(rig.scene().user, 0);
    assert_eq!(rig.phase(), Phase::Idle);

    let mut rig = dimmed();
    assert_eq!(rig.send(Input::CycleSession), []);
    assert_eq!(rig.scene().session, 0);
    assert_eq!(rig.phase(), Phase::Idle);

    let mut rig = dimmed();
    assert_eq!(rig.send(Input::Escape), []);
    assert_eq!(rig.phase(), Phase::Idle);

    // What is no input of the user leaves the screen black.
    let mut rig = dimmed();
    for input in [
        Input::Tick,
        Input::CapsLock(true),
        Input::FocusLost,
        Input::PowerFailed(Power::Suspend),
        Input::Greetd(Ok(Response::Success)),
    ] {
        rig.send(input);
        assert_eq!(rig.phase(), Phase::Dimmed);
    }
}

#[test]
fn an_input_that_comes_after_the_minute_finds_the_screen_dimmed() {
    // No tick ran in between: the late input still wipes the field and is
    // consumed.
    let mut rig = Rig::ready();
    rig.after(DIM_AFTER);
    assert_eq!(rig.submit(), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Idle);
    assert_eq!(rig.submit(), [Rig::create("toni")]);
}

#[test]
fn a_refusal_line_survives_the_dim() {
    let mut rig = Rig::ready();
    rig.refuse();
    rig.after(DIM_AFTER);
    assert_eq!(rig.tick(), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Dimmed);
    assert_eq!(rig.send(Input::Activity), []);
    assert_eq!(rig.phase(), Phase::Idle);
    assert_eq!(rig.lines(), [Line::Refused]);
}

#[test]
fn focus_lost_clears_the_field() {
    let mut rig = Rig::ready();
    assert_eq!(rig.send(Input::FocusLost), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Idle);
    // Also while a wait runs and while the session starts.
    rig.refuse();
    assert_eq!(rig.send(Input::FocusLost), [Action::ClearField]);
    rig.wait_out();
    rig.submit();
    rig.reply(Response::Success);
    assert_eq!(rig.send(Input::FocusLost), [Action::ClearField]);
    assert_eq!(rig.phase(), Phase::Entering);
}

#[test]
fn a_wake_is_asked_for_once() {
    let mut rig = Rig::ready();
    assert_eq!(rig.raw(Input::Tick).len(), 1);
    // Nothing moved: no second wake for the same instant.
    assert_eq!(rig.after(SECS(1)).raw(Input::Tick), []);
    assert_eq!(rig.raw(Input::CapsLock(true)), []);
}
