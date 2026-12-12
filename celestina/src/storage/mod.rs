//! Removable storage (CEL-I-044, plan
//! `docs/superpowers/plans/2026-12-04-celestina-removable-storage-plan.md`):
//! what the loop asks the UDisks2 worker and what the worker publishes.
//!
//! The rules (what counts, what may be mounted, the eject order) are the pure
//! domain's, `celestina_shell::storage`; the bus is the worker's
//! ([`worker`]); the devices' sheet is [`view`]'s.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
};

use celestina_settings::shell_file::{Duty, Settings};
use celestina_shell::{
    notifications::{Incoming, ShellOrigin},
    storage::{power_allowed, Change, Device, DriveId, EjectError, MountError, StorageState},
};
use celestina_wayland::Sender;

use crate::{message::Message, providers::duty::DutyWorker, providers::Worker};
use notice::NoticeState;
use view::{StorageAction, Usage, UsageMap};

pub mod notice;
pub mod view;
pub mod worker;

/// What the loop may ask the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StorageCommand {
    /// Unmount every volume of the drive, then power it off or eject it.
    Eject(DriveId),
}

/// What the worker publishes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StorageEvent {
    /// Whether udisks answers; published once per change, the first always.
    Available(bool),
    /// The counted devices changed since the last `Changes` (the reducer
    /// applies them with `StorageState::apply`).
    Changes(Vec<Change>),
    /// The shell mounted volumes of a drive plugged in after the start; one
    /// per drive, once its volumes settled.
    Mounted {
        drive: DriveId,
        mount_points: Vec<PathBuf>,
    },
    /// The shell's mount of a plugged drive failed, and nothing of it was
    /// mounted.
    MountFailed { drive: DriveId, error: MountError },
    /// A drive plugged in holds a block udisks recognizes no filesystem on.
    Unrecognized { drive: DriveId },
    /// A drive plugged in holds an encrypted volume; it is never unlocked.
    EncryptedFound { drive: DriveId },
    /// An eject started: its first call is next.
    Ejecting(DriveId),
    /// Every volume was unmounted and the drive powered off or ejected (or,
    /// when it can be neither, only unmounted): it may be pulled out.
    Ejected(DriveId),
    /// An eject stopped; nothing after the failed step was called.
    EjectFailed { drive: DriveId, error: EjectError },
    /// The usage of each mounted device, read by the worker after the
    /// devices changed and every [`worker::USAGE_POLL`] while any is mounted;
    /// sent only when it changed.
    Usage(UsageMap),
}

/// What the worker sends to the loop: the event and the run of the worker
/// that sent it (see [`crate::providers::duty`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StorageNews {
    pub run: u64,
    pub event: StorageEvent,
}

/// The loop's side of the worker.
pub trait StorageControl: Send {
    /// # Errors
    ///
    /// The command back when the worker did not take it.
    fn request(&self, command: StorageCommand) -> Result<(), StorageCommand>;
}

impl StorageControl for worker::StorageProvider {
    fn request(&self, command: StorageCommand) -> Result<(), StorageCommand> {
        worker::StorageProvider::request(self, command)
    }
}

/// How the worker comes to exist: the seam between the rules and the bus.
pub trait Spawner {
    /// Starts the worker; its news is stamped with `run`. While `hold` is
    /// set the worker mounts and announces nothing (see
    /// [`StorageHandle::hold_mounts`]).
    ///
    /// # Errors
    ///
    /// The failure to start the thread.
    fn spawn(
        &self,
        run: u64,
        shutdown: &Arc<AtomicBool>,
        hold: &Arc<AtomicBool>,
    ) -> io::Result<(Box<dyn StorageControl>, Worker)>;
}

/// The real spawner: the system bus.
struct Live {
    sender: Sender<Message>,
}

impl Spawner for Live {
    fn spawn(
        &self,
        run: u64,
        shutdown: &Arc<AtomicBool>,
        hold: &Arc<AtomicBool>,
    ) -> io::Result<(Box<dyn StorageControl>, Worker)> {
        let sender = self.sender.clone();
        let (provider, worker) = worker::spawn(shutdown, Arc::clone(hold), move |event| {
            sender
                .send(Message::Storage(Box::new(StorageNews { run, event })))
                .is_ok()
        })?;
        Ok((Box::new(provider), worker))
    }
}

struct Inner {
    spawner: Box<dyn Spawner>,
    duty: DutyWorker<dyn StorageControl>,
    /// Shared with every worker this handle starts, so one started while
    /// held starts held. A flag, not a [`StorageCommand`]: the bounded queue
    /// may refuse a command, and a hold must never be lost.
    hold: Arc<AtomicBool>,
}

/// The storage duty: the worker, if the duty is on.
pub struct StorageHandle {
    inner: RefCell<Inner>,
}

impl std::fmt::Debug for StorageHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StorageHandle")
            .field("running", &self.running())
            .finish()
    }
}

impl StorageHandle {
    /// The handle over the system bus; nothing runs until
    /// [`StorageHandle::apply`] finds the duty on.
    #[must_use]
    pub fn new(sender: Sender<Message>) -> Self {
        Self::with_spawner(Box::new(Live { sender }))
    }

    /// The handle over `spawner`, for tests.
    #[must_use]
    pub fn with_spawner(spawner: Box<dyn Spawner>) -> Self {
        Self {
            inner: RefCell::new(Inner {
                spawner,
                duty: DutyWorker::new("storage"),
                hold: Arc::new(AtomicBool::new(false)),
            }),
        }
    }

    /// Whether the worker exists.
    #[must_use]
    pub fn running(&self) -> bool {
        self.inner.borrow().duty.is_on()
    }

    /// Whether news stamped `run` is the running worker's.
    #[must_use]
    pub fn accepts(&self, run: u64) -> bool {
        self.inner.borrow().duty.accepts(run)
    }

    /// Brings the worker to what `settings` ask for; whether one started or
    /// stopped.
    pub fn apply(&self, settings: &Settings) -> bool {
        let mut inner = self.inner.borrow_mut();
        let Inner {
            spawner,
            duty,
            hold,
        } = &mut *inner;
        duty.set(settings.duties.storage == Duty::On, |run, flag| {
            spawner.spawn(run, flag, hold)
        })
    }

    /// Holds the mounts (the session is locked) or releases them. While
    /// held the worker still lists the devices but mounts nothing and posts
    /// no notice; at the release it mounts, by the usual rules, what was
    /// plugged in meanwhile and is still there, and announces it.
    pub fn hold_mounts(&self, held: bool) {
        self.inner.borrow().hold.store(held, Ordering::Release);
    }

    /// Queues `command` for the running worker.
    ///
    /// # Errors
    ///
    /// Why it was not queued: the duty is off, or the queue is full.
    pub fn request(&self, command: StorageCommand) -> Result<(), String> {
        match self.inner.borrow().duty.control() {
            Some(control) => control
                .request(command)
                .map_err(|_| "the storage queue is full or the worker has stopped".to_owned()),
            None => Err("the storage duty is off".to_owned()),
        }
    }

    /// Stops the worker and waits for it. Also what dropping the handle does.
    pub fn stop(&self) {
        self.inner.borrow_mut().duty.stop();
    }
}

/// What the loop must do after the flow took an event.
#[derive(Debug, Default, PartialEq)]
pub struct Effects {
    /// Notices to post (a post with a known origin updates in place).
    pub raise: Vec<Incoming>,
    /// Notices to withdraw.
    pub withdraw: Vec<ShellOrigin>,
    /// Folders to open in the file manager.
    pub open: Vec<PathBuf>,
    /// The devices, an eject in flight or the usage changed: the Islands
    /// are given the state.
    pub shown: bool,
}

/// One drive's notice: its slot's device as last seen (the notice outlives
/// the device) and what it says now.
#[derive(Clone, Debug)]
struct Slot {
    drive: DriveId,
    device: Device,
    state: NoticeState,
}

/// The loop's reducer of the storage duty: the devices as the worker last
/// said, their usage, and the notice of each drive. It runs no command and
/// reads no disk but through what it is handed.
#[derive(Debug, Default)]
pub struct Flow {
    state: StorageState,
    usage: UsageMap,
    slots: BTreeMap<u64, Slot>,
    next_slot: u64,
}

impl Flow {
    /// The devices as shown.
    #[must_use]
    pub fn state(&self) -> &StorageState {
        &self.state
    }

    /// The usage of each mounted drive.
    #[must_use]
    pub fn usage(&self) -> &UsageMap {
        &self.usage
    }

    /// The duty went off: the state and every notice go.
    pub fn reset(&mut self) -> Effects {
        let shown = self.state != StorageState::default() || !self.usage.is_empty();
        let withdraw = self
            .slots
            .keys()
            .map(|&slot| notice::origin(slot))
            .collect();
        self.state = StorageState::default();
        self.usage.clear();
        self.slots.clear();
        Effects {
            withdraw,
            shown,
            ..Effects::default()
        }
    }

    fn slot_of(&self, drive: &DriveId) -> Option<u64> {
        self.slots
            .iter()
            .find_map(|(&n, slot)| (&slot.drive == drive).then_some(n))
    }

    fn slot_mut(&mut self, drive: &DriveId) -> Option<&mut Slot> {
        self.slots.values_mut().find(|slot| &slot.drive == drive)
    }

    /// The device of `drive` the notice is about: the state's, else the one
    /// its slot kept, else a nameless stand-in (a format udisks lists no
    /// device for).
    fn device_of(&self, drive: &DriveId) -> Device {
        self.state
            .devices
            .iter()
            .find(|d| &d.drive == drive)
            .cloned()
            .or_else(|| {
                self.slots
                    .values()
                    .find(|slot| &slot.drive == drive)
                    .map(|slot| slot.device.clone())
            })
            .unwrap_or_else(|| Device {
                drive: drive.clone(),
                name: String::new(),
                kind: celestina_shell::storage::Kind::Disk,
                size: 0,
                can_power_off: false,
                ejectable: false,
                volumes: Vec::new(),
            })
    }

    /// Says `state` in the notice of `drive`, in a slot made for it if it has
    /// none.
    fn say(&mut self, drive: &DriveId, state: NoticeState, effects: &mut Effects) {
        let device = self.device_of(drive);
        let n = self.slot_of(drive).unwrap_or_else(|| {
            self.next_slot += 1;
            self.next_slot
        });
        effects.raise.push(notice::incoming(state, &device, n));
        self.slots.insert(
            n,
            Slot {
                drive: drive.clone(),
                device,
                state,
            },
        );
    }

    /// Takes one event of the running worker.
    pub fn news(&mut self, event: StorageEvent) -> Effects {
        let mut effects = Effects::default();
        match event {
            StorageEvent::Available(available) => {
                if self.state.available != available {
                    self.state.available = available;
                    effects.shown = true;
                }
            }
            StorageEvent::Changes(changes) => {
                effects.shown = self.state.apply(&changes);
                for change in &changes {
                    match change {
                        Change::Appeared(device) | Change::Changed(device) => {
                            if let Some(slot) = self.slot_mut(&device.drive) {
                                slot.device = device.clone();
                            }
                        }
                        // A drive pulled out: its notice goes, unless it is
                        // the one that says it may be, the eject still owes
                        // an answer, or an eject failed (pulled out in the
                        // middle: the person must read that). A busy notice
                        // goes: its retry has nothing left to act on.
                        Change::Gone(drive) => {
                            if let Some(n) = self.slot_of(drive) {
                                let keep = self.slots.get(&n).is_some_and(|s| {
                                    matches!(
                                        s.state,
                                        NoticeState::Ejected
                                            | NoticeState::Ejecting
                                            | NoticeState::EjectFailed
                                    )
                                });
                                if !keep {
                                    self.slots.remove(&n);
                                    effects.withdraw.push(notice::origin(n));
                                }
                            }
                        }
                    }
                }
            }
            StorageEvent::Mounted { drive, .. } => {
                if self.state.devices.iter().any(|d| d.drive == drive) {
                    self.say(&drive, NoticeState::Mounted, &mut effects);
                } else {
                    tracing::debug!("storage: a mount of a device the state does not list");
                }
            }
            StorageEvent::MountFailed { drive, error } => {
                let state = if error == MountError::Unrecognized {
                    NoticeState::Unrecognized
                } else {
                    NoticeState::MountFailed
                };
                self.say(&drive, state, &mut effects);
            }
            StorageEvent::Unrecognized { drive } => {
                self.say(&drive, NoticeState::Unrecognized, &mut effects);
            }
            StorageEvent::EncryptedFound { drive } => {
                self.say(&drive, NoticeState::Encrypted, &mut effects);
            }
            StorageEvent::Ejecting(drive) => {
                self.state.start_eject(&drive);
                effects.shown = true;
                self.say(&drive, NoticeState::Ejecting, &mut effects);
            }
            StorageEvent::Ejected(drive) => {
                self.say(&drive, NoticeState::Ejected, &mut effects);
                self.state.end_eject(&drive, Ok(()));
                self.state.devices.retain(|d| d.drive != drive);
                effects.shown = true;
            }
            StorageEvent::Usage(usage) => {
                if usage != self.usage {
                    self.usage = usage;
                    effects.shown = true;
                }
            }
            StorageEvent::EjectFailed { drive, error } => {
                self.state.end_eject(&drive, Err(error));
                effects.shown = true;
                let state = if error == EjectError::Busy {
                    NoticeState::Busy
                } else {
                    NoticeState::EjectFailed
                };
                self.say(&drive, state, &mut effects);
            }
        }
        effects
    }

    /// The person pressed `key` on the notice of `slot`. `request` queues a
    /// command for the worker and says whether it was taken.
    pub fn invoked(
        &mut self,
        slot: u64,
        key: &str,
        request: &mut dyn FnMut(StorageCommand) -> bool,
    ) -> Effects {
        let mut effects = Effects::default();
        let Some(drive) = self.slots.get(&slot).map(|s| s.drive.clone()) else {
            return effects;
        };
        match notice::parse_key(key) {
            Some(notice::NoticeAction::Open) => {
                effects
                    .open
                    .extend(notice::open_target(&self.state, &drive));
            }
            Some(notice::NoticeAction::Eject | notice::NoticeAction::Retry) => {
                return self.eject(&drive, request);
            }
            None => {}
        }
        effects
    }

    /// The notice of `slot` ended; the device stays.
    pub fn closed(&mut self, slot: u64) {
        self.slots.remove(&slot);
    }

    /// Ejects `drive`: marks it, asks the worker, and says so in its notice.
    /// A request nobody took ends as a failure at once.
    pub fn eject(
        &mut self,
        drive: &DriveId,
        request: &mut dyn FnMut(StorageCommand) -> bool,
    ) -> Effects {
        let mut effects = Effects::default();
        if self.state.ejecting.contains(drive) {
            return effects;
        }
        self.state.start_eject(drive);
        if request(StorageCommand::Eject(drive.clone())) {
            self.say(drive, NoticeState::Ejecting, &mut effects);
        } else {
            self.state.end_eject(drive, Err(EjectError::Failed));
            self.say(drive, NoticeState::EjectFailed, &mut effects);
        }
        effects.shown = true;
        effects
    }

    /// What a sheet's action asks: eject through the worker, or the folder
    /// to open.
    pub fn sheet_action(
        &mut self,
        action: &StorageAction,
        request: &mut dyn FnMut(StorageCommand) -> bool,
    ) -> Effects {
        match action {
            StorageAction::Eject(drive) => self.eject(drive, request),
            StorageAction::Open(drive) => Effects {
                open: notice::open_target(&self.state, drive)
                    .into_iter()
                    .collect(),
                ..Effects::default()
            },
            StorageAction::OpenAll => Effects {
                open: notice::open_all_target(&self.state).into_iter().collect(),
                ..Effects::default()
            },
        }
    }
}

/// The usage of each mounted device of `devices`: `read` of the first mount
/// point of each mounted volume, summed; a device none of whose points read
/// is absent. The worker calls it, off the loop.
#[must_use]
pub fn usage_map(devices: &[Device], read: impl Fn(&Path) -> Option<(u64, u64)>) -> UsageMap {
    let mut map = UsageMap::new();
    for device in devices.iter().filter(|d| !power_allowed(d)) {
        let usage = notice::mounted_points(device)
            .into_iter()
            .filter_map(&read)
            .reduce(|(free, total), (f, t)| (free.saturating_add(f), total.saturating_add(t)));
        if let Some((free, total)) = usage {
            map.insert(device.drive.clone(), Usage { free, total });
        }
    }
    map
}

/// `(free, total)` bytes of the filesystem at `path`, by `statvfs`: free is
/// what a person may use (`f_bavail`), both in fragment-size units.
#[must_use]
pub fn statvfs_read(path: &Path) -> Option<(u64, u64)> {
    let stat = rustix::fs::statvfs(path).ok()?;
    Some((
        stat.f_bavail.saturating_mul(stat.f_frsize),
        stat.f_blocks.saturating_mul(stat.f_frsize),
    ))
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use celestina_shell::storage::{FsState, Kind};

    use super::*;
    use crate::pieces::tests_support::storage_device;

    fn mounted(name: &str) -> Device {
        storage_device(
            name,
            Kind::Usb,
            FsState::Mounted(vec![format!("/run/media/fake/{name}").into()]),
        )
    }

    fn flow_with(device: &Device) -> Flow {
        let mut flow = Flow::default();
        flow.news(StorageEvent::Changes(vec![Change::Appeared(
            device.clone(),
        )]));
        flow
    }

    fn accept(sent: &mut Vec<StorageCommand>) -> impl FnMut(StorageCommand) -> bool + '_ {
        move |command| {
            sent.push(command);
            true
        }
    }

    #[test]
    fn a_mount_raises_a_notice_with_the_first_slot() {
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        let effects = flow.news(StorageEvent::Mounted {
            drive: device.drive.clone(),
            mount_points: vec!["/run/media/fake/KINGSTON".into()],
        });
        assert_eq!(effects.raise.len(), 1);
        assert_eq!(effects.raise[0].body, "Montado en /run/media/fake/KINGSTON");
        let again = flow.news(StorageEvent::Mounted {
            drive: device.drive.clone(),
            mount_points: Vec::new(),
        });
        assert_eq!(again.raise[0].origin, effects.raise[0].origin, "in place");
    }

    #[test]
    fn eject_action_sends_the_command_for_the_drive_of_its_slot() {
        let device = mounted("KINGSTON");
        let other = mounted("SANDISK");
        let mut flow = flow_with(&device);
        flow.news(StorageEvent::Changes(vec![Change::Appeared(other.clone())]));
        flow.news(StorageEvent::Mounted {
            drive: device.drive.clone(),
            mount_points: Vec::new(),
        });
        flow.news(StorageEvent::Mounted {
            drive: other.drive.clone(),
            mount_points: Vec::new(),
        });
        let mut sent = Vec::new();
        let effects = flow.invoked(2, "eject", &mut accept(&mut sent));
        assert_eq!(sent, [StorageCommand::Eject(other.drive.clone())]);
        assert!(flow.state().ejecting.contains(&other.drive));
        assert!(!flow.state().ejecting.contains(&device.drive));
        assert!(effects.raise[0].busy, "the spinner shows at once");
    }

    #[test]
    fn an_action_for_an_unknown_slot_does_nothing() {
        let mut flow = flow_with(&mounted("KINGSTON"));
        let mut sent = Vec::new();
        let effects = flow.invoked(9, "eject", &mut accept(&mut sent));
        assert!(sent.is_empty());
        assert_eq!(effects, Effects::default());
    }

    #[test]
    fn a_refused_request_shows_the_failure() {
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        flow.news(StorageEvent::Mounted {
            drive: device.drive.clone(),
            mount_points: Vec::new(),
        });
        let effects = flow.invoked(1, "eject", &mut |_| false);
        assert_eq!(effects.raise[0].body, "No se pudo expulsar KINGSTON");
        assert!(flow.state().ejecting.is_empty());
        assert!(flow.state().failed.contains_key(&device.drive));
    }

    #[test]
    fn retry_runs_the_eject_again() {
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        flow.news(StorageEvent::EjectFailed {
            drive: device.drive.clone(),
            error: EjectError::Busy,
        });
        let mut sent = Vec::new();
        let effects = flow.invoked(1, "retry", &mut accept(&mut sent));
        assert_eq!(sent, [StorageCommand::Eject(device.drive.clone())]);
        assert!(effects.raise[0].busy);
        assert!(!flow.state().failed.contains_key(&device.drive));
    }

    #[test]
    fn closing_the_notice_forgets_its_slot_but_not_the_device() {
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        flow.news(StorageEvent::Mounted {
            drive: device.drive.clone(),
            mount_points: Vec::new(),
        });
        flow.closed(1);
        let mut sent = Vec::new();
        assert_eq!(
            flow.invoked(1, "eject", &mut accept(&mut sent)),
            Effects::default()
        );
        assert!(sent.is_empty());
        assert_eq!(flow.state().devices.len(), 1);
    }

    #[test]
    fn ejected_removes_the_device_from_the_state_and_updates_the_notice() {
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        flow.news(StorageEvent::Mounted {
            drive: device.drive.clone(),
            mount_points: Vec::new(),
        });
        flow.news(StorageEvent::Ejecting(device.drive.clone()));
        let effects = flow.news(StorageEvent::Ejected(device.drive.clone()));
        assert_eq!(effects.raise[0].summary, "Ya puedes quitarlo");
        assert!(flow.state().devices.is_empty());
        assert!(flow.state().ejecting.is_empty());
        // The drive then leaves the bus: the notice that says so stays.
        let gone = flow.news(StorageEvent::Changes(vec![Change::Gone(
            device.drive.clone(),
        )]));
        assert!(gone.withdraw.is_empty());
    }

    #[test]
    fn a_drive_pulled_out_withdraws_its_notice() {
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        flow.news(StorageEvent::Mounted {
            drive: device.drive.clone(),
            mount_points: Vec::new(),
        });
        let effects = flow.news(StorageEvent::Changes(vec![Change::Gone(device.drive)]));
        assert_eq!(effects.withdraw, [notice::origin(1)]);
        assert!(effects.shown);
    }

    #[test]
    fn an_unlisted_unrecognized_drive_still_gets_a_notice() {
        let mut flow = Flow::default();
        let drive = mounted("X").drive;
        let effects = flow.news(StorageEvent::Unrecognized { drive });
        assert_eq!(effects.raise[0].body, "Formato no reconocido");
        assert_eq!(effects.raise[0].summary, "Disco externo");
    }

    #[test]
    fn the_sheet_opens_folders_and_ejects() {
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        let mut sent = Vec::new();
        let open = flow.sheet_action(
            &StorageAction::Open(device.drive.clone()),
            &mut accept(&mut sent),
        );
        assert_eq!(open.open, [PathBuf::from("/run/media/fake/KINGSTON")]);
        let all = flow.sheet_action(&StorageAction::OpenAll, &mut accept(&mut sent));
        assert_eq!(all.open, [PathBuf::from("/run/media/fake")]);
        flow.sheet_action(
            &StorageAction::Eject(device.drive.clone()),
            &mut accept(&mut sent),
        );
        assert_eq!(sent, [StorageCommand::Eject(device.drive)]);
    }

    #[test]
    fn usage_sums_the_mounted_volumes_of_a_drive() {
        let device = mounted("KINGSTON");
        let unmounted = storage_device("OTHER", Kind::Usb, FsState::Unmounted);
        let devices = [device.clone(), unmounted];
        let map = usage_map(&devices, |path| {
            assert_eq!(path, Path::new("/run/media/fake/KINGSTON"));
            Some((10, 40))
        });
        assert_eq!(
            map[&device.drive],
            Usage {
                free: 10,
                total: 40
            }
        );
        assert_eq!(map.len(), 1, "only mounted devices");
        assert!(usage_map(&devices, |_| None).is_empty());
    }

    #[test]
    fn statvfs_reads_a_real_directory() {
        let (free, total) = statvfs_read(&std::env::temp_dir()).expect("statvfs");
        assert!(total > 0 && free <= total);
        assert_eq!(statvfs_read(Path::new("/no/such/dir")), None);
    }

    /// Counts starts and records the runs and requests, with no bus.
    #[derive(Clone, Default)]
    struct Fake {
        runs: Arc<Mutex<Vec<u64>>>,
        requests: Arc<Mutex<Vec<StorageCommand>>>,
    }

    /// Records whether each worker started with its mounts held.
    #[derive(Clone, Default)]
    struct Holding(Arc<Mutex<Vec<Arc<AtomicBool>>>>);

    impl Spawner for Holding {
        fn spawn(
            &self,
            run: u64,
            shutdown: &Arc<AtomicBool>,
            hold: &Arc<AtomicBool>,
        ) -> io::Result<(Box<dyn StorageControl>, Worker)> {
            self.0.lock().expect("lock").push(Arc::clone(hold));
            Fake::default().spawn(run, shutdown, hold)
        }
    }

    #[test]
    fn a_worker_started_while_held_starts_held_and_follows_the_hold() {
        let holding = Holding::default();
        let handle = StorageHandle::with_spawner(Box::new(holding.clone()));
        handle.hold_mounts(true);
        handle.apply(&settings(Duty::On));
        let hold = Arc::clone(&holding.0.lock().expect("lock")[0]);
        assert!(hold.load(Ordering::Acquire), "held from its start");
        handle.hold_mounts(false);
        assert!(!hold.load(Ordering::Acquire), "released");

        // Off while held, then on again: the new worker is held too.
        handle.hold_mounts(true);
        handle.apply(&settings(Duty::Off));
        handle.apply(&settings(Duty::On));
        let hold = Arc::clone(&holding.0.lock().expect("lock")[1]);
        assert!(hold.load(Ordering::Acquire));
        handle.stop();
    }

    struct FakeControl(Arc<Mutex<Vec<StorageCommand>>>);

    impl StorageControl for FakeControl {
        fn request(&self, command: StorageCommand) -> Result<(), StorageCommand> {
            self.0.lock().expect("lock").push(command);
            Ok(())
        }
    }

    impl Spawner for Fake {
        fn spawn(
            &self,
            run: u64,
            shutdown: &Arc<AtomicBool>,
            _hold: &Arc<AtomicBool>,
        ) -> io::Result<(Box<dyn StorageControl>, Worker)> {
            self.runs.lock().expect("lock").push(run);
            let flag = Arc::clone(shutdown);
            let worker = Worker::spawn("test-storage", shutdown, move || {
                while !flag.load(Ordering::Acquire) {
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
            })?;
            Ok((Box::new(FakeControl(Arc::clone(&self.requests))), worker))
        }
    }

    fn settings(storage: Duty) -> Settings {
        let mut settings = Settings::default();
        settings.duties.storage = storage;
        settings
    }

    #[test]
    fn storage_duty_off_starts_no_worker_and_clears_the_state() {
        let fake = Fake::default();
        let handle = StorageHandle::with_spawner(Box::new(fake.clone()));
        assert!(!handle.apply(&settings(Duty::Off)));
        assert!(!handle.running());
        assert!(fake.runs.lock().expect("lock").is_empty());
        assert!(handle
            .request(StorageCommand::Eject(mounted("X").drive))
            .is_err());

        assert!(handle.apply(&settings(Duty::On)));
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        flow.news(StorageEvent::Mounted {
            drive: device.drive.clone(),
            mount_points: Vec::new(),
        });
        handle
            .request(StorageCommand::Eject(device.drive))
            .expect("queued while on");
        assert_eq!(fake.requests.lock().expect("lock").len(), 1);

        assert!(handle.apply(&settings(Duty::Off)));
        let effects = flow.reset();
        assert_eq!(effects.withdraw, [notice::origin(1)]);
        assert!(effects.shown);
        assert_eq!(*flow.state(), StorageState::default());
        assert!(flow.usage().is_empty());
    }

    #[test]
    fn a_late_news_of_a_stopped_run_is_dropped() {
        let fake = Fake::default();
        let handle = StorageHandle::with_spawner(Box::new(fake.clone()));
        handle.apply(&settings(Duty::On));
        assert!(handle.accepts(1));
        handle.apply(&settings(Duty::Off));
        assert!(!handle.accepts(1));
        handle.apply(&settings(Duty::On));
        assert!(handle.accepts(2));
        assert!(!handle.accepts(1));
        handle.stop();
    }

    #[test]
    fn a_failed_eject_notice_stays_when_the_drive_leaves() {
        // Pulled out mid-eject: the worker says Gone before the drive's
        // `Changes`; the failure is what the person must read.
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        flow.news(StorageEvent::Ejecting(device.drive.clone()));
        flow.news(StorageEvent::EjectFailed {
            drive: device.drive.clone(),
            error: EjectError::Gone,
        });
        let gone = flow.news(StorageEvent::Changes(vec![Change::Gone(
            device.drive.clone(),
        )]));
        assert!(gone.withdraw.is_empty());
        // A busy one goes: its "Reintentar" would act on a drive that left.
        let other = mounted("SANDISK");
        flow.news(StorageEvent::Changes(vec![Change::Appeared(other.clone())]));
        flow.news(StorageEvent::EjectFailed {
            drive: other.drive.clone(),
            error: EjectError::Busy,
        });
        let gone = flow.news(StorageEvent::Changes(vec![Change::Gone(other.drive)]));
        assert_eq!(gone.withdraw.len(), 1);
    }

    #[test]
    fn an_unlisted_drive_that_leaves_withdraws_its_notice() {
        let mut flow = Flow::default();
        let drive = mounted("X").drive;
        flow.news(StorageEvent::Unrecognized {
            drive: drive.clone(),
        });
        let gone = flow.news(StorageEvent::Changes(vec![Change::Gone(drive)]));
        assert_eq!(gone.withdraw, [notice::origin(1)]);
    }

    #[test]
    fn usage_from_the_worker_is_kept_and_shown_once() {
        let device = mounted("KINGSTON");
        let mut flow = flow_with(&device);
        let mut map = UsageMap::new();
        map.insert(
            device.drive.clone(),
            Usage {
                free: 10,
                total: 40,
            },
        );
        let effects = flow.news(StorageEvent::Usage(map.clone()));
        assert!(effects.shown);
        assert_eq!(flow.usage(), &map);
        assert!(!flow.news(StorageEvent::Usage(map)).shown);
    }
}
