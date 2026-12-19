//! The phones section: Magnetita's records (`devices.rs`) as side-panel rows,
//! and the name a phone's mount shows instead of its stable id (Qt
//! `controller/mounts.rs`).

use std::path::{Path, PathBuf};

use crate::{devices::Device, sidedata::Phone};

/// A mount path as a location, `None` for a phone that has none yet (not
/// mounted: the row is not openable).
pub fn mount_of(device: &Device) -> Option<PathBuf> {
    (!device.mount_path.is_empty()).then(|| PathBuf::from(&device.mount_path))
}

/// The rows of the phones section, in Magnetita's order.
pub fn rows(devices: &[Device]) -> Vec<Phone> {
    devices
        .iter()
        .map(|device| Phone {
            id: device.id.clone(),
            label: device.name.clone(),
            connected: device.connected,
            mount: mount_of(device),
        })
        .collect()
}

/// The name a location shows: a phone's mount reads as the phone's name, since
/// Magnetita mounts by stable device id and that detail must not reach a tab
/// or a heading. Anything else keeps its base name.
pub fn visible_location_name(path: &Path, phones: &[Phone]) -> String {
    let shown = path.to_string_lossy();
    let normalized = shown.trim_end_matches('/');
    if normalized.is_empty() {
        return "/".to_owned();
    }
    if let Some(phone) = phones.iter().find(|phone| {
        !phone.label.is_empty()
            && phone
                .mount
                .as_ref()
                .is_some_and(|mount| mount.to_string_lossy().trim_end_matches('/') == normalized)
    }) {
        return phone.label.clone();
    }
    Path::new(normalized)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| normalized.to_owned())
}
