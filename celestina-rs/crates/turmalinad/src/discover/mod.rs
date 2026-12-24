//! Discovery: `hidraw` nodes from sysfs and an inotify watch, paired
//! Bluetooth devices from BlueZ, and batteries the kernel publishes.

pub(crate) mod bluez;
pub(crate) mod hidraw;
pub(crate) mod power;
pub(crate) mod run;

use std::path::Path;

use celestina_core::atomic_file;

/// sysfs attributes and uevent files are small; anything longer is not one.
pub(crate) const ATTR_MAX: u64 = 4096;

/// A sysfs text attribute, trimmed; `None` when absent, unreadable or too long.
pub(crate) fn attr(path: &Path) -> Option<String> {
    let bytes = atomic_file::read_bounded(path, ATTR_MAX).ok()??;
    String::from_utf8(bytes).ok().map(|s| s.trim().to_owned())
}
