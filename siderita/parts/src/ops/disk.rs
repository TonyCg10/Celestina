//! Disk work on removable volumes (Qt `controller/mounts.rs` and
//! `drives.rs`): mount, unmount, rename and format through UDisks2 on a
//! worker. It can wait on a polkit prompt or overwrite a disk for minutes, so
//! it is a notice and a busy flag, never a job of the P2 row.

use std::sync::Arc;

use zbus::blocking::Connection;

use super::{OpEvent, Work};

/// How a worker reaches UDisks2: the system bus, or a private one in tests.
pub type Bus = Arc<dyn Fn() -> Result<Connection, String> + Send + Sync>;

/// The system bus, connected when the work runs.
pub fn system_bus() -> Bus {
    Arc::new(crate::volumes::system_bus)
}

/// A change to a volume, named by its UDisks2 object and its device node.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DiskWork {
    /// `open`: navigate to the mount point once it is mounted.
    Mount {
        path: String,
        open: bool,
    },
    Unmount {
        path: String,
    },
    Rename {
        path: String,
        device: String,
        label: String,
    },
    Format {
        path: String,
        device: String,
        uuid: String,
        fstype: String,
        label: String,
        quick: bool,
        whole_disk: bool,
    },
}

impl DiskWork {
    /// The notice that stands while it runs and the one that settles it.
    pub fn words(&self) -> (&'static str, &'static str, &'static str) {
        use crate::copy;
        match self {
            DiskWork::Mount { .. } => (copy::MOUNTING, copy::MOUNTED, "hard-drive"),
            DiskWork::Unmount { .. } => (copy::UNMOUNTING, copy::UNMOUNTED, "unplug"),
            DiskWork::Rename { .. } => (copy::RENAMING_VOLUME, copy::VOLUME_RENAMED, "pencil"),
            DiskWork::Format { .. } => (copy::FORMATTING, copy::VOLUME_FORMATTED, "eraser"),
        }
    }
}

/// What a finished piece of disk work reports.
#[derive(Debug)]
pub struct DiskDone {
    pub work: DiskWork,
    /// The mount point of a mount; empty otherwise. The failure is UDisks2's
    /// own message, already short and Spanish where the Qt build had it so.
    pub result: Result<String, String>,
}

/// Runs `work` on `bus`. A rename or a format takes the process's one
/// drive-operation slot first, so two never run under each other.
pub fn run(work: DiskWork, bus: Bus) -> Work {
    Box::new(move |emit| {
        let changes = !matches!(work, DiskWork::Mount { .. } | DiskWork::Unmount { .. });
        let claim = if changes {
            crate::drives::claim()
        } else {
            None
        };
        let result = if changes && claim.is_none() {
            Err(crate::copy::VOLUME_BUSY.to_owned())
        } else {
            bus().and_then(|connection| perform(&connection, &work))
        };
        drop(claim);
        emit(OpEvent::Disk(Box::new(DiskDone { work, result })));
    })
}

fn perform(connection: &Connection, work: &DiskWork) -> Result<String, String> {
    match work {
        DiskWork::Mount { path, .. } => crate::volumes::mount_on(connection, path),
        DiskWork::Unmount { path } => {
            crate::volumes::unmount_on(connection, path).map(|()| String::new())
        }
        DiskWork::Rename {
            path,
            device,
            label,
        } => crate::drives::set_label_on(connection, path, device, label).map(|()| String::new()),
        DiskWork::Format {
            path,
            device,
            uuid,
            fstype,
            label,
            quick,
            whole_disk: false,
        } => crate::drives::format_partition_on(
            connection, path, device, uuid, fstype, label, *quick,
        )
        .map(|()| String::new()),
        DiskWork::Format {
            path,
            device,
            uuid,
            fstype,
            label,
            quick,
            whole_disk: true,
        } => crate::drives::format_whole_disk_on(
            connection, path, device, uuid, fstype, label, *quick,
        )
        .map(|()| String::new()),
    }
}
