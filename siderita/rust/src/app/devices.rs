//! Devices in the app: the volumes UDisks2 lists and the phones Magnetita
//! knows, as the side panel's rows and Format's facts; mount on click, the
//! eject button, rename and format through UDisks2, and the phone rows
//! (Qt `controller/mounts.rs`, `drives.rs`).
//!
//! A volume is named by its device node in every action, never by its row:
//! the rows are sorted by name and rebuilt on every hotplug, so a position
//! taken when a menu opened can point at another drive by the time the
//! person confirms. `crate::drives` checks again on the worker that the
//! UDisks2 object still is that device, that it is removable and that it is
//! not part of the running system.

use std::path::PathBuf;

use celestina_app::{NoticeKind, UiEvent};

use super::Siderita;
use crate::{
    copy,
    devicemodel::DeviceModel,
    devices::Device,
    dialogs::{Dialog, FormatTarget},
    drives,
    navigation::Go,
    ops::disk::{self, Bus, DiskDone, DiskWork},
    phones,
    volumes::Volume,
    window::{
        side::{self, DevicePress, SideRow},
        Location, Renaming,
    },
};

/// What the app knows of the devices.
pub struct Devices {
    /// The volumes as UDisks2 listed them, the hidden ones too.
    pub volumes: Vec<Volume>,
    pub phones: Vec<Device>,
    /// The names of the volumes the person hid.
    pub hidden: Vec<String>,
    /// The workers that keep the lists current; none in tests.
    pub model: Option<DeviceModel>,
    /// Disk work is running: one at a time.
    pub busy: bool,
    pub bus: Bus,
    /// The filesystem UUID the format dialog was opened on, with its device.
    pub chosen: Option<(String, String)>,
}

impl std::fmt::Debug for Devices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Devices")
            .field("volumes", &self.volumes.len())
            .field("phones", &self.phones.len())
            .field("busy", &self.busy)
            .finish()
    }
}

impl Default for Devices {
    fn default() -> Devices {
        Devices {
            volumes: Vec::new(),
            phones: Vec::new(),
            hidden: Vec::new(),
            model: None,
            busy: false,
            bus: disk::system_bus(),
            chosen: None,
        }
    }
}

/// A change to a volume that takes a name or a format.
enum Change {
    Rename(String),
    Format {
        uuid: String,
        fstype: String,
        label: String,
        quick: bool,
        whole_disk: bool,
    },
}

/// The listed volume whose device node is `device`, wherever it sorts now.
pub(super) fn find_volume<'a>(volumes: &'a [Volume], device: &str) -> Option<&'a Volume> {
    if device.is_empty() {
        return None;
    }
    volumes.iter().find(|volume| volume.device == device)
}

/// The row of a volume in the side panel.
fn side_volume(volume: &Volume) -> side::Volume {
    side::Volume {
        row: SideRow {
            label: volume.name.clone(),
            icon: "hard-drive",
            target: Location::Folder(PathBuf::from(&volume.mount_point)),
        },
        mounted: !volume.mount_point.is_empty(),
        device: volume.device.clone(),
        system: volume.system,
        can_label: drives::FS_TYPES.contains(&volume.fs_type.as_str()),
    }
}

impl Siderita {
    /// Replaces the bus the disk work reaches UDisks2 on (tests give a private one).
    pub fn set_disk_bus(&mut self, bus: Bus) {
        self.devices.bus = bus;
    }

    /// The workers start (a real run only).
    pub(super) fn start_devices(&mut self) {
        self.devices.model = DeviceModel::start(&self.posts);
    }

    /// The side panel's device rows, from what is listed and not hidden.
    pub(super) fn sync_side_devices(&mut self) {
        let devices = &self.devices;
        let side = &mut self.window.side;
        side.volumes = devices
            .volumes
            .iter()
            .filter(|v| !devices.hidden.contains(&v.name))
            .map(side_volume)
            .collect();
        side.hidden_devices = devices.hidden.len();
        side.phones = phones::rows(&devices.phones);
        self.effects.redraw = true;
        self.pickers
            .sync_side(&self.window.side, std::time::Instant::now());
    }

    /// UDisks2's listing arrived.
    pub fn volumes_listed(&mut self, listed: Result<Vec<Volume>, String>) {
        match listed {
            Ok(volumes) => self.devices.volumes = volumes,
            Err(error) => {
                self.notice(error, NoticeKind::Error, "circle-alert");
                return;
            }
        }
        self.sync_side_devices();
        self.follow_format();
    }

    /// Magnetita's listing arrived.
    pub fn phones_listed(&mut self, phones: Vec<Device>) {
        self.devices.phones = phones;
        self.sync_side_devices();
    }

    /// The open format dialog hears whether its volume is still there and
    /// still holds the file system it was opened on.
    fn follow_format(&mut self) {
        let volumes = &self.devices.volumes;
        let chosen = self.devices.chosen.clone();
        let busy = self.devices.busy;
        if let Some(Dialog::Format(dialog)) = self.dialog.as_mut() {
            let now = find_volume(volumes, dialog.device());
            dialog.set_present(now.is_some());
            dialog.set_changed(match (&chosen, now) {
                (Some((_, uuid)), Some(volume)) => !drives::same_content(uuid, Some(&volume.uuid)),
                _ => false,
            });
            dialog.set_busy(busy);
        }
    }

    /// What the format dialog needs to know of `device`.
    pub(super) fn format_target(&self, device: &str) -> Option<FormatTarget> {
        let volume = find_volume(&self.devices.volumes, device)?;
        Some(FormatTarget {
            device: volume.device.clone(),
            name: volume.name.clone(),
            node: volume.device.clone(),
            capacity: volume.size,
            disk: (!volume.disk.is_empty()).then(|| (volume.disk.clone(), volume.disk_size)),
            label: volume.label.clone(),
        })
    }

    /// The uuid `device` has now, noted for the dialog that opens on it.
    pub(super) fn choose_volume(&mut self, device: &str) {
        self.devices.chosen = find_volume(&self.devices.volumes, device)
            .map(|volume| (volume.device.clone(), volume.uuid.clone()));
    }

    /// A press on a volume, its eject button or a phone; `false` for any
    /// other node.
    pub(super) fn device_pressed(&mut self, ev: &UiEvent) -> bool {
        let (UiEvent::Click(key) | UiEvent::Activate(key)) = ev else {
            return false;
        };
        match side::device_press(&self.window.side, *key) {
            Some(DevicePress::Volume(i)) => self.open_volume(i),
            Some(DevicePress::Eject(i)) => self.unmount_volume(i),
            Some(DevicePress::Phone(i)) => self.open_phone(i),
            None => return false,
        }
        true
    }

    /// Opens the volume at `index`: its mount point, mounting it first when
    /// it is not mounted.
    pub fn open_volume(&mut self, index: usize) {
        if self.devices.busy {
            return;
        }
        let Some(volume) = self.volume_at(index) else {
            return;
        };
        if !volume.mount_point.is_empty() {
            let tab = self.window.active_tab_id();
            let now = std::time::Instant::now();
            self.go(tab, Go::To(PathBuf::from(&volume.mount_point)), now);
            return;
        }
        self.run_disk(DiskWork::Mount {
            path: volume.object_path,
            open: true,
        });
    }

    /// Unmounts the volume at `index`.
    pub fn unmount_volume(&mut self, index: usize) {
        if self.devices.busy {
            return;
        }
        if let Some(volume) = self.volume_at(index) {
            self.run_disk(DiskWork::Unmount {
                path: volume.object_path,
            });
        }
    }

    /// The listed volume the visible row `index` stands for.
    fn volume_at(&self, index: usize) -> Option<Volume> {
        let device = self.window.side.volumes.get(index)?.device.clone();
        find_volume(&self.devices.volumes, &device).cloned()
    }

    /// A phone's row: opens its mount, when it has one.
    pub fn open_phone(&mut self, index: usize) {
        let Some(mount) = self
            .window
            .side
            .phones
            .get(index)
            .and_then(|phone| phone.mount.clone())
        else {
            return;
        };
        let tab = self.window.active_tab_id();
        self.go(tab, Go::To(mount), std::time::Instant::now());
    }

    /// Asks the connected phone `index` to ring.
    pub fn ring_phone(&self, index: usize) {
        if let (Some(model), Some(phone)) = (&self.devices.model, self.connected_phone(index)) {
            model.ring(&phone.id);
        }
    }

    fn connected_phone(&self, index: usize) -> Option<&side::Phone> {
        self.window.side.phones.get(index).filter(|p| p.connected)
    }

    /// The volume row `index` goes into its name field (`Cambiar nombre`).
    pub(super) fn start_volume_rename(&mut self, device: &str) {
        let at = self
            .window
            .side
            .volumes
            .iter()
            .position(|volume| volume.device == device);
        if let Some(index) = at {
            self.start_rename(Renaming::Volume(index));
        }
    }

    /// Enter in a volume's name field: renamed through UDisks2.
    pub(super) fn volume_renamed(&mut self, index: usize, text: &str) {
        let Some(device) = self
            .window
            .side
            .volumes
            .get(index)
            .map(|volume| volume.device.clone())
        else {
            return;
        };
        self.rename_volume(&device, text);
    }

    /// Renames the volume whose device node is `device`. An invalid label is
    /// told and nothing runs; the current label is a no-op.
    pub fn rename_volume(&mut self, device: &str, label: &str) {
        self.change_volume(device, Change::Rename(label.to_owned()));
    }

    /// Formats the volume whose device node is `device` as `fstype`, or, with
    /// `whole_disk`, wipes its whole drive into one new partition.
    pub fn format_volume(
        &mut self,
        device: &str,
        fstype: &str,
        label: &str,
        quick: bool,
        whole_disk: bool,
    ) {
        let uuid = match &self.devices.chosen {
            Some((chosen, uuid)) if chosen == device => uuid.clone(),
            _ => String::new(),
        };
        self.change_volume(
            device,
            Change::Format {
                uuid,
                fstype: fstype.to_owned(),
                label: label.to_owned(),
                quick,
                whole_disk,
            },
        );
    }

    fn change_volume(&mut self, device: &str, change: Change) {
        if self.devices.busy {
            return;
        }
        let Some(volume) = find_volume(&self.devices.volumes, device).cloned() else {
            return self.told(copy::VOLUME_GONE);
        };
        if let Change::Format { uuid, .. } = &change {
            if !drives::same_content(uuid, Some(&volume.uuid)) {
                return self.told(drives::CHANGED);
            }
        }
        if volume.system {
            return self.told(copy::VOLUME_SYSTEM);
        }
        let (fstype, label) = match &change {
            Change::Rename(label) => (volume.fs_type.as_str(), label.as_str()),
            Change::Format { fstype, label, .. } => (fstype.as_str(), label.as_str()),
        };
        if matches!(&change, Change::Format { fstype, .. } if !drives::FS_TYPES.contains(&fstype.as_str()))
        {
            return self.told(copy::VOLUME_FS_UNKNOWN);
        }
        if let Some(error) = drives::label_error(fstype, label) {
            return self.told(&error);
        }
        if matches!(&change, Change::Rename(label)
            if drives::normalize_label(&volume.fs_type, label) == volume.label)
        {
            return;
        }
        let path = volume.object_path;
        self.run_disk(match change {
            Change::Rename(label) => DiskWork::Rename {
                path,
                device: volume.device,
                label,
            },
            Change::Format {
                uuid,
                fstype,
                label,
                quick,
                whole_disk,
            } => DiskWork::Format {
                path,
                device: volume.device,
                uuid,
                fstype,
                label,
                quick,
                whole_disk,
            },
        });
    }

    fn told(&mut self, line: &str) {
        self.notice(line.to_owned(), NoticeKind::Error, "circle-alert");
    }

    /// Starts `work` on a worker, with its running notice.
    pub(super) fn run_disk(&mut self, work: DiskWork) {
        let (running, _, icon) = work.words();
        self.devices.busy = true;
        self.notice(running.to_owned(), NoticeKind::Info, icon);
        let started = self
            .ops
            .runner
            .run(disk::run(work, self.devices.bus.clone()), None);
        if let Err(error) = started {
            self.devices.busy = false;
            self.start_failed(&error);
        }
        self.follow_format();
    }

    /// Disk work ended: the list is read again either way (a failed format
    /// can still have changed the partition table or left the volume
    /// unmounted), and the person is told.
    pub(super) fn disk_done(&mut self, done: DiskDone) {
        self.devices.busy = false;
        if let Some(model) = &self.devices.model {
            model.reload_volumes();
        }
        let (_, settled, icon) = done.work.words();
        match (done.result, &done.work) {
            (Ok(mount), DiskWork::Mount { open: true, .. }) if !mount.is_empty() => {
                let tab = self.window.active_tab_id();
                self.go(tab, Go::To(PathBuf::from(mount)), std::time::Instant::now());
            }
            (Ok(_), _) => self.notice(settled.to_owned(), NoticeKind::Info, icon),
            (Err(error), _) => self.notice(error, NoticeKind::Error, "circle-alert"),
        }
        self.follow_format();
    }
}

#[cfg(test)]
mod tests;
