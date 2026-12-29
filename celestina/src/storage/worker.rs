//! The UDisks2 worker (CEL-I-044, decisions 6 to 8): reads udisks' object
//! tree into a [`Snapshot`], publishes what changed, mounts what was plugged
//! in after the start, and runs the eject sequence.
//!
//! One named thread behind the [`Worker`] guard owns two blocking `zbus`
//! connections: reads give up after [`CALL_TIMEOUT`], the four writes after
//! [`WRITE_TIMEOUT`] (udisks itself waits for a flush or a slow filesystem,
//! so the worker must not give up first). It
//! takes [`StorageCommand`]s from a queue of [`COMMAND_QUEUE`] and publishes
//! [`StorageEvent`]s through a sink, the shape of the power worker.
//!
//! - **Signals only wake it.** A second thread (the pump) owns a second
//!   connection subscribed to udisks' `InterfacesAdded`, `InterfacesRemoved`
//!   and `PropertiesChanged` and to udisks' name changing hands; any of them
//!   marks the worker dirty, and the worker answers by reading the whole tree
//!   again (`GetManagedObjects`) and diffing it against the last read. A
//!   read every [`SAFETY_POLL`] covers a missed signal. Closing the pump's
//!   connection ends the pump, so its join is bounded.
//! - **A read lets the bus start `udisksd` only while udisks is not known
//!   present**: the first read, and every read after udisks was found absent
//!   or lost (each retry of the backoff, 5 s doubling to 60 s), go without
//!   `NoAutoStart`, so an inactive udisks with a service file is activated.
//!   Every other call, and every write, carries `NoAutoStart`. A udisks that
//!   cannot be started is published unavailable once and retried with the
//!   backoff, which bounds how often activation is asked for.
//! - **The first read is the baseline**: nothing present then is ever
//!   mounted. A block plugged in later is mounted once, with udisks' own
//!   automount hint, through `Filesystem.Mount` with no options. A block seen
//!   mounted by someone else, or one of a drive being ejected (from the
//!   eject's first read on), is never mounted by the shell. A block that
//!   vanishes or loses its media is forgotten, so the next device or medium
//!   under the same name is new again; one with no media at the first read
//!   is not part of the baseline.
//! - **While udisks comes back nothing is mounted**: a read that answers
//!   after udisks was unavailable, or `NameOwnerChanged` for its name while
//!   it was available (a restart between two reads), opens a window of
//!   [`RECOVERY`]. In it a block absent from a read is not forgotten
//!   and every block that shows up joins the baseline, so a partial first
//!   answer cannot make a block present since the start look plugged in;
//!   the devices are still listed. The tree is read again when the window
//!   ends, and the usual rules resume: a block absent then is forgotten. A
//!   stick plugged in during the restart is listed but not mounted.
//! - **Held while the session is locked** (the shared flag of
//!   [`super::StorageHandle::hold_mounts`]): the devices are still listed,
//!   but nothing is mounted and no drive is announced. At the release the
//!   tree is read at once and what was plugged in meanwhile, and is still
//!   there, is mounted by the rules above and announced; a block that left
//!   in between is forgotten as usual.
//! - **One announcement per drive**, [`Timing::settle`] after the last change
//!   of that drive: mounted, failed, encrypted or unrecognized, in that
//!   order of precedence. A drive announced that no device lists (an
//!   unrecognized format) gets its own `Gone` when it leaves the tree.
//! - **Usage is read here, never on the loop**: the free space of the
//!   mounted volumes (`statvfs`, which a slow stick can hold) after the
//!   devices changed and every [`USAGE_POLL`] while any is mounted,
//!   published as [`StorageEvent::Usage`] only when it changed.
//! - **The eject order is the data path**: every mounted volume is unmounted
//!   (never forced), the tree is read again, and only when no volume of the
//!   drive reads mounted is `Drive.PowerOff` (or, for an optical drive,
//!   `Drive.Eject`) called. A failed step stops the sequence; a drive that
//!   vanished in the middle ends as [`EjectError::Gone`], never as ejected.
//!   The worker's only writes are `Mount`, `Unmount`, `PowerOff` and `Eject`.
//! - **Everything from the bus is bounded**: at most [`MAX_DRIVES`] drives
//!   and [`MAX_BLOCKS`] blocks are read, a property of an unexpected type
//!   drops its object, texts are cut at [`MAX_TEXT_CHARS`] before the
//!   domain cleans them, and no bus text reaches the journal: a log line
//!   carries a fixed kind token ([`BusError::kind`]).
//! - **A timed-out write is a failure, not absence**: an `Unmount`,
//!   `PowerOff` or `Eject` that outlived its bound ends the eject as
//!   [`EjectError::Failed`] (power still needs the clean re-read); a `Mount`
//!   that did is a failure unless the read at the announcement shows the
//!   block mounted after all, which is then announced. Only a connection
//!   that cannot be opened or is gone, or udisks' name unowned on a read,
//!   makes udisks unavailable.
//! - Every wait is at most [`TICK`], so the shutdown flag is seen at that
//!   interval. A read can hold the worker [`CALL_TIMEOUT`], a write in
//!   flight [`WRITE_TIMEOUT`]: a shutdown then waits for it no longer than
//!   the caller's `Worker::join_within` bound, past which the thread is
//!   reported and left behind until its call ends.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::Arc;
use std::time::{Duration, Instant};

use celestina_shell::storage::{
    counted, devices, diff, eject_error_of, eject_plan, has_media, mount_error_of,
    mountable_on_plug, power_allowed, Baseline, BlockId, Change, Device, DriveId, EjectError,
    EjectStep, FsState, MountError, RawBlock, RawDrive, Snapshot, MAX_BLOCKS, MAX_DRIVES,
    MAX_MOUNT_POINTS,
};
use zbus::blocking::{connection::Builder, fdo::DBusProxy, Connection, MessageIterator, Proxy};
use zbus::message::Type as MessageType;
use zbus::proxy::MethodFlags;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};
use zbus::MatchRule;

use crate::bus_signal::name_owner_change;
use crate::connectivity::power::{Bus, CALL_TIMEOUT, RETRY_MAX, RETRY_START};
use crate::providers::Worker;

use super::view::UsageMap;
use super::{StorageCommand, StorageEvent};

/// How late a signal's news, a deadline or the shutdown flag may be seen.
const TICK: Duration = Duration::from_millis(200);
/// How often the tree is read with no signal at all.
pub const SAFETY_POLL: Duration = Duration::from_secs(20);
/// How long a plugged drive must stay unchanged before it is announced, and
/// a block without a filesystem before it is called unrecognized.
pub const SETTLE: Duration = Duration::from_millis(500);
/// How long after udisks comes back nothing is mounted or forgotten: its
/// first answers may still be enumerating the devices.
pub const RECOVERY: Duration = Duration::from_secs(10);
/// The longest a write (`Mount`, `Unmount`, `PowerOff`, `Eject`) may hold
/// the worker. udisks answers an unmount only after the volume's dirty pages
/// are flushed, and a mount of a large exFAT or NTFS volume can take seconds:
/// giving up first would report a failure for a step that still completes.
pub const WRITE_TIMEOUT: Duration = Duration::from_secs(60);
/// Commands that may wait for the worker; more are refused.
pub const COMMAND_QUEUE: usize = 4;
/// How often the usage of the mounted volumes is read again while any is
/// mounted: free space changes with no udisks signal.
pub const USAGE_POLL: Duration = Duration::from_secs(30);
/// The longest the worker waits for its signal pump to end.
const PUMP_JOIN: Duration = Duration::from_millis(800);
/// The longest text kept from a udisks property before the domain cleans it.
pub const MAX_TEXT_CHARS: usize = 256;
/// The most `Block.Configuration` entries looked at.
const MAX_CONFIGURATION_ENTRIES: usize = 16;

const UDISKS_NAME: &str = "org.freedesktop.UDisks2";
const UDISKS_ROOT: &str = "/org/freedesktop/UDisks2";
const OBJECT_MANAGER: &str = "org.freedesktop.DBus.ObjectManager";
const DRIVE_INTERFACE: &str = "org.freedesktop.UDisks2.Drive";
const BLOCK_INTERFACE: &str = "org.freedesktop.UDisks2.Block";
const FILESYSTEM_INTERFACE: &str = "org.freedesktop.UDisks2.Filesystem";
const PARTITION_TABLE_INTERFACE: &str = "org.freedesktop.UDisks2.PartitionTable";
const PARTITION_INTERFACE: &str = "org.freedesktop.UDisks2.Partition";
const CRYPTO_TYPE: &str = "crypto_LUKS";

/// The intervals of the worker, so a test need not wait seconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Timing {
    /// Between reads when no signal came.
    pub safety_poll: Duration,
    /// How long a plugged drive must stay unchanged before it is announced.
    pub settle: Duration,
    /// First wait after udisks was found absent.
    pub retry_start: Duration,
    /// Cap of the doubling wait.
    pub retry_max: Duration,
    /// The bound of each write ([`WRITE_TIMEOUT`]).
    pub write_timeout: Duration,
    /// Between usage reads while anything is mounted ([`USAGE_POLL`]).
    pub usage_poll: Duration,
    /// The window after udisks comes back ([`RECOVERY`]).
    pub recovery: Duration,
}

/// Reads `(free, total)` bytes of the filesystem mounted at a path; the
/// worker's is [`super::statvfs_read`], a test's a stand-in.
pub type UsageReader = Arc<dyn Fn(&Path) -> Option<(u64, u64)> + Send + Sync>;

impl Default for Timing {
    fn default() -> Self {
        Self {
            safety_poll: SAFETY_POLL,
            settle: SETTLE,
            retry_start: RETRY_START,
            retry_max: RETRY_MAX,
            write_timeout: WRITE_TIMEOUT,
            usage_poll: USAGE_POLL,
            recovery: RECOVERY,
        }
    }
}

/// The loop's handle on the worker: the bounded command queue.
#[derive(Debug, Clone)]
pub struct StorageProvider {
    commands: SyncSender<StorageCommand>,
}

impl StorageProvider {
    /// Queues a command for the worker.
    ///
    /// # Errors
    ///
    /// The command back, when [`COMMAND_QUEUE`] commands already wait or the
    /// worker has stopped.
    pub fn request(&self, command: StorageCommand) -> Result<(), StorageCommand> {
        match self.commands.try_send(command) {
            Ok(()) => Ok(()),
            Err(TrySendError::Full(refused) | TrySendError::Disconnected(refused)) => Err(refused),
        }
    }
}

/// Starts the worker on the system bus. `publish` returns whether the event
/// was accepted (false ends the worker).
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn(
    shutdown: &Arc<AtomicBool>,
    hold: Arc<AtomicBool>,
    publish: impl FnMut(StorageEvent) -> bool + Send + 'static,
) -> io::Result<(StorageProvider, Worker)> {
    spawn_with(
        Bus::System,
        Timing::default(),
        Arc::new(super::statvfs_read),
        shutdown,
        hold,
        publish,
    )
}

/// [`spawn`] with its bus, intervals and usage reader given.
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn_with(
    bus: Bus,
    timing: Timing,
    read_usage: UsageReader,
    shutdown: &Arc<AtomicBool>,
    hold: Arc<AtomicBool>,
    mut publish: impl FnMut(StorageEvent) -> bool + Send + 'static,
) -> io::Result<(StorageProvider, Worker)> {
    let (commands, queue) = mpsc::sync_channel(COMMAND_QUEUE);
    let flag = Arc::clone(shutdown);
    let worker = Worker::spawn("storage", shutdown, move || {
        let mut state = State::new(bus, timing, Instant::now());
        state.read_usage = read_usage;
        state.hold = hold;
        run(state, &queue, &flag, &mut publish);
    })?;
    Ok((StorageProvider { commands }, worker))
}

// ---------------------------------------------------------------------------
// The bus
// ---------------------------------------------------------------------------

/// Why one bus operation failed. Only [`BusError::kind`] reaches the journal.
#[derive(Debug)]
enum BusError {
    /// No connection could be opened.
    Connect,
    /// udisks is not on the bus.
    Absent,
    /// The connection itself is gone (an I/O error, a disconnect).
    Lost,
    /// No answer within the call's bound (ours, or the bus daemon's
    /// `NoReply`): the link may be alive and the call may still complete.
    TimedOut,
    /// udisks or the bus answered with this D-Bus error name.
    Method(String),
    /// The reply had an unexpected type.
    Shape,
}

impl BusError {
    /// A fixed token for the journal: the error name came from the bus, so a
    /// log line never holds it.
    const fn kind(&self) -> &'static str {
        match self {
            Self::Connect => "connect",
            Self::Absent => "absent",
            Self::Lost => "lost",
            Self::TimedOut => "timeout",
            Self::Method(_) => "method",
            Self::Shape => "shape",
        }
    }

    /// The eject failure this error stands for.
    fn eject_error(&self) -> EjectError {
        match self {
            Self::Method(name) => eject_error_of(name),
            Self::Connect | Self::Absent | Self::Lost | Self::TimedOut | Self::Shape => {
                EjectError::Failed
            }
        }
    }

    /// The mount failure this error stands for.
    fn mount_error(&self) -> MountError {
        match self {
            Self::Method(name) => mount_error_of(name),
            Self::Connect | Self::Absent | Self::Lost | Self::TimedOut | Self::Shape => {
                MountError::Failed
            }
        }
    }

    /// Whether a failed read means udisks is unavailable: no connection, or
    /// udisks' name unowned. A timeout, a refusal or a malformed reply does
    /// not (the read is retried with the backoff, the state kept).
    const fn unavailable(&self) -> bool {
        matches!(self, Self::Connect | Self::Absent | Self::Lost)
    }
}

fn call_error(error: &zbus::Error) -> BusError {
    use zbus::Error as E;
    let name = match error {
        E::MethodError(name, _, _) => name.as_str().to_owned(),
        E::FDO(fdo) => zbus::DBusError::name(fdo.as_ref()).as_str().to_owned(),
        E::InputOutput(io) if io.kind() == io::ErrorKind::TimedOut => return BusError::TimedOut,
        E::InputOutput(_) => return BusError::Lost,
        _ => return BusError::Shape,
    };
    match name.as_str() {
        // Unowned, or the bus could not start it (its activation failed or
        // timed out): udisks is not there.
        "org.freedesktop.DBus.Error.ServiceUnknown"
        | "org.freedesktop.DBus.Error.NameHasNoOwner"
        | "org.freedesktop.DBus.Error.TimedOut" => BusError::Absent,
        spawn if spawn.starts_with("org.freedesktop.DBus.Error.Spawn.") => BusError::Absent,
        "org.freedesktop.DBus.Error.NoReply" | "org.freedesktop.DBus.Error.Timeout" => {
            BusError::TimedOut
        }
        "org.freedesktop.DBus.Error.Disconnected" => BusError::Lost,
        _ => BusError::Method(name),
    }
}

fn connect(bus: &Bus, timeout: Duration) -> Result<Connection, BusError> {
    let builder = match bus {
        Bus::System => Builder::system(),
        Bus::Address(address) => Builder::address(address.as_str()),
    };
    builder
        .map(|builder| builder.method_timeout(timeout))
        .and_then(Builder::build)
        .map_err(|_| BusError::Connect)
}

/// Whether a call may ask the bus to start udisks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// The call goes without `NoAutoStart`: only a read while udisks is not
    /// known present ([`State::read_start`]).
    Allowed,
    /// The call carries `NoAutoStart`: every write, and a read while udisks
    /// answers.
    Never,
}

impl Start {
    /// The flag the call carries, if any.
    fn no_auto_start(self) -> Option<MethodFlags> {
        match self {
            Self::Allowed => None,
            Self::Never => Some(MethodFlags::NoAutoStart),
        }
    }
}

// The tests `only_a_read_while_udisks_is_not_known_present_may_start_it` and
// `absent_udisks_is_asked_to_start_and_stays_unavailable` pin when the bus
// may start udisks.
fn call<B, R>(
    connection: &Connection,
    start: Start,
    path: &str,
    interface: &'static str,
    method: &'static str,
    body: &B,
) -> Result<R, BusError>
where
    B: zbus::export::serde::ser::Serialize + zbus::zvariant::DynamicType,
    R: for<'d> zbus::zvariant::DynamicDeserialize<'d>,
{
    let proxy = Proxy::new(connection, UDISKS_NAME, path, interface).map_err(|e| call_error(&e))?;
    let flags = start
        .no_auto_start()
        .map_or_else(Default::default, Into::into);
    // zbus applies the connection's `method_timeout` to `call_method`
    // only, not to a call with flags: the bound is raced here, so a read
    // gives up after `CALL_TIMEOUT` and a write after `WRITE_TIMEOUT`.
    let reply = proxy
        .inner()
        .call_with_flags::<_, _, R>(method, flags, body);
    let bounded = async { Some(reply.await) };
    let reply = match connection.method_timeout() {
        Some(bound) => async_io::block_on(futures_lite::future::or(bounded, async {
            async_io::Timer::after(bound).await;
            None
        })),
        None => async_io::block_on(bounded),
    };
    match reply {
        Some(Ok(Some(reply))) => Ok(reply),
        Some(Ok(None)) => Err(BusError::Shape),
        Some(Err(error)) => Err(call_error(&error)),
        None => Err(BusError::TimedOut),
    }
}

/// The empty `a{sv}` of udisks' options: no `force`, no file system type,
/// no mount options; udisks chooses `/run/media/<user>/<label>`.
fn no_options() -> HashMap<String, OwnedValue> {
    HashMap::new()
}

type Properties = HashMap<String, OwnedValue>;
type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;

fn read_tree(connection: &Connection, start: Start) -> Result<Snapshot, BusError> {
    let objects: ManagedObjects = call(
        connection,
        start,
        UDISKS_ROOT,
        OBJECT_MANAGER,
        "GetManagedObjects",
        &(),
    )?;
    Ok(parse_tree(&objects))
}

// ---------------------------------------------------------------------------
// Parsing, bounded
// ---------------------------------------------------------------------------

/// A property of type `T`; `None` when missing or of another type.
fn field<T: TryFrom<OwnedValue>>(properties: &Properties, key: &str) -> Option<T> {
    properties
        .get(key)
        .and_then(|value| value.try_clone().ok())
        .and_then(|value| T::try_from(value).ok())
}

fn text(properties: &Properties, key: &str) -> Option<String> {
    field::<String>(properties, key).map(|raw| raw.chars().take(MAX_TEXT_CHARS).collect())
}

fn parse_drive(path: &str, interfaces: &HashMap<String, Properties>) -> Option<RawDrive> {
    let properties = interfaces.get(DRIVE_INTERFACE)?;
    Some(RawDrive {
        id: DriveId::new(path)?,
        vendor: text(properties, "Vendor")?,
        model: text(properties, "Model")?,
        size: field(properties, "Size")?,
        removable: field(properties, "Removable")?,
        connection_bus: text(properties, "ConnectionBus")?,
        optical: field(properties, "Optical")?,
        can_power_off: field(properties, "CanPowerOff")?,
        ejectable: field(properties, "Ejectable")?,
    })
}

/// Whether `Block.Configuration` (`a(sa{sv})`) holds an `fstab` or
/// `crypttab` entry; `None` when it has another shape.
fn configured(value: &Value<'_>) -> Option<bool> {
    let Value::Array(entries) = value else {
        return None;
    };
    let mut found = false;
    for entry in entries.iter().take(MAX_CONFIGURATION_ENTRIES) {
        let Value::Structure(entry) = entry else {
            return None;
        };
        let Some(Value::Str(kind)) = entry.fields().first() else {
            return None;
        };
        found |= matches!(kind.as_str(), "fstab" | "crypttab");
    }
    Some(found)
}

/// `Filesystem.MountPoints`; every entry is kept as udisks gave it (the
/// domain decides what a usable path is, and any entry means mounted), at
/// most [`MAX_MOUNT_POINTS`].
fn mount_points(properties: &Properties) -> Option<Vec<Vec<u8>>> {
    let mut points: Vec<Vec<u8>> = field(properties, "MountPoints")?;
    points.truncate(MAX_MOUNT_POINTS);
    Some(points)
}

fn parse_block(path: &str, interfaces: &HashMap<String, Properties>) -> Option<RawBlock> {
    let properties = interfaces.get(BLOCK_INTERFACE)?;
    let drive: OwnedObjectPath = field(properties, "Drive")?;
    let filesystem = match interfaces.get(FILESYSTEM_INTERFACE) {
        Some(filesystem) => Some(mount_points(filesystem)?),
        None => None,
    };
    let in_container = match interfaces.get(PARTITION_INTERFACE) {
        // A missing flag reads as an ordinary partition.
        Some(partition) => match partition.get("IsContainer") {
            Some(_) => field::<bool>(partition, "IsContainer")?,
            None => false,
        },
        None => false,
    };
    Some(RawBlock {
        id: BlockId::new(path)?,
        drive: DriveId::new(drive.as_str()),
        hint_system: field(properties, "HintSystem")?,
        hint_ignore: field(properties, "HintIgnore")?,
        hint_auto: field(properties, "HintAuto")?,
        id_usage: text(properties, "IdUsage")?,
        id_type: text(properties, "IdType")?,
        id_label: text(properties, "IdLabel")?,
        size: field(properties, "Size")?,
        mount_points: filesystem,
        configured: configured(properties.get("Configuration")?)?,
        is_container: interfaces.contains_key(PARTITION_TABLE_INTERFACE) || in_container,
    })
}

/// The tree as a bounded [`Snapshot`], objects in path order so the bound
/// keeps the same ones every time. An object with a property of an
/// unexpected type is dropped.
fn parse_tree(objects: &ManagedObjects) -> Snapshot {
    let mut paths: Vec<&OwnedObjectPath> = objects.keys().collect();
    paths.sort_by(|a, b| a.as_str().cmp(b.as_str()));
    let mut snapshot = Snapshot::default();
    for path in paths {
        let Some(interfaces) = objects.get(path) else {
            continue;
        };
        if snapshot.drives.len() < MAX_DRIVES {
            if let Some(drive) = parse_drive(path.as_str(), interfaces) {
                snapshot.drives.push(drive);
                continue;
            }
        }
        if snapshot.blocks.len() < MAX_BLOCKS {
            if let Some(block) = parse_block(path.as_str(), interfaces) {
                snapshot.blocks.push(block);
            }
        }
    }
    snapshot
}

/// A block of a removable or USB drive that udisks recognizes nothing on: no
/// filesystem interface, not encrypted, not a partition table or extended
/// partition, not a known non-filesystem (swap, RAID member), not a system,
/// ignored or configured device, and with media (an empty card reader slot
/// or optical tray reads size 0).
fn unreadable(drive: &RawDrive, block: &RawBlock) -> bool {
    block.drive.as_ref() == Some(&drive.id)
        && (drive.removable || drive.connection_bus == "usb")
        && !block.hint_system
        && !block.hint_ignore
        && !block.configured
        && !block.is_container
        && block.mount_points.is_none()
        && block.id_type != CRYPTO_TYPE
        && matches!(block.id_usage.as_str(), "" | "filesystem")
        && block.size > 0
}

// ---------------------------------------------------------------------------
// The signal pump
// ---------------------------------------------------------------------------

/// The second connection and the thread that turns any udisks signal on it
/// into a dirty mark. Dropping it closes the connection, which ends the
/// thread's iterator, and joins the thread within [`PUMP_JOIN`].
struct Pump {
    connection: Connection,
    dirty: Arc<AtomicBool>,
    /// udisks' name changed hands: it left, came or was restarted.
    restarted: Arc<AtomicBool>,
    ended: Arc<AtomicBool>,
    worker: Option<Worker>,
}

fn subscribe(connection: &Connection) -> zbus::Result<()> {
    let dbus = DBusProxy::new(connection)?;
    let manager = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(UDISKS_NAME)?
        .path(UDISKS_ROOT)?
        .interface(OBJECT_MANAGER)?
        .build();
    dbus.add_match_rule(manager)?;
    let properties = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender(UDISKS_NAME)?
        .interface("org.freedesktop.DBus.Properties")?
        .member("PropertiesChanged")?
        .path_namespace(UDISKS_ROOT)?
        .build();
    dbus.add_match_rule(properties)?;
    let owner = MatchRule::builder()
        .msg_type(MessageType::Signal)
        .sender("org.freedesktop.DBus")?
        .interface("org.freedesktop.DBus")?
        .member("NameOwnerChanged")?
        .arg(0, UDISKS_NAME)?
        .build();
    dbus.add_match_rule(owner)?;
    Ok(())
}

impl Pump {
    fn start(bus: &Bus) -> Result<Self, BusError> {
        let connection = connect(bus, CALL_TIMEOUT)?;
        // The iterator exists before the rules, so nothing they match is
        // missed between them and the first read.
        let messages = MessageIterator::from(&connection);
        subscribe(&connection).map_err(|e| call_error(&e))?;
        let dirty = Arc::new(AtomicBool::new(true));
        let restarted = Arc::new(AtomicBool::new(false));
        let ended = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let dirty = Arc::clone(&dirty);
            let restarted = Arc::clone(&restarted);
            let ended = Arc::clone(&ended);
            let stop_flag = Arc::clone(&stop);
            Worker::spawn("storage-signals", &stop, move || {
                pump(messages, &dirty, &restarted, &stop_flag);
                ended.store(true, Ordering::Release);
            })
            .map_err(|_| BusError::Connect)?
        };
        Ok(Self {
            connection,
            dirty,
            restarted,
            ended,
            worker: Some(worker),
        })
    }

    /// Whether a signal came since the last look.
    fn take_dirty(&self) -> bool {
        self.dirty.swap(false, Ordering::AcqRel)
    }

    /// Whether udisks' name changed hands since the last look.
    fn take_restarted(&self) -> bool {
        self.restarted.swap(false, Ordering::AcqRel)
    }

    fn has_ended(&self) -> bool {
        self.ended.load(Ordering::Acquire)
    }

    /// Closes the connection and joins the thread; whether it ended in time.
    fn stop(&mut self) -> bool {
        if let Err(error) = self.connection.clone().close() {
            tracing::debug!(
                kind = call_error(&error).kind(),
                "storage: closing the signal connection failed"
            );
        }
        self.worker
            .take()
            .is_none_or(|worker| worker.join_within(PUMP_JOIN))
    }
}

impl Drop for Pump {
    fn drop(&mut self) {
        self.stop();
    }
}

fn pump(messages: MessageIterator, dirty: &AtomicBool, restarted: &AtomicBool, stop: &AtomicBool) {
    for message in messages {
        if stop.load(Ordering::Acquire) {
            return;
        }
        match message {
            Ok(message) => {
                if name_owner_change(&message).is_some_and(|change| change.name == UDISKS_NAME) {
                    restarted.store(true, Ordering::Release);
                }
            }
            Err(error) => {
                tracing::debug!(
                    kind = call_error(&error).kind(),
                    "storage: a signal could not be read"
                );
            }
        }
        dirty.store(true, Ordering::Release);
    }
}

/// The connection for reads, the one for writes (bounded apart), and the
/// pump that wakes the worker.
struct Link {
    reads: Connection,
    writes: Connection,
    pump: Pump,
}

impl Link {
    fn open(bus: &Bus, write_timeout: Duration) -> Result<Self, BusError> {
        let pump = Pump::start(bus)?;
        Ok(Self {
            reads: connect(bus, CALL_TIMEOUT)?,
            writes: connect(bus, write_timeout)?,
            pump,
        })
    }
}

// ---------------------------------------------------------------------------
// The worker
// ---------------------------------------------------------------------------

/// The doubling wait of an absent udisks. Pure: the caller passes the clock.
#[derive(Debug, Clone, Copy)]
struct Schedule {
    delay: Duration,
    next: Instant,
}

impl Schedule {
    fn new(now: Instant, timing: Timing) -> Self {
        Self {
            delay: timing.retry_start,
            next: now,
        }
    }

    fn due(&self, now: Instant) -> bool {
        now >= self.next
    }

    fn succeeded(&mut self, now: Instant, timing: Timing) {
        self.delay = timing.retry_start;
        self.next = now + timing.safety_poll;
    }

    fn failed(&mut self, now: Instant, timing: Timing) {
        self.next = now + self.delay;
        self.delay = (self.delay * 2).min(timing.retry_max);
    }
}

/// What a drive plugged in after the start has shown so far.
#[derive(Debug)]
struct News {
    due: Instant,
    /// The blocks the shell asked udisks to mount (a mount that timed out
    /// included: it may still have completed).
    asked: BTreeSet<BlockId>,
    /// The first mount failure.
    failed: Option<MountError>,
    encrypted: bool,
}

impl News {
    fn new(due: Instant) -> Self {
        Self {
            due,
            asked: BTreeSet::new(),
            failed: None,
            encrypted: false,
        }
    }
}

/// Where events go; once the loop refuses one, nothing more is sent.
struct Out<'a> {
    publish: &'a mut dyn FnMut(StorageEvent) -> bool,
    open: bool,
}

impl Out<'_> {
    fn send(&mut self, event: StorageEvent) {
        if self.open && !(self.publish)(event) {
            tracing::debug!("storage: the loop is gone; the worker stops");
            self.open = false;
        }
    }
}

struct State {
    bus: Bus,
    timing: Timing,
    link: Option<Link>,
    schedule: Schedule,
    /// The last availability published.
    available: Option<bool>,
    /// The blocks of the first read still present, and the domain's view
    /// of them; `None` until udisks answered once.
    baseline: Option<(BTreeSet<BlockId>, Baseline)>,
    /// The last read.
    snapshot: Snapshot,
    /// The devices of the last `Changes`.
    devices: Vec<Device>,
    /// Blocks the shell will not mount (again): mounted once, seen mounted
    /// by someone else, or part of an eject. Forgotten when they vanish.
    mounted_once: BTreeSet<BlockId>,
    /// Blocks already looked at.
    seen: BTreeSet<BlockId>,
    /// The end of the window opened when udisks came back.
    recovering_until: Option<Instant>,
    /// udisks changed hands before a read that failed: the next read that
    /// answers opens the window.
    restart_pending: bool,
    news: BTreeMap<DriveId, News>,
    /// Drives announced (unrecognized, encrypted, failed) while no device
    /// listed them: their `Gone` is published when they leave the tree.
    unlisted: BTreeSet<DriveId>,
    /// The drive an eject is running on: nothing of it is mounted.
    ejecting: Option<DriveId>,
    /// The last read failed: the next waits for [`State::schedule`].
    backing_off: bool,
    /// Reads the usage of a mount point.
    read_usage: UsageReader,
    /// The last usage published.
    usage: UsageMap,
    /// When the usage is read again; `None` while nothing is mounted.
    usage_due: Option<Instant>,
    /// Set while the session is locked: nothing is mounted or announced.
    hold: Arc<AtomicBool>,
}

impl State {
    fn new(bus: Bus, timing: Timing, now: Instant) -> Self {
        Self {
            bus,
            timing,
            link: None,
            schedule: Schedule::new(now, timing),
            available: None,
            baseline: None,
            snapshot: Snapshot::default(),
            devices: Vec::new(),
            mounted_once: BTreeSet::new(),
            seen: BTreeSet::new(),
            recovering_until: None,
            restart_pending: false,
            news: BTreeMap::new(),
            unlisted: BTreeSet::new(),
            ejecting: None,
            backing_off: false,
            read_usage: Arc::new(super::statvfs_read),
            usage: UsageMap::new(),
            usage_due: None,
            hold: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Whether mounts and announcements wait for the release.
    fn held(&self) -> bool {
        self.hold.load(Ordering::Acquire)
    }

    fn link(&mut self) -> Result<&Link, BusError> {
        if self.link.is_none() {
            self.link = Some(Link::open(&self.bus, self.timing.write_timeout)?);
        }
        self.link.as_ref().ok_or(BusError::Connect)
    }

    /// The connection for `GetManagedObjects`, bounded by [`CALL_TIMEOUT`].
    fn reads(&mut self) -> Result<&Connection, BusError> {
        self.link().map(|link| &link.reads)
    }

    /// The connection for the four writes, bounded by
    /// [`Timing::write_timeout`].
    fn writes(&mut self) -> Result<&Connection, BusError> {
        self.link().map(|link| &link.writes)
    }

    /// Drops the link when `error` says the connection itself is gone.
    fn note(&mut self, error: &BusError) {
        if matches!(error, BusError::Lost | BusError::Connect) {
            self.link = None;
        }
    }

    /// Whether the next read may start udisks: only while it is not known
    /// present (the first read, and every one after it was found absent).
    fn read_start(&self) -> Start {
        if self.available == Some(true) {
            Start::Never
        } else {
            Start::Allowed
        }
    }

    /// Every read goes through here, the eject's included, so udisks
    /// coming back opens the recovery window before any of its answers is
    /// absorbed.
    fn read(&mut self) -> Result<Snapshot, BusError> {
        // A restart between two reads: no read failed to tell. Taken before
        // the read, so an answer of the new daemon is never read outside
        // the window.
        let before = self.take_restarted();
        let start = self.read_start();
        let result = self
            .reads()
            .and_then(|connection| read_tree(connection, start));
        // A change during the read may already be the new daemon's answer.
        // A restart seen before a failed read is kept for the next read
        // that answers, whichever path reads and even if the link is
        // dropped with its pump.
        let restarted =
            std::mem::take(&mut self.restart_pending) || before || self.take_restarted();
        match &result {
            Ok(_) if restarted || self.available == Some(false) => {
                self.came_back(Instant::now());
            }
            Ok(_) => {}
            Err(error) => {
                self.restart_pending = restarted;
                self.note(error);
            }
        }
        result
    }

    fn publish_available(&mut self, available: bool, out: &mut Out<'_>) {
        if self.available != Some(available) {
            self.available = Some(available);
            out.send(StorageEvent::Available(available));
        }
    }

    /// Reads the tree and acts on it; whether udisks answered.
    fn refresh(&mut self, out: &mut Out<'_>) -> bool {
        let now = Instant::now();
        match self.read() {
            Ok(snapshot) => {
                self.backing_off = false;
                self.schedule.succeeded(now, self.timing);
                self.publish_available(true, out);
                self.absorb(snapshot, out);
                true
            }
            Err(error) => {
                self.read_failed(&error, now, out);
                false
            }
        }
    }

    /// Whether udisks' name changed hands since the last look.
    fn take_restarted(&self) -> bool {
        self.link
            .as_ref()
            .is_some_and(|link| link.pump.take_restarted())
    }

    /// udisks came back at `now`: opens the recovery window, once a baseline
    /// exists (before it, the first answer is the baseline).
    fn came_back(&mut self, now: Instant) {
        if self.baseline.is_some() {
            self.recovering_until = Some(now + self.timing.recovery);
        }
    }

    /// A read failed at `now`: the next waits for the backoff, and udisks is
    /// unavailable when `error` says so.
    fn read_failed(&mut self, error: &BusError, now: Instant, out: &mut Out<'_>) {
        tracing::debug!(kind = error.kind(), "storage: udisks is not readable");
        self.backing_off = true;
        self.schedule.failed(now, self.timing);
        if error.unavailable() {
            self.publish_available(false, out);
        }
    }

    /// Publishes what changed in `snapshot`, keeps it, and mounts what was
    /// plugged in.
    fn absorb(&mut self, snapshot: Snapshot, out: &mut Out<'_>) {
        let now = Instant::now();
        let settle = self.timing.settle;
        let found = devices(&snapshot);
        let mut changes = diff(&self.devices, &found);
        // A drive announced while unlisted is gone when it leaves the tree
        // (its notice goes with it); one listed since is the diff's.
        self.unlisted.retain(|drive| {
            if found.iter().any(|d| &d.drive == drive) {
                return false;
            }
            // A reader or a tray stays in the tree once its card or disc is
            // out: the drive is here while a block of it holds media.
            let here = snapshot
                .blocks
                .iter()
                .any(|b| b.drive.as_ref() == Some(drive) && has_media(b));
            if !here {
                changes.push(Change::Gone(drive.clone()));
            }
            here
        });
        for change in &changes {
            match change {
                Change::Gone(drive) => {
                    self.news.remove(drive);
                }
                Change::Appeared(device) | Change::Changed(device) => {
                    if let Some(news) = self.news.get_mut(&device.drive) {
                        news.due = now + settle;
                    }
                }
            }
        }
        self.devices = found;
        if !changes.is_empty() {
            out.send(StorageEvent::Changes(changes));
            // Read by the loop, not here: a stuck filesystem must not hold
            // an eject between its unmounts and its power-off.
            self.usage_due = Some(now);
        }

        // A block that vanished or lost its media (a card pulled from its
        // reader, a disc from its tray) is forgotten: what comes next under
        // its name is new.
        let present: BTreeSet<BlockId> = snapshot
            .blocks
            .iter()
            .filter(|b| has_media(b))
            .map(|b| b.id.clone())
            .collect();
        // While udisks comes back its answers may be partial: nothing is
        // forgotten, and the tree is read again when the window ends.
        self.recovering_until = self.recovering_until.filter(|end| now < *end);
        if let Some(end) = self.recovering_until {
            self.schedule.next = self.schedule.next.min(end);
        } else {
            self.mounted_once.retain(|block| present.contains(block));
            self.seen.retain(|block| present.contains(block));
        }
        let Some((start, baseline)) = self.baseline.as_mut() else {
            self.baseline = Some((present.clone(), Baseline::new(&snapshot)));
            self.seen = present;
            self.snapshot = snapshot;
            return;
        };
        if self.recovering_until.is_some() {
            // What shows up then is taken as present at the first read: never
            // mounted, never announced.
            start.extend(present.iter().cloned());
            self.seen.extend(present);
        } else {
            // A block of the first read that vanished or lost its media is
            // forgotten: a device plugged in later under its name is new.
            start.retain(|block| present.contains(block));
        }
        // The baseline of this read: the blocks of the start set it lists.
        let kept = Snapshot {
            drives: Vec::new(),
            blocks: snapshot
                .blocks
                .iter()
                .filter(|b| start.contains(&b.id))
                .cloned()
                .collect(),
        };
        *baseline = Baseline::new(&kept);

        // A volume seen mounted, by the shell or anyone else, is never the
        // shell's to mount again (after an unmount by hand, or an eject).
        self.mounted_once.extend(
            self.devices
                .iter()
                .flat_map(|device| &device.volumes)
                .filter(|volume| matches!(volume.state, FsState::Mounted(_)))
                .map(|volume| volume.block.clone()),
        );
        // Nor is anything of a drive being ejected, whatever appears on it
        // while the eject runs.
        if let Some(ejecting) = &self.ejecting {
            self.mounted_once.extend(
                snapshot
                    .blocks
                    .iter()
                    .filter(|b| b.drive.as_ref() == Some(ejecting))
                    .map(|b| b.id.clone()),
            );
        }
        let held = self.hold.load(Ordering::Acquire);
        let mut mounts = Vec::new();
        for block in &snapshot.blocks {
            let Some(drive) = block
                .drive
                .as_ref()
                .and_then(|id| snapshot.drives.iter().find(|d| &d.id == id))
            else {
                continue;
            };
            if has_media(block)
                && self.seen.insert(block.id.clone())
                && baseline.is_new(&block.id)
                && self.ejecting.as_ref() != Some(&drive.id)
            {
                let news = self
                    .news
                    .entry(drive.id.clone())
                    .or_insert_with(|| News::new(now + settle));
                news.due = now + settle;
                news.encrypted |= counted(drive, block) && block.id_type == CRYPTO_TYPE;
            }
            // Held: not marked, so the read at the release finds it again.
            if !held && mountable_on_plug(baseline, &self.mounted_once, drive, block) {
                mounts.push((drive.id.clone(), block.id.clone()));
            }
        }
        self.snapshot = snapshot;
        for (drive, block) in mounts {
            self.mount(&drive, &block);
        }
    }

    /// `Filesystem.Mount` of `block`, once, whatever it answers.
    fn mount(&mut self, drive: &DriveId, block: &BlockId) {
        self.mounted_once.insert(block.clone());
        let result = self.writes().and_then(|connection| {
            call::<_, String>(
                connection,
                Start::Never,
                block.as_str(),
                FILESYSTEM_INTERFACE,
                "Mount",
                &(no_options(),),
            )
        });
        let now = Instant::now();
        let news = self
            .news
            .entry(drive.clone())
            .or_insert_with(|| News::new(now));
        news.due = now + self.timing.settle;
        match result {
            // The mount points are read from the tree, not this reply.
            Ok(_) => {
                news.asked.insert(block.clone());
            }
            Err(error) => {
                tracing::debug!(kind = error.kind(), "storage: a mount failed");
                match error.mount_error() {
                    // Someone else mounted it first: nothing to tell.
                    MountError::AlreadyMounted => {}
                    other => {
                        // A failure, unless the read at the announcement
                        // shows the block mounted (a late success).
                        news.asked.insert(block.clone());
                        news.failed.get_or_insert(other);
                    }
                }
                self.note(&error);
            }
        }
        // Read again at once, so the next `Changes` shows the mount points.
        self.schedule.next = now;
    }

    /// Announces each drive whose news settled, after a fresh read (a block
    /// must still be without a filesystem `settle` later).
    fn settle(&mut self, out: &mut Out<'_>) {
        // While held, udisks is away, or a read just failed, the news wait;
        // the backoff paces the reads.
        let now = Instant::now();
        if self.held()
            || self.available != Some(true)
            || (self.backing_off && !self.schedule.due(now))
            || !self.news.values().any(|n| n.due <= now)
        {
            return;
        }
        if !self.refresh(out) {
            return;
        }
        let now = Instant::now();
        let due: Vec<DriveId> = self
            .news
            .iter()
            .filter(|(_, news)| news.due <= now)
            .map(|(drive, _)| drive.clone())
            .collect();
        for drive in due {
            if let Some(news) = self.news.remove(&drive) {
                if let Some(event) = self.verdict(&drive, &news) {
                    if !self.devices.iter().any(|d| d.drive == drive) {
                        self.unlisted.insert(drive.clone());
                    }
                    out.send(event);
                }
            }
        }
    }

    fn verdict(&self, drive: &DriveId, news: &News) -> Option<StorageEvent> {
        let raw = self.snapshot.drives.iter().find(|d| &d.id == drive)?;
        let mount_points: Vec<PathBuf> = self
            .devices
            .iter()
            .filter(|device| &device.drive == drive)
            .flat_map(|device| &device.volumes)
            .filter(|volume| news.asked.contains(&volume.block))
            .filter_map(|volume| match &volume.state {
                FsState::Mounted(points) => Some(points.iter().cloned()),
                _ => None,
            })
            .flatten()
            .collect();
        if !mount_points.is_empty() {
            return Some(StorageEvent::Mounted {
                drive: drive.clone(),
                mount_points,
            });
        }
        if let Some(error) = news.failed {
            return Some(StorageEvent::MountFailed {
                drive: drive.clone(),
                error,
            });
        }
        if news.encrypted {
            return Some(StorageEvent::EncryptedFound {
                drive: drive.clone(),
            });
        }
        let start = self.baseline.as_ref().map(|(start, _)| start);
        let unrecognized = self.snapshot.blocks.iter().any(|block| {
            unreadable(raw, block) && start.is_none_or(|start| !start.contains(&block.id))
        });
        unrecognized.then(|| StorageEvent::Unrecognized {
            drive: drive.clone(),
        })
    }

    /// Runs the eject of `drive`. `between` is called after each unmount
    /// that succeeded (a seam for the tests; the loop passes a no-op). From
    /// the first read on, nothing of the drive is mounted by the shell.
    fn eject(&mut self, drive: &DriveId, out: &mut Out<'_>, between: &mut dyn FnMut(&EjectStep)) {
        self.ejecting = Some(drive.clone());
        // A plug announcement still settling would overwrite the eject's
        // notice with a mount's.
        self.news.remove(drive);
        self.eject_steps(drive, out, between);
        self.ejecting = None;
    }

    fn eject_steps(
        &mut self,
        drive: &DriveId,
        out: &mut Out<'_>,
        between: &mut dyn FnMut(&EjectStep),
    ) {
        let snapshot = match self.read() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                tracing::debug!(kind = error.kind(), "storage: no tree to eject from");
                out.send(StorageEvent::EjectFailed {
                    drive: drive.clone(),
                    error: EjectError::Failed,
                });
                return;
            }
        };
        let device = devices(&snapshot).into_iter().find(|d| &d.drive == drive);
        self.absorb(snapshot, out);
        let Some(device) = device else {
            out.send(StorageEvent::EjectFailed {
                drive: drive.clone(),
                error: EjectError::Gone,
            });
            return;
        };
        // Nothing of a drive being ejected is mounted by the shell again.
        self.mounted_once
            .extend(device.volumes.iter().map(|v| v.block.clone()));
        out.send(StorageEvent::Ejecting(drive.clone()));

        let plan = eject_plan(&device);
        let mut last = EjectStep::Done;
        for step in plan {
            match &step {
                EjectStep::Unmount(block) => {
                    let result = self.writes().and_then(|connection| {
                        call::<_, ()>(
                            connection,
                            Start::Never,
                            block.as_str(),
                            FILESYSTEM_INTERFACE,
                            "Unmount",
                            &(no_options(),),
                        )
                    });
                    if let Err(error) = result {
                        self.fail(drive, &error, out);
                        return;
                    }
                    between(&step);
                }
                EjectStep::PowerOff(_) | EjectStep::Eject(_) | EjectStep::Done => last = step,
            }
        }

        // Power is allowed only by a fresh read that shows nothing mounted,
        // taken in after it: no read or mount comes between the verdict
        // and the call.
        let snapshot = match self.read() {
            Ok(snapshot) => snapshot,
            Err(error) => {
                self.fail(drive, &error, out);
                return;
            }
        };
        self.absorb(snapshot, out);
        let verdict = match self.devices.iter().find(|d| &d.drive == drive) {
            None => Some(EjectError::Gone),
            Some(device) if !power_allowed(device) => Some(EjectError::Busy),
            Some(_) => None,
        };
        if let Some(error) = verdict {
            out.send(StorageEvent::EjectFailed {
                drive: drive.clone(),
                error,
            });
            return;
        }

        let method = match &last {
            EjectStep::PowerOff(_) => Some("PowerOff"),
            EjectStep::Eject(_) => Some("Eject"),
            EjectStep::Unmount(_) | EjectStep::Done => None,
        };
        if let Some(method) = method {
            let result = self.writes().and_then(|connection| {
                call::<_, ()>(
                    connection,
                    Start::Never,
                    drive.as_str(),
                    DRIVE_INTERFACE,
                    method,
                    &(no_options(),),
                )
            });
            if let Err(error) = result {
                self.fail(drive, &error, out);
                return;
            }
        }
        // `Ejected` first, so the loop still knows the device it names.
        out.send(StorageEvent::Ejected(drive.clone()));
        self.refresh(out);
    }

    /// Ends an eject on `error`: [`EjectError::Gone`] when the drive is no
    /// longer in the tree, whatever the step said.
    fn fail(&mut self, drive: &DriveId, error: &BusError, out: &mut Out<'_>) {
        tracing::debug!(kind = error.kind(), "storage: an eject step failed");
        self.note(error);
        let kind = error.eject_error();
        match self.read() {
            Ok(snapshot) => {
                let gone = !devices(&snapshot).iter().any(|d| &d.drive == drive);
                out.send(StorageEvent::EjectFailed {
                    drive: drive.clone(),
                    error: if gone { EjectError::Gone } else { kind },
                });
                self.absorb(snapshot, out);
            }
            Err(_) => out.send(StorageEvent::EjectFailed {
                drive: drive.clone(),
                error: kind,
            }),
        }
    }

    /// Reads the usage of the mounted devices and publishes it when it
    /// changed; it is read again [`Timing::usage_poll`] later while any is
    /// mounted.
    fn update_usage(&mut self, now: Instant, out: &mut Out<'_>) {
        let read = Arc::clone(&self.read_usage);
        let usage = super::usage_map(&self.devices, |path| read(path));
        let mounted = self.devices.iter().any(|d| !power_allowed(d));
        self.usage_due = mounted.then(|| now + self.timing.usage_poll);
        if usage != self.usage {
            self.usage.clone_from(&usage);
            out.send(StorageEvent::Usage(usage));
        }
    }

    /// Whether a signal came, or the pump ended (the link is then dropped
    /// and read again at once). udisks' name changing hands is left for
    /// [`State::read`], which opens the recovery window.
    fn woken(&mut self) -> bool {
        let Some(link) = &self.link else {
            return false;
        };
        if link.pump.has_ended() {
            self.link = None;
            return true;
        }
        link.pump.take_dirty()
    }
}

fn run(
    mut state: State,
    queue: &Receiver<StorageCommand>,
    shutdown: &AtomicBool,
    publish: &mut dyn FnMut(StorageEvent) -> bool,
) {
    let mut out = Out {
        publish,
        open: true,
    };
    let mut held = state.held();
    state.refresh(&mut out);
    loop {
        if shutdown.load(Ordering::Acquire) || !out.open {
            return;
        }
        match queue.recv_timeout(TICK) {
            Ok(first) => {
                let batch: Vec<StorageCommand> = std::iter::once(first)
                    .chain(queue.try_iter().take(COMMAND_QUEUE))
                    .collect();
                for command in batch {
                    if shutdown.load(Ordering::Acquire) || !out.open {
                        return;
                    }
                    match command {
                        StorageCommand::Eject(drive) => {
                            state.eject(&drive, &mut out, &mut |_| {});
                        }
                    }
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // At the release, read at once: what was plugged in while held
        // is mounted now, by the same rules.
        let released = std::mem::replace(&mut held, state.held()) && !held;
        let woken = state.woken();
        if released || woken || state.schedule.due(Instant::now()) {
            state.refresh(&mut out);
        }
        state.settle(&mut out);
        let now = Instant::now();
        if state.usage_due.is_some_and(|due| now >= due) {
            state.update_usage(now, &mut out);
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_fake_system::{FakeDrive, FakeError, FakeSystem, FakeVolume, Services};
    use celestina_shell::storage::Kind;

    use crate::storage::view::{Usage, UsageMap};

    const FAST: Timing = Timing {
        safety_poll: Duration::from_secs(30),
        settle: Duration::from_millis(150),
        retry_start: Duration::from_millis(40),
        retry_max: Duration::from_millis(160),
        write_timeout: Duration::from_secs(1),
        usage_poll: Duration::from_secs(30),
        recovery: Duration::from_millis(150),
    };
    const WAIT: Duration = Duration::from_secs(5);
    const JOIN_WAIT: Duration = Duration::from_secs(2);
    const BUSY: &str = "org.freedesktop.UDisks2.Error.DeviceBusy";

    struct Running {
        provider: StorageProvider,
        worker: Worker,
        events: Receiver<StorageEvent>,
    }

    /// The bus address without its `guid=` part (a restarted daemon at the
    /// same socket has a new guid).
    fn plain(address: &str) -> String {
        address.split(',').next().unwrap_or(address).to_owned()
    }

    fn start_on(system: &FakeSystem, timing: Timing) -> Running {
        start_at(Bus::Address(plain(system.address())), timing)
    }

    fn start_at(bus: Bus, timing: Timing) -> Running {
        start_reading(bus, timing, Arc::new(|_: &Path| None))
    }

    fn start_reading(bus: Bus, timing: Timing, read_usage: UsageReader) -> Running {
        start_holding(bus, timing, read_usage, Arc::new(AtomicBool::new(false)))
    }

    fn start_holding(
        bus: Bus,
        timing: Timing,
        read_usage: UsageReader,
        hold: Arc<AtomicBool>,
    ) -> Running {
        let shutdown = Arc::new(AtomicBool::new(false));
        let (tx, events) = mpsc::channel();
        let (provider, worker) =
            spawn_with(bus, timing, read_usage, &shutdown, hold, move |event| {
                tx.send(event).is_ok()
            })
            .expect("the thread");
        Running {
            provider,
            worker,
            events,
        }
    }

    fn fake(name: &str, services: Services) -> Option<FakeSystem> {
        match FakeSystem::start(name, services) {
            Ok(system) => Some(system),
            Err(FakeError::DaemonMissing) => {
                eprintln!("dbus-daemon is not installed: the storage worker test is skipped");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    fn next(running: &Running) -> StorageEvent {
        running.events.recv_timeout(WAIT).expect("an event")
    }

    /// The next event satisfying `wanted`, skipping others; every event seen
    /// on the way is kept in `seen`.
    fn until_in(
        running: &Running,
        seen: &mut Vec<StorageEvent>,
        wanted: impl Fn(&StorageEvent) -> bool,
    ) -> StorageEvent {
        loop {
            let event = next(running);
            seen.push(event.clone());
            if wanted(&event) {
                return event;
            }
        }
    }

    fn until(running: &Running, wanted: impl Fn(&StorageEvent) -> bool) -> StorageEvent {
        until_in(running, &mut Vec::new(), wanted)
    }

    /// Every event within `wait`.
    fn drain(running: &Running, wait: Duration) -> Vec<StorageEvent> {
        let deadline = Instant::now() + wait;
        let mut seen = Vec::new();
        while let Some(left) = deadline.checked_duration_since(Instant::now()) {
            match running.events.recv_timeout(left) {
                Ok(event) => seen.push(event),
                Err(_) => break,
            }
        }
        seen
    }

    fn stop(running: Running) {
        assert!(running.worker.join_within(JOIN_WAIT));
    }

    fn drive_id(name: &str) -> DriveId {
        DriveId::new(&format!("/org/freedesktop/UDisks2/drives/{name}")).expect("a drive path")
    }

    fn block_id(name: &str) -> BlockId {
        BlockId::new(&format!("/org/freedesktop/UDisks2/block_devices/{name}"))
            .expect("a block path")
    }

    fn is_available(event: &StorageEvent) -> bool {
        matches!(event, StorageEvent::Available(true))
    }

    fn appeared(drive: &DriveId) -> impl Fn(&StorageEvent) -> bool + '_ {
        move |event| {
            matches!(event, StorageEvent::Changes(changes)
                if changes.iter().any(|c| matches!(c, Change::Appeared(d) if &d.drive == drive)))
        }
    }

    fn gone(drive: &DriveId) -> impl Fn(&StorageEvent) -> bool + '_ {
        move |event| {
            matches!(event, StorageEvent::Changes(changes)
                if changes.iter().any(|c| c == &Change::Gone(drive.clone())))
        }
    }

    fn volume(name: &'static str, label: &'static str) -> FakeVolume {
        FakeVolume {
            name,
            label,
            id_type: "vfat",
            size: 8_000_000_000,
            hint_auto: true,
            configured: false,
            mounted_at: None,
            filesystem_interface: true,
        }
    }

    /// A USB disk `sdd` with two volumes mounted by someone else.
    fn two_volume_disk() -> FakeDrive {
        FakeDrive {
            name: "sdd",
            vendor: "WD",
            model: "Elements",
            size: 16_000_000_000,
            volumes: vec![
                FakeVolume {
                    mounted_at: Some("/run/media/fake/A"),
                    ..volume("sdd1", "A")
                },
                FakeVolume {
                    mounted_at: Some("/run/media/fake/B"),
                    ..volume("sdd2", "B")
                },
            ],
            ..FakeDrive::usb_stick()
        }
    }

    /// A worker on `system` whose first read is done.
    fn started(system: &FakeSystem) -> Running {
        let running = start_on(system, FAST);
        until(&running, is_available);
        running
    }

    // ------------------------------------------------------------ the pump

    #[test]
    fn shutdown_is_seen_within_a_bound_with_no_signals() {
        let Some(system) = fake("st-stop", Services::with_udisks()) else {
            return;
        };
        let slow = Timing {
            safety_poll: Duration::from_secs(60),
            ..FAST
        };
        let running = start_on(&system, slow);
        until(&running, is_available);
        let began = Instant::now();
        stop(running);
        assert!(began.elapsed() < JOIN_WAIT);
    }

    #[test]
    fn the_signal_pump_ends_when_its_connection_closes() {
        // The spike of decision 6: a blocking `MessageIterator` on a quiet
        // bus is ended by closing its connection, within the pump's bound.
        let Some(system) = fake("st-pump", Services::with_udisks()) else {
            return;
        };
        let mut pump = Pump::start(&Bus::Address(plain(system.address()))).expect("a pump");
        std::thread::sleep(Duration::from_millis(100));
        assert!(!pump.has_ended());
        let began = Instant::now();
        assert!(pump.stop(), "the pump thread ended");
        assert!(began.elapsed() < PUMP_JOIN);
    }

    #[test]
    fn a_signal_wakes_the_worker_long_before_the_safety_poll() {
        let Some(system) = fake("st-wake", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let began = Instant::now();
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        until(&running, appeared(&drive_id("sdc")));
        assert!(began.elapsed() < Duration::from_secs(2));
        stop(running);
    }

    // ------------------------------------------------------------ mounting

    #[test]
    fn devices_present_at_start_are_not_mounted() {
        let Some(system) = fake("st-start", Services::with_udisks()) else {
            return;
        };
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        system
            .udisks_add_drive(FakeDrive::internal_nvme())
            .expect("a disk");
        let running = start_on(&system, FAST);
        let first = until(&running, |e| matches!(e, StorageEvent::Changes(_)));
        let StorageEvent::Changes(changes) = first else {
            unreachable!()
        };
        assert_eq!(changes.len(), 1, "only the stick counts");
        assert!(matches!(&changes[0], Change::Appeared(d) if d.drive == drive_id("sdc")));
        let later = drain(&running, FAST.settle * 4);
        assert!(later
            .iter()
            .all(|e| !matches!(e, StorageEvent::Mounted { .. })));
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        stop(running);
    }

    #[test]
    fn a_stick_plugged_later_is_mounted_as_the_user_and_announced() {
        let Some(system) = fake("st-plug", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        let sdc = drive_id("sdc");
        until(&running, appeared(&sdc));
        let mounted = until(&running, |e| matches!(e, StorageEvent::Mounted { .. }));
        assert_eq!(
            mounted,
            StorageEvent::Mounted {
                drive: sdc.clone(),
                mount_points: vec![PathBuf::from("/run/media/fake/STICK")],
            }
        );
        assert_eq!(system.calls().all(), ["UDisks2.Mount sdc1"]);
        let later = drain(&running, FAST.settle * 4);
        assert!(later
            .iter()
            .all(|e| !matches!(e, StorageEvent::Mounted { .. })));
        assert_eq!(system.calls().count("UDisks2.Mount"), 1);
        stop(running);
    }

    #[test]
    fn filesystem_added_later_mounts_once() {
        let Some(system) = fake("st-late", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let mut stick = FakeDrive::usb_stick();
        stick.volumes[0].filesystem_interface = false;
        system.udisks_add_drive(stick).expect("a stick");
        until(&running, appeared(&drive_id("sdc")));
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        system
            .udisks_add_filesystem_later("sdc1")
            .expect("a filesystem");
        let mut seen = Vec::new();
        until_in(&running, &mut seen, |e| {
            matches!(e, StorageEvent::Mounted { .. })
        });
        seen.extend(drain(&running, FAST.settle * 4));
        assert_eq!(system.calls().count("UDisks2.Mount"), 1);
        assert!(seen
            .iter()
            .all(|e| !matches!(e, StorageEvent::Unrecognized { .. })));
        stop(running);
    }

    #[test]
    fn already_mounted_block_is_not_mounted_again() {
        let Some(system) = fake("st-mounted", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let mut stick = FakeDrive::usb_stick();
        stick.volumes[0].mounted_at = Some("/media/elsewhere");
        system.udisks_add_drive(stick).expect("a stick");
        let mut seen = Vec::new();
        let StorageEvent::Changes(changes) =
            until_in(&running, &mut seen, appeared(&drive_id("sdc")))
        else {
            unreachable!()
        };
        let Some(Change::Appeared(device)) = changes.first() else {
            panic!("an appeared device");
        };
        assert_eq!(
            device.volumes[0].state,
            FsState::Mounted(vec![PathBuf::from("/media/elsewhere")])
        );
        seen.extend(drain(&running, FAST.settle * 4));
        assert!(seen
            .iter()
            .all(|e| !matches!(e, StorageEvent::Mounted { .. })));
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        stop(running);
    }

    #[test]
    fn configured_blocks_are_listed_but_never_mounted() {
        let Some(system) = fake("st-fstab", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let mut stick = FakeDrive::usb_stick();
        stick.volumes[0].configured = true;
        system.udisks_add_drive(stick).expect("a stick");
        let seen = drain(&running, FAST.settle * 5);
        assert!(
            seen.iter().any(|e| matches!(e, StorageEvent::Changes(_))),
            "an fstab disk is listed: {seen:?}"
        );
        assert!(
            seen.iter().all(|e| !matches!(
                e,
                StorageEvent::Mounted { .. } | StorageEvent::Unrecognized { .. }
            )),
            "{seen:?}"
        );
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        stop(running);
    }

    #[test]
    fn an_unreadable_block_is_announced_unrecognized() {
        let Some(system) = fake("st-unread", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let mut stick = FakeDrive::usb_stick();
        stick.volumes[0].id_type = "";
        stick.volumes[0].filesystem_interface = false;
        system.udisks_add_drive(stick).expect("a stick");
        let began = Instant::now();
        let event = until(&running, |e| matches!(e, StorageEvent::Unrecognized { .. }));
        assert!(began.elapsed() >= FAST.settle);
        assert_eq!(
            event,
            StorageEvent::Unrecognized {
                drive: drive_id("sdc")
            }
        );
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        stop(running);
    }

    #[test]
    fn an_unlisted_drive_announced_then_pulled_out_is_gone() {
        let Some(system) = fake("st-unlisted", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let mut stick = FakeDrive::usb_stick();
        stick.volumes[0].id_type = "";
        stick.volumes[0].filesystem_interface = false;
        system.udisks_add_drive(stick).expect("a stick");
        let sdc = drive_id("sdc");
        until(&running, |e| matches!(e, StorageEvent::Unrecognized { .. }));
        system.udisks_remove_drive("sdc").expect("pulled out");
        until(&running, gone(&sdc));
        stop(running);
    }

    #[test]
    fn mount_not_supported_is_unrecognized_and_other_errors_fail() {
        let Some(system) = fake("st-mountfail", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let sdc = drive_id("sdc");
        system.udisks_script_mount_error("sdc1", "org.freedesktop.UDisks2.Error.NotSupported");
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        assert_eq!(
            until(&running, |e| matches!(e, StorageEvent::MountFailed { .. })),
            StorageEvent::MountFailed {
                drive: sdc.clone(),
                error: MountError::Unrecognized
            }
        );
        // Pulled out and plugged in again: new again, mounted again.
        system.udisks_remove_drive("sdc").expect("removed");
        until(&running, gone(&sdc));
        system.udisks_script_mount_error("sdc1", "org.freedesktop.UDisks2.Error.Failed");
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        assert_eq!(
            until(&running, |e| matches!(e, StorageEvent::MountFailed { .. })),
            StorageEvent::MountFailed {
                drive: sdc,
                error: MountError::Failed
            }
        );
        assert_eq!(system.calls().count("UDisks2.Mount"), 2);
        stop(running);
    }

    #[test]
    fn an_encrypted_block_is_announced_and_never_unlocked() {
        let Some(system) = fake("st-luks", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let mut stick = FakeDrive::usb_stick();
        stick.volumes[0].id_type = "crypto_LUKS";
        stick.volumes[0].filesystem_interface = false;
        system.udisks_add_drive(stick).expect("a stick");
        let mut seen = Vec::new();
        until_in(&running, &mut seen, |e| {
            matches!(e, StorageEvent::EncryptedFound { .. })
        });
        seen.extend(drain(&running, FAST.settle * 3));
        assert!(seen.contains(&StorageEvent::EncryptedFound {
            drive: drive_id("sdc")
        }));
        assert!(seen
            .iter()
            .all(|e| !matches!(e, StorageEvent::Unrecognized { .. })));
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        assert_eq!(system.calls().count("UDisks2.Unlock"), 0);
        assert_eq!(system.calls().all(), Vec::<String>::new());
        stop(running);
    }

    // ------------------------------------------------------------ the hold

    /// A worker on `system` that starts with its mounts held (the session
    /// locked), its first read done.
    fn started_held(system: &FakeSystem) -> (Running, Arc<AtomicBool>) {
        let hold = Arc::new(AtomicBool::new(true));
        let running = start_holding(
            Bus::Address(plain(system.address())),
            FAST,
            Arc::new(|_: &Path| None),
            Arc::clone(&hold),
        );
        until(&running, is_available);
        (running, hold)
    }

    fn announcement(event: &StorageEvent) -> bool {
        matches!(
            event,
            StorageEvent::Mounted { .. }
                | StorageEvent::MountFailed { .. }
                | StorageEvent::Unrecognized { .. }
                | StorageEvent::EncryptedFound { .. }
        )
    }

    #[test]
    fn a_stick_plugged_while_held_is_mounted_only_once_released() {
        let Some(system) = fake("st-hold", Services::with_udisks()) else {
            return;
        };
        let (running, hold) = started_held(&system);
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        let sdc = drive_id("sdc");
        // The device is listed while held; nothing is mounted or announced.
        until(&running, appeared(&sdc));
        let held = drain(&running, FAST.settle * 4);
        assert!(held.iter().all(|e| !announcement(e)), "{held:?}");
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);

        hold.store(false, Ordering::Release);
        let mounted = until(&running, |e| matches!(e, StorageEvent::Mounted { .. }));
        assert_eq!(
            mounted,
            StorageEvent::Mounted {
                drive: sdc,
                mount_points: vec![PathBuf::from("/run/media/fake/STICK")],
            }
        );
        assert_eq!(system.calls().all(), ["UDisks2.Mount sdc1"]);
        stop(running);
    }

    #[test]
    fn a_stick_pulled_out_while_held_is_never_mounted() {
        let Some(system) = fake("st-hold-gone", Services::with_udisks()) else {
            return;
        };
        let (running, hold) = started_held(&system);
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        let sdc = drive_id("sdc");
        until(&running, appeared(&sdc));
        let held = drain(&running, FAST.settle * 2);
        assert!(held.iter().all(|e| !announcement(e)), "{held:?}");
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        system.udisks_remove_drive("sdc").expect("removed");
        until(&running, gone(&sdc));
        hold.store(false, Ordering::Release);
        let after = drain(&running, FAST.settle * 4);
        assert!(after.iter().all(|e| !announcement(e)), "{after:?}");
        assert_eq!(system.calls().all(), Vec::<String>::new());
        stop(running);
    }

    #[test]
    fn an_encrypted_notice_waits_for_the_release() {
        let Some(system) = fake("st-hold-luks", Services::with_udisks()) else {
            return;
        };
        let (running, hold) = started_held(&system);
        let mut stick = FakeDrive::usb_stick();
        stick.volumes[0].id_type = "crypto_LUKS";
        stick.volumes[0].filesystem_interface = false;
        system.udisks_add_drive(stick).expect("a stick");
        until(&running, appeared(&drive_id("sdc")));
        let held = drain(&running, FAST.settle * 4);
        assert!(held.iter().all(|e| !announcement(e)), "{held:?}");
        hold.store(false, Ordering::Release);
        assert_eq!(
            until(&running, announcement),
            StorageEvent::EncryptedFound {
                drive: drive_id("sdc")
            }
        );
        assert_eq!(system.calls().all(), Vec::<String>::new());
        stop(running);
    }

    #[test]
    fn the_baseline_is_not_mounted_at_the_release() {
        let Some(system) = fake("st-hold-base", Services::with_udisks()) else {
            return;
        };
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        let (running, hold) = started_held(&system);
        hold.store(false, Ordering::Release);
        let after = drain(&running, FAST.settle * 4);
        assert!(after.iter().all(|e| !announcement(e)), "{after:?}");
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        stop(running);
    }

    // ------------------------------------------------------------ ejecting

    #[test]
    fn eject_unmounts_every_volume_then_powers_off() {
        let Some(system) = fake("st-eject", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let sdd = drive_id("sdd");
        system.udisks_add_drive(two_volume_disk()).expect("a disk");
        until(&running, appeared(&sdd));
        running
            .provider
            .request(StorageCommand::Eject(sdd.clone()))
            .expect("queued");
        let mut seen = Vec::new();
        until_in(&running, &mut seen, gone(&sdd));
        let ejecting = seen
            .iter()
            .position(|e| e == &StorageEvent::Ejecting(sdd.clone()))
            .expect("ejecting");
        let ejected = seen
            .iter()
            .position(|e| e == &StorageEvent::Ejected(sdd.clone()))
            .expect("ejected");
        assert!(ejecting < ejected);
        assert_eq!(
            system.calls().all(),
            [
                "UDisks2.Unmount sdd1",
                "UDisks2.Unmount sdd2",
                "UDisks2.PowerOff sdd"
            ]
        );
        stop(running);
    }

    #[test]
    fn busy_unmount_never_powers_off() {
        let Some(system) = fake("st-busy", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let sdd = drive_id("sdd");
        system.udisks_add_drive(two_volume_disk()).expect("a disk");
        until(&running, appeared(&sdd));
        system.udisks_script_unmount_error("sdd2", BUSY);
        running
            .provider
            .request(StorageCommand::Eject(sdd.clone()))
            .expect("queued");
        let mut seen = Vec::new();
        let failed = until_in(&running, &mut seen, |e| {
            matches!(e, StorageEvent::EjectFailed { .. })
        });
        assert_eq!(
            failed,
            StorageEvent::EjectFailed {
                drive: sdd,
                error: EjectError::Busy
            }
        );
        seen.extend(drain(&running, FAST.settle * 3));
        assert!(seen.iter().all(|e| !matches!(e, StorageEvent::Ejected(_))));
        assert_eq!(system.calls().count("UDisks2.PowerOff"), 0);
        assert_eq!(
            system.calls().all(),
            ["UDisks2.Unmount sdd1", "UDisks2.Unmount sdd2"]
        );
        assert!(
            system.udisks_mount_points("sdd1").is_empty(),
            "a stays unmounted"
        );
        assert_eq!(system.udisks_mount_points("sdd2").len(), 1);
        assert_eq!(system.calls().count("UDisks2.Mount"), 0, "never remounted");
        stop(running);
    }

    #[test]
    fn optical_drives_are_ejected_not_powered_off() {
        let Some(system) = fake("st-optical", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let sr = drive_id("sr0");
        system
            .udisks_add_drive(FakeDrive {
                name: "sr0",
                optical: true,
                ejectable: true,
                size: 700_000_000,
                volumes: vec![FakeVolume {
                    id_type: "iso9660",
                    mounted_at: Some("/run/media/fake/CD"),
                    ..volume("sr0p1", "CD")
                }],
                ..FakeDrive::usb_stick()
            })
            .expect("a drive");
        let StorageEvent::Changes(changes) = until(&running, appeared(&sr)) else {
            unreachable!()
        };
        assert!(matches!(&changes[0], Change::Appeared(d) if d.kind == Kind::Optical));
        running
            .provider
            .request(StorageCommand::Eject(sr.clone()))
            .expect("queued");
        until(&running, |e| e == &StorageEvent::Ejected(sr.clone()));
        assert_eq!(
            system.calls().all(),
            ["UDisks2.Unmount sr0p1", "UDisks2.Eject sr0"]
        );
        stop(running);
    }

    #[test]
    fn a_drive_that_cannot_power_off_ends_after_the_unmounts() {
        let Some(system) = fake("st-reader", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let reader = drive_id("sdc");
        let mut stick = FakeDrive::usb_stick();
        stick.can_power_off = false;
        stick.volumes[0].mounted_at = Some("/run/media/fake/STICK");
        system.udisks_add_drive(stick).expect("a reader");
        until(&running, appeared(&reader));
        running
            .provider
            .request(StorageCommand::Eject(reader.clone()))
            .expect("queued");
        until(&running, |e| e == &StorageEvent::Ejected(reader.clone()));
        assert_eq!(system.calls().all(), ["UDisks2.Unmount sdc1"]);
        stop(running);
    }

    #[test]
    fn drive_removed_during_eject_ends_the_eject() {
        let Some(system) = fake("st-pulled", Services::with_udisks()) else {
            return;
        };
        let sdd = drive_id("sdd");
        let mut state = State::new(Bus::Address(plain(system.address())), FAST, Instant::now());
        let mut events = Vec::new();
        let mut publish = |event| {
            events.push(event);
            true
        };
        {
            let mut out = Out {
                publish: &mut publish,
                open: true,
            };
            assert!(state.refresh(&mut out));
            system.udisks_add_drive(two_volume_disk()).expect("a disk");
            assert!(state.refresh(&mut out));
            // Pulled out right after the first unmount.
            state.eject(&sdd, &mut out, &mut |step| {
                if step == &EjectStep::Unmount(block_id("sdd1")) {
                    system.udisks_remove_drive("sdd").expect("removed");
                }
            });
        }
        assert!(events.contains(&StorageEvent::Ejecting(sdd.clone())));
        assert!(!events.contains(&StorageEvent::Ejected(sdd.clone())));
        assert!(events.contains(&StorageEvent::EjectFailed {
            drive: sdd.clone(),
            error: EjectError::Gone
        }));
        assert!(events.iter().any(gone(&sdd)));
        assert_eq!(system.calls().count("UDisks2.PowerOff"), 0);
    }

    #[test]
    fn a_block_probed_during_an_eject_is_never_mounted() {
        let Some(system) = fake("st-probe", Services::with_udisks()) else {
            return;
        };
        let sdd = drive_id("sdd");
        let mut disk = two_volume_disk();
        // The second volume is still being probed: no filesystem yet.
        disk.volumes[1].mounted_at = None;
        disk.volumes[1].filesystem_interface = false;
        let mut state = State::new(Bus::Address(plain(system.address())), FAST, Instant::now());
        let mut events = Vec::new();
        let mut publish = |event| {
            events.push(event);
            true
        };
        {
            let mut out = Out {
                publish: &mut publish,
                open: true,
            };
            assert!(state.refresh(&mut out));
            system.udisks_add_drive(disk).expect("a disk");
            assert!(state.refresh(&mut out));
            // Its filesystem shows up just as the person asks to eject.
            system.udisks_add_filesystem_later("sdd2").expect("probed");
            state.eject(&sdd, &mut out, &mut |_| {});
        }
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        assert_eq!(
            system.calls().all(),
            ["UDisks2.Unmount sdd1", "UDisks2.PowerOff sdd"]
        );
        assert!(events.contains(&StorageEvent::Ejected(sdd.clone())));
        assert!(events
            .iter()
            .all(|e| !matches!(e, StorageEvent::EjectFailed { .. })));
    }

    // ------------------------------------------------------------ udisks back

    /// A recovery window long enough for a test's reads to fall inside it on
    /// a loaded machine.
    const BACK: Timing = Timing {
        recovery: Duration::from_secs(1),
        ..FAST
    };

    /// The events a `State` reading `system` published while `steps` ran.
    fn on_state(
        system: &FakeSystem,
        steps: impl FnOnce(&mut State, &mut Out<'_>),
    ) -> Vec<StorageEvent> {
        let mut state = State::new(Bus::Address(plain(system.address())), BACK, Instant::now());
        let mut events = Vec::new();
        {
            let mut publish = |event| {
                events.push(event);
                true
            };
            let mut out = Out {
                publish: &mut publish,
                open: true,
            };
            steps(&mut state, &mut out);
        }
        events
    }

    /// udisks came back without the stick present since the start, then
    /// found it; `came_back` makes the worker learn of the restart.
    fn stick_found_again(system: &FakeSystem, came_back: impl FnOnce(&mut State, &mut Out<'_>)) {
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        let events = on_state(system, |state, out| {
            assert!(state.refresh(out), "the baseline");
            came_back(state, out);
            // Its first answer does not list the stick yet.
            system.udisks_remove_drive("sdc").expect("not found yet");
            assert!(state.refresh(out));
            system
                .udisks_add_drive(FakeDrive::usb_stick())
                .expect("found");
            assert!(state.refresh(out));
            assert!(state.news.is_empty(), "nothing to announce");
            // Past the window it is still part of the baseline.
            std::thread::sleep(BACK.recovery);
            assert!(state.refresh(out));
            state.settle(out);
        });
        assert!(
            events.iter().any(appeared(&drive_id("sdc"))),
            "still listed: {events:?}"
        );
        assert_eq!(system.calls().count("UDisks2.Mount"), 0);
        assert!(events.iter().all(|e| !announcement(e)), "{events:?}");
    }

    #[test]
    fn a_partial_answer_after_udisks_returns_mounts_nothing() {
        let Some(system) = fake("st-back", Services::with_udisks()) else {
            return;
        };
        stick_found_again(&system, |state, out| {
            state.read_failed(&BusError::Absent, Instant::now(), out);
            assert_eq!(state.available, Some(false));
        });
    }

    #[test]
    fn a_restart_between_two_reads_mounts_nothing() {
        let Some(system) = fake("st-restart", Services::with_udisks()) else {
            return;
        };
        stick_found_again(&system, |state, _| {
            // Only the owner change tells: no read failed in between.
            let link = state.link.as_ref().expect("linked");
            link.pump.restarted.store(true, Ordering::Release);
            state.woken();
            assert_eq!(state.available, Some(true));
        });
    }

    #[test]
    fn a_read_outside_the_refresh_after_udisks_returns_mounts_nothing() {
        let Some(system) = fake("st-ejread", Services::with_udisks()) else {
            return;
        };
        stick_found_again(&system, |state, out| {
            state.read_failed(&BusError::Absent, Instant::now(), out);
            // An eject's read absorbs before any refresh publishes udisks
            // available again: the window is already open.
            let snapshot = state.read().expect("udisks answers");
            state.absorb(snapshot, out);
            assert!(state.recovering_until.is_some());
        });
    }

    #[test]
    fn a_restart_seen_before_a_failed_read_opens_the_window_at_the_next_answer() {
        let Some(system) = fake("st-pending", Services::with_udisks()) else {
            return;
        };
        stick_found_again(&system, |state, _| {
            // The read that took the change failed and dropped the link
            // with its pump: the change is kept by the state.
            state.restart_pending = true;
            state.link = None;
            assert_eq!(state.available, Some(true));
        });
    }

    #[test]
    fn a_stick_plugged_after_the_window_is_mounted() {
        let Some(system) = fake("st-after", Services::with_udisks()) else {
            return;
        };
        on_state(&system, |state, out| {
            assert!(state.refresh(out), "the baseline");
            state.read_failed(&BusError::Absent, Instant::now(), out);
            assert!(state.refresh(out), "udisks is back");
            std::thread::sleep(BACK.recovery);
            system
                .udisks_add_drive(FakeDrive::usb_stick())
                .expect("a stick");
            assert!(state.refresh(out));
        });
        assert_eq!(system.calls().all(), ["UDisks2.Mount sdc1"]);
    }

    #[test]
    fn a_block_absent_at_the_end_of_the_window_is_forgotten() {
        let Some(system) = fake("st-forgot", Services::with_udisks()) else {
            return;
        };
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        on_state(&system, |state, out| {
            assert!(state.refresh(out), "the baseline");
            state.read_failed(&BusError::Absent, Instant::now(), out);
            system.udisks_remove_drive("sdc").expect("pulled out");
            assert!(state.refresh(out), "udisks is back");
            std::thread::sleep(BACK.recovery);
            assert!(state.refresh(out), "still absent after the window");
            system
                .udisks_add_drive(FakeDrive::usb_stick())
                .expect("plugged in again");
            assert!(state.refresh(out));
        });
        assert_eq!(system.calls().all(), ["UDisks2.Mount sdc1"]);
    }

    #[test]
    fn eject_of_an_unknown_drive_is_refused_without_calls() {
        let Some(system) = fake("st-unknown", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let ghost = drive_id("sdz");
        running
            .provider
            .request(StorageCommand::Eject(ghost.clone()))
            .expect("queued");
        let mut seen = Vec::new();
        let failed = until_in(&running, &mut seen, |e| {
            matches!(e, StorageEvent::EjectFailed { .. })
        });
        assert_eq!(
            failed,
            StorageEvent::EjectFailed {
                drive: ghost,
                error: EjectError::Gone
            }
        );
        assert!(seen.iter().all(|e| !matches!(e, StorageEvent::Ejecting(_))));
        assert_eq!(system.calls().all(), Vec::<String>::new());
        stop(running);
    }

    #[test]
    fn the_worker_reads_the_usage_and_publishes_only_changes() {
        let Some(system) = fake("st-usage", Services::with_udisks()) else {
            return;
        };
        let free = Arc::new(std::sync::atomic::AtomicU64::new(10));
        let asked = Arc::new(std::sync::Mutex::new(Vec::<PathBuf>::new()));
        let reader: UsageReader = {
            let free = Arc::clone(&free);
            let asked = Arc::clone(&asked);
            Arc::new(move |path: &Path| {
                asked.lock().expect("lock").push(path.to_path_buf());
                Some((free.load(Ordering::Acquire), 100))
            })
        };
        let timing = Timing {
            usage_poll: Duration::from_millis(200),
            ..FAST
        };
        let running = start_reading(Bus::Address(plain(system.address())), timing, reader);
        until(&running, is_available);
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        let sdc = drive_id("sdc");
        let usage = |free: u64| {
            let mut map = UsageMap::new();
            map.insert(sdc.clone(), Usage { free, total: 100 });
            StorageEvent::Usage(map)
        };
        let first = usage(10);
        until(&running, |e| e == &first);
        // Unchanged: nothing more is sent, though it is read again.
        let quiet = drain(&running, timing.usage_poll * 3);
        assert!(quiet.iter().all(|e| !matches!(e, StorageEvent::Usage(_))));
        assert!(asked.lock().expect("lock").len() >= 2, "read on its period");
        assert!(asked
            .lock()
            .expect("lock")
            .iter()
            .all(|p| p == Path::new("/run/media/fake/STICK")));
        free.store(7, Ordering::Release);
        let second = usage(7);
        until(&running, |e| e == &second);
        stop(running);
    }

    #[test]
    fn a_failed_read_waits_for_its_backoff_before_an_announcement_read() {
        // A read that failed without making udisks unavailable (a timeout)
        // is not tried again on every tick while news is due.
        let mut state = State::new(
            Bus::Address("unix:path=/nonexistent/celestina-storage-test".to_owned()),
            FAST,
            Instant::now(),
        );
        state.available = Some(true);
        state
            .news
            .insert(drive_id("sdc"), News::new(Instant::now()));
        let mut events = Vec::new();
        let mut publish = |event| {
            events.push(event);
            true
        };
        let mut out = Out {
            publish: &mut publish,
            open: true,
        };
        state.read_failed(&BusError::TimedOut, Instant::now(), &mut out);
        state.settle(&mut out);
        assert_eq!(state.available, Some(true), "no read before the backoff");
        std::thread::sleep(FAST.retry_start);
        state.settle(&mut out);
        assert_eq!(
            state.available,
            Some(false),
            "read once the backoff ran out (and found no bus)"
        );
    }

    // ------------------------------------------------------------ udisks

    #[test]
    fn absent_udisks_is_asked_to_start_and_stays_unavailable() {
        if !std::path::Path::new(celestina_fake_system::TOUCH).exists() {
            eprintln!("touch is not installed: the activation test is skipped");
            return;
        }
        let names = [celestina_fake_system::UDISKS_NAME];
        // The fake's activation only touches a marker: udisks never comes,
        // as on a system with no udisks service to start.
        let system = match FakeSystem::start_activatable("st-act", Services::none(), &names) {
            Ok(system) => system,
            Err(FakeError::DaemonMissing) => {
                eprintln!("dbus-daemon is not installed: the storage worker test is skipped");
                return;
            }
            Err(error) => panic!("{error}"),
        };
        let running = start_on(&system, FAST);
        assert_eq!(next(&running), StorageEvent::Available(false));
        assert_eq!(
            system.activated(),
            names,
            "the first read asks to start udisks"
        );
        // The retries and an eject: unavailable is not published again.
        running
            .provider
            .request(StorageCommand::Eject(drive_id("sdc")))
            .expect("queued");
        let seen = drain(&running, FAST.retry_max * 4);
        assert!(seen
            .iter()
            .all(|e| !matches!(e, StorageEvent::Available(_))));
        stop(running);
    }

    #[test]
    fn only_a_read_while_udisks_is_not_known_present_may_start_it() {
        assert_eq!(Start::Allowed.no_auto_start(), None);
        assert_eq!(Start::Never.no_auto_start(), Some(MethodFlags::NoAutoStart));
        let mut state = State::new(Bus::System, FAST, Instant::now());
        assert_eq!(state.read_start(), Start::Allowed, "the first read");
        state.available = Some(true);
        assert_eq!(state.read_start(), Start::Never, "udisks answers");
        state.available = Some(false);
        assert_eq!(state.read_start(), Start::Allowed, "lost, or retried");

        // A start the bus could not make is absence, not a refusal.
        for failed in [
            zbus::fdo::Error::TimedOut("activation".to_owned()),
            zbus::fdo::Error::SpawnChildExited("exited".to_owned()),
            zbus::fdo::Error::SpawnFailed("no exec".to_owned()),
        ] {
            let error = call_error(&zbus::Error::FDO(Box::new(failed)));
            assert!(matches!(error, BusError::Absent), "{error:?}");
        }
    }

    #[test]
    fn udisks_that_returns_is_picked_up() {
        let Some(first) = fake("st-return", Services::none()) else {
            return;
        };
        let running = start_on(&first, FAST);
        assert_eq!(next(&running), StorageEvent::Available(false));
        drop(first);
        let Some(second) = fake("st-return", Services::with_udisks()) else {
            return;
        };
        until(&running, is_available);
        second
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        until(&running, appeared(&drive_id("sdc")));
        stop(running);
    }

    const NO_REPLY: &str = "org.freedesktop.DBus.Error.NoReply";

    #[test]
    fn a_write_timeout_is_a_failure_not_absence() {
        // Our own bound (an I/O `TimedOut`) and the bus daemon's `NoReply`.
        let ours = zbus::Error::InputOutput(Arc::new(io::Error::new(
            io::ErrorKind::TimedOut,
            "timed out",
        )));
        let daemons = zbus::Error::FDO(Box::new(zbus::fdo::Error::NoReply("late".to_owned())));
        for error in [ours, daemons] {
            let error = call_error(&error);
            assert!(matches!(error, BusError::TimedOut), "{error:?}");
            assert!(!error.unavailable());
            assert_eq!(error.eject_error(), EjectError::Failed);
            assert_eq!(error.mount_error(), MountError::Failed);
        }
        // Absence is only an unowned name or no connection.
        let unowned = zbus::Error::FDO(Box::new(zbus::fdo::Error::ServiceUnknown(
            "gone".to_owned(),
        )));
        assert!(call_error(&unowned).unavailable());
        let broken = zbus::Error::InputOutput(Arc::new(io::Error::from(io::ErrorKind::BrokenPipe)));
        assert!(call_error(&broken).unavailable());

        // On the bus: an unmount that times out ends the eject as a plain
        // failure, powers nothing off, and udisks stays available.
        let Some(system) = fake("st-slowwrite", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let sdd = drive_id("sdd");
        system.udisks_add_drive(two_volume_disk()).expect("a disk");
        until(&running, appeared(&sdd));
        system.udisks_script_unmount_error("sdd1", NO_REPLY);
        running
            .provider
            .request(StorageCommand::Eject(sdd.clone()))
            .expect("queued");
        let mut seen = Vec::new();
        let failed = until_in(&running, &mut seen, |e| {
            matches!(e, StorageEvent::EjectFailed { .. })
        });
        assert_eq!(
            failed,
            StorageEvent::EjectFailed {
                drive: sdd,
                error: EjectError::Failed
            }
        );
        seen.extend(drain(&running, FAST.settle * 3));
        assert!(seen
            .iter()
            .all(|e| !matches!(e, StorageEvent::Available(_))));
        assert_eq!(system.calls().all(), ["UDisks2.Unmount sdd1"]);
        stop(running);
    }

    #[test]
    fn an_unmount_that_never_answers_ends_at_the_write_bound() {
        // zbus does not bound a call with flags by itself: the worker's own
        // race must, or a hung flush holds the worker for good.
        let Some(system) = fake("st-stall", Services::with_udisks()) else {
            return;
        };
        let running = started(&system);
        let sdd = drive_id("sdd");
        system.udisks_add_drive(two_volume_disk()).expect("a disk");
        until(&running, appeared(&sdd));
        system.udisks_stall_unmount("sdd1");
        let asked = Instant::now();
        running
            .provider
            .request(StorageCommand::Eject(sdd.clone()))
            .expect("queued");
        let mut seen = Vec::new();
        let failed = until_in(&running, &mut seen, |e| {
            matches!(e, StorageEvent::EjectFailed { .. })
        });
        assert!(
            asked.elapsed() < FAST.write_timeout * 4,
            "{:?}",
            asked.elapsed()
        );
        assert_eq!(
            failed,
            StorageEvent::EjectFailed {
                drive: sdd,
                error: EjectError::Failed
            }
        );
        assert_eq!(system.calls().all(), ["UDisks2.Unmount sdd1"]);
        stop(running);
    }

    #[test]
    fn a_mount_that_timed_out_but_completed_is_announced() {
        let Some(system) = fake("st-latemount", Services::with_udisks()) else {
            return;
        };
        let timing = Timing {
            settle: Duration::from_millis(400),
            ..FAST
        };
        let running = start_on(&system, timing);
        until(&running, is_available);
        system.udisks_script_mount_error("sdc1", NO_REPLY);
        system
            .udisks_add_drive(FakeDrive::usb_stick())
            .expect("a stick");
        let deadline = Instant::now() + WAIT;
        while system.calls().count("UDisks2.Mount") == 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        // The mount udisks was still doing completes after the worker gave up.
        let client = Builder::address(plain(system.address()).as_str())
            .and_then(Builder::build)
            .expect("a client");
        Proxy::new(
            &client,
            UDISKS_NAME,
            "/org/freedesktop/UDisks2/block_devices/sdc1",
            FILESYSTEM_INTERFACE,
        )
        .expect("a proxy")
        .call_method("Mount", &(no_options(),))
        .expect("mounted");
        let mut seen = Vec::new();
        let announced = until_in(&running, &mut seen, |e| {
            matches!(
                e,
                StorageEvent::Mounted { .. } | StorageEvent::MountFailed { .. }
            )
        });
        assert_eq!(
            announced,
            StorageEvent::Mounted {
                drive: drive_id("sdc"),
                mount_points: vec![PathBuf::from("/run/media/fake/STICK")],
            }
        );
        assert!(seen
            .iter()
            .all(|e| !matches!(e, StorageEvent::Available(_))));
        assert_eq!(
            system.calls().count("UDisks2.Mount"),
            2,
            "the worker asked once"
        );
        stop(running);
    }

    #[test]
    fn the_backoff_doubles_up_to_its_cap_and_starts_over() {
        let t0 = Instant::now();
        let mut schedule = Schedule::new(t0, FAST);
        assert!(schedule.due(t0));
        let mut waits = Vec::new();
        let mut at = t0;
        for _ in 0..5 {
            schedule.failed(at, FAST);
            waits.push(schedule.next - at);
            at = schedule.next;
        }
        assert_eq!(
            waits,
            [40, 80, 160, 160, 160].map(Duration::from_millis).to_vec()
        );
        schedule.succeeded(at, FAST);
        assert_eq!(schedule.next - at, FAST.safety_poll);
        schedule.failed(at, FAST);
        assert_eq!(schedule.next - at, FAST.retry_start);
    }

    #[test]
    fn the_default_timing_is_the_documented_one() {
        let timing = Timing::default();
        assert_eq!(timing.safety_poll, Duration::from_secs(20));
        assert_eq!(timing.settle, Duration::from_millis(500));
        assert_eq!(timing.retry_start, Duration::from_secs(5));
        assert_eq!(timing.retry_max, Duration::from_secs(60));
        assert_eq!(timing.write_timeout, Duration::from_secs(60));
        assert_eq!(timing.usage_poll, Duration::from_secs(30));
        assert!(WRITE_TIMEOUT > CALL_TIMEOUT);
    }

    #[test]
    fn the_queue_is_bounded_and_refuses_the_rest() {
        let (commands, _held) = mpsc::sync_channel(COMMAND_QUEUE);
        let provider = StorageProvider { commands };
        let eject = StorageCommand::Eject(drive_id("sdc"));
        for _ in 0..COMMAND_QUEUE {
            provider.request(eject.clone()).expect("room");
        }
        assert_eq!(provider.request(eject.clone()), Err(eject));
    }

    // ------------------------------------------------------------ parsing

    fn owned(value: Value<'_>) -> OwnedValue {
        value.try_to_owned().expect("an owned value")
    }

    fn stick_objects() -> ManagedObjects {
        let drive: Properties = [
            ("Vendor", owned(Value::from("KINGSTON"))),
            ("Model", owned(Value::from("DT"))),
            ("Size", owned(Value::from(32_u64))),
            ("Removable", owned(Value::from(true))),
            ("ConnectionBus", owned(Value::from("usb"))),
            ("Optical", owned(Value::from(false))),
            ("CanPowerOff", owned(Value::from(true))),
            ("Ejectable", owned(Value::from(false))),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let drive_path =
            OwnedObjectPath::try_from("/org/freedesktop/UDisks2/drives/sdc").expect("a path");
        let block: Properties = [
            ("Drive", owned(Value::from(drive_path.clone()))),
            ("HintSystem", owned(Value::from(false))),
            ("HintIgnore", owned(Value::from(false))),
            ("HintAuto", owned(Value::from(true))),
            ("IdUsage", owned(Value::from("filesystem"))),
            ("IdType", owned(Value::from("vfat"))),
            ("IdLabel", owned(Value::from("x".repeat(4096)))),
            ("Size", owned(Value::from(32_u64))),
            (
                "Configuration",
                owned(Value::from(
                    Vec::<(String, HashMap<String, OwnedValue>)>::new(),
                )),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect();
        let filesystem: Properties = [(
            "MountPoints".to_owned(),
            owned(Value::from(vec![b"/run/media/x\0".to_vec()])),
        )]
        .into_iter()
        .collect();
        let mut objects = ManagedObjects::new();
        objects.insert(
            drive_path,
            [(DRIVE_INTERFACE.to_owned(), drive)].into_iter().collect(),
        );
        objects.insert(
            OwnedObjectPath::try_from("/org/freedesktop/UDisks2/block_devices/sdc1")
                .expect("a path"),
            [
                (BLOCK_INTERFACE.to_owned(), block),
                (FILESYSTEM_INTERFACE.to_owned(), filesystem),
            ]
            .into_iter()
            .collect(),
        );
        objects
    }

    #[test]
    fn the_tree_is_parsed_and_texts_are_bounded() {
        let snapshot = parse_tree(&stick_objects());
        assert_eq!(snapshot.drives.len(), 1);
        assert_eq!(snapshot.blocks.len(), 1);
        let block = &snapshot.blocks[0];
        assert_eq!(block.drive, Some(drive_id("sdc")));
        assert_eq!(block.id_label.chars().count(), MAX_TEXT_CHARS);
        assert_eq!(block.mount_points, Some(vec![b"/run/media/x\0".to_vec()]));
        assert!(!block.configured && !block.is_container);
    }

    #[test]
    fn a_wrongly_typed_property_drops_its_object() {
        let mut objects = stick_objects();
        for interfaces in objects.values_mut() {
            if let Some(block) = interfaces.get_mut(BLOCK_INTERFACE) {
                block.insert("HintSystem".to_owned(), owned(Value::from("no")));
            }
            if let Some(drive) = interfaces.get_mut(DRIVE_INTERFACE) {
                drive.insert("Removable".to_owned(), owned(Value::from(1_u32)));
            }
        }
        let snapshot = parse_tree(&objects);
        assert!(snapshot.drives.is_empty());
        assert!(snapshot.blocks.is_empty());
    }

    #[test]
    fn a_configuration_entry_marks_the_block_configured() {
        let entry: (String, HashMap<String, OwnedValue>) = ("fstab".to_owned(), HashMap::new());
        let value = Value::from(vec![entry]);
        assert_eq!(configured(&value), Some(true));
        let other: (String, HashMap<String, OwnedValue>) = ("other".to_owned(), HashMap::new());
        assert_eq!(configured(&Value::from(vec![other])), Some(false));
        assert_eq!(configured(&Value::from("fstab")), None);
    }

    #[test]
    fn the_tree_is_bounded() {
        let mut objects = ManagedObjects::new();
        let (drive_path, drive) = stick_objects()
            .into_iter()
            .find(|(_, i)| i.contains_key(DRIVE_INTERFACE))
            .expect("the drive");
        for index in 0..(MAX_DRIVES + 10) {
            let path = format!("{}{index:03}", drive_path.as_str());
            objects.insert(
                OwnedObjectPath::try_from(path).expect("a path"),
                drive.clone(),
            );
        }
        let snapshot = parse_tree(&objects);
        assert_eq!(snapshot.drives.len(), MAX_DRIVES);
    }
}
