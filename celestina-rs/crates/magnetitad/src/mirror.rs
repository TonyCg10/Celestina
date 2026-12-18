//! The resident wireless mirror — one press, and thereafter no press at all.
//!
//! [`mirror_discovery`](crate::mirror_discovery) says where the phone is;
//! [`magnetita_core::mirror`] decides what should happen; this module is the
//! part that actually runs `adb` and `scrcpy` and keeps running while the
//! author is not looking.
//!
//! It is one owned thread. It polls discovery, feeds what changed into the pure
//! [`MirrorLink`], and carries out the single [`MirrorAction`] the link asks
//! for. Because Android re-randomises the ADB port on every toggle of Wireless
//! debugging, the standing intent to mirror is honoured against whatever
//! endpoint is advertised *now* — which is what makes the second mirror, and
//! every one after it, need no input.
//!
//! **The scrcpy process is owned by pid.** The author's script reached for
//! `pkill -9 scrcpy`, which would kill an unrelated scrcpy they had open. This
//! keeps the [`Child`] it spawned and terminates that process group and no
//! other. It is also the one long-lived child here: `adb` calls are bounded by
//! [`subprocess`], but scrcpy is meant to outlive its spawn and live until the
//! window closes, so it is polled for exit rather than waited on.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use magnetita_core::mirror::{
    AdbService, MirrorAction, MirrorEndpoint, MirrorError, MirrorEvent, MirrorLink, MirrorState,
    FIXED_PORT,
};
use magnetita_core::mirror_options::MirrorOptions;

use crate::mirror_discovery::{self, Advertisement};
use crate::runtime::log;
use rustix::process::Pid;

use crate::subprocess;

pub(crate) mod adb;
pub(crate) mod qr_pair;

/// How often the LAN is asked what is advertised while the phone's screen is
/// wanted off: fast enough that toggling Wireless debugging feels immediate.
/// With no screen off wanted the worker does not ask at all; adb serves
/// nothing else since the adb picture retired.
const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// Budget for one `adb` call. `adb connect` against an unreachable host is the
/// slow case and still answers well inside this.
const ADB_BUDGET: Duration = Duration::from_secs(10);

/// How long `adb` is given to move the device from `offline` to `device` after
/// a successful connect. The author's script needed six one-second tries.
const READY_TRIES: u32 = 8;

/// How long a wanted screen off that could not reach the phone waits before
/// it is tried again: pairing, or turning wireless debugging on, mid-mirror
/// darkens the phone within this, with no press.
const SCREEN_OFF_RETRY: Duration = Duration::from_secs(10);

/// How often `AdbReady` asks adb whether the phone is still a device, a
/// local call that does not touch the network.
const ADB_PROBE: Duration = Duration::from_secs(10);
/// How often a phone adb does not list is dialled: `adb connect` to a host
/// that does not answer takes seconds of the worker's thread.
const ADB_DIAL: Duration = Duration::from_secs(60);
/// What a `ListApps` caller waits for the worker before it gives up.
pub(crate) const LIST_APPS_WAIT: Duration = Duration::from_secs(60);

/// The apps a `ListApps` call receives, or why there are none.
pub(crate) type AppsReply = mpsc::SyncSender<Result<Vec<(String, String)>, String>>;

/// What the app can ask of the mirror.
#[derive(Clone, Debug)]
pub(crate) enum MirrorCommand {
    /// Pair with this code, which the phone is showing right now.
    Pair(String),
    /// Change one mirror option, by its contract name.
    SetOption(String, String),
    /// Turn the phone's screen off (true) or back on (false) while the own
    /// link mirrors it: a control-only scrcpy over `adb`, the one path
    /// that can power the panel down with the phone unlocked. Carries the
    /// phone's address as the link sees it, the first place to dial.
    ScreenOff(bool, Option<std::net::IpAddr>),
    /// Mirror over adb with the scrcpy server; the input handle is already
    /// the own mirror's (`OwnMirror::adb_begin`).
    StartAdb(
        crate::mirror::adb::proto::Target,
        crate::mirror::adb::AdbInput,
    ),
    /// Stop the adb mirror, if one runs.
    StopAdb,
    /// The phone's launchable apps, answered on the channel.
    ListApps(AppsReply),
    /// Wait for the phone that scans this QR, pair with it and connect.
    /// Replaces a QR already waiting.
    PairQr(qr_pair::QrPairing),
    /// Stop waiting for the QR's phone (the dialog closed).
    PairQrCancel,
}

/// What the app renders. A confirmed snapshot, never an optimistic one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MirrorSnapshot {
    pub(crate) state: &'static str,
    pub(crate) can_pair: bool,
    pub(crate) reason: &'static str,
    /// The mirror options, as the contract's `(key, value)` pairs. Published
    /// with the state so the settings surface never shows a value from one
    /// moment beside a state from another.
    pub(crate) options: Vec<(String, String)>,
    /// The phone's adb answers: the whole phone and one app mirror over
    /// it, with no consent on the phone.
    pub(crate) adb_ready: bool,
    /// `Mirror1.PairState`: the QR or code pairing's progress.
    pub(crate) pair_state: String,
}

/// The shared, always-current snapshot plus the channel into the worker.
#[derive(Clone)]
pub(crate) struct Mirror {
    snapshot: Arc<Mutex<MirrorSnapshot>>,
    commands: Sender<MirrorCommand>,
}

impl Mirror {
    pub(crate) fn snapshot(&self) -> MirrorSnapshot {
        self.snapshot
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    pub(crate) fn send(&self, command: MirrorCommand) -> Result<(), &'static str> {
        self.commands
            .send(command)
            .map_err(|_| "the mirror worker is not running")
    }
}

/// The worker's owned lifetime. Dropping the daemon sets `stopping` and joins,
/// so no mirror survives the service that started it.
pub(crate) struct MirrorWorker {
    stopping: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl MirrorWorker {
    pub(crate) fn stop(&mut self) {
        self.stopping.store(true, Ordering::Release);
        crate::link_wire::mirror::own().adb_cancel();
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MirrorWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

/// The worker's inbox, for the own link's mirror to ask for the screen.
static COMMANDS: Mutex<Option<Sender<MirrorCommand>>> = Mutex::new(None);

/// Held by every test that starts a worker or makes the link mirror ask one
/// for the screen: the inbox above is one slot for the whole process, so a
/// screen request from one test would otherwise reach another test's worker.
#[cfg(test)]
pub(crate) static TEST_INBOX: Mutex<()> = Mutex::new(());

/// Asks the adb worker to turn the phone's screen off or back on; `host`
/// is the phone's address as the link sees it.
pub(crate) fn request_screen_off(on: bool, host: Option<std::net::IpAddr>) {
    if let Some(commands) = COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        let _ = commands.send(MirrorCommand::ScreenOff(on, host));
    }
}

/// Starts the mirror worker and returns the handle the D-Bus interface holds.
///
/// `options_path` is the mirror's own settings file, a sibling of the plugin
/// settings rather than a key inside them: the plugin flags are a published
/// contract the app and the shell already read, and the mirror is not a plugin.
pub(crate) fn start(options_path: PathBuf, endpoint_path: PathBuf) -> (Mirror, MirrorWorker) {
    let (commands, inbox) = mpsc::channel();
    *COMMANDS.lock().unwrap_or_else(|e| e.into_inner()) = Some(commands.clone());
    let options = load_options(&options_path);
    let snapshot = Arc::new(Mutex::new(snapshot_of(&MirrorLink::new(), &options, false)));
    let stopping = Arc::new(AtomicBool::new(false));

    let worker_snapshot = Arc::clone(&snapshot);
    let worker_stopping = Arc::clone(&stopping);
    let handle = thread::spawn(move || {
        Session::new(
            worker_snapshot,
            worker_stopping,
            options,
            options_path,
            endpoint_path,
        )
        .run(&inbox);
    });

    (
        Mirror { snapshot, commands },
        MirrorWorker {
            stopping,
            handle: Some(handle),
        },
    )
}

/// Everything the worker thread owns. Nothing here is shared, so the link and
/// the child process have exactly one owner.
struct Session {
    link: MirrorLink,
    published: Arc<Mutex<MirrorSnapshot>>,
    stopping: Arc<AtomicBool>,
    /// The control-only scrcpy keeping the phone's screen off for the own
    /// link's mirror; exits and restores the screen when killed.
    screen_off: Option<(Child, Pid)>,
    /// The own link's mirror wants the screen off: the only time the LAN is
    /// browsed for the phone's adb, so its pairing code can be entered and
    /// its endpoint found.
    screen_off_wanted: bool,
    /// The phone's address as the link last saw it, kept for the retries.
    screen_off_host: Option<std::net::IpAddr>,
    /// When a failed screen off may be tried again; `None` means at once.
    screen_off_retry_at: Option<Instant>,
    /// The failure was already logged; the retries stay quiet until one
    /// holds.
    screen_off_failing: bool,
    seen_connect: Option<Advertisement>,
    seen_pairing: Option<Advertisement>,
    options: MirrorOptions,
    options_path: PathBuf,
    /// Where the last reached fixed-port endpoint persists, so a daemon
    /// restart does not lose the one way in that needs no discovery.
    endpoint_path: PathBuf,
    /// The adb mirror, while one runs.
    adb_source: Option<crate::mirror::adb::AdbSource>,
    /// The serial adb lists as a device, `AdbReady` when some.
    adb_serial: Option<String>,
    next_probe: Instant,
    next_dial: Instant,
    /// The installed scrcpy's version, read once it is first needed.
    scrcpy_version: Option<String>,
    /// The QR whose phone the worker waits for.
    qr: Option<qr_pair::QrPairing>,
    pair_state: qr_pair::PairState,
    /// The thread answering `ListApps`, so its adb calls never hold the
    /// worker, and the flag that ends its adb calls early.
    apps: Option<(JoinHandle<()>, Arc<AtomicBool>)>,
}

impl Session {
    fn new(
        published: Arc<Mutex<MirrorSnapshot>>,
        stopping: Arc<AtomicBool>,
        options: MirrorOptions,
        options_path: PathBuf,
        endpoint_path: PathBuf,
    ) -> Self {
        Self {
            link: match load_endpoint(&endpoint_path) {
                Some(remembered) => MirrorLink::with_remembered(remembered),
                None => MirrorLink::new(),
            },
            published,
            stopping,
            screen_off: None,
            screen_off_wanted: false,
            screen_off_host: None,
            screen_off_retry_at: None,
            screen_off_failing: false,
            seen_connect: None,
            seen_pairing: None,
            options,
            options_path,
            endpoint_path,
            adb_source: None,
            adb_serial: None,
            next_probe: Instant::now(),
            next_dial: Instant::now(),
            scrcpy_version: None,
            qr: None,
            pair_state: qr_pair::PairState::Idle,
            apps: None,
        }
    }

    fn run(&mut self, inbox: &Receiver<MirrorCommand>) {
        if !tool_available("adb") || !tool_available("scrcpy") {
            log(
                "mirror",
                "adb or scrcpy is not installed; the mirror is off",
            );
            self.apply(MirrorEvent::ToolMissing);
        }

        while !self.stopping.load(Ordering::Acquire) {
            match inbox.recv_timeout(POLL_INTERVAL) {
                Ok(command) => self.command(command),
                Err(RecvTimeoutError::Timeout) => {}
                // The app and the daemon are gone; take the mirror with us.
                Err(RecvTimeoutError::Disconnected) => break,
            }
            if self.stopping.load(Ordering::Acquire) {
                break;
            }
            if self.qr.is_some() {
                self.poll_qr();
            } else if self.wants_discovery() {
                self.poll_discovery();
            }
            self.reap_screen_off();
            self.reap_adb();
            if self.screen_off_due(Instant::now()) {
                self.hold_screen_off();
            }
            self.probe_adb(Instant::now(), false);
        }
        self.kill_screen_off();
        self.stop_adb();
        // A closed inbox leaves the loop without `stopping`: set it so the
        // listing's adb calls return at their next check.
        self.stopping.store(true, Ordering::Release);
        self.join_apps();
    }

    /// Ends a `ListApps` listing and waits for it: it pushes the server jar
    /// to the one path a mirror's start pushes it to. Its adb calls return
    /// at their next check of the flag, so the worker waits that long.
    fn join_apps(&mut self) {
        if let Some((apps, cancel)) = self.apps.take() {
            cancel.store(true, Ordering::Release);
            let _ = apps.join();
        }
    }

    /// Where the phone's adb may be: where the link sees it at the fixed
    /// port, the remembered endpoint, the advertised one.
    fn adb_candidates(&self) -> Vec<MirrorEndpoint> {
        let mut candidates: Vec<MirrorEndpoint> = Vec::new();
        if let Some(host) = self
            .screen_off_host
            .or_else(|| crate::link_wire::mirror::own().host())
        {
            candidates.push(MirrorEndpoint {
                host,
                port: FIXED_PORT,
            });
        }
        candidates.extend(self.link.remembered());
        candidates.extend(self.seen_connect.as_ref().map(|seen| seen.endpoint));
        candidates.dedup();
        candidates
    }

    /// Keeps `AdbReady` current: a device adb lists, else, at most every
    /// [`ADB_DIAL`], a dial. `now_or_never` probes and dials at once, for a
    /// call that needs the answer.
    fn probe_adb(&mut self, now: Instant, now_or_never: bool) {
        if self.adb_source.is_some() || (!now_or_never && now < self.next_probe) {
            return;
        }
        self.next_probe = now + ADB_PROBE;
        let candidates = self.adb_candidates();
        if candidates.is_empty() || !tool_available("adb") {
            self.set_adb_serial(None);
            return;
        }
        let mut serial = candidates
            .iter()
            .map(MirrorEndpoint::serial)
            .find(|serial| self.device_ready(serial));
        if serial.is_none() && (now_or_never || now >= self.next_dial) {
            self.next_dial = now + ADB_DIAL;
            if let Some(reached) = candidates.into_iter().find_map(|e| self.connect(e)) {
                self.remember(reached);
                serial = Some(reached.serial());
            }
        }
        self.set_adb_serial(serial);
    }

    fn set_adb_serial(&mut self, serial: Option<String>) {
        if self.adb_serial != serial {
            log(
                "mirror",
                &match &serial {
                    Some(serial) => format!("adb: {serial} answers"),
                    None => "adb: the phone does not answer".to_owned(),
                },
            );
            // A QR that paired before the phone answered is done now.
            if serial.is_some() && self.pair_state == qr_pair::PairState::Failed("no-connect") {
                self.pair_state = qr_pair::PairState::Done;
            }
            self.adb_serial = serial;
            self.publish();
        }
    }

    /// Starts the adb mirror; a failure is the own mirror's `failed` with
    /// its reason.
    fn start_adb(
        &mut self,
        target: crate::mirror::adb::proto::Target,
        input: crate::mirror::adb::AdbInput,
    ) {
        use crate::mirror::adb::{self as adb, proto::ServerOptions};
        self.stop_adb();
        self.join_apps();
        // scrcpy's own screen-off client would hold a second server.
        self.kill_screen_off();
        self.probe_adb(Instant::now(), true);
        let own = crate::link_wire::mirror::own();
        let Some(serial) = self.adb_serial.clone() else {
            own.adb_end(&input, Some(adb::reason::ADB_UNAVAILABLE));
            return;
        };
        let version = match self.scrcpy_version() {
            Ok(version) => version,
            Err(reason) => {
                own.adb_end(&input, Some(&reason));
                return;
            }
        };
        let start = crate::link_wire::mirror::start_from_options(
            &self
                .options
                .to_pairs()
                .into_iter()
                .map(|(k, v)| (k.to_owned(), v))
                .collect(),
        );
        let options = ServerOptions {
            scid: adb::new_scid(),
            target,
            max_size: start.max_size,
            max_fps: start.fps,
            bit_rate: start.bitrate_kbps.saturating_mul(1000),
        };
        let picture = Arc::new(crate::link_wire::mirror::OwnPicture(input.clone()));
        match adb::AdbSource::start(
            &serial,
            &version,
            &options,
            start.screen_off,
            input.clone(),
            picture,
            input.cancelled(),
        ) {
            Ok(mut source) => {
                if input.cancelled().load(Ordering::Acquire) {
                    source.stop();
                } else {
                    self.adb_source = Some(source);
                }
            }
            Err(_) if input.cancelled().load(Ordering::Acquire) => own.adb_end(&input, None),
            Err(reason) => {
                log(
                    "mirror",
                    &format!("adb: could not mirror {serial}: {reason}"),
                );
                if reason == adb::reason::VERSION_MISMATCH {
                    // scrcpy was upgraded under the daemon: read it again.
                    self.scrcpy_version = None;
                }
                own.adb_end(&input, Some(&reason));
            }
        }
    }

    fn scrcpy_version(&mut self) -> Result<String, String> {
        if let Some(version) = &self.scrcpy_version {
            return Ok(version.clone());
        }
        let version = crate::mirror::adb::scrcpy_version(&self.stopping)?;
        self.scrcpy_version = Some(version.clone());
        Ok(version)
    }

    fn stop_adb(&mut self) {
        if let Some(mut source) = self.adb_source.take() {
            source.stop();
            log("mirror", "adb: stopped");
        }
    }

    /// Cleans up an adb mirror whose stream ended by itself (adb lost, the
    /// phone rebooted); the next start dials again.
    fn reap_adb(&mut self) {
        if self.adb_source.as_ref().is_some_and(|s| s.finished()) {
            self.stop_adb();
            self.next_probe = Instant::now();
        }
    }

    /// Answers on a thread of its own: the listing takes up to 30 s of adb,
    /// which would hold a stop or a pairing behind it. A start ends it first
    /// ([`Session::join_apps`]).
    fn list_apps(&mut self, reply: AppsReply) {
        use crate::mirror::adb::{self as adb};
        if self
            .apps
            .as_ref()
            .is_some_and(|(apps, _)| !apps.is_finished())
        {
            let _ = reply.try_send(Err(adb::reason::BUSY.to_owned()));
            return;
        }
        self.join_apps();
        self.probe_adb(Instant::now(), true);
        let prepared = match self.adb_serial.clone() {
            None => Err(adb::reason::ADB_UNAVAILABLE.to_owned()),
            Some(serial) => self.scrcpy_version().map(|version| (serial, version)),
        };
        let (serial, version) = match prepared {
            Ok(ready) => ready,
            Err(reason) => {
                log("mirror", &format!("adb: no app list: {reason}"));
                let _ = reply.try_send(Err(reason));
                return;
            }
        };
        let push = self.adb_source.is_none();
        let cancel = Arc::new(AtomicBool::new(false));
        let cancelled = Arc::clone(&cancel);
        let handle = thread::spawn(move || {
            let result = adb::list_apps(&serial, &version, push, &cancelled);
            match &result {
                // The own link, when up, then brings the icons of these apps.
                Ok(apps) => crate::link_wire::app_icons::store()
                    .want(apps.iter().map(|(_, package)| package.clone())),
                Err(reason) => log("mirror", &format!("adb: no app list: {reason}")),
            }
            let _ = reply.try_send(result);
        });
        self.apps = Some((handle, cancel));
    }

    /// One look for the QR's phone; pairs and connects when it shows.
    fn poll_qr(&mut self) {
        let Some(mut qr) = self.qr.take() else {
            return;
        };
        match qr.poll(Instant::now(), self) {
            qr_pair::Poll::Waiting => self.qr = Some(qr),
            qr_pair::Poll::Paired(reached) => {
                log("mirror", "paired by QR");
                self.next_probe = Instant::now();
                // Paired but not reached: the probe keeps looking, and the
                // dialog says the mirror is not there yet.
                let state = match reached {
                    Some(reached) => {
                        self.remember(reached);
                        self.set_adb_serial(Some(reached.serial()));
                        qr_pair::PairState::Done
                    }
                    None => qr_pair::PairState::Failed("no-connect"),
                };
                self.set_pair_state(state);
            }
            qr_pair::Poll::Failed(reason) => {
                log("mirror", &format!("QR pairing failed: {reason}"));
                self.set_pair_state(qr_pair::PairState::Failed(reason));
            }
        }
    }

    fn set_pair_state(&mut self, state: qr_pair::PairState) {
        if self.pair_state != state {
            self.pair_state = state;
            self.publish();
        }
    }

    /// Whether anything needs the phone's adb advertisements now.
    fn wants_discovery(&self) -> bool {
        self.screen_off_wanted || self.screen_off.is_some()
    }

    /// The phone's screen off while the own link mirrors it, through a
    /// control-only scrcpy over `adb`. Back on: that scrcpy is killed, and it
    /// restores the screen as it leaves. A screen off that cannot reach the
    /// phone now stays wanted and is retried by the worker's loop.
    fn screen_off(&mut self, on: bool, host: Option<std::net::IpAddr>) {
        self.screen_off_wanted = on;
        self.screen_off_retry_at = None;
        self.screen_off_failing = false;
        if !on {
            self.screen_off_host = None;
            self.kill_screen_off();
            return;
        }
        if host.is_some() {
            self.screen_off_host = host;
        }
        if self.screen_off.is_none() {
            self.hold_screen_off();
        }
    }

    /// Whether a wanted screen off is not held and may be tried now.
    fn screen_off_due(&self, now: Instant) -> bool {
        self.screen_off_wanted
            && self.screen_off.is_none()
            && self.screen_off_retry_at.is_none_or(|at| now >= at)
    }

    /// Schedules the next try of a screen off that did not hold.
    fn screen_off_failed(&mut self, now: Instant) {
        self.screen_off_retry_at = Some(now + SCREEN_OFF_RETRY);
    }

    /// Drops a holding scrcpy that exited on its own, so the loop dials again.
    fn reap_screen_off(&mut self) {
        let exited = self
            .screen_off
            .as_mut()
            .is_some_and(|(child, _)| !matches!(child.try_wait(), Ok(None)));
        if exited {
            if let Some((mut child, group)) = self.screen_off.take() {
                subprocess::terminate_group_and_reap(&mut child, group);
            }
            log(
                "mirror",
                "screen off: scrcpy exited; dialling the phone again",
            );
        }
    }

    /// One attempt: the phone where the link sees it at the fixed port, the
    /// remembered endpoint, then the advertised one.
    fn hold_screen_off(&mut self) {
        // Nothing was browsed while nothing wanted the screen off.
        self.poll_discovery();
        match self.spawn_screen_off() {
            Ok(()) => {
                self.screen_off_retry_at = None;
                self.screen_off_failing = false;
            }
            Err(reason) => {
                if !self.screen_off_failing {
                    log(
                        "mirror",
                        &format!(
                            "screen off: {reason}; retrying every {}s",
                            SCREEN_OFF_RETRY.as_secs()
                        ),
                    );
                    self.screen_off_failing = true;
                }
                self.screen_off_failed(Instant::now());
            }
        }
    }

    fn spawn_screen_off(&mut self) -> Result<(), String> {
        if self.adb_source.is_some() {
            return Err("the adb mirror holds the phone".into());
        }
        if !tool_available("scrcpy") || !tool_available("adb") {
            return Err("scrcpy or adb is not installed".into());
        }
        // Where to dial, in order: the phone where the link sees it, at
        // the fixed port; the remembered endpoint; the advertised one.
        let mut candidates: Vec<MirrorEndpoint> = Vec::new();
        if let Some(host) = self.screen_off_host {
            candidates.push(MirrorEndpoint {
                host,
                port: FIXED_PORT,
            });
        }
        candidates.extend(self.link.remembered());
        candidates.extend(self.seen_connect.as_ref().map(|seen| seen.endpoint));
        if candidates.is_empty() {
            return Err("no adb endpoint is known for the phone".into());
        }
        let Some(reached) = candidates
            .into_iter()
            .find_map(|endpoint| self.connect(endpoint))
        else {
            return Err(
                "the phone's adb did not answer; is wireless debugging on and paired?".into(),
            );
        };
        self.remember(reached);
        let serial = reached.serial();
        let args = [
            "-s",
            serial.as_str(),
            "--no-video",
            "--no-audio",
            "--no-window",
            "--turn-screen-off",
        ];
        let (child, group) = subprocess::spawn_grouped("scrcpy", &args, Stdio::null())
            .map_err(|error| format!("scrcpy: {error}"))?;
        log(
            "mirror",
            &format!("screen off: scrcpy {} holds {serial} dark", child.id()),
        );
        self.screen_off = Some((child, group));
        Ok(())
    }

    fn kill_screen_off(&mut self) {
        if let Some((mut child, group)) = self.screen_off.take() {
            subprocess::terminate_group_and_reap(&mut child, group);
            log("mirror", "screen off: released");
        }
    }

    fn command(&mut self, command: MirrorCommand) {
        match command {
            MirrorCommand::Pair(code) => {
                // The pairing advertisement as it is now, not as last browsed.
                self.poll_discovery();
                self.set_pair_state(qr_pair::PairState::Pairing);
                self.apply(MirrorEvent::CodeEntered { code });
                // No pairing advertisement took the code: the phone is not
                // showing its code screen.
                if self.pair_state == qr_pair::PairState::Pairing {
                    self.set_pair_state(qr_pair::PairState::Failed("no-pairing-screen"));
                }
            }
            MirrorCommand::PairQr(qr) => {
                self.qr = Some(qr);
                self.set_pair_state(qr_pair::PairState::Waiting);
            }
            MirrorCommand::PairQrCancel => {
                self.qr = None;
                self.set_pair_state(qr_pair::PairState::Idle);
            }
            MirrorCommand::SetOption(key, value) => {
                self.set_option(&key, &value);
            }
            MirrorCommand::ScreenOff(on, host) => {
                self.screen_off(on, host);
            }
            MirrorCommand::StartAdb(target, input) => {
                self.start_adb(target, input);
            }
            MirrorCommand::StopAdb => {
                self.stop_adb();
            }
            MirrorCommand::ListApps(reply) => {
                self.list_apps(reply);
            }
        }
    }

    /// Applies and persists one option. A running mirror is left alone: scrcpy
    /// cannot change its resolution mid-stream, and silently restarting it
    /// under the author would be worse than the setting taking effect next
    /// time. The state line says as much.
    fn set_option(&mut self, key: &str, value: &str) {
        if !self.options.set(key, value) {
            log("mirror", &format!("refused option {key}={value}"));
            return;
        }
        if let Err(error) = save_options(&self.options, &self.options_path) {
            log("mirror", &format!("could not persist options: {error}"));
        }
        log("mirror", &format!("option {key}={value}"));
        self.publish();
        if key == "screenOff" {
            if let Some(source) = &self.adb_source {
                source.set_screen_off(value == "true");
            }
        }
    }

    /// Asks the LAN what is advertised and turns the difference into events.
    /// The *endpoint* is compared, not merely presence: a phone whose port
    /// changed while we were not looking is a new endpoint, not the old one.
    fn poll_discovery(&mut self) {
        for service in [AdbService::Connect, AdbService::Pairing] {
            let found = mirror_discovery::browse(service, &self.stopping)
                .into_iter()
                .next();
            let seen = match service {
                AdbService::Connect => &mut self.seen_connect,
                AdbService::Pairing => &mut self.seen_pairing,
            };
            if *seen == found {
                continue;
            }
            let previous = seen.take();
            *seen = found.clone();
            if previous.is_some() && found.is_none() {
                log("mirror", &format!("{} went away", service.service_type()));
                self.apply(MirrorEvent::ServiceLost { service });
            } else if let Some(found) = found {
                log(
                    "mirror",
                    &format!("{} at {}", service.service_type(), found.endpoint.serial()),
                );
                self.apply(MirrorEvent::ServiceFound {
                    service,
                    endpoint: found.endpoint,
                });
            }
        }
    }

    /// Notices the author closing the scrcpy window, without blocking on it.
    /// Advances the pure link and carries out what it asks for, following the
    /// chain until it asks for nothing — a successful pair leads straight into
    /// a connect, and a connect straight into the mirror, with no press between.
    fn apply(&mut self, event: MirrorEvent) {
        let mut next = Some(event);
        while let Some(event) = next.take() {
            let action = self.link.handle(event);
            self.publish();
            next = self.carry_out(action);
        }
    }

    fn carry_out(&mut self, action: MirrorAction) -> Option<MirrorEvent> {
        match action {
            MirrorAction::None => None,
            MirrorAction::Pair { endpoint, code } => {
                let paired = self.pair(endpoint, &code);
                self.set_pair_state(if paired {
                    qr_pair::PairState::Done
                } else {
                    qr_pair::PairState::Failed("pair-rejected")
                });
                Some(MirrorEvent::PairFinished { paired })
            }
            MirrorAction::Connect { endpoint } => {
                let reached = self.connect(endpoint);
                log(
                    "mirror",
                    &match reached {
                        Some(reached) => format!("connected to {}", reached.serial()),
                        None => format!("could not reach {}", endpoint.serial()),
                    },
                );
                if let Some(reached) = reached {
                    self.remember(reached);
                }
                Some(MirrorEvent::ConnectFinished { endpoint: reached })
            }
            MirrorAction::StartMirror { .. } => {
                // The mirror is the own link's since MAG-P6 and the scrcpy
                // picture retired in MAG-P7-D; the adb worker only turns the
                // screen off now. A start that reaches here ends at once.
                log("mirror", "the adb mirror is retired: Start is the link's");
                Some(MirrorEvent::MirrorExited { failed: false })
            }
            MirrorAction::StopMirror => None,
        }
    }

    fn pair(&self, endpoint: MirrorEndpoint, code: &str) -> bool {
        // The secret is the six digits on the phone's screen or the QR's
        // password, passed as its own argument, never through a shell. It
        // shows in `/proc/<pid>/cmdline` while adb runs (seconds, single-use,
        // SPAKE2 does not leak it to the LAN). Feeding it to adb's own prompt
        // on stdin would hide it; that prompt is not tried yet.
        let serial = endpoint.serial();
        let Some(output) = self.adb(&["pair", &serial, code]) else {
            return false;
        };
        String::from_utf8_lossy(&output).contains("Successfully paired")
    }

    /// Reaches the phone, and returns the endpoint that actually answered.
    ///
    /// That is not always the one dialled. After a discovered endpoint comes
    /// up, this pins the device to [`FIXED_PORT`] so the *next* mirror needs no
    /// discovery at all — the port `adb tcpip` opens keeps answering when
    /// Android has turned wireless debugging off and taken the advertisement
    /// with it.
    fn connect(&self, endpoint: MirrorEndpoint) -> Option<MirrorEndpoint> {
        let reached = self.dial(endpoint)?;
        if reached.port == FIXED_PORT {
            return Some(reached);
        }
        // Best-effort: a phone that refuses to be pinned still mirrors on the
        // endpoint that already works, so a failure here is not the mirror's.
        Some(self.pin_fixed_port(reached).unwrap_or(reached))
    }

    /// One `adb connect`, waited until adb calls the device ready.
    fn dial(&self, endpoint: MirrorEndpoint) -> Option<MirrorEndpoint> {
        let serial = endpoint.serial();
        let output = self.adb(&["connect", &serial])?;
        if !String::from_utf8_lossy(&output).contains("connected") {
            return None;
        }
        // `connected` only means the socket opened. The author's script learned
        // the hard way that the device can sit `offline` afterwards, so the
        // mirror does not start until adb calls it a device.
        for _ in 0..READY_TRIES {
            if self.stopping.load(Ordering::Acquire) {
                return None;
            }
            if self.device_ready(&serial) {
                return Some(endpoint);
            }
            thread::sleep(Duration::from_millis(500));
        }
        None
    }

    /// Moves the device onto [`FIXED_PORT`] and reconnects there.
    ///
    /// `adb tcpip` restarts `adbd`, which drops the very connection that asked
    /// for it — so this is a disconnect and a fresh dial, not a live
    /// reconfiguration.
    fn pin_fixed_port(&self, reached: MirrorEndpoint) -> Option<MirrorEndpoint> {
        let serial = reached.serial();
        let port = FIXED_PORT.to_string();
        self.adb(&["-s", &serial, "tcpip", &port])?;
        let _ = self.adb(&["disconnect", &serial]);
        thread::sleep(Duration::from_secs(1));

        let pinned = self.dial(MirrorEndpoint {
            host: reached.host,
            port: FIXED_PORT,
        })?;
        log(
            "mirror",
            &format!("pinned {} — discovery is no longer needed", pinned.serial()),
        );
        Some(pinned)
    }

    fn device_ready(&self, serial: &str) -> bool {
        let Some(output) = self.adb(&["devices"]) else {
            return false;
        };
        String::from_utf8_lossy(&output).lines().any(|line| {
            let mut fields = line.split_whitespace();
            fields.next() == Some(serial) && fields.next() == Some("device")
        })
    }

    fn adb(&self, args: &[&str]) -> Option<Vec<u8>> {
        subprocess::command_output_from("adb", args, Instant::now() + ADB_BUDGET, &self.stopping)
    }

    /// Persists a reached fixed-port endpoint. Only the fixed port is worth
    /// keeping: a discovered one is stale by the next toggle.
    fn remember(&self, reached: MirrorEndpoint) {
        if reached.port != FIXED_PORT {
            return;
        }
        if let Err(error) = save_endpoint(&reached, &self.endpoint_path) {
            log(
                "mirror",
                &format!("could not persist the endpoint: {error}"),
            );
        }
    }

    fn publish(&self) {
        let mut snapshot = snapshot_of(
            &self.link,
            &self.options,
            self.adb_serial.is_some() || self.adb_source.is_some(),
        );
        snapshot.pair_state = self.pair_state.label();
        let mut published = self
            .published
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        *published = snapshot;
    }
}

impl qr_pair::PairTools for Session {
    fn pairing_ads(&mut self) -> Vec<Advertisement> {
        mirror_discovery::browse(AdbService::Pairing, &self.stopping)
    }

    fn connect_ads(&mut self) -> Vec<Advertisement> {
        mirror_discovery::browse(AdbService::Connect, &self.stopping)
    }

    fn pair(&mut self, endpoint: MirrorEndpoint, secret: &str) -> bool {
        Session::pair(self, endpoint, secret)
    }

    fn connect(&mut self, endpoint: MirrorEndpoint) -> Option<MirrorEndpoint> {
        Session::connect(self, endpoint)
    }

    fn report(&mut self, state: qr_pair::PairState) {
        self.set_pair_state(state);
    }
}

/// Whether a program exists on `PATH`, so "scrcpy is not installed" is a stated
/// reason rather than a mirror that silently never appears.
fn tool_available(program: &str) -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| dir.join(program).is_file())
}

fn snapshot_of(link: &MirrorLink, options: &MirrorOptions, adb_ready: bool) -> MirrorSnapshot {
    let state = link.state();
    MirrorSnapshot {
        state: state_label(state),
        can_pair: link.can_pair(),
        reason: match state {
            MirrorState::Failed(reason) => reason_label(reason),
            _ => "",
        },
        options: options
            .to_pairs()
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value))
            .collect(),
        adb_ready,
        pair_state: qr_pair::PairState::Idle.label(),
    }
}

/// Reads the remembered fixed-port endpoint, or `None`.
///
/// Validated through [`MirrorEndpoint::parse`] like anything else that becomes
/// a subprocess argument. This file is ours, but it is on disk and hand
/// editable, and the parse costs nothing.
fn load_endpoint(path: &Path) -> Option<MirrorEndpoint> {
    let text = std::fs::read_to_string(path).ok()?;
    let (host, port) = text.trim().rsplit_once(':')?;
    let host = host.trim_start_matches('[').trim_end_matches(']');
    let endpoint = MirrorEndpoint::parse(host, port.parse().ok()?).ok()?;
    (endpoint.port == FIXED_PORT).then_some(endpoint)
}

fn save_endpoint(endpoint: &MirrorEndpoint, path: &Path) -> std::io::Result<()> {
    celestina_core::atomic_file::replace_private(path, endpoint.serial().as_bytes())
        .map(drop)
        .map_err(std::io::Error::other)
}

/// Loads the stored options, falling back to defaults for a missing or corrupt
/// file: losing a preference is not worth refusing to mirror.
fn load_options(path: &Path) -> MirrorOptions {
    match std::fs::read_to_string(path) {
        Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
        Err(_) => MirrorOptions::default(),
    }
}

fn save_options(options: &MirrorOptions, path: &Path) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(options)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
    celestina_core::atomic_file::replace_private(path, text.as_bytes())
        .map(drop)
        .map_err(std::io::Error::other)
}

/// The contract's state names. Language-neutral, like the packet types: the
/// app owns the wording the author reads.
fn state_label(state: MirrorState) -> &'static str {
    match state {
        MirrorState::Idle => "idle",
        MirrorState::Available => "available",
        MirrorState::Pairing => "pairing",
        MirrorState::Connecting => "connecting",
        MirrorState::Connected => "connected",
        MirrorState::Mirroring => "mirroring",
        MirrorState::Failed(_) => "failed",
    }
}

/// The session's display variables, for a child that must open a window.
///
/// This process's own environment comes first, but a user service started at
/// login may simply not have them: the compositor pushes `WAYLAND_DISPLAY` and
/// `DISPLAY` into the systemd user manager's environment *after* it starts, and
/// only processes launched afterwards inherit them. So the manager is asked
/// too, which is where the compositor publishes the authoritative values.
///
/// Empty means there is no graphical session to draw on, which is a state to
/// report rather than a failure to retry.
pub(crate) fn session_display_env() -> Vec<(String, String)> {
    let mut resolved = Vec::new();
    for key in ["WAYLAND_DISPLAY", "DISPLAY", "NIRI_SOCKET"] {
        if let Some(value) = std::env::var_os(key).and_then(|value| value.into_string().ok()) {
            if !value.is_empty() {
                resolved.push((key.to_owned(), value));
            }
        }
    }
    if !resolved.is_empty() {
        return resolved;
    }
    systemd_user_environment()
        .into_iter()
        .filter(|(key, _)| key == "WAYLAND_DISPLAY" || key == "DISPLAY" || key == "NIRI_SOCKET")
        .collect()
}

/// Launches the Magnetita application in its mirror-only mode unless one is
/// already running, which then shows the window itself. Best-effort: with
/// no session display the mirror streams to a FIFO nobody reads.
fn ensure_mirror_window() {
    if application_running() {
        return;
    }
    let display = session_display_env();
    if display.is_empty() {
        crate::runtime::log("mirror", "no display variables: the window cannot open");
        return;
    }
    let candidates = [
        std::env::var_os("HOME")
            .map(|home| std::path::PathBuf::from(home).join(".local/bin/magnetita")),
        Some(std::path::PathBuf::from("magnetita")),
    ];
    for binary in candidates.into_iter().flatten() {
        let mut command = std::process::Command::new(&binary);
        command
            .arg("--mirror")
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::inherit());
        for (key, value) in &display {
            command.env(key, value);
        }
        match command.spawn() {
            Ok(mut child) => {
                // Not waited for: the application outlives this call and
                // reaps itself; a thread collects the exit so no zombie stays.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                crate::runtime::log("mirror", &format!("window: launched {}", binary.display()));
                return;
            }
            Err(_) => continue,
        }
    }
    crate::runtime::log("mirror", "window: the application is not installed");
}

/// Whether a `magnetita` application process exists on this host: its
/// executable's name, read from `/proc`, is the only claim checked.
fn application_running() -> bool {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        if !name.to_string_lossy().bytes().all(|b| b.is_ascii_digit()) {
            return false;
        }
        std::fs::read_link(entry.path().join("exe"))
            .ok()
            .and_then(|exe| exe.file_name().map(|n| n == "magnetita"))
            .unwrap_or(false)
    })
}

/// The systemd user manager's environment block, or empty if it cannot be
/// read. Best-effort by design: an unreachable session bus just means the
/// mirror stays windowless, not that the daemon should fail.
fn systemd_user_environment() -> Vec<(String, String)> {
    let Ok(connection) = zbus::blocking::Connection::session() else {
        return Vec::new();
    };
    let Ok(proxy) = zbus::blocking::Proxy::new(
        &connection,
        "org.freedesktop.systemd1",
        "/org/freedesktop/systemd1",
        "org.freedesktop.systemd1.Manager",
    ) else {
        return Vec::new();
    };
    let Ok(block) = proxy.get_property::<Vec<String>>("Environment") else {
        return Vec::new();
    };
    block
        .into_iter()
        .filter_map(|entry| {
            entry
                .split_once('=')
                .map(|(key, value)| (key.to_owned(), value.to_owned()))
        })
        .collect()
}

fn reason_label(reason: MirrorError) -> &'static str {
    match reason {
        MirrorError::BadAddress => "bad-address",
        MirrorError::BadPort => "bad-port",
        MirrorError::BadServiceName => "bad-service-name",
        MirrorError::NotAdvertised => "not-advertised",
        MirrorError::PairRejected => "pair-rejected",
        MirrorError::ConnectFailed => "connect-failed",
        MirrorError::DeviceOffline => "device-offline",
        MirrorError::MirrorFailed => "mirror-failed",
        MirrorError::ToolMissing => "tool-missing",
        MirrorError::NoDisplay => "no-display",
    }
}

/// Where the mirror contract is served. A sibling of `org.celestina.Devices1`
/// on the same bus name, not an extension of it: mirroring is Android
/// debugging, not KDE Connect, and the shell and Siderita consume that contract
/// without ever wanting this one.
pub(crate) const OBJECT_PATH: &str = "/org/celestina/Mirror1";

/// The interface name.
pub(crate) const INTERFACE: &str = "org.celestina.Mirror1";

/// `org.celestina.Mirror1` — the app's whole view of the mirror.
pub(crate) struct MirrorInterface {
    mirror: Mirror,
}

impl MirrorInterface {
    pub(crate) fn new(mirror: Mirror) -> Self {
        Self { mirror }
    }
}

impl MirrorInterface {
    /// The own link's mirror: the phone captures after its consent.
    async fn start_phone(&self) -> zbus::fdo::Result<()> {
        let state = crate::link_wire::mirror::own().state();
        crate::runtime::log(
            "mirror",
            &format!(
                "StartLink while {}",
                crate::link_wire::mirror::state_word(&state)
            ),
        );
        if matches!(
            state,
            crate::link_wire::mirror::LinkState::Starting
                | crate::link_wire::mirror::LinkState::Streaming { .. }
        ) && !crate::link_wire::mirror::own().adb_active()
        {
            // Already on its way or up: a second press changes nothing and
            // must not restart the phone's capture nor open a second window.
            return Ok(());
        }
        let options = self.mirror.snapshot().options.into_iter().collect();
        crate::link_wire::mirror::own()
            .request_start(crate::link_wire::mirror::start_from_options(&options));
        // The window is the application's: a start from the shell's plugin,
        // with no application running, launches it in its mirror-only mode.
        // It may ask systemd over the bus, which a blocking zbus call must
        // never do on the bus's own runtime.
        if let Err(e) = tokio::task::spawn_blocking(ensure_mirror_window).await {
            crate::runtime::log("mirror", &format!("window: {e}"));
        }
        Ok(())
    }

    /// The adb mirror: the input handle is the own mirror's at once, so
    /// the window opening now reads `starting` and the own link's sessions
    /// leave it alone; the worker then runs the server.
    async fn start_adb(&self, target: crate::mirror::adb::proto::Target) -> zbus::fdo::Result<()> {
        if !self.mirror.snapshot().adb_ready {
            return Err(zbus::fdo::Error::Failed(
                crate::mirror::adb::reason::ADB_UNAVAILABLE.into(),
            ));
        }
        let input = crate::mirror::adb::AdbInput::new();
        crate::link_wire::mirror::own().adb_begin(input.clone());
        self.mirror
            .send(MirrorCommand::StartAdb(target, input))
            .map_err(|reason| zbus::fdo::Error::Failed(reason.to_owned()))?;
        if let Err(e) = tokio::task::spawn_blocking(ensure_mirror_window).await {
            crate::runtime::log("mirror", &format!("window: {e}"));
        }
        Ok(())
    }
}

#[zbus::interface(name = "org.celestina.Mirror1")]
impl MirrorInterface {
    /// Start mirroring, and keep mirroring across the phone's port changes.
    /// Answers immediately: the work is the worker's, and the app reflects only
    /// what [`State`](Self::state) then confirms.
    async fn start(&self) -> zbus::fdo::Result<()> {
        // Since MAG-P7-D the one mirror is the link's; the older name stays
        // for the consumers that call it.
        self.start_link().await
    }

    /// Stop mirroring and stop reconnecting. Never touches a scrcpy this daemon
    /// did not start.
    fn stop(&self) -> zbus::fdo::Result<()> {
        self.stop_link()
    }

    /// Pair with the code the phone is showing. Only meaningful while
    /// [`CanPair`](Self::can_pair) is true — that is, while a pairing screen is
    /// actually open, which is the only moment a code exists.
    fn pair(&self, code: String) -> zbus::fdo::Result<()> {
        self.mirror
            .send(MirrorCommand::Pair(code))
            .map_err(|reason| zbus::fdo::Error::Failed(reason.to_owned()))
    }

    /// Shows a QR for Android's "pair device with QR code" screen: returns
    /// its text, `WIFI:T:ADB;S:<name>;P:<password>;;`, with a new random
    /// name and password, good for 120 s. The daemon waits for the phone
    /// that scans it, pairs and connects; `PairState` follows.
    fn pair_qr(&self) -> zbus::fdo::Result<String> {
        let qr = qr_pair::QrPairing::new(std::time::Instant::now());
        let text = qr.qr_text();
        self.mirror
            .send(MirrorCommand::PairQr(qr))
            .map_err(|reason| zbus::fdo::Error::Failed(reason.to_owned()))?;
        Ok(text)
    }

    /// Stops waiting for the QR's phone.
    fn pair_qr_cancel(&self) -> zbus::fdo::Result<()> {
        self.mirror
            .send(MirrorCommand::PairQrCancel)
            .map_err(|reason| zbus::fdo::Error::Failed(reason.to_owned()))
    }

    /// The QR or code pairing's progress: `idle`, `waiting`, `found`,
    /// `pairing`, `done` or `failed:<reason>` (`expired`, `pair-rejected`,
    /// `no-pairing-screen`).
    #[zbus(property)]
    fn pair_state(&self) -> String {
        self.mirror.snapshot().pair_state
    }

    /// One of `idle`, `available`, `pairing`, `connecting`, `connected`,
    /// `mirroring`, `failed`.
    #[zbus(property)]
    fn state(&self) -> String {
        self.mirror.snapshot().state.to_owned()
    }

    /// True while the phone is showing a pairing screen.
    #[zbus(property)]
    fn can_pair(&self) -> bool {
        self.mirror.snapshot().can_pair
    }

    /// Why the last attempt failed, empty when it did not. Language-neutral;
    /// the app owns the wording.
    #[zbus(property)]
    fn reason(&self) -> String {
        self.mirror.snapshot().reason.to_owned()
    }

    /// The mirror options as `key -> value`, both from the closed contract
    /// vocabulary. Keys: `resolution`, `rate`, `quality`, `audio`, `screenOff`,
    /// `stayAwake`.
    #[zbus(property)]
    fn options(&self) -> std::collections::HashMap<String, String> {
        self.mirror.snapshot().options.into_iter().collect()
    }

    /// Start the mirror over the paired phone's own link, with the same
    /// options mapped onto the wire. The window opens when the phone
    /// answers; `LinkState` says where it stands.
    async fn start_link(&self) -> zbus::fdo::Result<()> {
        if self.mirror.snapshot().adb_ready {
            return self
                .start_adb(crate::mirror::adb::proto::Target::Full)
                .await;
        }
        self.start_phone().await
    }

    /// Start the mirror from one source: `adb-full` (the whole phone over
    /// adb), `adb-app` (`package` on a virtual display over adb) or `phone`
    /// (the own link; the phone asks for consent and offers its own choice
    /// of one app). An adb source without adb fails with `adb-unavailable`.
    async fn start_link_from(&self, source: String, package: String) -> zbus::fdo::Result<()> {
        use crate::mirror::adb::proto::{is_package, Target};
        match source.as_str() {
            "phone" => {
                crate::link_wire::mirror::own().adb_cancel();
                let _ = self.mirror.send(MirrorCommand::StopAdb);
                self.start_phone().await
            }
            "adb-full" => self.start_adb(Target::Full).await,
            "adb-app" if is_package(&package) => self.start_adb(Target::App(package)).await,
            "adb-app" => Err(zbus::fdo::Error::InvalidArgs("package".into())),
            _ => Err(zbus::fdo::Error::InvalidArgs("source".into())),
        }
    }

    /// The phone's launchable apps as `(label, package)`, sorted by label.
    /// Fails with `adb-unavailable` without adb.
    async fn list_apps(&self) -> zbus::fdo::Result<Vec<(String, String)>> {
        let (reply, answer) = mpsc::sync_channel(1);
        self.mirror
            .send(MirrorCommand::ListApps(reply))
            .map_err(|reason| zbus::fdo::Error::Failed(reason.to_owned()))?;
        // The worker's adb calls block; so does this wait, off the bus's
        // executor.
        let answer = tokio::task::spawn_blocking(move || answer.recv_timeout(LIST_APPS_WAIT))
            .await
            .map_err(|e| zbus::fdo::Error::Failed(e.to_string()))?;
        match answer {
            Ok(result) => result.map_err(zbus::fdo::Error::Failed),
            Err(_) => Err(zbus::fdo::Error::Failed("timeout".into())),
        }
    }

    /// The icons the daemon holds for the packages `known` names, each with
    /// the `versionCode` the caller already has (0 for none): those whose
    /// version differs, as `(package, versionCode, png)`. Icons arrive over
    /// the own link after a `ListApps`, with `Changed` emitted on each batch;
    /// without a link the answer is empty.
    fn app_icons(&self, known: HashMap<String, u64>) -> Vec<(String, u64, Vec<u8>)> {
        crate::link_wire::app_icons::store().newer(&known)
    }

    /// True while the phone's adb answers: `StartLink` then mirrors the
    /// whole phone over adb with no consent on the phone.
    #[zbus(property)]
    fn adb_ready(&self) -> bool {
        self.mirror.snapshot().adb_ready
    }

    /// True when the phone said it cannot play the window's touches: its
    /// accessibility service is off. Only the `phone` source sets it.
    #[zbus(property)]
    fn link_input_off(&self) -> bool {
        crate::link_wire::mirror::own().input_off()
    }

    /// Why the link mirror failed, empty unless `LinkState` is `failed`.
    /// Language-neutral; the app owns the wording.
    #[zbus(property)]
    fn link_reason(&self) -> String {
        crate::link_wire::mirror::own().reason()
    }

    /// Stop the link mirror and close its window.
    fn stop_link(&self) -> zbus::fdo::Result<()> {
        crate::link_wire::mirror::own().adb_cancel();
        let _ = self.mirror.send(MirrorCommand::StopAdb);
        crate::link_wire::mirror::own().request_stop();
        Ok(())
    }

    /// One of `idle`, `starting`, `streaming`, `failed`.
    #[zbus(property)]
    fn link_state(&self) -> String {
        crate::link_wire::mirror::state_word(&crate::link_wire::mirror::own().state()).to_owned()
    }

    /// The FIFO carrying the picture while the link mirror streams, raw
    /// HEVC or H.264 as the phone encodes it; empty otherwise. The
    /// application's window reads it.
    #[zbus(property)]
    fn link_video(&self) -> String {
        match crate::link_wire::mirror::own().state() {
            crate::link_wire::mirror::LinkState::Streaming { .. } => {
                crate::link_wire::mirror::video_fifo()
                    .map(|path| path.to_string_lossy().into_owned())
                    .unwrap_or_default()
            }
            _ => String::new(),
        }
    }

    /// The streamed picture's size, `width height`, empty while not
    /// streaming; touches are in these pixels.
    #[zbus(property)]
    fn link_picture(&self) -> String {
        match crate::link_wire::mirror::own().state() {
            crate::link_wire::mirror::LinkState::Streaming { width, height } => {
                format!("{width} {height}")
            }
            _ => String::new(),
        }
    }

    /// A touch on the mirrored phone: `action` 0 down, 1 move, 2 up, in the
    /// phone's native pixels, `pointer` the finger index.
    fn link_touch(&self, action: u8, x: u16, y: u16, pointer: u8) -> zbus::fdo::Result<()> {
        use magnetita_proto::mirror::{MirrorTouch, TouchAction};
        let action = match action {
            0 => TouchAction::Down,
            1 => TouchAction::Move,
            2 => TouchAction::Up,
            _ => return Err(zbus::fdo::Error::InvalidArgs("action".into())),
        };
        crate::link_wire::mirror::own().queue_input(magnetita_proto::Envelope {
            capability: magnetita_proto::capability::MIRROR,
            kind: MirrorTouch::KIND,
            id: 0,
            body: MirrorTouch {
                action,
                x,
                y,
                pointer,
            }
            .encode(),
        });
        Ok(())
    }

    /// An Android key code, down or up, on the mirrored phone.
    fn link_key(&self, keycode: u16, pressed: bool) -> zbus::fdo::Result<()> {
        use magnetita_proto::mirror::MirrorKey;
        crate::link_wire::mirror::own().queue_input(magnetita_proto::Envelope {
            capability: magnetita_proto::capability::MIRROR,
            kind: MirrorKey::KIND,
            id: 0,
            body: MirrorKey { keycode, pressed }.encode(),
        });
        Ok(())
    }

    /// "Back", "Home" or "Recents" on the mirrored phone.
    fn link_global(&self, action: String) -> zbus::fdo::Result<()> {
        use magnetita_proto::mirror::{GlobalAction, MirrorGlobal};
        let action = match action.as_str() {
            "Back" => GlobalAction::Back,
            "Home" => GlobalAction::Home,
            "Recents" => GlobalAction::Recents,
            _ => return Err(zbus::fdo::Error::InvalidArgs("action".into())),
        };
        crate::link_wire::mirror::own().queue_input(magnetita_proto::Envelope {
            capability: magnetita_proto::capability::MIRROR,
            kind: MirrorGlobal::KIND,
            id: 0,
            body: MirrorGlobal { action }.encode(),
        });
        Ok(())
    }

    /// Change one option. A value outside the contract is refused and the
    /// stored setting is left as it was. Takes effect on the next mirror:
    /// scrcpy cannot be reconfigured mid-stream.
    fn set_option(&self, key: String, value: String) -> zbus::fdo::Result<()> {
        self.mirror
            .send(MirrorCommand::SetOption(key, value))
            .map_err(|reason| zbus::fdo::Error::Failed(reason.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_state_and_reason_has_a_contract_name() {
        // The app switches on these strings; an unnamed one would render blank.
        for state in [
            MirrorState::Idle,
            MirrorState::Available,
            MirrorState::Pairing,
            MirrorState::Connecting,
            MirrorState::Connected,
            MirrorState::Mirroring,
            MirrorState::Failed(MirrorError::NotAdvertised),
        ] {
            assert!(!state_label(state).is_empty());
        }
        for reason in [
            MirrorError::BadAddress,
            MirrorError::BadPort,
            MirrorError::BadServiceName,
            MirrorError::NotAdvertised,
            MirrorError::PairRejected,
            MirrorError::ConnectFailed,
            MirrorError::DeviceOffline,
            MirrorError::MirrorFailed,
            MirrorError::ToolMissing,
            MirrorError::NoDisplay,
        ] {
            assert!(!reason_label(reason).is_empty());
        }
    }

    /// MAG-11: the worker browses for the phone's adb only while the
    /// link's mirror wants the screen off.
    #[test]
    fn the_lan_is_browsed_only_while_the_screen_off_is_wanted() {
        let dir = std::env::temp_dir().join(format!("magnetita-adb-idle-{}", std::process::id()));
        let mut session = Session::new(
            Arc::new(Mutex::new(snapshot_of(
                &MirrorLink::new(),
                &MirrorOptions::default(),
                false,
            ))),
            Arc::new(AtomicBool::new(false)),
            MirrorOptions::default(),
            dir.join("mirror.json"),
            dir.join("mirror-endpoint"),
        );
        assert!(!session.wants_discovery(), "an idle worker browses nothing");
        session.screen_off_wanted = true;
        assert!(session.wants_discovery());
        session.screen_off(false, None);
        assert!(!session.wants_discovery());
    }

    fn idle_session(name: &str) -> Session {
        let dir = std::env::temp_dir().join(format!("magnetita-{name}-{}", std::process::id()));
        Session::new(
            Arc::new(Mutex::new(snapshot_of(
                &MirrorLink::new(),
                &MirrorOptions::default(),
                false,
            ))),
            Arc::new(AtomicBool::new(false)),
            MirrorOptions::default(),
            dir.join("mirror.json"),
            dir.join("mirror-endpoint"),
        )
    }

    /// A screen off that could not reach the phone is tried again while it
    /// is wanted, so pairing or turning wireless debugging on mid-mirror
    /// darkens the phone with no press.
    #[test]
    fn a_failed_screen_off_is_retried_while_it_is_wanted() {
        let mut session = idle_session("adb-retry");
        let now = Instant::now();
        assert!(!session.screen_off_due(now), "nothing wanted, nothing due");
        session.screen_off_wanted = true;
        assert!(session.screen_off_due(now), "a fresh want is due at once");
        session.screen_off_failed(now);
        assert!(!session.screen_off_due(now), "not hammered");
        assert!(session.screen_off_due(now + SCREEN_OFF_RETRY));
        session.screen_off(false, None);
        assert!(!session.screen_off_due(now + SCREEN_OFF_RETRY));
    }

    /// A holding scrcpy that died (adb dropped, the network changed) is
    /// noticed and the screen off is due again.
    #[test]
    fn a_dead_screen_off_scrcpy_is_noticed() {
        let mut session = idle_session("adb-dead");
        session.screen_off_wanted = true;
        let (mut child, group) =
            subprocess::spawn_grouped("true", &[], Stdio::null()).expect("spawn true");
        let _ = child.wait();
        session.screen_off = Some((child, group));
        assert!(!session.screen_off_due(Instant::now()), "held");
        session.reap_screen_off();
        assert!(session.screen_off.is_none());
        assert!(session.screen_off_due(Instant::now()));
    }

    #[test]
    fn a_fresh_link_reports_idle_with_no_reason() {
        let snapshot = snapshot_of(&MirrorLink::new(), &MirrorOptions::default(), false);
        assert_eq!(snapshot.state, "idle");
        assert!(!snapshot.can_pair);
        assert_eq!(snapshot.reason, "");
    }

    #[test]
    fn a_failure_carries_its_reason_into_the_snapshot() {
        let mut link = MirrorLink::new();
        link.handle(MirrorEvent::MirrorRequested);
        let snapshot = snapshot_of(&link, &MirrorOptions::default(), false);
        assert_eq!(snapshot.state, "failed");
        assert_eq!(snapshot.reason, "not-advertised");
    }

    #[test]
    fn the_worker_starts_and_joins_deterministically() {
        let _inbox = TEST_INBOX.lock().unwrap_or_else(|e| e.into_inner());
        let (mirror, mut worker) = start(
            PathBuf::from("/nonexistent/mirror.json"),
            PathBuf::from("/nonexistent/mirror-endpoint"),
        );
        // Without adb or scrcpy the worker publishes the missing tool as
        // soon as it runs, which races this read; either is a started worker.
        let state = mirror.snapshot().state;
        assert!(matches!(state, "idle" | "failed"), "started as {state}");
        worker.stop();
        // A second stop is a no-op, so Drop after an explicit stop is safe.
        worker.stop();
    }

    #[test]
    fn a_stopped_worker_refuses_commands_instead_of_panicking() {
        let _inbox = TEST_INBOX.lock().unwrap_or_else(|e| e.into_inner());
        let (mirror, mut worker) = start(
            PathBuf::from("/nonexistent/mirror.json"),
            PathBuf::from("/nonexistent/mirror-endpoint"),
        );
        worker.stop();
        // The worker is joined; the channel may or may not have been dropped
        // yet, but neither outcome may panic.
        let _ = mirror.send(MirrorCommand::ScreenOff(false, None));
    }

    #[test]
    fn a_remembered_endpoint_round_trips_through_its_file() {
        let dir = std::env::temp_dir().join(format!("magnetita-mirror-{}", std::process::id()));
        let path = dir.join("mirror-endpoint");
        let endpoint = MirrorEndpoint::parse("10.0.0.190", u32::from(FIXED_PORT)).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        save_endpoint(&endpoint, &path).expect("save");
        assert_eq!(load_endpoint(&path), Some(endpoint));
        save_options(&MirrorOptions::default(), &dir.join("mirror.json")).expect("save");
        for file in ["mirror-endpoint", "mirror.json"] {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(dir.join(file))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{file} is the owner's alone");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_stored_discovery_port_is_refused_on_load() {
        // The file is ours, but it is on disk: a hand-edited discovery port is
        // exactly the stale cache this design refuses, so it is not honoured.
        let dir = std::env::temp_dir().join(format!("magnetita-stale-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        let path = dir.join("mirror-endpoint");
        std::fs::write(&path, b"10.0.0.190:37059").expect("write");
        assert_eq!(load_endpoint(&path), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_or_malformed_endpoint_file_is_simply_no_memory() {
        let dir = std::env::temp_dir().join(format!("magnetita-bad-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir");
        assert_eq!(load_endpoint(&dir.join("absent")), None);
        for junk in [
            "",
            "nonsense",
            "10.0.0.190",
            "phone.local:5555",
            "10.0.0.190:0",
        ] {
            let path = dir.join("junk");
            std::fs::write(&path, junk.as_bytes()).expect("write");
            assert_eq!(load_endpoint(&path), None, "{junk:?} was honoured");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_tool_that_cannot_exist_is_not_reported_as_available() {
        assert!(!tool_available("magnetita-no-such-tool"));
    }
}
