//! Removable storage: which drives the shell counts as a person's own
//! removable media, what it may mount when one is plugged in, and the order
//! an eject must follow (CEL-I-044, plan
//! `docs/superpowers/plans/2026-12-04-celestina-removable-storage-plan.md`).
//!
//! The worker in the product reads UDisks2's object tree into a [`Snapshot`];
//! everything here is a pure function of that snapshot and of what the worker
//! already did. Nothing in this module speaks D-Bus.
//!
//! Three rules carry the data path:
//!
//! - **Counted** ([`counted`]): a block of a removable or USB drive that holds
//!   a filesystem or an encrypted container, is not a system or ignored
//!   device. A block with an `fstab` or `crypttab` entry (the author's USB
//!   backup disks have one) counts too: it is listed and may be ejected, but
//!   the system mounts it, never the shell (CEL-I-051).
//! - **Mount on plug** ([`mountable_on_plug`]): only a counted block that
//!   appeared after the first read ([`Baseline`]), with udisks' automount
//!   hint, a filesystem interface and no mount point, and only once.
//! - **Eject** ([`eject_plan`], [`power_allowed`]): every mounted volume is
//!   unmounted first; the drive is powered off or ejected only after none
//!   reads mounted.
//!
//! Text a device reports (label, vendor, model) is hostile: [`clean_text`]
//! drops controls and direction marks and bounds it. Mount points are kept
//! only when absolute and bounded.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// The object path prefix of a UDisks2 drive.
const DRIVE_PREFIX: &str = "/org/freedesktop/UDisks2/drives/";
/// The object path prefix of a UDisks2 block device.
const BLOCK_PREFIX: &str = "/org/freedesktop/UDisks2/block_devices/";
/// The longest object path kept, in bytes.
pub const MAX_ID_BYTES: usize = 256;
/// The most drives one snapshot is read with.
pub const MAX_DRIVES: usize = 64;
/// The most blocks one snapshot is read with.
pub const MAX_BLOCKS: usize = 256;
/// The most volumes one device lists.
pub const MAX_VOLUMES: usize = 16;
/// The most mount points kept for one volume.
pub const MAX_MOUNT_POINTS: usize = 16;
/// The longest device name kept, in characters.
pub const MAX_NAME_CHARS: usize = 64;
/// The longest volume label kept, in characters.
pub const MAX_LABEL_CHARS: usize = 64;
/// The longest mount path kept, in bytes.
pub const MAX_PATH_BYTES: usize = 4096;
/// The largest USB drive still called a stick rather than an external disk:
/// above every stick sold today (256 GB reads as about 256e9 bytes), below
/// the smallest external disk worth the name.
pub const STICK_MAX_BYTES: u64 = 300_000_000_000;

/// The checked object path of a UDisks2 drive.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DriveId(String);

impl DriveId {
    /// `path` when it names a drive (`/org/freedesktop/UDisks2/drives/…`,
    /// at most [`MAX_ID_BYTES`]).
    #[must_use]
    pub fn new(path: &str) -> Option<Self> {
        checked_path(path, DRIVE_PREFIX).map(Self)
    }

    /// The object path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The checked object path of a UDisks2 block device.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BlockId(String);

impl BlockId {
    /// `path` when it names a block device
    /// (`/org/freedesktop/UDisks2/block_devices/…`, at most [`MAX_ID_BYTES`]).
    #[must_use]
    pub fn new(path: &str) -> Option<Self> {
        checked_path(path, BLOCK_PREFIX).map(Self)
    }

    /// The object path.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

fn checked_path(path: &str, prefix: &str) -> Option<String> {
    (path.len() <= MAX_ID_BYTES && path.len() > prefix.len() && path.starts_with(prefix))
        .then(|| path.to_owned())
}

/// What a device is, for its title and glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A USB stick: a USB drive up to [`STICK_MAX_BYTES`].
    Usb,
    /// An external disk, or a card reader.
    Disk,
    /// An optical drive.
    Optical,
}

/// What one volume holds and whether it is mounted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FsState {
    /// Mounted at these paths. Empty when it is mounted only at paths this
    /// module does not keep (relative or too long): still mounted, so the
    /// drive is never powered off under it.
    Mounted(Vec<PathBuf>),
    /// A filesystem udisks can mount, not mounted.
    Unmounted,
    /// An encrypted container: announced, never unlocked or mounted here.
    Encrypted,
    /// A filesystem udisks offers no filesystem interface for: it cannot be
    /// mounted (yet: udisks may still be probing it).
    Unrecognized,
}

/// One counted block of a device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Volume {
    pub block: BlockId,
    /// The filesystem label, cleaned; may be empty.
    pub label: String,
    pub size: u64,
    pub state: FsState,
}

/// A drive with at least one counted block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub drive: DriveId,
    /// The first volume's label, else `vendor model`; cleaned. Empty when the
    /// device reports nothing usable: the view names it.
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    pub can_power_off: bool,
    pub ejectable: bool,
    /// Sorted by block id, at most [`MAX_VOLUMES`].
    pub volumes: Vec<Volume>,
}

/// One block device as the worker read it from UDisks2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawBlock {
    pub id: BlockId,
    pub drive: Option<DriveId>,
    pub hint_system: bool,
    pub hint_ignore: bool,
    pub hint_auto: bool,
    pub id_usage: String,
    pub id_type: String,
    pub id_label: String,
    pub size: u64,
    /// `Filesystem.MountPoints`, NUL-terminated byte strings; `None` when the
    /// block has no filesystem interface.
    pub mount_points: Option<Vec<Vec<u8>>>,
    /// The block has an `fstab` or `crypttab` entry.
    pub configured: bool,
    /// The block holds a partition table.
    pub is_container: bool,
}

/// One drive as the worker read it from UDisks2.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawDrive {
    pub id: DriveId,
    pub vendor: String,
    pub model: String,
    pub size: u64,
    pub removable: bool,
    pub connection_bus: String,
    pub optical: bool,
    pub can_power_off: bool,
    pub ejectable: bool,
}

/// What the worker read in one pass: at most [`MAX_DRIVES`] drives and
/// [`MAX_BLOCKS`] blocks are looked at.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub drives: Vec<RawDrive>,
    pub blocks: Vec<RawBlock>,
}

const CRYPTO_TYPE: &str = "crypto_LUKS";

fn is_encrypted(block: &RawBlock) -> bool {
    block.id_type == CRYPTO_TYPE
}

/// Whether `block` of `drive` is removable media this shell handles.
#[must_use]
pub fn counted(drive: &RawDrive, block: &RawBlock) -> bool {
    block.drive.as_ref() == Some(&drive.id)
        && (drive.removable || drive.connection_bus == "usb")
        && !block.hint_system
        && !block.hint_ignore
        && !block.is_container
        && (block.id_usage == "filesystem" || is_encrypted(block))
}

/// Whether `block` lists any non-empty mount point: udisks lists only real
/// mount points, so any entry means mounted, kept by [`mount_paths`] or not.
fn has_mount_point(block: &RawBlock) -> bool {
    block
        .mount_points
        .as_ref()
        .is_some_and(|points| points.iter().any(|point| !trim_nul(point).is_empty()))
}

/// Whether `block` holds media: udisks reads an empty card reader slot or
/// optical tray as size 0.
#[must_use]
pub const fn has_media(block: &RawBlock) -> bool {
    block.size > 0
}

fn trim_nul(bytes: &[u8]) -> &[u8] {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    &bytes[..end]
}

/// The absolute mount paths of `raw` that fit [`MAX_PATH_BYTES`].
fn mount_paths(raw: &[Vec<u8>]) -> Vec<PathBuf> {
    raw.iter()
        .map(|point| trim_nul(point))
        .filter(|bytes| !bytes.is_empty() && bytes.len() <= MAX_PATH_BYTES)
        .map(|bytes| Path::new(OsStr::from_bytes(bytes)))
        .filter(|path| path.is_absolute())
        .take(MAX_MOUNT_POINTS)
        .map(Path::to_path_buf)
        .collect()
}

fn fs_state(block: &RawBlock) -> FsState {
    if is_encrypted(block) {
        return FsState::Encrypted;
    }
    match &block.mount_points {
        None => FsState::Unrecognized,
        Some(points) if has_mount_point(block) => FsState::Mounted(mount_paths(points)),
        Some(_) => FsState::Unmounted,
    }
}

fn kind_of(drive: &RawDrive) -> Kind {
    if drive.optical {
        Kind::Optical
    } else if drive.connection_bus == "usb" && drive.size <= STICK_MAX_BYTES {
        Kind::Usb
    } else {
        Kind::Disk
    }
}

/// The counted blocks of `snapshot`, grouped by drive and sorted by drive id;
/// a drive with no counted block is left out.
#[must_use]
pub fn devices(snapshot: &Snapshot) -> Vec<Device> {
    let blocks = &snapshot.blocks[..snapshot.blocks.len().min(MAX_BLOCKS)];
    let mut found: Vec<Device> = snapshot
        .drives
        .iter()
        .take(MAX_DRIVES)
        .filter_map(|drive| {
            let mut volumes: Vec<Volume> = blocks
                .iter()
                .filter(|block| counted(drive, block))
                .map(|block| Volume {
                    block: block.id.clone(),
                    label: clean_text(&block.id_label, MAX_LABEL_CHARS),
                    size: block.size,
                    state: fs_state(block),
                })
                .collect();
            if volumes.is_empty() {
                return None;
            }
            volumes.sort_by(|a, b| a.block.cmp(&b.block));
            volumes.dedup_by(|a, b| a.block == b.block);
            volumes.truncate(MAX_VOLUMES);
            Some(Device {
                drive: drive.id.clone(),
                name: device_name(drive, &volumes),
                kind: kind_of(drive),
                size: drive.size,
                can_power_off: drive.can_power_off,
                ejectable: drive.ejectable,
                volumes,
            })
        })
        .collect();
    found.sort_by(|a, b| a.drive.cmp(&b.drive));
    found.dedup_by(|a, b| a.drive == b.drive);
    found
}

fn device_name(drive: &RawDrive, volumes: &[Volume]) -> String {
    if let Some(label) = volumes.first().map(|v| &v.label).filter(|l| !l.is_empty()) {
        return clean_text(label, MAX_NAME_CHARS);
    }
    clean_text(&format!("{} {}", drive.vendor, drive.model), MAX_NAME_CHARS)
}

/// Bidirectional and invisible format characters that change how the text
/// around them reads.
const fn is_bidi_format(character: char) -> bool {
    matches!(
        character,
        '\u{061C}' | '\u{200B}'..='\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// `raw` with control and bidirectional format characters dropped, the ends
/// trimmed and at most `max_chars` characters kept.
#[must_use]
pub fn clean_text(raw: &str, max_chars: usize) -> String {
    let kept: String = raw
        .chars()
        .filter(|&c| !c.is_control() && !is_bidi_format(c))
        .skip_while(|c| c.is_whitespace())
        .take(max_chars)
        .collect();
    kept.trim_end().to_owned()
}

/// What changed between two lists of devices.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    Appeared(Device),
    Gone(DriveId),
    Changed(Device),
}

/// The changes from `old` to `new`, each drive at most once.
#[must_use]
pub fn diff(old: &[Device], new: &[Device]) -> Vec<Change> {
    let before: BTreeMap<&DriveId, &Device> = old.iter().map(|d| (&d.drive, d)).collect();
    let after: BTreeSet<&DriveId> = new.iter().map(|d| &d.drive).collect();
    let mut changes: Vec<Change> = old
        .iter()
        .filter(|d| !after.contains(&d.drive))
        .map(|d| Change::Gone(d.drive.clone()))
        .collect();
    let mut seen = BTreeSet::new();
    for device in new {
        if !seen.insert(&device.drive) {
            continue;
        }
        match before.get(&device.drive) {
            None => changes.push(Change::Appeared(device.clone())),
            Some(previous) if *previous != device => changes.push(Change::Changed(device.clone())),
            Some(_) => {}
        }
    }
    changes
}

/// What the worker does about a block that appeared.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlugAction {
    Mount(BlockId),
    Announce(Device),
    None,
}

/// The blocks and drives present at the first read: nothing in it is ever
/// mounted by the shell. A block with no media then (size 0: a card reader
/// with no card, an empty optical tray) is left out, so the media put in
/// later is new.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Baseline {
    blocks: BTreeSet<BlockId>,
    drives: BTreeSet<DriveId>,
}

impl Baseline {
    /// The baseline of the first snapshot.
    #[must_use]
    pub fn new(snapshot: &Snapshot) -> Self {
        Self {
            blocks: snapshot
                .blocks
                .iter()
                .take(MAX_BLOCKS)
                .filter(|b| has_media(b))
                .map(|b| b.id.clone())
                .collect(),
            drives: snapshot
                .drives
                .iter()
                .take(MAX_DRIVES)
                .map(|d| d.id.clone())
                .collect(),
        }
    }

    /// Whether `block` was not there at the first read.
    #[must_use]
    pub fn is_new(&self, block: &BlockId) -> bool {
        !self.blocks.contains(block)
    }

    /// Whether `drive` was not there at the first read.
    #[must_use]
    pub fn is_new_drive(&self, drive: &DriveId) -> bool {
        !self.drives.contains(drive)
    }
}

/// Whether the shell mounts `block` now: counted, with no `fstab` or
/// `crypttab` entry (the system mounts those), with udisks' automount hint,
/// a filesystem interface and no mount point, not present at the first read
/// and not mounted by the shell before.
#[must_use]
pub fn mountable_on_plug(
    baseline: &Baseline,
    mounted_once: &BTreeSet<BlockId>,
    drive: &RawDrive,
    block: &RawBlock,
) -> bool {
    counted(drive, block)
        && !block.configured
        && block.hint_auto
        && !is_encrypted(block)
        && block.mount_points.is_some()
        && !has_mount_point(block)
        && baseline.is_new(&block.id)
        && !mounted_once.contains(&block.id)
}

/// One step of an eject, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EjectStep {
    Unmount(BlockId),
    PowerOff(DriveId),
    Eject(DriveId),
    /// Nothing more to do: the drive can be neither powered off nor ejected.
    Done,
}

/// How `device` is ejected: one unmount per mounted volume in listed order,
/// then the optical eject, the power off, or nothing.
#[must_use]
pub fn eject_plan(device: &Device) -> Vec<EjectStep> {
    let mut steps: Vec<EjectStep> = device
        .volumes
        .iter()
        .filter(|v| matches!(v.state, FsState::Mounted(_)))
        .map(|v| EjectStep::Unmount(v.block.clone()))
        .collect();
    steps.push(if device.kind == Kind::Optical {
        EjectStep::Eject(device.drive.clone())
    } else if device.can_power_off {
        EjectStep::PowerOff(device.drive.clone())
    } else {
        EjectStep::Done
    });
    steps
}

/// Whether the drive may be powered off or ejected: no volume reads mounted.
#[must_use]
pub fn power_allowed(device: &Device) -> bool {
    !device
        .volumes
        .iter()
        .any(|v| matches!(v.state, FsState::Mounted(_)))
}

const UDISKS_ERROR: &str = "org.freedesktop.UDisks2.Error.";

/// Why an eject step failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EjectError {
    /// A file is open on the volume.
    Busy,
    /// polkit refused or the person dismissed the prompt.
    Denied,
    /// The device is gone.
    Gone,
    Failed,
}

/// The kind of a D-Bus error name an eject step returned.
#[must_use]
pub fn eject_error_of(dbus_error_name: &str) -> EjectError {
    let udisks = dbus_error_name.strip_prefix(UDISKS_ERROR);
    match (dbus_error_name, udisks) {
        (_, Some("DeviceBusy")) => EjectError::Busy,
        (_, Some(name)) if name.starts_with("NotAuthorized") => EjectError::Denied,
        ("org.freedesktop.DBus.Error.AccessDenied", _) => EjectError::Denied,
        (_, Some("NotFound")) | ("org.freedesktop.DBus.Error.UnknownObject", _) => EjectError::Gone,
        _ => EjectError::Failed,
    }
}

/// Why a mount failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MountError {
    /// udisks cannot mount this filesystem.
    Unrecognized,
    /// Someone else mounted it first.
    AlreadyMounted,
    Failed,
}

/// The kind of a D-Bus error name `Filesystem.Mount` returned.
#[must_use]
pub fn mount_error_of(dbus_error_name: &str) -> MountError {
    match dbus_error_name.strip_prefix(UDISKS_ERROR) {
        Some("NotSupported") => MountError::Unrecognized,
        Some("AlreadyMounted") => MountError::AlreadyMounted,
        _ => MountError::Failed,
    }
}

/// What the piece and the sheet show: the counted devices, which of them are
/// being ejected, the last failed eject of each, and whether udisks answers.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StorageState {
    /// Sorted by drive id.
    pub devices: Vec<Device>,
    pub ejecting: BTreeSet<DriveId>,
    pub failed: BTreeMap<DriveId, EjectError>,
    pub available: bool,
}

impl StorageState {
    /// Applies `changes`; whether anything shown changed (the mounted
    /// devices, an eject in flight, a failure).
    pub fn apply(&mut self, changes: &[Change]) -> bool {
        let before = self.shown();
        for change in changes {
            match change {
                Change::Appeared(device) | Change::Changed(device) => {
                    match self
                        .devices
                        .binary_search_by(|have| have.drive.cmp(&device.drive))
                    {
                        Ok(at) => self.devices[at] = device.clone(),
                        Err(at) => self.devices.insert(at, device.clone()),
                    }
                }
                Change::Gone(drive) => {
                    self.devices.retain(|have| &have.drive != drive);
                    self.ejecting.remove(drive);
                    self.failed.remove(drive);
                }
            }
        }
        before != self.shown()
    }

    fn shown(
        &self,
    ) -> (
        Vec<Device>,
        BTreeSet<DriveId>,
        BTreeMap<DriveId, EjectError>,
    ) {
        (
            self.mounted_devices().cloned().collect(),
            self.ejecting.clone(),
            self.failed.clone(),
        )
    }

    /// The devices with at least one mounted volume.
    pub fn mounted_devices(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|d| !power_allowed(d))
    }

    /// An eject of `drive` started: it is ejecting and its last failure is
    /// forgotten. A drive this state does not know is ignored.
    pub fn start_eject(&mut self, drive: &DriveId) {
        if self.knows(drive) {
            self.failed.remove(drive);
            self.ejecting.insert(drive.clone());
        }
    }

    /// The eject of `drive` ended. A failure is kept while the drive is
    /// still here, until the next [`StorageState::start_eject`].
    pub fn end_eject(&mut self, drive: &DriveId, result: Result<(), EjectError>) {
        self.ejecting.remove(drive);
        match result {
            Err(error) if self.knows(drive) => {
                self.failed.insert(drive.clone(), error);
            }
            _ => {
                self.failed.remove(drive);
            }
        }
    }

    fn knows(&self, drive: &DriveId) -> bool {
        self.devices.iter().any(|d| &d.drive == drive)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DRIVES: &str = "/org/freedesktop/UDisks2/drives/";
    const BLOCKS: &str = "/org/freedesktop/UDisks2/block_devices/";

    fn drive_id(name: &str) -> DriveId {
        DriveId::new(&format!("{DRIVES}{name}")).expect("a drive path")
    }

    fn block_id(name: &str) -> BlockId {
        BlockId::new(&format!("{BLOCKS}{name}")).expect("a block path")
    }

    /// The author's Samsung T7 as `udisksctl dump` showed it (2026-12-04).
    fn t7_drive() -> RawDrive {
        RawDrive {
            id: drive_id("Samsung_PSSD_T7"),
            vendor: "Samsung".to_owned(),
            model: "PSSD T7".to_owned(),
            size: 1_000_204_886_016,
            removable: true,
            connection_bus: "usb".to_owned(),
            optical: false,
            can_power_off: true,
            ejectable: false,
        }
    }

    /// The T7's partition, `sda1`, mounted from fstab at `/mnt/samsungT7`.
    fn t7_block() -> RawBlock {
        RawBlock {
            id: block_id("sda1"),
            drive: Some(drive_id("Samsung_PSSD_T7")),
            hint_system: false,
            hint_ignore: false,
            hint_auto: true,
            id_usage: "filesystem".to_owned(),
            id_type: "ext4".to_owned(),
            id_label: "Samsung T7".to_owned(),
            size: 1_000_202_043_392,
            mount_points: Some(vec![b"/mnt/samsungT7\0".to_vec()]),
            configured: true,
            is_container: false,
        }
    }

    /// The internal NVMe disk: system, not removable, no bus.
    fn nvme_drive() -> RawDrive {
        RawDrive {
            id: drive_id("WD_BLACK_SN850X"),
            vendor: String::new(),
            model: "WD_BLACK SN850X 2000GB".to_owned(),
            size: 2_000_398_934_016,
            removable: false,
            connection_bus: String::new(),
            optical: false,
            can_power_off: false,
            ejectable: false,
        }
    }

    fn nvme_block() -> RawBlock {
        RawBlock {
            id: block_id("nvme0n1p2"),
            drive: Some(drive_id("WD_BLACK_SN850X")),
            hint_system: true,
            hint_ignore: false,
            hint_auto: false,
            id_usage: "filesystem".to_owned(),
            id_type: "btrfs".to_owned(),
            id_label: String::new(),
            size: 1_999_000_000_000,
            mount_points: Some(vec![b"/\0".to_vec()]),
            configured: true,
            is_container: false,
        }
    }

    /// A 32 GB stick plugged in after the start, not yet mounted.
    fn stick_drive() -> RawDrive {
        RawDrive {
            id: drive_id("Kingston_DataTraveler"),
            vendor: "Kingston".to_owned(),
            model: "DataTraveler 3.0".to_owned(),
            size: 31_914_983_424,
            removable: true,
            connection_bus: "usb".to_owned(),
            optical: false,
            can_power_off: true,
            ejectable: true,
        }
    }

    fn stick_block(name: &str, label: &str) -> RawBlock {
        RawBlock {
            id: block_id(name),
            drive: Some(drive_id("Kingston_DataTraveler")),
            hint_system: false,
            hint_ignore: false,
            hint_auto: true,
            id_usage: "filesystem".to_owned(),
            id_type: "vfat".to_owned(),
            id_label: label.to_owned(),
            size: 31_900_000_000,
            mount_points: Some(Vec::new()),
            configured: false,
            is_container: false,
        }
    }

    fn volume(name: &str, state: FsState) -> Volume {
        Volume {
            block: block_id(name),
            label: name.to_owned(),
            size: 1_000,
            state,
        }
    }

    fn device(name: &str, volumes: Vec<Volume>) -> Device {
        Device {
            drive: drive_id(name),
            name: name.to_owned(),
            kind: Kind::Usb,
            size: 2_000,
            can_power_off: true,
            ejectable: false,
            volumes,
        }
    }

    fn mounted(path: &str) -> FsState {
        FsState::Mounted(vec![PathBuf::from(path)])
    }

    #[test]
    fn ids_take_only_their_own_udisks_paths() {
        assert!(DriveId::new("/org/freedesktop/UDisks2/drives/x").is_some());
        assert!(DriveId::new("/org/freedesktop/UDisks2/block_devices/x").is_none());
        assert!(DriveId::new("/org/freedesktop/UDisks2/drives/").is_none());
        assert!(DriveId::new(&format!("{DRIVES}{}", "x".repeat(300))).is_none());
        assert!(BlockId::new("/org/freedesktop/UDisks2/block_devices/sdb1").is_some());
        assert!(BlockId::new("/org/freedesktop/UDisks2/drives/sdb1").is_none());
        assert_eq!(drive_id("a").as_str(), "/org/freedesktop/UDisks2/drives/a");
        assert_eq!(
            block_id("b").as_str(),
            "/org/freedesktop/UDisks2/block_devices/b"
        );
    }

    #[test]
    fn fixed_internal_disks_never_count() {
        assert!(!counted(&nvme_drive(), &nvme_block()));
        let mut block = nvme_block();
        block.hint_system = false;
        block.configured = false;
        assert!(!counted(&nvme_drive(), &block), "not removable, no bus");
        let mut ignored = stick_block("sdc1", "X");
        ignored.hint_ignore = true;
        assert!(!counted(&stick_drive(), &ignored));
        let mut system = stick_block("sdc1", "X");
        system.hint_system = true;
        assert!(!counted(&stick_drive(), &system));
    }

    #[test]
    fn the_authors_usb_disks_count_but_the_shell_never_mounts_them() {
        assert!(counted(&t7_drive(), &t7_block()));
        let mut unmounted = t7_block();
        unmounted.mount_points = Some(Vec::new());
        let baseline = Baseline::new(&Snapshot::default());
        assert!(
            !mountable_on_plug(&baseline, &BTreeSet::new(), &t7_drive(), &unmounted),
            "fstab mounts it, not the shell"
        );
        unmounted.configured = false;
        assert!(mountable_on_plug(
            &baseline,
            &BTreeSet::new(),
            &t7_drive(),
            &unmounted
        ));
    }

    #[test]
    fn a_removable_or_usb_drive_with_a_filesystem_counts() {
        let block = stick_block("sdc1", "KINGSTON");
        let mut drive = stick_drive();
        drive.connection_bus = String::new();
        assert!(counted(&drive, &block), "removable, no bus");
        let mut drive = stick_drive();
        drive.removable = false;
        assert!(counted(&drive, &block), "usb, not removable");
        let mut blank = stick_block("sdc1", "");
        blank.id_usage = String::new();
        blank.id_type = String::new();
        assert!(!counted(&stick_drive(), &blank), "no filesystem, no crypto");
        let mut table = stick_block("sdc", "");
        table.is_container = true;
        assert!(!counted(&stick_drive(), &table), "a partition table");
        let mut other = stick_block("sdc1", "");
        other.drive = Some(drive_id("Someone_else"));
        assert!(!counted(&stick_drive(), &other), "another drive's block");
    }

    #[test]
    fn encrypted_blocks_count_as_encrypted_and_never_mountable() {
        let mut block = stick_block("sdc1", "");
        block.id_usage = "crypto".to_owned();
        block.id_type = "crypto_LUKS".to_owned();
        block.mount_points = None;
        assert!(counted(&stick_drive(), &block));
        let snapshot = Snapshot {
            drives: vec![stick_drive()],
            blocks: vec![block.clone()],
        };
        let found = devices(&snapshot);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].volumes[0].state, FsState::Encrypted);
        let baseline = Baseline::new(&Snapshot::default());
        assert!(!mountable_on_plug(
            &baseline,
            &BTreeSet::new(),
            &stick_drive(),
            &block
        ));
    }

    #[test]
    fn devices_group_volumes_by_drive_and_name_falls_back_to_the_model() {
        let snapshot = Snapshot {
            drives: vec![stick_drive(), t7_drive(), nvme_drive()],
            blocks: vec![
                stick_block("sdc2", "DATA"),
                nvme_block(),
                t7_block(),
                stick_block("sdc1", "KINGSTON"),
            ],
        };
        let found = devices(&snapshot);
        let ids: Vec<&str> = found.iter().map(|d| d.drive.as_str()).collect();
        assert_eq!(
            ids,
            [
                "/org/freedesktop/UDisks2/drives/Kingston_DataTraveler",
                "/org/freedesktop/UDisks2/drives/Samsung_PSSD_T7",
            ]
        );
        let stick = &found[0];
        assert_eq!(stick.volumes.len(), 2);
        assert_eq!(stick.volumes[0].block, block_id("sdc1"));
        assert_eq!(stick.name, "KINGSTON", "the first volume's label");
        assert_eq!(stick.kind, Kind::Usb);
        assert_eq!(stick.size, 31_914_983_424);
        assert!(stick.can_power_off);
        assert!(stick.ejectable);
        assert_eq!(found[1].kind, Kind::Disk, "a 1 TB USB disk");
        assert_eq!(
            found[1].volumes[0].state,
            mounted("/mnt/samsungT7"),
            "the NUL is trimmed"
        );

        let unlabelled = Snapshot {
            drives: vec![stick_drive()],
            blocks: vec![stick_block("sdc1", "")],
        };
        assert_eq!(devices(&unlabelled)[0].name, "Kingston DataTraveler 3.0");
        let mut bare = stick_drive();
        bare.vendor = String::new();
        bare.model = "\u{7}".to_owned();
        let nameless = Snapshot {
            drives: vec![bare],
            blocks: vec![stick_block("sdc1", "")],
        };
        assert_eq!(
            devices(&nameless)[0].name,
            "",
            "no English stand-in: the view names it"
        );

        let mut optical = stick_drive();
        optical.optical = true;
        let disc = Snapshot {
            drives: vec![optical],
            blocks: vec![stick_block("sr0", "DVD")],
        };
        assert_eq!(devices(&disc)[0].kind, Kind::Optical);
    }

    #[test]
    fn mount_points_are_absolute_bounded_and_volumes_capped() {
        let mut block = stick_block("sdc1", "X");
        let long = format!("/{}\0", "a".repeat(MAX_PATH_BYTES));
        block.mount_points = Some(vec![
            b"relative/path\0".to_vec(),
            long.into_bytes(),
            b"/run/media/u/X\0".to_vec(),
        ]);
        let snapshot = Snapshot {
            drives: vec![stick_drive()],
            blocks: vec![block],
        };
        assert_eq!(
            devices(&snapshot)[0].volumes[0].state,
            mounted("/run/media/u/X")
        );
        // A block mounted only at paths that cannot be kept still reads as
        // mounted: nothing is powered off under it.
        let mut odd = stick_block("sdc1", "X");
        odd.mount_points = Some(vec![b"relative\0".to_vec()]);
        let snapshot = Snapshot {
            drives: vec![stick_drive()],
            blocks: vec![odd],
        };
        assert_eq!(
            devices(&snapshot)[0].volumes[0].state,
            FsState::Mounted(Vec::new())
        );
        let many = Snapshot {
            drives: vec![stick_drive()],
            blocks: (0..40)
                .map(|i| stick_block(&format!("sdc{i:02}"), ""))
                .collect(),
        };
        assert_eq!(devices(&many)[0].volumes.len(), MAX_VOLUMES);
    }

    #[test]
    fn hostile_names_are_sanitized() {
        assert_eq!(clean_text("a\u{0}b\n\u{202e}c", 32), "abc");
        assert_eq!(clean_text("  \u{2066}spaced\u{2069}  ", 32), "spaced");
        let huge = "x".repeat(4096);
        assert_eq!(clean_text(&huge, 32).chars().count(), 32);
        assert_eq!(clean_text("\u{0}\u{1b}\n\u{200f}", 32), "");
        let hostile = stick_block("sdc1", &format!("\u{1b}[31m{}", "y".repeat(4096)));
        let snapshot = Snapshot {
            drives: vec![stick_drive()],
            blocks: vec![hostile],
        };
        let found = devices(&snapshot);
        assert_eq!(found[0].name.chars().count(), MAX_NAME_CHARS);
        assert!(found[0].name.chars().all(|c| !c.is_control()));
        assert_eq!(found[0].volumes[0].label.chars().count(), MAX_LABEL_CHARS);
        let controls = stick_block("sdc1", "\u{0}\n\u{202e}");
        let snapshot = Snapshot {
            drives: vec![stick_drive()],
            blocks: vec![controls],
        };
        assert_eq!(devices(&snapshot)[0].name, "Kingston DataTraveler 3.0");
    }

    #[test]
    fn devices_present_at_start_are_not_mountable() {
        let block = stick_block("sdc1", "KINGSTON");
        let at_start = Snapshot {
            drives: vec![stick_drive()],
            blocks: vec![block.clone()],
        };
        let baseline = Baseline::new(&at_start);
        assert!(!baseline.is_new(&block.id));
        assert!(!mountable_on_plug(
            &baseline,
            &BTreeSet::new(),
            &stick_drive(),
            &block
        ));
        let later = Baseline::new(&Snapshot::default());
        assert!(later.is_new(&block.id));
        let mut once = BTreeSet::new();
        assert!(mountable_on_plug(&later, &once, &stick_drive(), &block));
        once.insert(block.id.clone());
        assert!(!mountable_on_plug(&later, &once, &stick_drive(), &block));
        let mut no_auto = block.clone();
        no_auto.hint_auto = false;
        assert!(!mountable_on_plug(
            &later,
            &BTreeSet::new(),
            &stick_drive(),
            &no_auto
        ));
        let mut probing = block;
        probing.mount_points = None;
        assert!(!mountable_on_plug(
            &later,
            &BTreeSet::new(),
            &stick_drive(),
            &probing
        ));
    }

    #[test]
    fn already_mounted_block_is_not_mountable() {
        let mut block = stick_block("sdc1", "X");
        block.mount_points = Some(vec![b"/mnt/x".to_vec()]);
        let baseline = Baseline::new(&Snapshot::default());
        assert!(!mountable_on_plug(
            &baseline,
            &BTreeSet::new(),
            &stick_drive(),
            &block
        ));
    }

    #[test]
    fn partial_drive_counts_only_what_is_mounted() {
        let mut state = StorageState {
            devices: vec![device(
                "d",
                vec![
                    volume("a", mounted("/run/media/u/A")),
                    volume("b", FsState::Unrecognized),
                ],
            )],
            ..StorageState::default()
        };
        let shown: Vec<&Device> = state.mounted_devices().collect();
        assert_eq!(shown.len(), 1);
        let mounted_count = shown[0]
            .volumes
            .iter()
            .filter(|v| matches!(v.state, FsState::Mounted(_)))
            .count();
        assert_eq!(mounted_count, 1);
        state.devices[0].volumes[0].state = FsState::Unmounted;
        assert_eq!(state.mounted_devices().count(), 0);
    }

    #[test]
    fn eject_plan_unmounts_every_volume_before_powering_off() {
        let mut two = device(
            "d",
            vec![
                volume("a", mounted("/run/media/u/A")),
                volume("b", mounted("/run/media/u/B")),
            ],
        );
        assert_eq!(
            eject_plan(&two),
            [
                EjectStep::Unmount(block_id("a")),
                EjectStep::Unmount(block_id("b")),
                EjectStep::PowerOff(drive_id("d")),
            ]
        );
        two.kind = Kind::Optical;
        assert_eq!(
            eject_plan(&two).last(),
            Some(&EjectStep::Eject(drive_id("d")))
        );
        two.kind = Kind::Usb;
        two.can_power_off = false;
        assert_eq!(eject_plan(&two).last(), Some(&EjectStep::Done));
        let partial = device(
            "d",
            vec![
                volume("a", FsState::Unmounted),
                volume("b", mounted("/run/media/u/B")),
            ],
        );
        assert_eq!(
            eject_plan(&partial),
            [
                EjectStep::Unmount(block_id("b")),
                EjectStep::PowerOff(drive_id("d")),
            ]
        );
    }

    #[test]
    fn power_is_not_allowed_while_anything_is_mounted() {
        let mut d = device(
            "d",
            vec![
                volume("a", FsState::Unmounted),
                volume("b", mounted("/run/media/u/B")),
            ],
        );
        assert!(!power_allowed(&d));
        d.volumes[1].state = FsState::Mounted(Vec::new());
        assert!(!power_allowed(&d), "mounted at a path we did not keep");
        d.volumes[1].state = FsState::Unmounted;
        assert!(power_allowed(&d));
    }

    #[test]
    fn error_names_map_to_kinds() {
        for (name, kind) in [
            ("org.freedesktop.UDisks2.Error.DeviceBusy", EjectError::Busy),
            (
                "org.freedesktop.UDisks2.Error.NotAuthorized",
                EjectError::Denied,
            ),
            (
                "org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain",
                EjectError::Denied,
            ),
            (
                "org.freedesktop.UDisks2.Error.NotAuthorizedDismissed",
                EjectError::Denied,
            ),
            (
                "org.freedesktop.DBus.Error.AccessDenied",
                EjectError::Denied,
            ),
            ("org.freedesktop.UDisks2.Error.NotFound", EjectError::Gone),
            ("org.freedesktop.DBus.Error.UnknownObject", EjectError::Gone),
            ("org.freedesktop.UDisks2.Error.Failed", EjectError::Failed),
            ("", EjectError::Failed),
            ("DeviceBusy", EjectError::Failed),
        ] {
            assert_eq!(eject_error_of(name), kind, "{name}");
        }
        for (name, kind) in [
            (
                "org.freedesktop.UDisks2.Error.NotSupported",
                MountError::Unrecognized,
            ),
            (
                "org.freedesktop.UDisks2.Error.AlreadyMounted",
                MountError::AlreadyMounted,
            ),
            ("org.freedesktop.UDisks2.Error.Failed", MountError::Failed),
            ("x", MountError::Failed),
        ] {
            assert_eq!(mount_error_of(name), kind, "{name}");
        }
    }

    #[test]
    fn diff_reports_appeared_gone_and_changed_once() {
        let a = device("a", vec![volume("a1", mounted("/run/media/u/A"))]);
        let b = device("b", vec![volume("b1", FsState::Unmounted)]);
        assert!(diff(&[a.clone(), b.clone()], &[a.clone(), b.clone()]).is_empty());
        assert_eq!(
            diff(std::slice::from_ref(&a), &[a.clone(), b.clone()]),
            [Change::Appeared(b.clone())]
        );
        let mut b2 = b.clone();
        b2.volumes[0].state = mounted("/run/media/u/B");
        assert_eq!(
            diff(&[a.clone(), b.clone()], &[a.clone(), b2.clone()]),
            [Change::Changed(b2)]
        );
        assert_eq!(diff(&[a.clone(), b], &[a]), [Change::Gone(drive_id("b"))]);
    }

    #[test]
    fn apply_reports_whether_anything_shown_changed() {
        let mut state = StorageState::default();
        let quiet = device("q", vec![volume("q1", FsState::Unmounted)]);
        assert!(
            !state.apply(&[Change::Appeared(quiet.clone())]),
            "nothing mounted"
        );
        assert_eq!(state.devices.len(), 1);
        let mut loud = quiet;
        loud.volumes[0].state = mounted("/run/media/u/Q");
        assert!(state.apply(&[Change::Changed(loud.clone())]));
        assert!(!state.apply(&[Change::Changed(loud)]), "the same again");
        assert!(state.apply(&[Change::Gone(drive_id("q"))]));
        assert!(state.devices.is_empty());
        assert!(!state.apply(&[]));
    }

    #[test]
    fn removed_drive_clears_its_ejecting_flag() {
        let d = device("d", vec![volume("a", mounted("/run/media/u/A"))]);
        let mut state = StorageState::default();
        state.apply(&[Change::Appeared(d)]);
        state.start_eject(&drive_id("d"));
        assert!(state.ejecting.contains(&drive_id("d")));
        assert!(state.apply(&[Change::Gone(drive_id("d"))]));
        assert!(state.ejecting.is_empty());
        assert!(state.failed.is_empty());
        // An answer for a drive that is gone leaves nothing behind.
        state.end_eject(&drive_id("d"), Err(EjectError::Gone));
        assert!(state.failed.is_empty());
    }

    #[test]
    fn a_failed_eject_is_kept_until_the_next_try() {
        let d = device("d", vec![volume("a", mounted("/run/media/u/A"))]);
        let mut state = StorageState::default();
        state.apply(&[Change::Appeared(d)]);
        state.start_eject(&drive_id("d"));
        state.end_eject(&drive_id("d"), Err(EjectError::Busy));
        assert!(state.ejecting.is_empty());
        assert_eq!(state.failed.get(&drive_id("d")), Some(&EjectError::Busy));
        state.start_eject(&drive_id("d"));
        assert!(state.failed.is_empty());
        assert!(state.ejecting.contains(&drive_id("d")));
        state.end_eject(&drive_id("d"), Ok(()));
        assert!(state.ejecting.is_empty());
        assert!(state.failed.is_empty());
    }

    #[test]
    fn a_block_empty_at_start_is_new_once_media_arrives() {
        // A card reader with no card, an optical tray with no disc: udisks
        // lists the block at size 0. The card put in later is new.
        let mut empty = stick_block("sdd", "");
        empty.size = 0;
        empty.mount_points = None;
        let baseline = Baseline::new(&Snapshot {
            drives: vec![stick_drive()],
            blocks: vec![empty],
        });
        let card = stick_block("sdd", "CARD");
        assert!(baseline.is_new(&card.id));
        assert!(mountable_on_plug(
            &baseline,
            &BTreeSet::new(),
            &stick_drive(),
            &card
        ));
        assert!(!baseline.is_new_drive(&drive_id("Kingston_DataTraveler")));
    }
}
