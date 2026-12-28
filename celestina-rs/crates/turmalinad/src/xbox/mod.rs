//! Xbox mode: the DualSense's gamepad evdev node is grabbed and its events drive a
//! virtual Xbox 360 pad, on one thread that outlives a disconnection of the pad.
//! Both are let go while a Steam game runs.

mod device;
mod lease;
mod rumble;
mod steam;

use std::io;
use std::os::fd::BorrowedFd;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, PollFlags, Timespec};
use turmalina_core::xbox::{map, PadEvent, PadKind, BUTTONS, HATS, STICKS, TRIGGERS};
use turmalina_core::{Capability, DeviceId, XboxState};

use crate::lock::LockOk;
use crate::log::log;
use crate::registry::Registry;

pub(crate) use device::Uinput;
use lease::Leases;
use rumble::{Effects, Motor, Unplugged};

/// The longest a turn waits for an event, so a stop or a new node is seen.
const TURN: Duration = Duration::from_millis(200);
/// udev grants access to a new node shortly after it appears; only a pad that
/// still cannot be opened after this long is a failure.
const GIVE_UP: Duration = Duration::from_secs(3);
/// How often the processes are scanned for a Steam game.
const STEAM_POLL: Duration = Duration::from_secs(2);
const TAKEN: &str = "another gamepad already drives Xbox mode";

/// The virtual pad the games see.
pub(crate) trait PadSink: Send {
    fn emit(&mut self, events: &[PadEvent]);
    /// Answers every force-feedback request the games made since the last call.
    fn serve(&mut self, effects: &mut Effects, motor: &mut dyn Motor, percent: u8);
    fn fd(&self) -> Option<BorrowedFd<'_>>;
}

/// The real pad's grabbed evdev node.
pub(crate) trait RealPad: Send {
    /// What is pending, packet by packet, without blocking.
    fn read(&mut self) -> io::Result<Vec<Vec<PadEvent>>>;
    fn motor(&mut self) -> &mut dyn Motor;
    fn fd(&self) -> Option<BorrowedFd<'_>>;
}

pub(crate) trait Backend: Send + Sync {
    fn create(&self) -> io::Result<Box<dyn PadSink>>;
    fn open(&self, node: &Path) -> io::Result<Box<dyn RealPad>>;
}

/// Every button released and every axis at rest.
pub(crate) fn release_all() -> Vec<PadEvent> {
    let at_rest = |kind| {
        move |&code| PadEvent {
            kind,
            code,
            value: 0,
        }
    };
    BUTTONS
        .iter()
        .map(at_rest(PadKind::Key))
        .chain(
            STICKS
                .iter()
                .chain(&TRIGGERS)
                .chain(&HATS)
                .map(at_rest(PadKind::Abs)),
        )
        .collect()
}

/// What the hub asks of the running thread.
#[derive(Default)]
struct Control {
    /// Counts changes of `hidraw`, so a replug under the same name is seen.
    generation: u64,
    hidraw: Option<PathBuf>,
    retry: bool,
    stop: bool,
}

struct Worker {
    id: DeviceId,
    registry: Registry,
    backend: Arc<dyn Backend>,
    sys: PathBuf,
    proc_root: PathBuf,
    /// Whether a Steam game was running at the last scan, and when that was.
    paused: bool,
    scanned: Option<Instant>,
    effects: Effects,
    real: Option<Box<dyn RealPad>>,
    pad: Option<Box<dyn PadSink>>,
    generation: u64,
    failing_since: Option<Instant>,
    failed: bool,
}

impl Worker {
    fn new(
        id: DeviceId,
        registry: Registry,
        backend: Arc<dyn Backend>,
        sys: PathBuf,
        proc_root: PathBuf,
    ) -> Worker {
        Worker {
            id,
            registry,
            backend,
            sys,
            proc_root,
            paused: false,
            scanned: None,
            effects: Effects::default(),
            real: None,
            pad: None,
            generation: 0,
            failing_since: None,
            failed: false,
        }
    }

    /// Brings the two pads to what `control` asks and publishes the state.
    fn turn(&mut self, generation: u64, hidraw: Option<&Path>, retry: bool, now: Instant) {
        let replugged = generation != self.generation;
        if replugged {
            self.generation = generation;
            self.release_real();
        }
        if replugged || retry {
            self.failed = false;
            self.failing_since = None;
        }
        if self
            .scanned
            .is_none_or(|at| now.duration_since(at) >= STEAM_POLL)
        {
            self.scanned = Some(now);
            self.paused = steam::game_running(&self.proc_root);
        }
        if self.paused {
            self.destroy();
            self.failing_since = None;
            publish(&self.registry, &self.id, XboxState::PausedForSteam);
            return;
        }
        if let (Some(hidraw), false, true) = (hidraw, self.failed, self.real.is_none()) {
            match self.connect(hidraw) {
                Ok(()) => self.failing_since = None,
                Err(error) => {
                    let since = *self.failing_since.get_or_insert(now);
                    if now.duration_since(since) >= GIVE_UP {
                        log("xbox", &format!("Xbox mode failed: {error}"));
                        self.failed = true;
                        self.destroy();
                    }
                }
            }
        }
        publish(
            &self.registry,
            &self.id,
            if self.failed {
                XboxState::Failed
            } else {
                XboxState::On
            },
        );
    }

    /// The real node first: without it there is no virtual pad either.
    fn connect(&mut self, hidraw: &Path) -> io::Result<()> {
        let node = device::pad_node(&self.sys, hidraw).ok_or_else(|| {
            io::Error::new(io::ErrorKind::NotFound, "the pad has no gamepad event node")
        })?;
        let real = self.backend.open(&node)?;
        if self.pad.is_none() {
            self.pad = Some(self.backend.create()?);
        }
        self.real = Some(real);
        Ok(())
    }

    /// Forwards what is pending in both directions.
    fn pump(&mut self) {
        let percent = self.strength();
        if let Some(real) = self.real.as_mut() {
            match real.read() {
                Ok(packets) => {
                    for packet in packets {
                        let mapped: Vec<PadEvent> = packet.into_iter().filter_map(map).collect();
                        if let (Some(pad), false) = (self.pad.as_mut(), mapped.is_empty()) {
                            pad.emit(&mapped);
                        }
                    }
                }
                // The node is tried again; if it stays closed, that is a failure.
                Err(error) => {
                    log("xbox", &format!("gamepad gone: {error}"));
                    self.release_real();
                }
            }
        }
        if let Some(pad) = self.pad.as_mut() {
            let mut unplugged = Unplugged;
            let motor: &mut dyn Motor = match self.real.as_mut() {
                Some(real) => real.motor(),
                None => &mut unplugged,
            };
            pad.serve(&mut self.effects, motor, percent);
        }
    }

    fn strength(&self) -> u8 {
        self.registry
            .device(&self.id)
            .and_then(|d| {
                d.capabilities.iter().find_map(|c| match c {
                    Capability::Vibration { strength } => Some(*strength),
                    _ => None,
                })
            })
            .unwrap_or(100)
    }

    fn release_real(&mut self) {
        // Effect handles belong to the node, so they go before it.
        self.effects.detach();
        if self.real.take().is_some() {
            if let Some(pad) = self.pad.as_mut() {
                pad.emit(&release_all());
            }
        }
    }

    /// Lets go of both pads; a game's effects die with the virtual one.
    fn destroy(&mut self) {
        self.release_real();
        self.pad = None;
        self.effects = Effects::default();
    }

    fn wait(&self) {
        let mut fds: Vec<PollFd<'_>> = Vec::with_capacity(2);
        if let Some(fd) = self.real.as_ref().and_then(|r| r.fd()) {
            fds.push(PollFd::from_borrowed_fd(fd, PollFlags::IN));
        }
        if let Some(fd) = self.pad.as_ref().and_then(|p| p.fd()) {
            fds.push(PollFd::from_borrowed_fd(fd, PollFlags::IN));
        }
        let timeout = Timespec::try_from(TURN).unwrap_or(Timespec {
            tv_sec: 1,
            tv_nsec: 0,
        });
        // An error or a timeout both mean: take another turn.
        let _ = poll(&mut fds, Some(&timeout));
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        self.release_real();
    }
}

fn serve(mut worker: Worker, control: &Mutex<Control>) {
    loop {
        let (generation, hidraw, retry) = {
            let mut control = control.lock_ok();
            if control.stop {
                return;
            }
            (
                control.generation,
                control.hidraw.clone(),
                std::mem::take(&mut control.retry),
            )
        };
        worker.turn(generation, hidraw.as_deref(), retry, Instant::now());
        worker.pump();
        worker.wait();
    }
}

fn publish(registry: &Registry, id: &DeviceId, now: XboxState) {
    registry.update(id, |d| {
        for c in &mut d.capabilities {
            if let Capability::XboxMode { state } = c {
                *state = now;
            }
        }
    });
}

struct Running {
    id: DeviceId,
    control: Arc<Mutex<Control>>,
    join: Option<JoinHandle<()>>,
}

impl Drop for Running {
    fn drop(&mut self) {
        self.control.lock_ok().stop = true;
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

/// The one Xbox thread the daemon may have, and the pad that owns it.
pub(crate) struct Hub {
    registry: Registry,
    backend: Arc<dyn Backend>,
    sys: PathBuf,
    proc_root: PathBuf,
    running: Mutex<Option<Running>>,
    leases: Mutex<Leases>,
}

impl Hub {
    pub(crate) fn new(
        registry: Registry,
        backend: Arc<dyn Backend>,
        sys: PathBuf,
        proc_root: PathBuf,
    ) -> Hub {
        Hub {
            registry,
            backend,
            sys,
            proc_root,
            running: Mutex::default(),
            leases: Mutex::default(),
        }
    }

    /// Records `holder`'s wish for `id`; the pad's thread applies it.
    pub(crate) fn lease(&self, id: &DeviceId, holder: &str, on: bool) -> Result<(), String> {
        if self.leases.lock_ok().lease(id, holder, on) {
            Ok(())
        } else {
            Err("too many programs hold Xbox mode".to_owned())
        }
    }

    /// Whether `holder` had a lease on `id` to drop.
    pub(crate) fn release(&self, id: &DeviceId, holder: &str) -> bool {
        self.leases.lock_ok().release(id, holder)
    }

    /// Drops everything `holder` had and names the pads to apply again.
    pub(crate) fn drop_holder(&self, holder: &str) -> Vec<DeviceId> {
        self.leases.lock_ok().drop_holder(holder)
    }

    pub(crate) fn leased(&self, id: &DeviceId) -> bool {
        self.leases.lock_ok().leased(id)
    }

    /// The mode `id` should be in: the newest lease, else `stored`.
    pub(crate) fn effective(&self, id: &DeviceId, stored: bool) -> bool {
        self.leases.lock_ok().effective(id, stored)
    }

    /// Lets go of the virtual pad `id` owns and no longer wants, when its
    /// thread could not be asked: the pad is away, busy or its handle gone.
    pub(crate) fn drop_unwanted(&self, id: &DeviceId, stored: bool) {
        let mut running = self.running.lock_ok();
        if self.effective(id, stored) || running.as_ref().is_none_or(|r| r.id != *id) {
            return;
        }
        *running = None;
        publish(&self.registry, id, XboxState::Off);
    }

    /// Turns the mode on or off for the pad at `hidraw`. A second pad is
    /// refused while another one that is present owns the virtual pad.
    pub(crate) fn set(&self, id: &DeviceId, on: bool, hidraw: &Path) -> Result<(), String> {
        let mut running = self.running.lock_ok();
        let other = running
            .as_ref()
            .filter(|current| current.id != *id)
            .map(|current| {
                (
                    current.id.clone(),
                    current.control.lock_ok().hidraw.is_none(),
                )
            });
        if let Some((owner, away)) = other {
            if !(on && away) {
                publish(&self.registry, id, XboxState::Off);
                return if on { Err(TAKEN.to_owned()) } else { Ok(()) };
            }
            // An absent pad does not keep the mode from one that is here. Its
            // thread is joined before its row is written over.
            *running = None;
            publish(&self.registry, &owner, XboxState::Off);
        }
        match running.as_ref() {
            Some(current) if on => {
                let mut control = current.control.lock_ok();
                if control.hidraw.as_deref() != Some(hidraw) {
                    control.hidraw = Some(hidraw.to_path_buf());
                    control.generation += 1;
                }
            }
            None if on => *running = Some(self.spawn(id, hidraw)?),
            _ => *running = None,
        }
        publish(
            &self.registry,
            id,
            if on { XboxState::On } else { XboxState::Off },
        );
        Ok(())
    }

    fn spawn(&self, id: &DeviceId, hidraw: &Path) -> Result<Running, String> {
        let control = Arc::new(Mutex::new(Control {
            generation: 1,
            hidraw: Some(hidraw.to_path_buf()),
            ..Control::default()
        }));
        let worker = Worker::new(
            id.clone(),
            self.registry.clone(),
            Arc::clone(&self.backend),
            self.sys.clone(),
            self.proc_root.clone(),
        );
        let shared = Arc::clone(&control);
        let join = thread::Builder::new()
            .name("turmalina-xbox".into())
            .spawn(move || serve(worker, &shared))
            .map_err(|e| format!("no Xbox mode thread: {e}"))?;
        Ok(Running {
            id: id.clone(),
            control,
            join: Some(join),
        })
    }

    fn with_owner(&self, id: &DeviceId, edit: impl FnOnce(&mut Control)) {
        if let Some(running) = self.running.lock_ok().as_ref().filter(|r| r.id == *id) {
            edit(&mut running.control.lock_ok());
        }
    }

    /// The pad left: the virtual pad stays for its return.
    pub(crate) fn unplugged(&self, id: &DeviceId) {
        self.with_owner(id, |c| {
            c.hidraw = None;
            c.generation += 1;
        });
    }

    /// Whether `id` owns the mode and its thread has no node to read.
    pub(crate) fn waits_for(&self, id: &DeviceId) -> bool {
        self.running
            .lock_ok()
            .as_ref()
            .is_some_and(|r| r.id == *id && r.control.lock_ok().hidraw.is_none())
    }

    pub(crate) fn retry(&self, id: &DeviceId) {
        self.with_owner(id, |c| c.retry = true);
    }

    #[cfg(test)]
    pub(crate) fn owner(&self) -> Option<DeviceId> {
        self.running.lock_ok().as_ref().map(|r| r.id.clone())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::discover::hidraw::tests::Tree;
    use crate::registry::Changed;
    use turmalina_core::{Connection, Device, Kind};

    type Events = Arc<Mutex<Vec<PadEvent>>>;

    struct Recorder(Events);

    impl PadSink for Recorder {
        fn emit(&mut self, events: &[PadEvent]) {
            self.0.lock_ok().extend_from_slice(events);
        }
        fn serve(&mut self, _: &mut Effects, _: &mut dyn Motor, _: u8) {}
        fn fd(&self) -> Option<BorrowedFd<'_>> {
            None
        }
    }

    /// A pad that answers one read and is then gone.
    struct OneRead(Option<Vec<PadEvent>>, Unplugged);

    impl RealPad for OneRead {
        fn read(&mut self) -> io::Result<Vec<Vec<PadEvent>>> {
            self.0
                .take()
                .map(|packet| vec![packet])
                .ok_or_else(|| io::Error::other("no device"))
        }
        fn motor(&mut self) -> &mut dyn Motor {
            &mut self.1
        }
        fn fd(&self) -> Option<BorrowedFd<'_>> {
            None
        }
    }

    #[derive(Default)]
    pub(crate) struct Fake {
        pub(crate) emitted: Events,
        /// Whether opening the real node is refused.
        pub(crate) refuse: bool,
    }

    impl Backend for Fake {
        fn create(&self) -> io::Result<Box<dyn PadSink>> {
            Ok(Box::new(Recorder(Arc::clone(&self.emitted))))
        }
        fn open(&self, _: &Path) -> io::Result<Box<dyn RealPad>> {
            if self.refuse {
                return Err(io::ErrorKind::PermissionDenied.into());
            }
            let press = PadEvent {
                kind: PadKind::Key,
                code: turmalina_core::xbox::BTN_SOUTH,
                value: 1,
            };
            Ok(Box::new(OneRead(Some(vec![press]), Unplugged)))
        }
    }

    fn worker(tree: &Tree, fake: Fake) -> (Worker, Registry, PathBuf) {
        let hidraw = device::tests::pad_tree(&tree.0);
        let registry = Registry::new(Changed::spawn(None));
        let id = DeviceId::usb(0x054c, 0x0ce6, None);
        let mut row = Device::new(id.clone(), "DualSense", Kind::Gamepad, Connection::Usb);
        row.capabilities.push(Capability::XboxMode {
            state: XboxState::Off,
        });
        registry.upsert(row, None);
        let worker = Worker::new(
            id,
            registry.clone(),
            Arc::new(fake),
            tree.0.join("sys"),
            tree.0.join("proc"),
        );
        (worker, registry, hidraw)
    }

    fn state(registry: &Registry) -> Option<XboxState> {
        registry.snapshot()[0]
            .capabilities
            .iter()
            .find_map(|c| match c {
                Capability::XboxMode { state } => Some(*state),
                _ => None,
            })
    }

    #[test]
    fn disconnect_releases_every_control() {
        let tree = Tree::new("xbox-gone");
        let fake = Fake::default();
        let emitted = Arc::clone(&fake.emitted);
        let (mut worker, _, hidraw) = worker(&tree, fake);
        worker.turn(1, Some(&hidraw), false, Instant::now());
        worker.pump();
        assert_eq!(emitted.lock_ok().len(), 1);
        emitted.lock_ok().clear();
        worker.pump();
        assert_eq!(*emitted.lock_ok(), release_all());
        assert_eq!(release_all().len(), 19);
        // The virtual pad stays, and a node still listed is tried again.
        assert!(worker.pad.is_some() && worker.real.is_none());
        worker.turn(1, Some(&hidraw), false, Instant::now());
        assert!(worker.real.is_some());
    }

    #[test]
    fn pause_releases_and_resume_restores() {
        let tree = Tree::new("xbox-steam");
        let fake = Fake::default();
        let emitted = Arc::clone(&fake.emitted);
        let (mut worker, registry, hidraw) = worker(&tree, fake);
        let start = Instant::now();
        worker.turn(1, Some(&hidraw), false, start);
        assert!(worker.pad.is_some() && worker.real.is_some());
        let proc_root = tree.0.join("proc");
        steam::tests::process(&proc_root, 50, &["reaper", "SteamLaunch", "AppId=620"]);
        worker.turn(1, Some(&hidraw), false, start + STEAM_POLL);
        assert!(worker.pad.is_none() && worker.real.is_none());
        assert_eq!(*emitted.lock_ok(), release_all());
        assert_eq!(state(&registry), Some(XboxState::PausedForSteam));
        let _ = std::fs::remove_dir_all(proc_root.join("50"));
        worker.turn(1, Some(&hidraw), false, start + STEAM_POLL + STEAM_POLL);
        assert!(worker.pad.is_some() && worker.real.is_some());
        assert_eq!(state(&registry), Some(XboxState::On));
    }

    #[test]
    fn a_node_that_stays_closed_fails_and_a_retry_clears_it() {
        let tree = Tree::new("xbox-failed");
        let fake = Fake {
            refuse: true,
            ..Fake::default()
        };
        let (mut worker, registry, hidraw) = worker(&tree, fake);
        let start = Instant::now();
        worker.turn(1, Some(&hidraw), false, start);
        assert_eq!(state(&registry), Some(XboxState::On));
        worker.turn(1, Some(&hidraw), false, start + GIVE_UP);
        assert_eq!(state(&registry), Some(XboxState::Failed));
        assert!(worker.pad.is_none());
        worker.turn(1, Some(&hidraw), true, start + GIVE_UP);
        assert_eq!(state(&registry), Some(XboxState::On));
        // A replug clears it too.
        worker.turn(1, Some(&hidraw), false, start + GIVE_UP + GIVE_UP);
        assert_eq!(state(&registry), Some(XboxState::Failed));
        worker.turn(2, Some(&hidraw), false, start + GIVE_UP + GIVE_UP);
        assert_eq!(state(&registry), Some(XboxState::On));
    }
}
