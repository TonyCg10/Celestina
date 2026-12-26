//! Following a Wi-Fi join to its outcome. NetworkManager answers the
//! activation call at once; whether the network was reached is told later by
//! the active connection's `StateChanged` and, for the reason a Wi-Fi join
//! failed, by the device's. A reader thread turns both signals into events;
//! a follower thread resolves them into one verdict within a deadline, then
//! settles: saves a new profile once the join works (and only then deletes
//! the profile it replaces), or on a failure deletes the profile it created,
//! marks the SSID failed and says so in a notice.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, MessageIterator};
use zbus::message::Type as MessageType;
use zbus::zvariant::OwnedObjectPath;
use zbus::MatchRule;

use super::{
    proxy, FailedJoins, Notify, ACTIVE_ACTIVATED, ACTIVE_DEACTIVATED, IFACE_ACTIVE,
    IFACE_CONNECTION, IFACE_DEVICE, NM,
};
use crate::bus::signal_header;
use crate::error::join_failed_message;
use crate::model::JoinFailure;

/// `NM_ACTIVE_CONNECTION_STATE_REASON_USER_DISCONNECTED` and
/// `_DEVICE_DISCONNECTED`: the join was called off, it did not fail (unless
/// the device failed first: see `join_verdict`).
const REASON_USER_DISCONNECTED: u32 = 2;
const REASON_DEVICE_DISCONNECTED: u32 = 3;
/// `NM_ACTIVE_CONNECTION_STATE_REASON_NO_SECRETS` and `_LOGIN_FAILED`: the
/// secret was missing or wrong.
const REASON_NO_SECRETS: u32 = 9;
const REASON_LOGIN_FAILED: u32 = 10;
/// `NM_ACTIVE_CONNECTION_STATE_REASON_CONNECTION_REMOVED`: the profile was
/// deleted, by the person or by this client replacing it.
const REASON_CONNECTION_REMOVED: u32 = 11;
/// `NM_DEVICE_STATE_FAILED`: the device gave up on the connection; its
/// `StateChanged` then carries why.
const DEVICE_FAILED: u32 = 120;
/// `NM_DEVICE_STATE_REASON_NO_SECRETS`: secrets were required and not
/// provided, which is how a wrong WPA passphrase ends. `_SUPPLICANT_DISCONNECT`
/// (8) is deliberately not a secret: the header names it only "802.1x
/// supplicant disconnected", which an access point dropping the link also
/// causes, and asking for a password then would be wrong.
const DEVICE_REASON_NO_SECRETS: u32 = 7;
/// The longest a join is followed; the bound only frees the thread when
/// NetworkManager never settles the activation. It outlasts several secret
/// prompts of up to 120 s each: a follower that gave up while the shell's agent
/// asked again would never save the new (volatile) profile once the join
/// worked.
pub(super) const JOIN_TIMEOUT: Duration = Duration::from_secs(600);
/// How long a connection that ended as "device disconnected" waits for the
/// device's `FAILED` to arrive, when its signal comes second.
const DEVICE_GRACE: Duration = Duration::from_millis(500);

/// What one `StateChanged(state, reason)` means for a join under way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinOutcome {
    /// Not decided yet: still activating, or deactivating.
    Pending,
    /// The network was reached: keep (save) the profile.
    Keep,
    /// The join failed: any other reason (a wrong passphrase reads
    /// `NO_SECRETS` 9 on a VPN, a network out of reach `CONNECT_TIMEOUT` 6):
    /// drop the new profile.
    Discard,
    /// Called off by the person, by the device going away or by the profile
    /// being removed: not a failure.
    Cancelled,
}

#[must_use]
pub fn join_outcome(state: u32, reason: u32) -> JoinOutcome {
    match state {
        ACTIVE_ACTIVATED => JoinOutcome::Keep,
        ACTIVE_DEACTIVATED
            if matches!(
                reason,
                REASON_USER_DISCONNECTED | REASON_DEVICE_DISCONNECTED | REASON_CONNECTION_REMOVED
            ) =>
        {
            JoinOutcome::Cancelled
        }
        ACTIVE_DEACTIVATED => JoinOutcome::Discard,
        // Activating, deactivating (the reason comes with deactivated) or a
        // state this client does not know.
        _ => JoinOutcome::Pending,
    }
}

/// Why a join failed, from the active connection's deactivation reason: a
/// missing or wrong secret reads `Secret`, anything else `Other`.
#[must_use]
pub fn join_failure(reason: u32) -> JoinFailure {
    match reason {
        REASON_NO_SECRETS | REASON_LOGIN_FAILED => JoinFailure::Secret,
        _ => JoinFailure::Other,
    }
}

/// Why a join failed, from the device's `StateChanged` reason on its way to
/// `FAILED`: only missing secrets read `Secret`.
#[must_use]
pub fn device_join_failure(reason: u32) -> JoinFailure {
    if reason == DEVICE_REASON_NO_SECRETS {
        JoinFailure::Secret
    } else {
        JoinFailure::Other
    }
}

/// The verdict on a join: the outcome and, for a failure, why. `device_failed`
/// is the reason the join's device gave when it passed through `FAILED`.
///
/// | active state | reason | device failed | outcome, failure |
/// |---|---|---|---|
/// | activated | any | any | Keep, Other |
/// | deactivated | 2, 11 | any | Cancelled, Other |
/// | deactivated | 3 | no | Cancelled, Other |
/// | deactivated | 3 | yes | Discard, by the device reason |
/// | deactivated | 9, 10 | any | Discard, Secret |
/// | deactivated | other | any | Discard, by the device reason if it failed, else Other |
/// | other | any | any | Pending, Other |
#[must_use]
pub fn join_verdict(
    state: u32,
    reason: u32,
    device_failed: Option<u32>,
) -> (JoinOutcome, JoinFailure) {
    let failure = || {
        if join_failure(reason) == JoinFailure::Secret {
            JoinFailure::Secret
        } else {
            device_failed.map_or(JoinFailure::Other, device_join_failure)
        }
    };
    match join_outcome(state, reason) {
        JoinOutcome::Cancelled
            if reason == REASON_DEVICE_DISCONNECTED && device_failed.is_some() =>
        {
            (JoinOutcome::Discard, failure())
        }
        JoinOutcome::Discard => (JoinOutcome::Discard, failure()),
        outcome => (outcome, JoinFailure::Other),
    }
}

/// One signal that matters to a join.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Event {
    /// The active connection's `StateChanged(state, reason)`; a state read
    /// at the start carries reason 0.
    Active { state: u32, reason: u32 },
    /// The device's `StateChanged(new, old, reason)`: the new state and why.
    Device { state: u32, reason: u32 },
}

/// What the events seen so far add up to.
#[derive(Debug, Default)]
struct Tracker {
    /// The reason the device gave when it passed through `FAILED`.
    device_failed: Option<u32>,
}

impl Tracker {
    /// Takes one event; returns the verdict when it settles the join.
    fn feed(&mut self, event: Event) -> Option<(JoinOutcome, JoinFailure)> {
        match event {
            Event::Device { state, reason } => {
                if state == DEVICE_FAILED {
                    self.device_failed = Some(reason);
                }
                None
            }
            Event::Active { state, reason } => {
                let verdict = join_verdict(state, reason, self.device_failed);
                (verdict.0 != JoinOutcome::Pending).then_some(verdict)
            }
        }
    }
}

/// Reads events until one settles the join, or `timeout` passes, or the
/// reader is gone: those two end as `Pending`, which settles nothing. A
/// connection that ends as "device disconnected" with no device failure seen
/// yet waits up to `grace` for it: the two signals can arrive in either
/// order.
fn resolve(
    events: &Receiver<Event>,
    tracker: &mut Tracker,
    timeout: Duration,
    grace: Duration,
) -> (JoinOutcome, JoinFailure) {
    let deadline = Instant::now().checked_add(timeout);
    loop {
        let left = deadline.map_or(timeout, |at| at.saturating_duration_since(Instant::now()));
        match events.recv_timeout(left) {
            Ok(event) => {
                let waits_for_device = event
                    == Event::Active {
                        state: ACTIVE_DEACTIVATED,
                        reason: REASON_DEVICE_DISCONNECTED,
                    }
                    && tracker.device_failed.is_none();
                if let Some(verdict) = tracker.feed(event) {
                    if waits_for_device {
                        return await_device(events, tracker, grace, verdict);
                    }
                    return verdict;
                }
            }
            Err(_) => return (JoinOutcome::Pending, JoinFailure::Other),
        }
    }
}

/// Gives the device `grace` to report `FAILED` after its connection ended as
/// "device disconnected"; `verdict` stands when it does not.
fn await_device(
    events: &Receiver<Event>,
    tracker: &mut Tracker,
    grace: Duration,
    verdict: (JoinOutcome, JoinFailure),
) -> (JoinOutcome, JoinFailure) {
    let deadline = Instant::now().checked_add(grace);
    loop {
        let left = deadline.map_or(grace, |at| at.saturating_duration_since(Instant::now()));
        match events.recv_timeout(left) {
            Ok(event) => {
                tracker.feed(event);
                if tracker.device_failed.is_some() {
                    return join_verdict(
                        ACTIVE_DEACTIVATED,
                        REASON_DEVICE_DISCONNECTED,
                        tracker.device_failed,
                    );
                }
            }
            Err(_) => return verdict,
        }
    }
}

/// One thing settling a join does, in order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    ClearFailure,
    RecordFailure(JoinFailure),
    SaveNew,
    DeleteNew,
    DeleteOld,
    Notify,
}

/// What settling does. `has_new`: the join created a volatile profile.
/// `has_old`: it replaces a saved profile. The old profile goes only after
/// the new one is saved, and only when the join worked.
fn settle_plan(
    outcome: JoinOutcome,
    failure: JoinFailure,
    has_new: bool,
    has_old: bool,
) -> Vec<Step> {
    let mut steps = Vec::new();
    match outcome {
        JoinOutcome::Keep => {
            steps.push(Step::ClearFailure);
            if has_new {
                steps.push(Step::SaveNew);
                if has_old {
                    steps.push(Step::DeleteOld);
                }
            }
        }
        JoinOutcome::Discard => {
            steps.push(Step::RecordFailure(failure));
            if has_new {
                steps.push(Step::DeleteNew);
            }
            steps.push(Step::Notify);
        }
        // A volatile profile leaves with its deactivation on its own.
        JoinOutcome::Cancelled | JoinOutcome::Pending => {}
    }
    steps
}

/// Whether a planned step still runs: the old profile goes only when the new
/// one was saved.
fn runs(step: Step, saved: bool) -> bool {
    saved || step != Step::DeleteOld
}

/// One join to follow.
pub(super) struct Join {
    pub connection: Connection,
    pub active: OwnedObjectPath,
    /// The device carrying the join: its `StateChanged` says why it failed.
    pub device: OwnedObjectPath,
    /// The profile `AddAndActivateConnection2` created, still volatile; `None`
    /// for a saved profile, which is never deleted here.
    pub volatile: Option<OwnedObjectPath>,
    /// The saved profile the new one replaces (`rejoin`): deleted only once
    /// the new one works.
    pub replaces: Option<OwnedObjectPath>,
    pub ssid: Vec<u8>,
    pub failed: FailedJoins,
    pub notify: Option<Notify>,
}

/// Spawns the follower. It ends with the join's verdict, or at `JOIN_TIMEOUT`.
pub(super) fn follow(join: Join) {
    let spawned = std::thread::Builder::new()
        .name("cuprita-nm-join".to_owned())
        .spawn(move || {
            let (sender, events) = mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            let reader = {
                let (connection, active, device) = (
                    join.connection.clone(),
                    join.active.clone(),
                    join.device.clone(),
                );
                let stop = Arc::clone(&stop);
                std::thread::Builder::new()
                    .name("cuprita-nm-join-signals".to_owned())
                    .spawn(move || read_events(&connection, &active, &device, &sender, &stop))
            };
            if let Err(error) = reader {
                eprintln!("Cuprita: cannot follow the Wi-Fi join: {error}");
                return;
            }
            let (outcome, failure) =
                resolve(&events, &mut Tracker::default(), JOIN_TIMEOUT, DEVICE_GRACE);
            // The reader ends at the next signal it sees.
            stop.store(true, Ordering::Relaxed);
            settle(&join, outcome, failure);
        });
    if let Err(error) = spawned {
        eprintln!("Cuprita: cannot follow the Wi-Fi join: {error}");
    }
}

/// The device's `(state, reason)` when it is in `FAILED`.
fn device_failure_now(connection: &Connection, device: &OwnedObjectPath) -> Option<u32> {
    let (state, reason): (u32, u32) = proxy(connection, device.as_str(), IFACE_DEVICE)
        .ok()?
        .get_property("StateReason")
        .ok()?;
    (state == DEVICE_FAILED).then_some(reason)
}

/// Turns the signals of the active connection and of its device into events.
/// Subscribes first, then reads the state once: a join decided between the
/// call's answer and the subscription is still seen.
fn read_events(
    connection: &Connection,
    active: &OwnedObjectPath,
    device: &OwnedObjectPath,
    sender: &Sender<Event>,
    stop: &AtomicBool,
) {
    let messages = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(NM)
        .and_then(|b| b.member("StateChanged"))
        .map(|b| b.build())
        .and_then(|rule| MessageIterator::for_match_rule(rule, connection, None));
    let messages = match messages {
        Ok(messages) => messages,
        Err(error) => {
            eprintln!("Cuprita: cannot follow the Wi-Fi join: {error}");
            return;
        }
    };
    // A device that already failed, or a connection already over, is read now.
    let initial = proxy(connection, active.as_str(), IFACE_ACTIVE)
        .and_then(|p| p.get_property::<u32>("State").map_err(super::map_error));
    let state = initial.unwrap_or(ACTIVE_DEACTIVATED);
    if state == ACTIVE_DEACTIVATED {
        if let Some(reason) = device_failure_now(connection, device) {
            let _ = sender.send(Event::Device {
                state: DEVICE_FAILED,
                reason,
            });
        }
    }
    if sender.send(Event::Active { state, reason: 0 }).is_err() {
        return;
    }
    for message in messages {
        if stop.load(Ordering::Relaxed) {
            return;
        }
        let Ok(message) = message else { continue };
        let (path, interface, _) = signal_header(&message);
        let body = message.body();
        let event = if path == active.as_str() && interface == IFACE_ACTIVE {
            body.deserialize::<(u32, u32)>()
                .ok()
                .map(|(state, reason)| Event::Active { state, reason })
        } else if path == device.as_str() && interface == IFACE_DEVICE {
            body.deserialize::<(u32, u32, u32)>()
                .ok()
                .map(|(state, _old, reason)| Event::Device { state, reason })
        } else {
            None
        };
        let Some(event) = event else { continue };
        // The connection can end as "device disconnected" before this thread
        // has seen the device fail: ask the device once.
        if let Event::Active {
            state: ACTIVE_DEACTIVATED,
            ..
        } = event
        {
            if let Some(reason) = device_failure_now(connection, device) {
                let _ = sender.send(Event::Device {
                    state: DEVICE_FAILED,
                    reason,
                });
            }
        }
        if sender.send(event).is_err() {
            return;
        }
    }
}

fn settle(join: &Join, outcome: JoinOutcome, failure: JoinFailure) {
    let lock = || join.failed.lock().unwrap_or_else(PoisonError::into_inner);
    let delete = |profile: &OwnedObjectPath| {
        // Best effort: a profile may already be gone.
        let _ = proxy(&join.connection, profile.as_str(), IFACE_CONNECTION)
            .and_then(|p| p.call::<_, _, ()>("Delete", &()).map_err(super::map_error));
    };
    let plan = settle_plan(
        outcome,
        failure,
        join.volatile.is_some(),
        join.replaces.is_some(),
    );
    let mut saved = true;
    for step in plan {
        if !runs(step, saved) {
            continue;
        }
        match step {
            Step::ClearFailure => {
                lock().remove(&join.ssid);
            }
            Step::RecordFailure(failure) => {
                lock().insert(join.ssid.clone(), failure);
            }
            Step::SaveNew => {
                if let Some(profile) = &join.volatile {
                    let result = proxy(&join.connection, profile.as_str(), IFACE_CONNECTION)
                        .and_then(|p| p.call::<_, _, ()>("Save", &()).map_err(super::map_error));
                    if let Err(error) = result {
                        eprintln!("Cuprita: the new Wi-Fi profile could not be saved: {error}");
                        saved = false;
                    }
                }
            }
            Step::DeleteNew => {
                if let Some(profile) = &join.volatile {
                    delete(profile);
                }
            }
            Step::DeleteOld => {
                if let Some(profile) = &join.replaces {
                    delete(profile);
                }
            }
            Step::Notify => {
                if let Some(notify) = &join.notify {
                    notify(join_failed_message(&String::from_utf8_lossy(&join.ssid)));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nm::{ACTIVE_ACTIVATING, ACTIVE_DEACTIVATING};

    /// `NM_ACTIVE_CONNECTION_STATE_REASON_CONNECT_TIMEOUT`.
    const REASON_CONNECT_TIMEOUT: u32 = 6;

    #[test]
    fn activated_keeps_the_profile() {
        assert_eq!(join_outcome(ACTIVE_ACTIVATED, 0), JoinOutcome::Keep);
    }

    #[test]
    fn a_wrong_passphrase_discards_it() {
        assert_eq!(
            join_outcome(ACTIVE_DEACTIVATED, REASON_NO_SECRETS),
            JoinOutcome::Discard
        );
        assert_eq!(
            join_outcome(ACTIVE_DEACTIVATED, REASON_CONNECT_TIMEOUT),
            JoinOutcome::Discard
        );
    }

    #[test]
    fn a_missing_or_wrong_secret_is_a_secret_failure() {
        assert_eq!(join_failure(REASON_NO_SECRETS), JoinFailure::Secret);
        assert_eq!(join_failure(REASON_LOGIN_FAILED), JoinFailure::Secret);
    }

    #[test]
    fn any_other_reason_is_another_failure() {
        assert_eq!(join_failure(REASON_CONNECT_TIMEOUT), JoinFailure::Other);
        assert_eq!(join_failure(0), JoinFailure::Other);
        assert_eq!(join_failure(11), JoinFailure::Other);
        assert_eq!(join_failure(u32::MAX), JoinFailure::Other);
    }

    #[test]
    fn calling_it_off_is_not_a_failure() {
        assert_eq!(
            join_outcome(ACTIVE_DEACTIVATED, REASON_USER_DISCONNECTED),
            JoinOutcome::Cancelled
        );
        assert_eq!(
            join_outcome(ACTIVE_DEACTIVATED, REASON_DEVICE_DISCONNECTED),
            JoinOutcome::Cancelled
        );
    }

    #[test]
    fn activating_and_deactivating_wait() {
        assert_eq!(join_outcome(ACTIVE_ACTIVATING, 0), JoinOutcome::Pending);
        assert_eq!(join_outcome(ACTIVE_DEACTIVATING, 0), JoinOutcome::Pending);
    }

    use std::sync::mpsc;

    /// `NM_DEVICE_STATE_REASON_NO_SECRETS` and `_SUPPLICANT_DISCONNECT`.
    const DEV_NO_SECRETS: u32 = 7;
    const DEV_SUPPLICANT_DISCONNECT: u32 = 8;

    #[test]
    fn only_missing_secrets_on_the_device_read_as_a_secret() {
        assert_eq!(device_join_failure(DEV_NO_SECRETS), JoinFailure::Secret);
        assert_eq!(
            device_join_failure(DEV_SUPPLICANT_DISCONNECT),
            JoinFailure::Other
        );
        assert_eq!(device_join_failure(0), JoinFailure::Other);
    }

    #[test]
    fn removing_the_profile_is_not_a_failure() {
        assert_eq!(
            join_outcome(ACTIVE_DEACTIVATED, REASON_CONNECTION_REMOVED),
            JoinOutcome::Cancelled
        );
    }

    #[test]
    fn verdict_table() {
        let v = join_verdict;
        // A wrong passphrase: the device failed for lack of secrets, then the
        // active connection ended as "device disconnected".
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 3, Some(DEV_NO_SECRETS)),
            (JoinOutcome::Discard, JoinFailure::Secret)
        );
        // The device failed for another reason.
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 3, Some(5)),
            (JoinOutcome::Discard, JoinFailure::Other)
        );
        // The same reason with no device failure: the device went away.
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 3, None),
            (JoinOutcome::Cancelled, JoinFailure::Other)
        );
        // A user disconnect stays one, even after a failed device.
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 2, None),
            (JoinOutcome::Cancelled, JoinFailure::Other)
        );
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 2, Some(DEV_NO_SECRETS)),
            (JoinOutcome::Cancelled, JoinFailure::Other)
        );
        // Active-connection secret reasons (a VPN) win.
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 9, None),
            (JoinOutcome::Discard, JoinFailure::Secret)
        );
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 10, Some(5)),
            (JoinOutcome::Discard, JoinFailure::Secret)
        );
        // A timeout, and a state that read already as deactivated.
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 6, None),
            (JoinOutcome::Discard, JoinFailure::Other)
        );
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 0, Some(DEV_NO_SECRETS)),
            (JoinOutcome::Discard, JoinFailure::Secret)
        );
        // Removed profile: not a failure, whatever the device did.
        assert_eq!(
            v(ACTIVE_DEACTIVATED, 11, Some(DEV_NO_SECRETS)),
            (JoinOutcome::Cancelled, JoinFailure::Other)
        );
        assert_eq!(
            v(ACTIVE_ACTIVATED, 0, None),
            (JoinOutcome::Keep, JoinFailure::Other)
        );
        assert_eq!(
            v(ACTIVE_ACTIVATING, 0, Some(DEV_NO_SECRETS)),
            (JoinOutcome::Pending, JoinFailure::Other)
        );
    }

    const SHORT: Duration = Duration::from_millis(20);

    #[test]
    fn a_failed_device_then_a_disconnected_connection_is_a_secret_failure() {
        let (tx, rx) = mpsc::channel();
        tx.send(Event::Device {
            state: DEVICE_FAILED,
            reason: DEV_NO_SECRETS,
        })
        .unwrap();
        tx.send(Event::Active {
            state: ACTIVE_DEACTIVATED,
            reason: 3,
        })
        .unwrap();
        assert_eq!(
            resolve(&rx, &mut Tracker::default(), SHORT, SHORT),
            (JoinOutcome::Discard, JoinFailure::Secret)
        );
    }

    #[test]
    fn other_device_states_do_not_count_as_a_failure() {
        let (tx, rx) = mpsc::channel();
        tx.send(Event::Device {
            state: 100,
            reason: 0,
        })
        .unwrap();
        tx.send(Event::Active {
            state: ACTIVE_DEACTIVATED,
            reason: 3,
        })
        .unwrap();
        assert_eq!(
            resolve(&rx, &mut Tracker::default(), SHORT, SHORT).0,
            JoinOutcome::Cancelled
        );
    }

    #[test]
    fn a_silent_join_ends_at_the_deadline_as_pending() {
        let (tx, rx) = mpsc::channel::<Event>();
        assert_eq!(
            resolve(&rx, &mut Tracker::default(), SHORT, SHORT),
            (JoinOutcome::Pending, JoinFailure::Other)
        );
        drop(tx);
        // A reader that is gone ends it too.
        assert_eq!(
            resolve(&rx, &mut Tracker::default(), Duration::from_secs(60), SHORT).0,
            JoinOutcome::Pending
        );
    }

    #[test]
    fn a_connection_found_deactivated_at_once_is_a_failed_join() {
        let (tx, rx) = mpsc::channel();
        tx.send(Event::Active {
            state: ACTIVE_DEACTIVATED,
            reason: 0,
        })
        .unwrap();
        assert_eq!(
            resolve(&rx, &mut Tracker::default(), SHORT, SHORT),
            (JoinOutcome::Discard, JoinFailure::Other)
        );
    }

    #[test]
    fn settling_a_kept_join_saves_the_new_profile_then_deletes_the_old() {
        assert_eq!(
            settle_plan(JoinOutcome::Keep, JoinFailure::Other, true, true),
            vec![Step::ClearFailure, Step::SaveNew, Step::DeleteOld]
        );
        assert_eq!(
            settle_plan(JoinOutcome::Keep, JoinFailure::Other, false, false),
            vec![Step::ClearFailure]
        );
        assert_eq!(
            settle_plan(JoinOutcome::Keep, JoinFailure::Other, true, false),
            vec![Step::ClearFailure, Step::SaveNew]
        );
    }

    #[test]
    fn settling_a_failed_join_keeps_the_old_profile() {
        let plan = settle_plan(JoinOutcome::Discard, JoinFailure::Secret, true, true);
        assert_eq!(
            plan,
            vec![
                Step::RecordFailure(JoinFailure::Secret),
                Step::DeleteNew,
                Step::Notify
            ]
        );
        assert!(!plan.contains(&Step::DeleteOld));
    }

    #[test]
    fn settling_a_call_off_or_a_silence_does_nothing() {
        for outcome in [JoinOutcome::Cancelled, JoinOutcome::Pending] {
            assert!(settle_plan(outcome, JoinFailure::Other, true, true).is_empty());
        }
    }

    #[test]
    fn a_failed_save_keeps_the_old_profile() {
        let plan = settle_plan(JoinOutcome::Keep, JoinFailure::Other, true, true);
        let run: Vec<Step> = plan.into_iter().filter(|s| runs(*s, false)).collect();
        assert_eq!(run, vec![Step::ClearFailure, Step::SaveNew]);
        let all: Vec<Step> = settle_plan(JoinOutcome::Keep, JoinFailure::Other, true, true)
            .into_iter()
            .filter(|s| runs(*s, true))
            .collect();
        assert!(all.contains(&Step::DeleteOld));
    }

    const GRACE: Duration = Duration::from_millis(500);

    #[test]
    fn a_device_failure_just_after_the_disconnect_still_fails_the_join() {
        let (tx, rx) = mpsc::channel();
        tx.send(Event::Active {
            state: ACTIVE_DEACTIVATED,
            reason: 3,
        })
        .unwrap();
        tx.send(Event::Device {
            state: DEVICE_FAILED,
            reason: DEV_NO_SECRETS,
        })
        .unwrap();
        assert_eq!(
            resolve(&rx, &mut Tracker::default(), SHORT, GRACE),
            (JoinOutcome::Discard, JoinFailure::Secret)
        );
    }

    #[test]
    fn a_disconnect_with_no_device_failure_in_the_grace_stays_cancelled() {
        let (tx, rx) = mpsc::channel();
        tx.send(Event::Active {
            state: ACTIVE_DEACTIVATED,
            reason: 3,
        })
        .unwrap();
        // The sender stays alive: the grace itself runs out.
        assert_eq!(
            resolve(&rx, &mut Tracker::default(), Duration::from_secs(60), SHORT),
            (JoinOutcome::Cancelled, JoinFailure::Other)
        );
        drop(tx);
    }
}
