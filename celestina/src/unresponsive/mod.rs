//! Ending the process of a window that stopped answering (CEL-I-045, plan
//! `docs/superpowers/plans/2026-12-04-celestina-unresponsive-windows-plan.md`,
//! Task 3, decisions D3, D4 and D5).
//!
//! The notice state and the judge are pure and live in
//! [`celestina_shell::unresponsive`]. This module owns the one place where the
//! shell sends a signal to another process: the force-close worker in
//! [`kill`]. It asks `SIGTERM`, waits 3 s, then `SIGKILL`, and reports 3 s
//! after the process ended so the loop can tell whether the window went with
//! it (D5).
//!
//! The guards, all checked before any signal:
//!
//! - the pid must be a process of the shell's own user (all four uids of
//!   `/proc/<pid>/status`);
//! - it must not be PID 1, the shell, its parent, the compositor (read from
//!   `SO_PEERCRED` of a fresh connection to `$NIRI_SOCKET`; unknown means
//!   refused, D4), nor the leader of the shell's own session (a leader of
//!   another session is allowed: the launcher starts programs with `setsid`,
//!   D3);
//! - the process must still be running when the checks are done.
//!
//! Why a pidfd: a pid names whichever process holds the number now. Between
//! the notice and the signal the process may exit and its pid be reused by
//! an unrelated one. The worker opens a pidfd first, so every later step
//! (the checks, the signals, the wait) addresses that one process; it reads
//! `/proc` and the session after the pidfd exists, and a pidfd that is
//! already readable (the process exited, so `/proc` may describe a newcomer)
//! aborts without a signal. Signals go only through `pidfd_send_signal`,
//! never `kill(2)` by number.
//!
//! [`UnresponsiveNotices`] (Task 4) joins the two for the loop: it follows the
//! compositor's model, answers the notice's buttons and turns what the state
//! asks into [`Outgoing`] notices for [`crate::app::App`] to post or
//! withdraw. Its words are in [`crate::copy`].

pub mod kill;

use std::cell::OnceCell;
use std::collections::VecDeque;
use std::rc::Rc;

use celestina_shell::notifications::{
    CloseReason, IconRole, Incoming, NoticeSource, Origin, ShellOrigin,
};
use celestina_shell::unresponsive::{
    is_satellite, Effect, ForceOutcome, HungKey, NoticeView, Unresponsive, WindowFacts,
};

use crate::copy;
use crate::providers::niri::NiriModel;
use crate::providers::notifications::ShellNoticeEvent;

pub use kill::{ForceCloser, FORCE_QUEUE, GRACE, KILL_WAIT, SETTLE};

/// How a force request reaches the worker: `false` when it was refused (the
/// queue is full or the worker stopped). A closure so a test can stand in.
/// With no pid the worker only waits [`SETTLE`] before answering.
pub type CloseFn = Box<dyn Fn(HungKey, Option<i32>) -> bool>;

/// The slot the worker's [`CloseFn`] is put in once the loop runs.
pub type CloserSlot = Rc<OnceCell<CloseFn>>;

/// The longest window title the notice uses as a name.
const TITLE_CHARS: usize = 40;

const WAIT: &str = "wait";
const FORCE: &str = "force";
const DISMISS: &str = "dismiss";

/// What the loop does with a notice.
#[derive(Clone, Debug, PartialEq)]
pub enum Outgoing {
    /// Post it, or update the live one of the same origin.
    Raise(Box<Incoming>),
    /// Withdraw the live notice of this origin.
    Close(ShellOrigin),
    /// Ask the compositor to close this window.
    CloseWindow(u64),
}

/// The unresponsive-window notices: the pure state, and the way to the
/// force-close worker.
pub struct UnresponsiveNotices {
    state: Unresponsive,
    closer: CloserSlot,
    /// Whether a pid is `xwayland-satellite`; a test stands in.
    satellite: fn(i32) -> bool,
}

impl UnresponsiveNotices {
    #[must_use]
    pub fn new(closer: CloserSlot) -> Self {
        Self {
            state: Unresponsive::default(),
            closer,
            satellite: pid_is_satellite,
        }
    }

    /// The model changed: the notices that follow.
    pub fn follow(&mut self, model: &NiriModel) -> Vec<Outgoing> {
        let effects = self.state.sync(&facts(model, self.satellite));
        self.apply(effects)
    }

    /// The person answered a notice, or it ended. A notice this module's
    /// own withdrawal ended is not an answer.
    pub fn chosen(&mut self, event: &ShellNoticeEvent) -> Vec<Outgoing> {
        let (origin, answer, closed) = match event {
            ShellNoticeEvent::Invoked { origin, key } => (origin, key.as_str(), false),
            ShellNoticeEvent::Closed { origin, reason } => {
                if *reason == CloseReason::Requested {
                    return Vec::new();
                }
                // Dismissed or expired: the person chose to wait.
                (origin, WAIT, true)
            }
        };
        if origin.source != NoticeSource::Unresponsive {
            return Vec::new();
        }
        let Some(key) = HungKey::from_slot(origin.slot) else {
            return Vec::new();
        };
        let effects = match answer {
            WAIT | DISMISS => self.state.wait(key),
            FORCE => self.state.force(key),
            _ => Vec::new(),
        };
        let mut out = self.apply(effects);
        if closed {
            // The notice is gone already.
            out.retain(|outgoing| !matches!(outgoing, Outgoing::Close(_)));
        }
        out
    }

    /// The force-close worker's answer.
    pub fn finished(&mut self, key: HungKey, outcome: ForceOutcome) -> Vec<Outgoing> {
        let effects = self.state.force_finished(key, outcome);
        self.apply(effects)
    }

    /// Turns effects into notices; a force nobody can carry out fails at once.
    fn apply(&mut self, effects: Vec<Effect>) -> Vec<Outgoing> {
        let mut pending: VecDeque<Effect> = effects.into();
        let mut out = Vec::new();
        while let Some(effect) = pending.pop_front() {
            match effect {
                Effect::Show { key, view } => {
                    out.push(Outgoing::Raise(Box::new(incoming(key, &view))))
                }
                Effect::Withdraw { key } => out.push(Outgoing::Close(origin(key))),
                Effect::Force { key, pid } => {
                    let sent = self.closer.get().is_some_and(|close| close(key, Some(pid)));
                    if !sent {
                        pending.extend(self.state.force_finished(key, ForceOutcome::Failed));
                    }
                }
                Effect::Close { key, window } => {
                    if self.closer.get().is_some_and(|close| close(key, None)) {
                        out.push(Outgoing::CloseWindow(window));
                    } else {
                        pending.extend(self.state.force_finished(key, ForceOutcome::Failed));
                    }
                }
            }
        }
        out
    }
}

fn origin(key: HungKey) -> ShellOrigin {
    ShellOrigin {
        source: NoticeSource::Unresponsive,
        slot: key.slot(),
    }
}

/// The notice for `view`: persistent, and in place of its live one.
fn incoming(key: HungKey, view: &NoticeView) -> Incoming {
    let base = Incoming {
        app_name: copy::POLKIT_NOTICE_APP.to_owned(),
        app_icon: "hourglass".to_owned(),
        expire_timeout: 0,
        origin: Origin::Shell(origin(key)),
        ..Incoming::default()
    };
    match view {
        NoticeView::Hung { name } => Incoming {
            summary: copy::unresponsive_summary(name),
            body: copy::UNRESPONSIVE_BODY.to_owned(),
            actions: [
                WAIT,
                copy::UNRESPONSIVE_WAIT,
                FORCE,
                copy::UNRESPONSIVE_FORCE,
            ]
            .map(str::to_owned)
            .to_vec(),
            danger: Some(FORCE.to_owned()),
            icon_role: Some(IconRole::Warning),
            ..base
        },
        NoticeView::Forcing { name } => Incoming {
            summary: copy::unresponsive_summary(name),
            body: copy::unresponsive_closing(name),
            busy: true,
            icon_role: Some(IconRole::Warning),
            ..base
        },
        NoticeView::CouldNotClose {
            name,
            process_known,
        } => Incoming {
            summary: copy::unresponsive_failed(name),
            body: if *process_known {
                copy::UNRESPONSIVE_FORCE_FAILED_BODY
            } else {
                copy::UNRESPONSIVE_FAILED_BODY
            }
            .to_owned(),
            actions: [DISMISS, copy::UNRESPONSIVE_DISMISS]
                .map(str::to_owned)
                .to_vec(),
            icon_role: Some(IconRole::Danger),
            ..base
        },
    }
}

/// An X11 window's pid is the satellite's.
fn pid_is_satellite(pid: i32) -> bool {
    kill::read_comm(pid).is_some_and(|comm| is_satellite(&comm))
}

/// What the state needs of every window of the model (decision D2 for the
/// name).
fn facts(model: &NiriModel, satellite: fn(i32) -> bool) -> Vec<WindowFacts> {
    model
        .windows
        .iter()
        .map(|window| {
            let named = |text: &Option<String>| {
                text.as_deref()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .map(str::to_owned)
            };
            let name = named(&window.app_name)
                .or_else(|| named(&window.app_id))
                .or_else(|| {
                    named(&window.title).map(|title| title.chars().take(TITLE_CHARS).collect())
                })
                .unwrap_or_else(|| copy::UNRESPONSIVE_UNNAMED.to_owned());
            WindowFacts {
                id: window.id,
                pid: window.pid,
                app_id: window.app_id.clone(),
                name,
                unresponsive: window.is_unresponsive,
                // Only a hung window can be forced: no `/proc` read for the rest.
                x11: window.is_unresponsive && window.pid.is_some_and(satellite),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;
    use crate::providers::niri::Window;

    fn hung_window(pid: Option<i32>) -> Window {
        Window {
            id: 7,
            app_id: Some("firefox".to_owned()),
            app_name: Some("Firefox".to_owned()),
            pid,
            is_unresponsive: true,
            ..Window::default()
        }
    }

    fn model(windows: Vec<Window>) -> NiriModel {
        NiriModel {
            windows,
            ..NiriModel::default()
        }
    }

    const KEY: HungKey = HungKey::Pid(4242);

    fn notice_origin() -> ShellOrigin {
        origin(KEY)
    }

    fn invoked(key: &str) -> ShellNoticeEvent {
        ShellNoticeEvent::Invoked {
            origin: notice_origin(),
            key: key.to_owned(),
        }
    }

    fn closed(reason: CloseReason) -> ShellNoticeEvent {
        ShellNoticeEvent::Closed {
            origin: notice_origin(),
            reason,
        }
    }

    fn no_closer() -> UnresponsiveNotices {
        UnresponsiveNotices::new(Rc::new(OnceCell::new()))
    }

    type Requests = Rc<RefCell<Vec<(HungKey, Option<i32>)>>>;

    /// Notices with a closer that records its requests and takes them.
    fn with_closer() -> (UnresponsiveNotices, Requests) {
        let requests = Rc::new(RefCell::new(Vec::new()));
        let seen = Rc::clone(&requests);
        let slot: CloserSlot = Rc::new(OnceCell::new());
        let close: CloseFn = Box::new(move |key, pid| {
            seen.borrow_mut().push((key, pid));
            true
        });
        assert!(slot.set(close).is_ok());
        (UnresponsiveNotices::new(slot), requests)
    }

    /// The one notice raised.
    fn raised(out: &[Outgoing]) -> &Incoming {
        match out {
            [Outgoing::Raise(incoming)] => incoming,
            other => panic!("expected one notice, got {other:?}"),
        }
    }

    fn announced(notices: &mut UnresponsiveNotices) {
        let out = notices.follow(&model(vec![hung_window(Some(4242))]));
        assert_eq!(out.len(), 1);
    }

    #[test]
    fn flag_posts_the_hung_notice() {
        let mut notices = no_closer();
        let out = notices.follow(&model(vec![hung_window(Some(4242))]));
        let notice = raised(&out);
        assert_eq!(notice.summary, copy::unresponsive_summary("Firefox"));
        assert_eq!(notice.body, copy::UNRESPONSIVE_BODY);
        assert_eq!(
            notice.actions,
            [
                "wait",
                copy::UNRESPONSIVE_WAIT,
                "force",
                copy::UNRESPONSIVE_FORCE
            ]
        );
        assert_eq!(notice.danger.as_deref(), Some("force"));
        assert_eq!(notice.expire_timeout, 0);
        assert_eq!(notice.app_icon, "hourglass");
        assert_eq!(notice.icon_role, Some(IconRole::Warning));
        assert!(!notice.busy);
        assert_eq!(notice.origin, Origin::Shell(notice_origin()));
        assert!(
            notices
                .follow(&model(vec![hung_window(Some(4242))]))
                .is_empty(),
            "once"
        );
    }

    #[test]
    fn answer_withdraws() {
        let mut notices = no_closer();
        announced(&mut notices);
        assert_eq!(
            notices.chosen(&invoked("wait")),
            vec![Outgoing::Close(notice_origin())]
        );
    }

    #[test]
    fn wait_dismisses_without_reposting() {
        let mut notices = no_closer();
        announced(&mut notices);
        // The person closed the notice: nothing to withdraw, nothing back.
        assert!(notices.chosen(&closed(CloseReason::Dismissed)).is_empty());
        assert!(notices
            .follow(&model(vec![hung_window(Some(4242))]))
            .is_empty());
        // The window recovers and hangs again: announced anew.
        assert!(notices.follow(&model(vec![Window::default()])).is_empty());
        assert_eq!(
            notices.follow(&model(vec![hung_window(Some(4242))])).len(),
            1
        );
    }

    #[test]
    fn own_close_is_not_taken_for_a_wait() {
        let (mut notices, requests) = with_closer();
        announced(&mut notices);
        assert!(notices.chosen(&closed(CloseReason::Requested)).is_empty());
        // Still announced: the force still works.
        let out = notices.chosen(&invoked("force"));
        assert!(raised(&out).busy);
        assert_eq!(requests.borrow().as_slice(), [(KEY, Some(4242))]);
    }

    #[test]
    fn force_shows_the_spinner_then_ends() {
        let (mut notices, requests) = with_closer();
        announced(&mut notices);
        let out = notices.chosen(&invoked("force"));
        let notice = raised(&out);
        assert!(notice.busy);
        assert!(notice.actions.is_empty());
        assert_eq!(notice.body, copy::unresponsive_closing("Firefox"));
        assert_eq!(notice.origin, Origin::Shell(notice_origin()));
        assert_eq!(requests.borrow().as_slice(), [(KEY, Some(4242))]);

        // The window went with the process: the notice goes.
        assert_eq!(
            notices.follow(&model(Vec::new())),
            vec![Outgoing::Close(notice_origin())]
        );

        // Another run: the window is still there when the worker reports.
        let (mut notices, _) = with_closer();
        announced(&mut notices);
        notices.chosen(&invoked("force"));
        let out = notices.finished(KEY, ForceOutcome::Ended);
        let notice = raised(&out);
        assert_eq!(notice.summary, copy::unresponsive_failed("Firefox"));
        assert_eq!(notice.body, copy::UNRESPONSIVE_FORCE_FAILED_BODY);
        assert_eq!(notice.icon_role, Some(IconRole::Danger));
    }

    #[test]
    fn x11_window_is_asked_to_close_and_no_pid_is_signalled() {
        let (mut notices, requests) = with_closer();
        notices.satellite = |pid| pid == 900;
        notices.follow(&model(vec![hung_window(Some(900))]));
        let key = HungKey::Window(7);
        let out = notices.chosen(&ShellNoticeEvent::Invoked {
            origin: origin(key),
            key: FORCE.to_owned(),
        });
        assert!(matches!(
            out.as_slice(),
            [Outgoing::Raise(notice), Outgoing::CloseWindow(7)] if notice.busy
        ));
        assert_eq!(requests.borrow().as_slice(), [(key, None)]);
    }

    #[test]
    fn no_pid_offers_only_dismiss() {
        let mut notices = no_closer();
        let out = notices.follow(&model(vec![hung_window(None)]));
        assert_eq!(raised(&out).summary, copy::unresponsive_summary("Firefox"));
        let key = HungKey::Window(7);
        let out = notices.chosen(&ShellNoticeEvent::Invoked {
            origin: origin(key),
            key: FORCE.to_owned(),
        });
        let notice = raised(&out);
        assert_eq!(notice.summary, copy::unresponsive_failed("Firefox"));
        assert_eq!(notice.body, copy::UNRESPONSIVE_FAILED_BODY);
        assert_eq!(notice.actions, ["dismiss", copy::UNRESPONSIVE_DISMISS]);
        assert_eq!(notice.danger, None);
        assert_eq!(notice.icon_role, Some(IconRole::Danger));
        assert!(!notice.busy);
    }

    #[test]
    fn a_force_nobody_can_carry_out_fails_at_once() {
        let mut notices = no_closer();
        announced(&mut notices);
        let out = notices.chosen(&invoked("force"));
        // The spinner, then the failure in its place.
        let [Outgoing::Raise(first), Outgoing::Raise(last)] = out.as_slice() else {
            panic!("expected two notices, got {out:?}");
        };
        assert!(first.busy);
        assert_eq!(last.summary, copy::unresponsive_failed("Firefox"));
        assert_eq!(last.body, copy::UNRESPONSIVE_FORCE_FAILED_BODY);
        assert_eq!(first.origin, last.origin);
    }

    #[test]
    fn name_falls_back_to_app_id_then_title_then_unnamed() {
        let title = "t".repeat(60);
        let windows = vec![
            Window {
                id: 1,
                app_id: Some("firefox".to_owned()),
                app_name: Some("Firefox".to_owned()),
                title: Some("page".to_owned()),
                ..Window::default()
            },
            Window {
                id: 2,
                app_id: Some("firefox".to_owned()),
                title: Some("page".to_owned()),
                ..Window::default()
            },
            Window {
                id: 3,
                app_id: Some("  ".to_owned()),
                title: Some(title),
                ..Window::default()
            },
            Window {
                id: 4,
                ..Window::default()
            },
        ];
        let names: Vec<String> = facts(&model(windows), |_| false)
            .into_iter()
            .map(|facts| facts.name)
            .collect();
        assert_eq!(
            names,
            [
                "Firefox".to_owned(),
                "firefox".to_owned(),
                "t".repeat(TITLE_CHARS),
                copy::UNRESPONSIVE_UNNAMED.to_owned(),
            ]
        );
    }

    #[test]
    fn stock_niri_model_posts_nothing() {
        let mut notices = no_closer();
        let windows = vec![
            Window {
                is_unresponsive: false,
                ..hung_window(Some(4242))
            },
            Window {
                id: 8,
                is_unresponsive: false,
                ..hung_window(None)
            },
        ];
        assert!(notices.follow(&model(windows)).is_empty());
    }
}
