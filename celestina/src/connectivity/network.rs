//! The network provider: NetworkManager read through Cuprita's client
//! (`cuprita_core::nm::NmNetwork`) behind `Box<dyn Network>`, adapted into
//! the shell's bounded [`NetSection`] (CEL-2-F, decisions D2-D6, D10).
//!
//! The provider is driven by the lane loop in `super` ([`super::Provider`]):
//! it opens the client and its signal watcher, reads a snapshot and turns it
//! into the shell's types, and performs the steps [`validate`] let through.
//! Each step reaches one command of the client (ADR 0029):
//!
//! | Step | Client call |
//! |---|---|
//! | `SetWifiEnabled` | `set_wifi_enabled` |
//! | `Join` | `connect` with no password |
//! | `JoinSecret`, unsaved row | `connect` with the password |
//! | `JoinSecret`, saved row | `rejoin`: the profile is replaced |
//! | `JoinHidden` | `connect_hidden` |
//! | `Leave` | `disconnect` |
//! | `Forget` | `forget` |
//! | `SetVpn` | `set_vpn_active` |
//! | `Scan(Network)` | `scan` |
//! | `SetAirplane` | `set_wifi_enabled` (see below) |
//!
//! `set_airplane` is never called: the client's flag is Cuprita's, and
//! airplane mode here is the shell's own state.
//!
//! **The password.** A step holds none. `JoinSecret` and `JoinHidden` come
//! with a [`SecretJoin`] beside them ([`Request::Secret`]), which
//! [`Provider::perform`] takes by value. It is read once, inside
//! `SecretJoin::with_password`, as a `&str` that lives for the one client
//! call; the buffer it was written into is wiped when that call returns and
//! the `SecretJoin` (and its secret) when `perform` does. The provider keeps
//! nothing of it: [`Join`] notes only that a join is under way. A step
//! and a payload that do not agree (a row other than the step's, no payload,
//! a payload beside a step that takes none) reach no client call. The
//! client's error is kept only as a kind; its text is never logged, shown or
//! stored. What the client and the bus library do with the borrowed text
//! while the call runs is theirs (ADR 0029, Consequences).
//!
//! **Airplane mode** (ADR 0029, decision 9). Turning it on reads the Wi-Fi
//! switch afresh, remembers it and turns it off; turning it off puts the
//! switch back. The
//! section says `airplane` only while the shell turned Wi-Fi off and Wi-Fi is
//! still off: a switch turned back on by anything ends the mode and what was
//! remembered, and after a restart nothing is remembered, so turning the mode
//! off changes nothing. The Bluetooth half is the other lane's: it follows
//! the flag this lane publishes (`super::airplane_relay`).
//!
//! Cuprita's model has no hardware kill switch; the section reports it as not
//! blocked, so NetworkManager's own refusal (the radio stays off) is what the
//! pending window observes. Its `Failed` row state (the last join ended
//! without the network) is not a shell state: the row reads `Disconnected`,
//! and a join of that row fails by kind.
//!
//! A join is confirmed as soon as NetworkManager takes the activation (the
//! row reads `Connecting`), but its outcome comes later: NetworkManager may
//! still give up on it (no secret, a wrong one, out of reach). The provider
//! therefore follows each Wi-Fi join (Cuprita marks a failure only for
//! Wi-Fi rows) until its row reads `Connected` or `Failed`, for at most
//! [`JOIN_FOLLOW`], and a failure observed after the confirmation is still
//! reported. Cuprita says why a join failed when NetworkManager did
//! (`NetworkSnapshot::join_failure`): a missing or refused secret on a
//! passphrase row is `WrongSecret`, whether the join carried a password or
//! used the saved one, so the row offers the password step and a changed
//! password is not `NeedsSecret` for ever; any other reason is out of reach;
//! with no reason given a passphrase row reads `NeedsSecret`, as before. A
//! row that already read `Failed` when the join began keeps that mark until
//! NetworkManager takes the new activation; if it still reads `Failed` once
//! the pending window is over, the mark is taken as this join's.
//!
//! A hidden join has no row to follow and no pending entry (the domain gives
//! it none): its failure is a journal line by kind and nothing else.
//!
//! Signal strength is kept only to the step the bar and the page draw
//! ([`SIGNAL_STEP`]): an access point's strength moves a little with every
//! scan, and a change nobody sees must not publish a new section (and so
//! redraw the bar).
//!
//! [`validate`]: celestina_shell::connectivity::validate

use std::collections::{HashMap, HashSet};
use std::net::Ipv4Addr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_shell::connectivity::{
    Action, Connectivity, Expected, Failure, Inventory, NetDraft, NetKind, NetRow, NetSection,
    NetSecurity, NetState, Resolution, RowId, Section, Service, Step, PENDING_WINDOW,
};
use cuprita_core::error::NetworkError;
use cuprita_core::model::{
    Connectivity as Reach, JoinFailure, Network as NetworkEntry, NetworkKind, NetworkSnapshot,
    NetworkState, Security,
};
use cuprita_core::network::Network;

use super::secret_join::{JoinTarget, SecretJoin, Unusable};
use super::{ConnectivityEvent, Provider, WatchGuard};

/// What the network lane's queue carries. It derives nothing: a value that
/// can hold a secret is not printed, copied or compared.
pub enum Request {
    /// A plain action.
    Action(Action),
    /// A join with what travels beside its step: the password, the hidden
    /// network's name.
    Secret(SecretJoin),
}

/// Opens a client: production connects to the system bus.
pub type NetworkOpener = Box<dyn FnMut() -> Result<Box<dyn Network>, NetworkError> + Send>;
/// Starts a change watcher that raises the flag it is given on every
/// coalesced burst; `None` when it could not start (the lane then relies on
/// its periodic re-read).
pub type NetworkWatcher = Box<dyn FnMut(Arc<AtomicBool>) -> Option<WatchGuard> + Send>;

/// The longest a join is followed to its outcome. NetworkManager decides
/// every activation under its own timeouts (a secret agent's prompt waits up
/// to two minutes); past this a later failure mark is not this join's.
pub const JOIN_FOLLOW: Duration = Duration::from_secs(180);

/// The signal steps kept: four bars of 25 each, as the page draws them
/// (`island::pages::rows::signal_bars`).
pub const SIGNAL_STEP: u8 = 25;

/// `signal` (0..=100) rounded up to its bar step, so that 1..=25 is one bar
/// and 76..=100 four, as the bars are lit.
#[must_use]
pub fn signal_step(signal: u8) -> u8 {
    signal.min(100).div_ceil(SIGNAL_STEP) * SIGNAL_STEP
}

/// What airplane mode remembers of the Wi-Fi switch.
#[derive(Clone, Copy, Debug)]
struct Airplane {
    /// The switch when the mode was turned on, to put back.
    wifi_was: bool,
    /// A read has shown the switch off since. Until one has, a read that
    /// still shows it on is the radio being slow, not somebody turning it
    /// back on.
    seen_off: bool,
}

/// What a join under way knows about its row's failure mark.
#[derive(Clone, Copy, Debug)]
struct Join {
    /// The row read `Failed` before this join and has not read otherwise
    /// since: that mark is the previous join's, not this one's.
    stale: bool,
    /// The row's security class when the join started.
    security: NetSecurity,
    /// When the join was asked for.
    since: Instant,
}

/// The network lane's provider.
pub struct NetworkProvider {
    opener: NetworkOpener,
    watcher: NetworkWatcher,
    backend: Option<Box<dyn Network>>,
    /// Rows whose last join failed, as of the last snapshot.
    failed: HashSet<RowId>,
    /// Joins started and not yet at their outcome, by row.
    joins: HashMap<RowId, Join>,
    /// Joins whose failure was observed, waiting to be taken.
    observed: Vec<(Expected, Failure)>,
    /// Set while the shell's airplane mode holds Wi-Fi off. It outlives a
    /// reconnect: the mode is the shell's, not the client's.
    airplane: Option<Airplane>,
}

impl std::fmt::Debug for NetworkProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NetworkProvider")
            .field("open", &self.backend.is_some())
            .field("following", &self.joins.len())
            .finish_non_exhaustive()
    }
}

impl NetworkProvider {
    /// A provider over `opener` and `watcher`; tests pass fakes.
    #[must_use]
    pub fn new(opener: NetworkOpener, watcher: NetworkWatcher) -> Self {
        Self {
            opener,
            watcher,
            backend: None,
            failed: HashSet::new(),
            joins: HashMap::new(),
            observed: Vec::new(),
            airplane: None,
        }
    }

    /// The provider over the system bus: `NmNetwork::connect_system` and
    /// `cuprita_core::nm::watch`. No notice callback is installed, so the
    /// client's Spanish notices (which quote network names) are never shown
    /// or logged by the shell.
    #[must_use]
    pub fn system() -> Self {
        Self::new(
            Box::new(|| {
                cuprita_core::nm::NmNetwork::connect_system()
                    .map(|client| Box::new(client) as Box<dyn Network>)
            }),
            Box::new(|dirty: Arc<AtomicBool>| {
                match cuprita_core::nm::watch(move || dirty.store(true, Ordering::Release)) {
                    Ok(handle) => Some(Box::new(handle) as WatchGuard),
                    Err(err) => {
                        tracing::warn!(
                            kind = error_kind(&err),
                            "network: no change watcher; re-reading periodically"
                        );
                        None
                    }
                }
            }),
        )
    }

    fn backend(&mut self) -> Result<&mut Box<dyn Network>, Failure> {
        self.backend.as_mut().ok_or(Failure::Unreachable)
    }

    /// The airplane flag for a read that shows the Wi-Fi switch at
    /// `wifi_enabled`: on only while the shell turned Wi-Fi off and it is
    /// still off. A switch seen on after it was seen off was turned on by
    /// somebody, and the mode ends there.
    fn airplane_flag(&mut self, wifi_enabled: bool) -> bool {
        let Some(airplane) = &mut self.airplane else {
            return false;
        };
        if !wifi_enabled {
            airplane.seen_off = true;
            return true;
        }
        if airplane.seen_off {
            self.airplane = None;
        }
        false
    }

    /// Notes a join of `id` under way, to follow it to its outcome. Only a
    /// Wi-Fi join is followed: Cuprita marks a failure only for Wi-Fi rows,
    /// so a wired or VPN join could never report one and would only keep the
    /// lane re-reading. Returns the row.
    fn follow<'a>(&mut self, id: &RowId, state: Option<&'a NetSection>) -> Option<&'a NetRow> {
        let row = state.and_then(|section| section.row(id))?;
        if row.kind() == NetKind::Wifi {
            self.joins.insert(
                id.clone(),
                Join {
                    stale: self.failed.contains(id),
                    security: row.security(),
                    since: Instant::now(),
                },
            );
        }
        Some(row)
    }

    /// Joins the row `id` with the payload that came beside `JoinSecret`.
    /// The password is borrowed for the one client call: `rejoin` for a row
    /// with a saved profile (the profile is replaced, so a changed password
    /// needs no agent), `connect` for one without.
    fn join_with_secret(
        &mut self,
        id: &RowId,
        payload: &SecretJoin,
        state: Option<&NetSection>,
    ) -> Result<(), Failure> {
        let saved = state
            .and_then(|section| section.row(id))
            .is_some_and(NetRow::known);
        let backend = self.backend.as_mut().ok_or(Failure::Unreachable)?;
        let called = payload.with_password(|target, password| match (target, password) {
            (JoinTarget::Row(row), Some(password)) if row == id => Some(if saved {
                backend.rejoin(id.as_str(), password)
            } else {
                backend.connect(id.as_str(), Some(password))
            }),
            _ => None,
        });
        let result = lent(called)?;
        // Followed only once the client took the call's arguments: a payload
        // that was refused started no join.
        self.follow(id, state);
        done(result)
    }

    /// Joins the hidden network of the payload that came beside
    /// `JoinHidden`, with its password when it has one.
    fn join_hidden(&mut self, payload: &SecretJoin) -> Result<(), Failure> {
        let backend = self.backend.as_mut().ok_or(Failure::Unreachable)?;
        let called = payload.with_password(|target, password| match target {
            JoinTarget::Hidden(name) => Some(backend.connect_hidden(name.as_str(), password)),
            JoinTarget::Row(_) => None,
        });
        done(lent(called)?)
    }

    /// Turns the shell's airplane mode on or off: the Wi-Fi half.
    fn set_airplane(&mut self, on: bool) -> Result<(), Failure> {
        if on {
            // The switch as it is now, not as the lane last read it: Wi-Fi
            // turned off a moment ago by something else must not be
            // remembered as on and turned on when the mode ends. A service
            // that cannot be read has no switch to remember.
            let enabled = self.read()?.wifi_enabled();
            if enabled {
                done(self.backend()?.set_wifi_enabled(false))?;
            }
            // A second request while the mode is on remembers nothing new:
            // the switch it would read is the one the first turned off.
            if self.airplane.is_none() {
                self.airplane = Some(Airplane {
                    wifi_was: enabled,
                    seen_off: !enabled,
                });
            }
            return Ok(());
        }
        // Nothing remembered (the mode is not on, or the shell restarted):
        // the switch stays as it is.
        let Some(airplane) = self.airplane else {
            return Ok(());
        };
        if airplane.wifi_was {
            // A failed restore keeps what was remembered, to try again.
            done(self.backend()?.set_wifi_enabled(true))?;
        }
        self.airplane = None;
        Ok(())
    }

    fn convert(&mut self, snapshot: NetworkSnapshot, now: Instant) -> NetSection {
        let airplane = self.airplane_flag(snapshot.wifi_enabled);
        let mut failed = HashSet::new();
        let rows: Vec<NetRow> = snapshot
            .networks
            .iter()
            .filter_map(|entry| {
                let row = row_of(entry)?;
                if entry.state == NetworkState::Failed {
                    failed.insert(row.id().clone());
                }
                Some(row)
            })
            .collect();
        let state_of = |id: &RowId| rows.iter().find(|row| row.id() == id).map(NetRow::state);
        let observed = &mut self.observed;
        self.joins.retain(|id, join| {
            // Followed to its end: the row reached the network, vanished,
            // or the join is too old for a later mark to be its own.
            match state_of(id) {
                None | Some(NetState::Connected) => return false,
                Some(_) if now.saturating_duration_since(join.since) >= JOIN_FOLLOW => {
                    return false
                }
                Some(_) => {}
            }
            if !failed.contains(id) {
                join.stale = false;
                return true;
            }
            // A mark that predates the join is not its own while the join
            // is young. One that still stands once the pending window is
            // over is: NetworkManager failed the new activation before any
            // read saw it `Connecting` (the mark was set again, not kept).
            if join.stale && now.saturating_duration_since(join.since) < PENDING_WINDOW {
                return true;
            }
            let passphrase = join.security == NetSecurity::Passphrase;
            let failure = match snapshot.join_failure(id.as_str()) {
                // The secret was missing or refused, sent with the join or
                // saved: the row offers the password step.
                Some(JoinFailure::Secret) if passphrase => Failure::WrongSecret,
                // No reason given: a passphrase network NetworkManager gave
                // up on most often lacks its secret.
                None if passphrase => Failure::NeedsSecret,
                // Anything else is out of reach.
                Some(_) | None => Failure::Unreachable,
            };
            observed.push((
                Expected::NetActive {
                    id: id.clone(),
                    active: true,
                },
                failure,
            ));
            false
        });
        self.failed = failed;
        let section = NetSection::new(snapshot.wifi_enabled, false, rows)
            .with_airplane(airplane)
            .with_connectivity(connectivity_of(snapshot.connectivity))
            .with_scanning(snapshot.scanning);
        match snapshot.portal_uri.as_deref() {
            // The section keeps only an address it would open.
            Some(uri) => section.with_portal_uri(uri),
            None => section,
        }
    }
}

/// One of Cuprita's rows as a shell row; `None` for an id the shell's bounds
/// refuse (the row is then not shown and cannot be named by a request).
fn row_of(entry: &NetworkEntry) -> Option<NetRow> {
    NetRow::new(NetDraft {
        id: &entry.id,
        kind: match entry.kind {
            NetworkKind::Wifi => NetKind::Wifi,
            NetworkKind::Ethernet => NetKind::Ethernet,
            NetworkKind::Vpn => NetKind::Vpn,
        },
        name: &entry.name,
        state: match entry.state {
            NetworkState::Connected => NetState::Connected,
            NetworkState::Connecting => NetState::Connecting,
            NetworkState::Disconnected | NetworkState::Failed => NetState::Disconnected,
        },
        signal: signal_step(entry.signal.unwrap_or(0)),
        security: match entry.security {
            Security::Open => NetSecurity::Open,
            Security::Psk => NetSecurity::Passphrase,
            Security::Enterprise => NetSecurity::Enterprise,
            Security::Wep => NetSecurity::Wep,
        },
        known: entry.known,
        address: entry
            .address
            .as_deref()
            .and_then(|text| text.parse::<Ipv4Addr>().ok()),
    })
}

/// The client's connectivity check as the shell's, kind by kind.
#[must_use]
pub fn connectivity_of(reach: Reach) -> Connectivity {
    match reach {
        Reach::Unknown => Connectivity::Unknown,
        Reach::None => Connectivity::None,
        Reach::Portal => Connectivity::Portal,
        Reach::Limited => Connectivity::Limited,
        Reach::Full => Connectivity::Full,
    }
}

/// A client call's end as the lane's: the error by kind, journalled by kind.
fn done(result: Result<(), NetworkError>) -> Result<(), Failure> {
    result.map_err(|err| {
        tracing::info!(kind = error_kind(&err), "network: request failed");
        failure_of(&err)
    })
}

/// What `SecretJoin::with_password` gave back for a client call: the call's
/// result, or why there was none. A secret that cannot be a password is a
/// wrong one (the row asks for it again); a payload that is not the step's is
/// dropped like a step of another lane.
fn lent(
    called: Result<Option<Result<(), NetworkError>>, Unusable>,
) -> Result<Result<(), NetworkError>, Failure> {
    match called {
        Ok(Some(result)) => Ok(result),
        Ok(None) => {
            tracing::warn!("network: a payload that is not its step's was dropped");
            Err(Failure::Other)
        }
        Err(Unusable::Empty | Unusable::NotText) => {
            tracing::info!("network: a secret that cannot be a password was dropped");
            Err(Failure::WrongSecret)
        }
    }
}

/// A client error by kind. The client's `Failed` detail is Spanish product
/// copy of Cuprita's or service text; it is matched only against the client's
/// own constructors and never shown or logged.
pub(super) fn failure_of(err: &NetworkError) -> Failure {
    match err {
        NetworkError::Unavailable => Failure::Unreachable,
        NetworkError::Denied => Failure::Denied,
        NetworkError::NotFound(_) => Failure::NotFound,
        NetworkError::Busy => Failure::Busy,
        NetworkError::Failed(_) if *err == NetworkError::password_required() => {
            Failure::NeedsSecret
        }
        // Refused by the client before any call: it cannot be the password.
        NetworkError::Failed(_) if *err == NetworkError::invalid_passphrase() => {
            Failure::WrongSecret
        }
        NetworkError::Failed(_) => Failure::Other,
    }
}

/// A stable journal token for `err`, without its payload (which can hold an
/// id or service text).
pub(super) fn error_kind(err: &NetworkError) -> &'static str {
    match err {
        NetworkError::Unavailable => "unavailable",
        NetworkError::Denied => "denied",
        NetworkError::NotFound(_) => "not-found",
        NetworkError::Busy => "busy",
        NetworkError::Failed(_) => "failed",
    }
}

impl Provider for NetworkProvider {
    type State = NetSection;
    const WHAT: &'static str = "network";
    const SECTION: Section = Section::Network;
    type Request = Request;
    type Payload = Option<SecretJoin>;

    fn split(&mut self, request: Request) -> (Action, Option<SecretJoin>) {
        match request {
            Request::Action(action) => (action, None),
            Request::Secret(join) => (join.permission(), Some(join)),
        }
    }

    fn open(&mut self) -> Result<(), Failure> {
        let backend = (self.opener)().map_err(|err| {
            tracing::debug!(kind = error_kind(&err), "network: cannot open the client");
            failure_of(&err)
        })?;
        self.backend = Some(backend);
        Ok(())
    }

    fn close(&mut self) {
        self.backend = None;
        self.failed.clear();
        self.joins.clear();
        self.observed.clear();
    }

    fn read(&mut self) -> Result<NetSection, Failure> {
        let snapshot = self.backend()?.snapshot().map_err(|err| {
            tracing::debug!(kind = error_kind(&err), "network: snapshot failed");
            failure_of(&err)
        })?;
        Ok(self.convert(snapshot, Instant::now()))
    }

    fn watch(&mut self, dirty: Arc<AtomicBool>) -> Option<WatchGuard> {
        (self.watcher)(dirty)
    }

    fn inventory(state: Option<&NetSection>) -> Inventory<'_> {
        Inventory {
            network: state,
            ..Inventory::default()
        }
    }

    fn perform(
        &mut self,
        step: &Step,
        payload: Option<SecretJoin>,
        state: Option<&NetSection>,
    ) -> Result<(), Failure> {
        let payload = match (step, payload) {
            (Step::JoinSecret(id), Some(payload)) => {
                return self.join_with_secret(id, &payload, state);
            }
            (Step::JoinHidden, Some(payload)) => return self.join_hidden(&payload),
            (Step::JoinSecret(_) | Step::JoinHidden, None) => {
                tracing::warn!(
                    step = super::step_kind(step),
                    "network: a step came without its payload"
                );
                return Err(Failure::Other);
            }
            // `Join` is what a payload with no secret asks for; the row is
            // the step's and the payload holds nothing more.
            (Step::Join(_), payload) => payload,
            (_, Some(_)) => {
                tracing::warn!(
                    step = super::step_kind(step),
                    "network: a payload beside a step that takes none was dropped"
                );
                return Err(Failure::Other);
            }
            (_, None) => None,
        };
        drop(payload);
        done(match step {
            Step::SetWifiEnabled(on) => self.backend()?.set_wifi_enabled(*on),
            Step::Join(id) => {
                self.follow(id, state);
                // No secret: the saved profile's, or none for an open
                // network. The client is told there is none.
                self.backend()?.connect(id.as_str(), None)
            }
            Step::Leave(id) => {
                self.joins.remove(id);
                self.backend()?.disconnect(id.as_str())
            }
            Step::Forget(id) => {
                self.joins.remove(id);
                self.backend()?.forget(id.as_str())
            }
            Step::SetVpn(id, on) => self.backend()?.set_vpn_active(id.as_str(), *on),
            Step::Scan(Section::Network) => self.backend()?.scan(),
            Step::SetAirplane(on) => return self.set_airplane(*on),
            other => {
                tracing::warn!(
                    step = super::step_kind(other),
                    "network: a step for another lane was dropped"
                );
                return Err(Failure::Other);
            }
        })
    }

    fn take_observed(&mut self) -> Vec<(Expected, Failure)> {
        std::mem::take(&mut self.observed)
    }

    fn settled(&mut self, resolution: &Resolution) {
        // A confirmed join is still followed (`convert` ends it); a failed
        // one, or a confirmed leave, has nothing left to follow.
        match resolution {
            Resolution::Confirmed(Expected::NetActive { active: true, .. }) => {}
            // A join that met a stale mark and timed out is kept: the next
            // read decides whether the mark that still stands is its own.
            Resolution::Failed(Expected::NetActive { id, active: true }, Failure::Timeout)
                if self.joins.get(id).is_some_and(|join| join.stale) => {}
            Resolution::Confirmed(Expected::NetActive { id, .. })
            | Resolution::Failed(Expected::NetActive { id, .. }, _) => {
                self.joins.remove(id);
            }
            // Airplane mode that did not take hold (the switch never read
            // off) is not on: a later Wi-Fi off is not that request's.
            Resolution::Failed(Expected::Airplane(true), _) => self.airplane = None,
            Resolution::Confirmed(_) | Resolution::Failed(..) => {}
        }
    }

    fn following(&self) -> bool {
        !self.joins.is_empty()
    }

    fn event(state: Service<NetSection>) -> ConnectivityEvent {
        ConnectivityEvent::Network(state)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::connectivity::secret_join::{HiddenName, JoinTarget};
    use celestina_shell::connectivity::{validate, PendingSet, Refusal};
    use cuprita_core::fake::FakeNetwork;
    use std::collections::VecDeque;
    use std::sync::Mutex;

    /// Every call the provider made into the client.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub(crate) enum NetCall {
        Snapshot,
        SetWifiEnabled(bool),
        SetAirplane(bool),
        /// `secret` records only whether one was passed, never its value.
        Connect {
            id: String,
            secret: bool,
        },
        /// As `Connect`: whether a password came, never which.
        ConnectHidden {
            name: String,
            secret: bool,
        },
        /// A rejoin always carries a password; it is not recorded.
        Rejoin(String),
        Scan,
        Disconnect(String),
        Forget(String),
        SetVpnActive(String, bool),
    }

    /// What a test controls about the recording client.
    #[derive(Default)]
    pub(crate) struct NetScript {
        pub(crate) calls: Vec<NetCall>,
        /// Errors the next commands (not snapshots) return, in order.
        pub(crate) fail_next: VecDeque<NetworkError>,
        /// While set, every call answers `Unavailable` (the service left).
        pub(crate) gone: bool,
        /// The next snapshot marks this row `Failed` (a join that ended
        /// without the network).
        pub(crate) mark_failed: Option<String>,
        /// While set, every snapshot shows this row in this state (an
        /// activation NetworkManager is still deciding, then its outcome).
        pub(crate) force_state: Option<(String, NetworkState)>,
        /// While set, every snapshot shows this row with this signal.
        pub(crate) force_signal: Option<(String, u8)>,
        /// While set, the client opens but its snapshots answer
        /// `Unavailable` (BlueZ with no adapter, NetworkManager not ready).
        pub(crate) unreadable: bool,
        /// How long every open and snapshot takes (a slow or loaded service).
        pub(crate) delay: Duration,
        /// The password a test expects the client to be handed. It is the
        /// test's own fixture, and it is compared here, inside the fake, so
        /// that no password a provider forwarded is ever stored or printed.
        pub(crate) expect_password: Option<String>,
        /// One entry per password the client was handed: whether it was
        /// exactly `expect_password`.
        pub(crate) password_matches: Vec<bool>,
    }

    pub(crate) type Script = Arc<Mutex<NetScript>>;

    /// `FakeNetwork` behind a recorder. The fake is shared, so it outlives a
    /// reconnect as a real service would.
    pub(crate) struct Recording {
        pub(crate) fake: Arc<Mutex<FakeNetwork>>,
        pub(crate) script: Script,
    }

    impl Recording {
        fn note(&self, call: NetCall) -> Result<(), NetworkError> {
            let mut script = self.script.lock().expect("script");
            script.calls.push(call.clone());
            if script.gone {
                return Err(NetworkError::Unavailable);
            }
            if call != NetCall::Snapshot {
                if let Some(err) = script.fail_next.pop_front() {
                    return Err(err);
                }
            }
            Ok(())
        }

        fn fake(&self) -> std::sync::MutexGuard<'_, FakeNetwork> {
            self.fake.lock().expect("fake")
        }

        /// Notes whether a password that was handed over is the expected
        /// one; the password itself goes nowhere.
        fn lent(&self, password: Option<&str>) {
            if let Some(password) = password {
                let mut script = self.script.lock().expect("script");
                let matches = script.expect_password.as_deref() == Some(password);
                script.password_matches.push(matches);
            }
        }
    }

    impl Network for Recording {
        fn snapshot(&mut self) -> Result<NetworkSnapshot, NetworkError> {
            let delay = self.script.lock().expect("script").delay;
            std::thread::sleep(delay);
            self.note(NetCall::Snapshot)?;
            let mut snapshot = self.fake().snapshot()?;
            let mut script = self.script.lock().expect("script");
            if script.unreadable {
                return Err(NetworkError::Unavailable);
            }
            if let Some(id) = script.mark_failed.take() {
                for entry in &mut snapshot.networks {
                    if entry.id == id {
                        entry.state = NetworkState::Failed;
                    }
                }
            }
            for entry in &mut snapshot.networks {
                if let Some((id, state)) = &script.force_state {
                    if entry.id == *id {
                        entry.state = *state;
                    }
                }
                if let Some((id, signal)) = &script.force_signal {
                    if entry.id == *id {
                        entry.signal = Some(*signal);
                    }
                }
            }
            Ok(snapshot)
        }
        fn set_wifi_enabled(&mut self, on: bool) -> Result<(), NetworkError> {
            self.note(NetCall::SetWifiEnabled(on))?;
            self.fake().set_wifi_enabled(on)
        }
        fn set_airplane(&mut self, on: bool) -> Result<(), NetworkError> {
            self.note(NetCall::SetAirplane(on))?;
            self.fake().set_airplane(on)
        }
        fn connect(&mut self, id: &str, password: Option<&str>) -> Result<(), NetworkError> {
            self.lent(password);
            self.note(NetCall::Connect {
                id: id.to_owned(),
                secret: password.is_some(),
            })?;
            self.fake().connect(id, password)
        }
        fn connect_hidden(
            &mut self,
            ssid: &str,
            password: Option<&str>,
        ) -> Result<(), NetworkError> {
            self.lent(password);
            self.note(NetCall::ConnectHidden {
                name: ssid.to_owned(),
                secret: password.is_some(),
            })?;
            self.fake().connect_hidden(ssid, password)
        }
        fn rejoin(&mut self, id: &str, password: &str) -> Result<(), NetworkError> {
            self.lent(Some(password));
            self.note(NetCall::Rejoin(id.to_owned()))?;
            self.fake().rejoin(id, password)
        }
        fn scan(&mut self) -> Result<(), NetworkError> {
            self.note(NetCall::Scan)?;
            self.fake().scan()
        }
        fn disconnect(&mut self, id: &str) -> Result<(), NetworkError> {
            self.note(NetCall::Disconnect(id.to_owned()))?;
            self.fake().disconnect(id)
        }
        fn forget(&mut self, id: &str) -> Result<(), NetworkError> {
            self.note(NetCall::Forget(id.to_owned()))?;
            self.fake().forget(id)
        }
        fn set_vpn_active(&mut self, id: &str, on: bool) -> Result<(), NetworkError> {
            self.note(NetCall::SetVpnActive(id.to_owned(), on))?;
            self.fake().set_vpn_active(id, on)
        }
    }

    /// A provider over a recording `FakeNetwork::scripted()` that every
    /// connection shares, and a counter of watchers started. While the
    /// script says `gone`, opening fails as with no NetworkManager.
    pub(crate) fn recording(script: &Script) -> (NetworkProvider, Arc<Mutex<usize>>) {
        recording_over(script, Arc::new(Mutex::new(FakeNetwork::scripted())))
    }

    /// [`recording`] over a fake the test keeps a hand on.
    pub(crate) fn recording_over(
        script: &Script,
        fake: Arc<Mutex<FakeNetwork>>,
    ) -> (NetworkProvider, Arc<Mutex<usize>>) {
        let watchers = Arc::new(Mutex::new(0));
        let opener_script = Arc::clone(script);
        let opener: NetworkOpener = Box::new(move || {
            let delay = opener_script.lock().expect("script").delay;
            std::thread::sleep(delay);
            if opener_script.lock().expect("script").gone {
                return Err(NetworkError::Unavailable);
            }
            Ok(Box::new(Recording {
                fake: Arc::clone(&fake),
                script: Arc::clone(&opener_script),
            }) as Box<dyn Network>)
        });
        let counter = Arc::clone(&watchers);
        let watcher: NetworkWatcher = Box::new(move |_dirty| {
            *counter.lock().expect("counter") += 1;
            Some(Box::new(()) as WatchGuard)
        });
        (NetworkProvider::new(opener, watcher), watchers)
    }

    fn id(raw: &str) -> RowId {
        RowId::new(raw).expect("id")
    }

    fn opened(script: &Script) -> NetworkProvider {
        let (mut provider, _) = recording(script);
        provider.open().expect("opens");
        provider
    }

    /// The row the scripted fake lacks: a passphrase network in view with no
    /// saved profile.
    pub(crate) const GUEST: &str = "guest-wifi";
    /// The tests' password. A fixture: it is compared inside the fake and
    /// never asserted on, so a failing test prints none of it.
    pub(crate) const PASSWORD: &str = "correct horse 42";

    pub(crate) fn fake_with_guest() -> Arc<Mutex<FakeNetwork>> {
        let mut fake = FakeNetwork::scripted();
        fake.state.networks.push(NetworkEntry {
            id: GUEST.to_owned(),
            kind: NetworkKind::Wifi,
            name: "Guests".to_owned(),
            state: NetworkState::Disconnected,
            signal: Some(55),
            security: Security::Psk,
            known: false,
            address: None,
        });
        Arc::new(Mutex::new(fake))
    }

    /// An open provider over [`fake_with_guest`], whose script expects
    /// [`PASSWORD`].
    fn opened_with_guest(script: &Script) -> (NetworkProvider, Arc<Mutex<FakeNetwork>>) {
        script.lock().expect("script").expect_password = Some(PASSWORD.to_owned());
        let fake = fake_with_guest();
        let (mut provider, _) = recording_over(script, Arc::clone(&fake));
        provider.open().expect("opens");
        (provider, fake)
    }

    pub(crate) fn typed(text: &str) -> celestina_ui::Secret {
        let mut secret = celestina_ui::Secret::new();
        for c in text.chars() {
            assert!(secret.push(c).is_ok());
        }
        secret
    }

    /// A join of the row `raw` with [`PASSWORD`].
    pub(crate) fn secret_row(raw: &str) -> SecretJoin {
        SecretJoin::new(JoinTarget::Row(id(raw)), Some(typed(PASSWORD)))
    }

    fn hidden(name: &str, secret: Option<&str>) -> SecretJoin {
        SecretJoin::new(
            JoinTarget::Hidden(HiddenName::new(name).expect("name")),
            secret.map(typed),
        )
    }

    /// Every call but the snapshots.
    fn commands(script: &Script) -> Vec<NetCall> {
        let calls = script.lock().expect("script").calls.clone();
        calls
            .into_iter()
            .filter(|call| *call != NetCall::Snapshot)
            .collect()
    }

    fn matches(script: &Script) -> Vec<bool> {
        script.lock().expect("script").password_matches.clone()
    }

    fn joined(raw: &str) -> Expected {
        Expected::NetActive {
            id: id(raw),
            active: true,
        }
    }

    #[test]
    fn a_secret_join_forwards_its_password_once() {
        let script = Script::default();
        let (mut provider, _fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");

        provider
            .perform(
                &Step::JoinSecret(id(GUEST)),
                Some(secret_row(GUEST)),
                Some(&section),
            )
            .expect("joins");

        assert_eq!(
            commands(&script),
            [NetCall::Connect {
                id: GUEST.to_owned(),
                secret: true,
            }]
        );
        assert_eq!(matches(&script), [true], "the exact password, once");
        assert!(provider.following(), "followed like any Wi-Fi join");
    }

    #[test]
    fn a_saved_row_with_a_secret_rejoins() {
        let script = Script::default();
        let (mut provider, _fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");

        provider
            .perform(
                &Step::JoinSecret(id("home-wifi")),
                Some(secret_row("home-wifi")),
                Some(&section),
            )
            .expect("rejoins");

        assert_eq!(commands(&script), [NetCall::Rejoin("home-wifi".to_owned())]);
        assert_eq!(matches(&script), [true]);
        assert!(provider.following());
    }

    #[test]
    fn a_hidden_join_reaches_connect_hidden() {
        let script = Script::default();
        let (mut provider, _fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");

        provider
            .perform(
                &Step::JoinHidden,
                Some(hidden("Attic", Some(PASSWORD))),
                Some(&section),
            )
            .expect("joins");
        // An open hidden network has no password to send.
        provider
            .perform(
                &Step::JoinHidden,
                Some(hidden("Shed", None)),
                Some(&section),
            )
            .expect("joins");

        assert_eq!(
            commands(&script),
            [
                NetCall::ConnectHidden {
                    name: "Attic".to_owned(),
                    secret: true,
                },
                NetCall::ConnectHidden {
                    name: "Shed".to_owned(),
                    secret: false,
                },
            ]
        );
        assert_eq!(matches(&script), [true]);
    }

    /// The network lane alone over `provider`, its events in a channel.
    fn lane(
        provider: NetworkProvider,
    ) -> (
        crate::connectivity::ConnectivityHandle,
        std::sync::mpsc::Receiver<ConnectivityEvent>,
    ) {
        let (sender, events) = std::sync::mpsc::channel();
        let handle = crate::connectivity::ConnectivityHandle::start_with(
            crate::connectivity::Providers {
                network: Some(provider),
                bluetooth: None,
                power: None,
            },
            Arc::new(move |event| sender.send(event).is_ok()),
            crate::connectivity::Timing {
                poll: Duration::from_millis(10),
                reread: Duration::from_secs(30),
                pending_reread: Duration::from_millis(50),
                backoff_first: Duration::from_millis(20),
                backoff_max: Duration::from_millis(80),
            },
        );
        (handle, events)
    }

    fn next(
        events: &std::sync::mpsc::Receiver<ConnectivityEvent>,
        what: &str,
        wanted: impl Fn(&ConnectivityEvent) -> bool,
    ) -> ConnectivityEvent {
        let wait = Duration::from_secs(5);
        let deadline = Instant::now() + wait;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            match events.recv_timeout(left) {
                Ok(event) if wanted(&event) => return event,
                Ok(_) => {}
                Err(_) => panic!("no {what} within {wait:?}"),
            }
        }
    }

    #[test]
    fn a_refused_secret_join_never_reaches_the_client() {
        let script = Script::default();
        script.lock().expect("script").expect_password = Some(PASSWORD.to_owned());
        let (provider, _) = recording_over(&script, fake_with_guest());
        let (handle, events) = lane(provider);
        next(&events, "the first state", |e| {
            matches!(e, ConnectivityEvent::Network(Service::Ready(_)))
        });

        let refused = [
            // A row the inventory does not hold.
            (
                secret_row("nowhere"),
                Action::JoinSecret(id("nowhere")),
                Refusal::UnknownId,
            ),
            // An open row takes no password, and neither does a wired one.
            (
                secret_row("open-cafe"),
                Action::JoinSecret(id("open-cafe")),
                Refusal::KindNotAllowed,
            ),
            (
                secret_row("wired"),
                Action::JoinSecret(id("wired")),
                Refusal::KindNotAllowed,
            ),
            // With no secret the join is a plain `Join`, which an unsaved
            // passphrase row cannot have.
            (
                SecretJoin::new(JoinTarget::Row(id(GUEST)), None),
                Action::Join(id(GUEST)),
                Refusal::NeedsSecretClass,
            ),
        ];
        for (join, action, refusal) in refused {
            handle.send_secret(join).expect("queued");
            next(&events, "the refusal", |e| {
                *e == ConnectivityEvent::Refused(action.clone(), refusal)
            });
        }
        // Wi-Fi off: no hidden join, and no row to join either.
        handle.send(Action::SetWifiEnabled(false)).expect("queued");
        next(&events, "wifi off", |e| {
            *e == ConnectivityEvent::Resolved(Resolution::Confirmed(Expected::WifiEnabled(false)))
        });
        handle
            .send_secret(hidden("Attic", Some(PASSWORD)))
            .expect("queued");
        next(&events, "the refusal", |e| {
            *e == ConnectivityEvent::Refused(Action::JoinHidden, Refusal::WifiDisabled)
        });

        assert_eq!(commands(&script), [NetCall::SetWifiEnabled(false)]);
        assert!(matches(&script).is_empty(), "no password left the lane");
        assert!(handle.stop());
    }

    #[test]
    fn a_step_and_a_payload_that_do_not_agree_reach_no_client() {
        let script = Script::default();
        let (mut provider, _fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");
        let state = Some(&section);

        // The permission with nothing beside it.
        assert_eq!(
            provider.perform(&Step::JoinSecret(id(GUEST)), None, state),
            Err(Failure::Other)
        );
        assert_eq!(
            provider.perform(&Step::JoinHidden, None, state),
            Err(Failure::Other)
        );
        // A payload for another row, or of the other kind.
        assert_eq!(
            provider.perform(
                &Step::JoinSecret(id(GUEST)),
                Some(secret_row("home-wifi")),
                state
            ),
            Err(Failure::Other)
        );
        assert_eq!(
            provider.perform(&Step::JoinHidden, Some(secret_row(GUEST)), state),
            Err(Failure::Other)
        );
        assert_eq!(
            provider.perform(
                &Step::JoinSecret(id(GUEST)),
                Some(hidden("Attic", Some(PASSWORD))),
                state
            ),
            Err(Failure::Other)
        );
        // A payload beside a step that takes none.
        assert_eq!(
            provider.perform(
                &Step::Scan(Section::Network),
                Some(secret_row(GUEST)),
                state
            ),
            Err(Failure::Other)
        );

        assert!(commands(&script).is_empty());
        assert!(matches(&script).is_empty());
        assert!(!provider.following());
    }

    #[test]
    fn an_empty_secret_is_a_wrong_secret_and_reaches_no_client() {
        let script = Script::default();
        let (mut provider, _fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");
        let empty = |target| Some(SecretJoin::new(target, Some(celestina_ui::Secret::new())));

        assert_eq!(
            provider.perform(
                &Step::JoinSecret(id(GUEST)),
                empty(JoinTarget::Row(id(GUEST))),
                Some(&section)
            ),
            Err(Failure::WrongSecret)
        );
        assert_eq!(
            provider.perform(
                &Step::JoinHidden,
                empty(JoinTarget::Hidden(HiddenName::new("Attic").expect("name"))),
                Some(&section)
            ),
            Err(Failure::WrongSecret)
        );

        assert!(commands(&script).is_empty());
        assert!(!provider.following());
    }

    #[test]
    fn a_wrong_secret_on_a_saved_row_reopens_the_step() {
        let script = Script::default();
        let (mut provider, fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");

        // The saved profile's password no longer works: the join carries no
        // secret, and NetworkManager gives up on it for the secret.
        provider
            .perform(&Step::Join(id("home-wifi")), None, Some(&section))
            .expect("joins");
        fake.lock()
            .expect("fake")
            .fail_join("home-wifi", JoinFailure::Secret);
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Failed));
        let section = provider.read().expect("reads");
        assert_eq!(
            provider.take_observed(),
            vec![(joined("home-wifi"), Failure::WrongSecret)],
            "not `NeedsSecret` for ever"
        );
        assert!(!provider.following());

        // The row offers the password step, and its join replaces the
        // profile.
        script.lock().expect("script").force_state = None;
        let action = Action::JoinSecret(id("home-wifi"));
        let inventory = NetworkProvider::inventory(Some(&section));
        let checked = validate(&action, &inventory).expect("the step is offered");
        provider
            .perform(
                checked.step(),
                Some(secret_row("home-wifi")),
                Some(&section),
            )
            .expect("rejoins");
        assert_eq!(
            commands(&script),
            [
                NetCall::Connect {
                    id: "home-wifi".to_owned(),
                    secret: false,
                },
                NetCall::Rejoin("home-wifi".to_owned()),
            ]
        );
        assert_eq!(matches(&script), [true]);

        // A secret that was sent and refused asks for it again as well:
        // NetworkManager takes the new activation, then gives up on it.
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Connecting));
        provider.read().expect("reads");
        assert!(provider.take_observed().is_empty());
        fake.lock()
            .expect("fake")
            .fail_join("home-wifi", JoinFailure::Secret);
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Failed));
        provider.read().expect("reads");
        assert_eq!(
            provider.take_observed(),
            vec![(joined("home-wifi"), Failure::WrongSecret)]
        );
    }

    #[test]
    fn a_join_that_failed_for_another_reason_is_out_of_reach() {
        let script = Script::default();
        let (mut provider, fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");

        provider
            .perform(
                &Step::JoinSecret(id(GUEST)),
                Some(secret_row(GUEST)),
                Some(&section),
            )
            .expect("joins");
        fake.lock()
            .expect("fake")
            .fail_join(GUEST, JoinFailure::Other);
        script.lock().expect("script").force_state = Some((GUEST.to_owned(), NetworkState::Failed));
        provider.read().expect("reads");

        assert_eq!(
            provider.take_observed(),
            vec![(joined(GUEST), Failure::Unreachable)]
        );
    }

    #[test]
    fn airplane_turns_wifi_off_and_remembers_it() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        assert!(section.wifi_enabled() && !section.airplane());

        provider
            .perform(&Step::SetAirplane(true), None, Some(&section))
            .expect("airplane on");
        let section = provider.read().expect("reads");
        assert!(section.airplane());
        assert!(!section.wifi_enabled());
        assert!(Expected::Airplane(true).is_met(&NetworkProvider::inventory(Some(&section))));

        provider
            .perform(&Step::SetAirplane(false), None, Some(&section))
            .expect("airplane off");
        let section = provider.read().expect("reads");
        assert!(!section.airplane());
        assert!(section.wifi_enabled(), "Wi-Fi is back as it was");

        // The radio is switched; the client's own airplane flag is not used.
        assert_eq!(
            commands(&script),
            [
                NetCall::SetWifiEnabled(false),
                NetCall::SetWifiEnabled(true)
            ]
        );
    }

    #[test]
    fn airplane_remembers_the_switch_as_it_is_now_not_as_last_read() {
        let script = Script::default();
        let (mut provider, fake) = opened_with_guest(&script);
        let stale = provider.read().expect("reads");
        assert!(stale.wifi_enabled());
        // Wi-Fi is turned off outside the shell, and the lane has not read
        // since.
        fake.lock().expect("fake").state.wifi_enabled = false;

        provider
            .perform(&Step::SetAirplane(true), None, Some(&stale))
            .expect("airplane on");
        let section = provider.read().expect("reads");
        assert!(section.airplane());
        provider
            .perform(&Step::SetAirplane(false), None, Some(&section))
            .expect("airplane off");
        let section = provider.read().expect("reads");

        assert!(!section.airplane());
        assert!(!section.wifi_enabled(), "it was off when the mode began");
        assert!(commands(&script).is_empty(), "the switch was never touched");
    }

    #[test]
    fn airplane_over_wifi_that_was_off_leaves_it_off() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        provider
            .perform(&Step::SetWifiEnabled(false), None, Some(&section))
            .expect("wifi off");
        let section = provider.read().expect("reads");
        assert!(!section.airplane(), "Wi-Fi off is not airplane mode");

        provider
            .perform(&Step::SetAirplane(true), None, Some(&section))
            .expect("airplane on");
        let section = provider.read().expect("reads");
        assert!(section.airplane());
        provider
            .perform(&Step::SetAirplane(false), None, Some(&section))
            .expect("airplane off");
        let section = provider.read().expect("reads");
        assert!(!section.airplane());
        assert!(!section.wifi_enabled(), "it was off before");

        assert_eq!(commands(&script), [NetCall::SetWifiEnabled(false)]);
    }

    #[test]
    fn airplane_off_with_nothing_remembered_changes_nothing() {
        let script = Script::default();
        let mut provider = opened(&script);
        // A shell that just started finds the radio off: it does not know
        // why, so turning airplane mode off is not a reason to turn it on.
        let section = provider.read().expect("reads");
        provider
            .perform(&Step::SetWifiEnabled(false), None, Some(&section))
            .expect("wifi off");
        let section = provider.read().expect("reads");
        let before = commands(&script).len();

        provider
            .perform(&Step::SetAirplane(false), None, Some(&section))
            .expect("nothing to do");

        assert_eq!(commands(&script).len(), before);
        let section = provider.read().expect("reads");
        assert!(!section.wifi_enabled() && !section.airplane());
        assert!(Expected::Airplane(false).is_met(&NetworkProvider::inventory(Some(&section))));
    }

    #[test]
    fn wifi_turned_on_by_hand_ends_airplane_mode() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        provider
            .perform(&Step::SetAirplane(true), None, Some(&section))
            .expect("airplane on");
        let section = provider.read().expect("reads");
        assert!(section.airplane());

        // The Wi-Fi switch, in the shell or anywhere else.
        provider
            .perform(&Step::SetWifiEnabled(true), None, Some(&section))
            .expect("wifi on");
        let section = provider.read().expect("reads");
        assert!(!section.airplane(), "the flag does not lie");

        // Wi-Fi off again is only Wi-Fi off, and airplane off restores
        // nothing: what was remembered went with the mode.
        provider
            .perform(&Step::SetWifiEnabled(false), None, Some(&section))
            .expect("wifi off");
        let section = provider.read().expect("reads");
        assert!(!section.airplane());
        provider
            .perform(&Step::SetAirplane(false), None, Some(&section))
            .expect("nothing to do");
        assert_eq!(
            commands(&script),
            [
                NetCall::SetWifiEnabled(false),
                NetCall::SetWifiEnabled(true),
                NetCall::SetWifiEnabled(false),
            ]
        );
    }

    #[test]
    fn a_radio_that_is_slow_to_turn_off_does_not_end_airplane_mode() {
        let script = Script::default();
        let (mut provider, fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");
        provider
            .perform(&Step::SetAirplane(true), None, Some(&section))
            .expect("airplane on");
        // A read that still shows the radio on, before it is seen off.
        fake.lock().expect("fake").state.wifi_enabled = true;
        let section = provider.read().expect("reads");
        assert!(!section.airplane(), "not yet: Wi-Fi is still on");
        fake.lock().expect("fake").state.wifi_enabled = false;
        let section = provider.read().expect("reads");
        assert!(section.airplane());
    }

    #[test]
    fn an_airplane_request_that_fails_remembers_nothing() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        script
            .lock()
            .expect("script")
            .fail_next
            .push_back(NetworkError::Denied);

        assert_eq!(
            provider.perform(&Step::SetAirplane(true), None, Some(&section)),
            Err(Failure::Denied)
        );
        // Wi-Fi off afterwards is only Wi-Fi off.
        provider
            .perform(&Step::SetWifiEnabled(false), None, Some(&section))
            .expect("wifi off");
        assert!(!provider.read().expect("reads").airplane());
        // And a service that cannot be read has no switch to remember.
        script.lock().expect("script").unreadable = true;
        assert_eq!(
            provider.perform(&Step::SetAirplane(true), None, Some(&section)),
            Err(Failure::Unreachable)
        );
        script.lock().expect("script").unreadable = false;
        provider
            .perform(&Step::SetWifiEnabled(false), None, Some(&section))
            .expect("wifi off");
        assert!(!provider.read().expect("reads").airplane());
    }

    #[test]
    fn airplane_that_never_took_hold_is_forgotten_when_it_times_out() {
        let script = Script::default();
        let (mut provider, fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");
        provider
            .perform(&Step::SetAirplane(true), None, Some(&section))
            .expect("asked");
        // The radio never went off, and the pending window ended.
        fake.lock().expect("fake").state.wifi_enabled = true;
        provider.settled(&Resolution::Failed(
            Expected::Airplane(true),
            Failure::Timeout,
        ));
        fake.lock().expect("fake").state.wifi_enabled = false;
        assert!(
            !provider.read().expect("reads").airplane(),
            "a later Wi-Fi off is not that request's"
        );
    }

    #[test]
    fn forget_confirms_when_the_row_stops_being_known() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        let forgotten = Expected::NetForgotten(id("home-wifi"));
        let mut pending = PendingSet::new();
        let now = Instant::now();
        pending.start(forgotten.clone(), now);
        assert!(pending
            .observe(&NetworkProvider::inventory(Some(&section)), now)
            .is_empty());

        provider
            .perform(&Step::Forget(id("home-wifi")), None, Some(&section))
            .expect("forgets");

        assert_eq!(commands(&script), [NetCall::Forget("home-wifi".to_owned())]);
        let section = provider.read().expect("reads");
        assert_eq!(
            section.row(&id("home-wifi")).map(NetRow::known),
            Some(false)
        );
        assert_eq!(
            pending.observe(&NetworkProvider::inventory(Some(&section)), now),
            vec![Resolution::Confirmed(forgotten)]
        );
    }

    #[test]
    fn forgetting_a_row_ends_the_join_that_was_followed() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        provider
            .perform(&Step::Join(id("home-wifi")), None, Some(&section))
            .expect("joins");
        assert!(provider.following());
        provider
            .perform(&Step::Forget(id("home-wifi")), None, Some(&section))
            .expect("forgets");
        assert!(!provider.following());
    }

    #[test]
    fn a_vpn_switch_and_a_scan_reach_their_calls() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        assert!(!section.scanning());

        provider
            .perform(&Step::SetVpn(id("office-vpn"), true), None, Some(&section))
            .expect("vpn up");
        provider
            .perform(&Step::SetVpn(id("office-vpn"), false), None, Some(&section))
            .expect("vpn down");
        provider
            .perform(&Step::Scan(Section::Network), None, Some(&section))
            .expect("scans");

        assert_eq!(
            commands(&script),
            [
                NetCall::SetVpnActive("office-vpn".to_owned(), true),
                NetCall::SetVpnActive("office-vpn".to_owned(), false),
                NetCall::Scan,
            ]
        );
        assert!(!provider.following(), "a VPN is not followed");
        assert!(provider.read().expect("reads").scanning());
        // A scan of another service is not this lane's.
        assert_eq!(
            provider.perform(&Step::Scan(Section::Bluetooth), None, Some(&section)),
            Err(Failure::Other)
        );
    }

    #[test]
    fn the_section_carries_connectivity_and_the_portal() {
        let script = Script::default();
        let (mut provider, fake) = opened_with_guest(&script);
        let section = provider.read().expect("reads");
        assert_eq!(section.connectivity(), Connectivity::Full);
        assert_eq!(section.portal_uri(), None);

        {
            let mut fake = fake.lock().expect("fake");
            fake.state.connectivity = Reach::Portal;
            fake.state.portal_uri = Some("http://check.example/".to_owned());
        }
        let section = provider.read().expect("reads");
        assert_eq!(section.connectivity(), Connectivity::Portal);
        assert_eq!(section.portal_uri(), Some("http://check.example/"));

        // An address the shell would not open is not kept.
        fake.lock().expect("fake").state.portal_uri = Some("file:///etc/passwd".to_owned());
        assert_eq!(provider.read().expect("reads").portal_uri(), None);
    }

    /// Fails to compile when `$ty` implements any of the traits: the two
    /// blanket impls make `some_item` ambiguous exactly when `$tr` holds (the
    /// technique of `celestina-ui`'s secret module, whose macro is private to
    /// its tests).
    macro_rules! assert_not_impl {
        ($ty:ty: $($tr:path),+ $(,)?) => {$({
            trait AmbiguousIfImpl<A> {
                fn some_item() {}
            }
            impl<T: ?Sized> AmbiguousIfImpl<()> for T {}
            impl<T: ?Sized + $tr> AmbiguousIfImpl<u8> for T {}
            let _ = <$ty as AmbiguousIfImpl<_>>::some_item;
        })+};
    }

    /// The source guard reads one file; this holds wherever an impl is
    /// written. `Serialize` cannot be named: the crate has no `serde`.
    #[test]
    fn what_carries_a_secret_or_a_hidden_name_cannot_be_printed_copied_or_compared() {
        assert_not_impl!(SecretJoin: std::fmt::Debug, std::fmt::Display, Clone, PartialEq);
        assert_not_impl!(HiddenName: std::fmt::Debug, std::fmt::Display, Clone, PartialEq);
        assert_not_impl!(JoinTarget: std::fmt::Debug, std::fmt::Display, Clone, PartialEq);
        assert_not_impl!(Request: std::fmt::Debug, std::fmt::Display, Clone, PartialEq);
    }

    #[test]
    fn connectivity_maps_by_kind() {
        assert_eq!(connectivity_of(Reach::Unknown), Connectivity::Unknown);
        assert_eq!(connectivity_of(Reach::None), Connectivity::None);
        assert_eq!(connectivity_of(Reach::Portal), Connectivity::Portal);
        assert_eq!(connectivity_of(Reach::Limited), Connectivity::Limited);
        assert_eq!(connectivity_of(Reach::Full), Connectivity::Full);
    }

    #[test]
    fn the_scripted_snapshot_becomes_a_bounded_section() {
        let script = Script::default();
        let mut provider = opened(&script);

        let section = provider.read().expect("reads");

        assert!(section.wifi_enabled());
        assert!(!section.wifi_hardware_blocked());
        let wired = section.row(&id("wired")).expect("wired row");
        assert_eq!(wired.kind(), NetKind::Ethernet);
        assert_eq!(wired.state(), NetState::Connected);
        assert_eq!(wired.address(), Some(Ipv4Addr::new(192, 168, 1, 23)));
        let home = section.row(&id("home-wifi")).expect("home row");
        assert_eq!(home.security(), NetSecurity::Passphrase);
        // 72 is kept as its bar step.
        assert_eq!(home.signal(), 75);
        assert!(home.known());
        assert_eq!(
            section.row(&id("office-vpn")).map(NetRow::kind),
            Some(NetKind::Vpn)
        );
    }

    #[test]
    fn a_hostile_row_is_bounded_or_dropped() {
        let entry = |id: &str, name: &str, address: Option<&str>| NetworkEntry {
            id: id.to_owned(),
            kind: NetworkKind::Wifi,
            name: name.to_owned(),
            state: NetworkState::Disconnected,
            signal: Some(250),
            security: Security::Psk,
            known: false,
            address: address.map(str::to_owned),
        };
        assert!(row_of(&entry("", "x", None)).is_none());
        assert!(row_of(&entry(&"a".repeat(129), "x", None)).is_none());
        assert!(row_of(&entry("bad\nid", "x", None)).is_none());
        let row = row_of(&entry(
            "ok",
            &"\u{202e}x\u{7}".repeat(100),
            Some("not an ip"),
        ))
        .expect("kept");
        assert_eq!(row.signal(), 100);
        assert!(row.address().is_none());
        assert!(!row.name().contains('\u{202e}'));
        assert!(row.name().chars().count() <= 48 * 8);
    }

    #[test]
    fn a_join_passes_no_secret_and_a_leave_disconnects() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");

        provider
            .perform(&Step::Join(id("home-wifi")), None, Some(&section))
            .expect("joins");
        provider
            .perform(&Step::Leave(id("wired")), None, Some(&section))
            .expect("leaves");

        let calls = script.lock().expect("script").calls.clone();
        assert!(calls.contains(&NetCall::Connect {
            id: "home-wifi".to_owned(),
            secret: false,
        }));
        assert!(calls.contains(&NetCall::Disconnect("wired".to_owned())));
    }

    #[test]
    fn steps_of_other_lanes_never_reach_the_client() {
        let script = Script::default();
        let mut provider = opened(&script);
        let before = script.lock().expect("script").calls.len();

        let err = provider.perform(&Step::SetBluetoothPowered(true), None, None);

        assert_eq!(err, Err(Failure::Other));
        assert_eq!(script.lock().expect("script").calls.len(), before);
    }

    #[test]
    fn client_errors_map_by_kind() {
        assert_eq!(failure_of(&NetworkError::Unavailable), Failure::Unreachable);
        assert_eq!(failure_of(&NetworkError::Denied), Failure::Denied);
        assert_eq!(
            failure_of(&NetworkError::NotFound("x".to_owned())),
            Failure::NotFound
        );
        assert_eq!(failure_of(&NetworkError::Busy), Failure::Busy);
        assert_eq!(
            failure_of(&NetworkError::password_required()),
            Failure::NeedsSecret
        );
        // A passphrase the client refused before any call (its length) is
        // a wrong one: the row asks for it again.
        assert_eq!(
            failure_of(&NetworkError::invalid_passphrase()),
            Failure::WrongSecret
        );
        assert_eq!(failure_of(&NetworkError::service_failed()), Failure::Other);
    }

    #[test]
    fn a_failed_mark_fails_the_join_only_once_it_is_this_joins() {
        let script = Script::default();
        let mut provider = opened(&script);
        // The row's previous join failed: the mark predates this one.
        script.lock().expect("script").mark_failed = Some("home-wifi".to_owned());
        let section = provider.read().expect("reads");
        assert_eq!(
            section.row(&id("home-wifi")).map(NetRow::state),
            Some(NetState::Disconnected)
        );
        script
            .lock()
            .expect("script")
            .fail_next
            .push_back(NetworkError::service_failed());
        let _ = provider.perform(&Step::Join(id("home-wifi")), None, Some(&section));
        script.lock().expect("script").mark_failed = Some("home-wifi".to_owned());
        provider.read().expect("reads");
        assert!(
            provider.take_observed().is_empty(),
            "a stale mark is not this join's"
        );

        // Read once without the mark, then the mark is this join's.
        provider.read().expect("reads");
        script.lock().expect("script").mark_failed = Some("home-wifi".to_owned());
        provider.read().expect("reads");
        assert_eq!(
            provider.take_observed(),
            vec![(
                Expected::NetActive {
                    id: id("home-wifi"),
                    active: true,
                },
                Failure::NeedsSecret,
            )]
        );
    }

    #[test]
    fn only_a_wifi_join_is_followed() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        assert_eq!(
            section.row(&id("wired")).map(NetRow::kind),
            Some(NetKind::Ethernet)
        );
        let _ = provider.perform(&Step::Join(id("wired")), None, Some(&section));
        assert!(!provider.following(), "a wired join reports no failure");
        provider
            .perform(&Step::Join(id("home-wifi")), None, Some(&section))
            .expect("joins");
        assert!(provider.following());
    }

    #[test]
    fn a_stale_mark_that_outlasts_the_pending_window_is_this_joins() {
        let script = Script::default();
        let mut provider = opened(&script);
        let join = Expected::NetActive {
            id: id("home-wifi"),
            active: true,
        };
        // The previous join failed, and NetworkManager fails the new one
        // before any read sees it `Connecting`: the row never stops reading
        // `Failed`.
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Failed));
        let section = provider.read().expect("reads");
        provider
            .perform(&Step::Join(id("home-wifi")), None, Some(&section))
            .expect("joins");
        provider.read().expect("reads");
        assert!(
            provider.take_observed().is_empty(),
            "young: not yet its own"
        );
        // The lane's window ends in a timeout; the join is still followed.
        provider.settled(&Resolution::Failed(join.clone(), Failure::Timeout));
        assert!(provider.following());
        let snapshot = provider
            .backend()
            .expect("open")
            .snapshot()
            .expect("snapshot");
        provider.convert(snapshot, Instant::now() + PENDING_WINDOW);
        assert_eq!(provider.take_observed(), vec![(join, Failure::NeedsSecret)]);
        assert!(!provider.following());
    }

    #[test]
    fn signal_is_kept_to_its_bar_step() {
        assert_eq!(signal_step(0), 0);
        assert_eq!(signal_step(1), 25);
        assert_eq!(signal_step(25), 25);
        assert_eq!(signal_step(26), 50);
        assert_eq!(signal_step(72), 75);
        assert_eq!(signal_step(76), 100);
        assert_eq!(signal_step(100), 100);
        assert_eq!(signal_step(250), 100);
    }

    #[test]
    fn strength_jitter_inside_a_step_reads_as_the_same_section() {
        let script = Script::default();
        let mut provider = opened(&script);
        script.lock().expect("script").force_signal = Some(("home-wifi".to_owned(), 71));
        let before = provider.read().expect("reads");
        script.lock().expect("script").force_signal = Some(("home-wifi".to_owned(), 74));
        let jittered = provider.read().expect("reads");
        assert_eq!(before, jittered, "a change nobody sees is no change");
        script.lock().expect("script").force_signal = Some(("home-wifi".to_owned(), 80));
        let stronger = provider.read().expect("reads");
        assert_ne!(before, stronger, "a bar more is a change");
    }

    #[test]
    fn a_join_confirmed_while_connecting_still_reports_its_failure() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        let join = Expected::NetActive {
            id: id("home-wifi"),
            active: true,
        };
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Connecting));
        provider
            .perform(&Step::Join(id("home-wifi")), None, Some(&section))
            .expect("joins");
        provider.read().expect("reads");
        // The lane confirms the join at `Connecting`; the provider keeps
        // following it.
        provider.settled(&Resolution::Confirmed(join.clone()));
        assert!(provider.following());
        assert!(provider.take_observed().is_empty());

        // NetworkManager gives up on it (no secret).
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Failed));
        provider.read().expect("reads");
        assert_eq!(provider.take_observed(), vec![(join, Failure::NeedsSecret)]);
        assert!(!provider.following());
    }

    #[test]
    fn a_join_is_followed_until_connected_or_too_old() {
        let script = Script::default();
        let mut provider = opened(&script);
        let section = provider.read().expect("reads");
        let join = Expected::NetActive {
            id: id("home-wifi"),
            active: true,
        };
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Connecting));
        provider
            .perform(&Step::Join(id("home-wifi")), None, Some(&section))
            .expect("joins");
        provider.read().expect("reads");
        provider.settled(&Resolution::Confirmed(join.clone()));
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Connected));
        provider.read().expect("reads");
        assert!(!provider.following(), "reached the network");

        // A join that never ends is let go after the bound, and a later
        // failure mark is then not its own.
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Connecting));
        provider
            .perform(&Step::Join(id("home-wifi")), None, Some(&section))
            .expect("joins");
        provider.settled(&Resolution::Confirmed(join));
        let snapshot = |provider: &mut NetworkProvider| {
            provider
                .backend()
                .expect("open")
                .snapshot()
                .expect("snapshot")
        };
        let later = Instant::now() + JOIN_FOLLOW;
        let current = snapshot(&mut provider);
        provider.convert(current, later);
        assert!(!provider.following(), "too old to follow");
        script.lock().expect("script").force_state =
            Some(("home-wifi".to_owned(), NetworkState::Failed));
        let current = snapshot(&mut provider);
        provider.convert(current, later);
        assert!(provider.take_observed().is_empty());
    }
}
