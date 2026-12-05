//! The notices of removable storage (CEL-I-044): one per drive, updated in
//! place as the drive mounts, ejects and fails. [`incoming`] builds what the
//! notification server shows for each [`NoticeState`]; [`parse_key`] reads the
//! action a person pressed; [`open_target`] names the folder "Abrir" opens.
//!
//! Nothing here runs a command or reads a disk. The paths come from udisks'
//! `MountPoints` (the domain keeps only absolute ones); a device's name only
//! ever lands in text.

use std::path::{Path, PathBuf};

use celestina_shell::notifications::{Incoming, NoticeSource, Origin, ShellOrigin, Urgency};
use celestina_shell::storage::{
    clean_text, Device, DriveId, EjectError, FsState, StorageState, MAX_PATH_BYTES,
};

use crate::copy;

/// What a drive's notice says now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeState {
    Mounted,
    Ejecting,
    Ejected,
    Busy,
    Unrecognized,
    Encrypted,
    MountFailed,
    EjectFailed,
}

/// The button a person pressed on a storage notice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeAction {
    Open,
    Eject,
    Retry,
}

const KEY_OPEN: &str = "open";
const KEY_EJECT: &str = "eject";
const KEY_RETRY: &str = "retry";

/// The action behind `key`; any key this module did not offer is `None`.
#[must_use]
pub fn parse_key(key: &str) -> Option<NoticeAction> {
    match key {
        KEY_OPEN => Some(NoticeAction::Open),
        KEY_EJECT => Some(NoticeAction::Eject),
        KEY_RETRY => Some(NoticeAction::Retry),
        _ => None,
    }
}

/// The identity of the notice of the drive that has `slot`.
#[must_use]
pub fn origin(slot: u64) -> ShellOrigin {
    ShellOrigin {
        source: NoticeSource::Storage,
        slot,
    }
}

/// The first mount point of each mounted volume of `device`.
pub(crate) fn mounted_points(device: &Device) -> Vec<&Path> {
    device
        .volumes
        .iter()
        .filter_map(|volume| match &volume.state {
            FsState::Mounted(points) => points.first().map(PathBuf::as_path),
            _ => None,
        })
        .collect()
}

/// The name a person reads for `device`: its own, else the fallback (the
/// domain leaves a device that reports nothing usable nameless).
pub(crate) fn display_name(device: &Device) -> &str {
    if device.name.is_empty() {
        copy::STORAGE_FALLBACK_NAME
    } else {
        &device.name
    }
}

fn mounted_volumes(device: &Device) -> usize {
    device
        .volumes
        .iter()
        .filter(|v| matches!(v.state, FsState::Mounted(_)))
        .count()
}

fn title(device: &Device) -> String {
    // A device the state never listed has no size: no "de 0 B".
    if device.size == 0 {
        copy::storage_kind_word(device.kind).to_owned()
    } else {
        copy::storage_title(device.kind, device.size)
    }
}

/// The notice of `device` in `state`, for the drive with `slot`.
#[must_use]
pub fn incoming(state: NoticeState, device: &Device, slot: u64) -> Incoming {
    let name = display_name(device);
    let mut summary = title(device);
    let mut notice = Incoming {
        app_name: copy::STORAGE_NOTICE_APP.to_owned(),
        urgency: Urgency::Normal,
        expire_timeout: 0,
        origin: Origin::Shell(origin(slot)),
        ..Incoming::default()
    };
    match state {
        NoticeState::Mounted => {
            notice.body = match (mounted_volumes(device), mounted_points(device).first()) {
                // The path comes from udisks: cleaned like a name for the
                // text; "Abrir" opens the path itself.
                (1, Some(path)) => {
                    copy::storage_mounted_at(&clean_text(&path.to_string_lossy(), MAX_PATH_BYTES))
                }
                (n, _) => copy::storage_volumes_mounted(n),
            };
            notice.actions = vec![
                KEY_OPEN.to_owned(),
                copy::STORAGE_OPEN.to_owned(),
                KEY_EJECT.to_owned(),
                copy::STORAGE_EJECT.to_owned(),
            ];
        }
        NoticeState::Ejecting => {
            notice.body = copy::storage_ejecting_body(name);
            notice.busy = true;
        }
        NoticeState::Ejected => {
            summary = copy::STORAGE_EJECTED.to_owned();
            notice.body = copy::storage_ejected_body(name);
            notice.expire_timeout = -1;
        }
        NoticeState::Busy => {
            notice.body = copy::storage_eject_failed(EjectError::Busy, name);
            notice.actions = vec![KEY_RETRY.to_owned(), copy::STORAGE_RETRY.to_owned()];
        }
        NoticeState::EjectFailed => {
            notice.body = copy::storage_eject_failed(EjectError::Failed, name);
        }
        NoticeState::Unrecognized => notice.body = copy::STORAGE_UNRECOGNIZED.to_owned(),
        NoticeState::Encrypted => notice.body = copy::STORAGE_ENCRYPTED.to_owned(),
        NoticeState::MountFailed => notice.body = copy::storage_mount_failed(name),
    }
    notice.summary = summary;
    notice
}

/// The folder "Abrir" opens for `drive`: the mount point of a one-volume
/// drive; for several volumes the directory they share (never `/`), else the
/// first mount point. `None` when nothing of the drive is mounted.
#[must_use]
pub fn open_target(state: &StorageState, drive: &DriveId) -> Option<PathBuf> {
    let device = state.devices.iter().find(|d| &d.drive == drive)?;
    let points = mounted_points(device);
    let first = *points.first()?;
    if points.len() > 1 {
        let common = points
            .iter()
            .map(|p| p.parent())
            .try_fold(first.parent(), |acc, parent| (acc == parent).then_some(acc))
            .flatten()
            .filter(|p| p.is_absolute() && *p != Path::new("/"));
        if let Some(parent) = common {
            return Some(parent.to_path_buf());
        }
    }
    Some(first.to_path_buf())
}

/// The folder "Todas las unidades" opens: the parent of the first mounted
/// device's mount point (the person's media directory); `None` while nothing
/// is mounted or the parent is `/`.
#[must_use]
pub fn open_all_target(state: &StorageState) -> Option<PathBuf> {
    let device = state.mounted_devices().next()?;
    let first = *mounted_points(device).first()?;
    first
        .parent()
        .filter(|p| p.is_absolute() && *p != Path::new("/"))
        .map(Path::to_path_buf)
        .or_else(|| Some(first.to_path_buf()))
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;

    use celestina_shell::storage::{BlockId, Kind, Volume};

    use super::*;
    use crate::pieces::tests_support::storage_device;

    fn stick() -> Device {
        storage_device(
            "KINGSTON",
            Kind::Usb,
            FsState::Mounted(vec!["/run/media/fake/KINGSTON".into()]),
        )
    }

    fn state_of(device: Device) -> StorageState {
        StorageState {
            devices: vec![device],
            available: true,
            ..StorageState::default()
        }
    }

    #[test]
    fn a_mounted_notice_has_open_and_eject_and_stays() {
        let n = incoming(NoticeState::Mounted, &stick(), 1);
        assert_eq!(n.summary, "USB de 32 GB");
        assert_eq!(n.body, "Montado en /run/media/fake/KINGSTON");
        assert_eq!(n.actions, ["open", "Abrir", "eject", "Expulsar"]);
        assert_eq!(n.expire_timeout, 0);
        assert_eq!(
            n.origin,
            Origin::Shell(ShellOrigin {
                source: NoticeSource::Storage,
                slot: 1
            })
        );
    }

    #[test]
    fn several_volumes_say_how_many() {
        let mut device = stick();
        let mut second = device.volumes[0].clone();
        second.block = BlockId::new("/org/freedesktop/UDisks2/block_devices/x2").expect("block");
        second.state = FsState::Mounted(vec!["/run/media/fake/OTHER".into()]);
        device.volumes.push(second);
        assert_eq!(
            incoming(NoticeState::Mounted, &device, 1).body,
            copy::storage_volumes_mounted(2)
        );
    }

    #[test]
    fn an_ejecting_notice_updates_in_place_with_a_spinner() {
        let mounted = incoming(NoticeState::Mounted, &stick(), 1);
        let ejecting = incoming(NoticeState::Ejecting, &stick(), 1);
        assert_eq!(mounted.origin, ejecting.origin);
        assert!(ejecting.busy);
        assert!(ejecting.actions.is_empty());
        assert_eq!(ejecting.body, "Expulsando KINGSTON…");
        assert_eq!(ejecting.expire_timeout, 0);
    }

    #[test]
    fn busy_offers_retry_and_names_the_drive() {
        let n = incoming(NoticeState::Busy, &stick(), 1);
        assert_eq!(
            n.body,
            "No se puede expulsar: hay archivos abiertos en KINGSTON"
        );
        assert_eq!(n.actions, ["retry", "Reintentar"]);
        assert_eq!(n.expire_timeout, 0);
    }

    #[test]
    fn ejected_says_it_can_be_removed_and_expires_normally() {
        let n = incoming(NoticeState::Ejected, &stick(), 1);
        assert_eq!(n.summary, "Ya puedes quitarlo");
        assert_eq!(n.body, "KINGSTON se ha expulsado.");
        assert_eq!(n.expire_timeout, -1);
        assert!(n.actions.is_empty());
        assert!(!n.busy);
    }

    #[test]
    fn unrecognized_and_encrypted_have_no_actions() {
        for (state, body) in [
            (NoticeState::Unrecognized, "Formato no reconocido"),
            (NoticeState::Encrypted, "Disco cifrado"),
            (NoticeState::MountFailed, "No se pudo montar KINGSTON"),
            (NoticeState::EjectFailed, "No se pudo expulsar KINGSTON"),
        ] {
            let n = incoming(state, &stick(), 2);
            assert!(n.actions.is_empty(), "{state:?}");
            assert_eq!(n.body, body);
            assert_eq!(n.expire_timeout, 0, "{state:?}");
        }
    }

    #[test]
    fn keys_parse_and_garbage_is_ignored() {
        assert_eq!(parse_key("open"), Some(NoticeAction::Open));
        assert_eq!(parse_key("eject"), Some(NoticeAction::Eject));
        assert_eq!(parse_key("retry"), Some(NoticeAction::Retry));
        assert_eq!(parse_key("eject:../x"), None);
        assert_eq!(parse_key(""), None);
    }

    #[test]
    fn open_uses_the_mount_point_only() {
        for label in ["-rf", "../x"] {
            let mut device = stick();
            device.name = label.to_owned();
            device.volumes[0].label = label.to_owned();
            let state = state_of(device.clone());
            let target = open_target(&state, &device.drive).expect("a target");
            assert_eq!(target, PathBuf::from("/run/media/fake/KINGSTON"));
            let argv = crate::launcher::spawn::open_argv(target.as_os_str());
            assert_eq!(
                argv,
                ["setsid", "-f", "xdg-open", "/run/media/fake/KINGSTON"]
                    .map(OsString::from)
                    .to_vec()
            );
        }
    }

    #[test]
    fn several_volumes_open_their_shared_directory() {
        let mut device = stick();
        let mut second: Volume = device.volumes[0].clone();
        second.block = BlockId::new("/org/freedesktop/UDisks2/block_devices/x2").expect("block");
        second.state = FsState::Mounted(vec!["/run/media/fake/OTHER".into()]);
        device.volumes.push(second.clone());
        let state = state_of(device.clone());
        assert_eq!(
            open_target(&state, &device.drive),
            Some(PathBuf::from("/run/media/fake"))
        );
        // Mounted in unrelated places: the first one.
        device.volumes[1].state = FsState::Mounted(vec!["/mnt/other".into()]);
        let state = state_of(device.clone());
        assert_eq!(
            open_target(&state, &device.drive),
            Some(PathBuf::from("/run/media/fake/KINGSTON"))
        );
        assert_eq!(
            open_all_target(&state),
            Some(PathBuf::from("/run/media/fake"))
        );
    }

    #[test]
    fn nothing_mounted_has_no_target() {
        let device = storage_device("X", Kind::Usb, FsState::Unmounted);
        let state = state_of(device.clone());
        assert_eq!(open_target(&state, &device.drive), None);
        assert_eq!(open_all_target(&state), None);
    }

    #[test]
    fn a_nameless_device_is_called_by_the_fallback_name() {
        let mut device = stick();
        device.name = String::new();
        assert_eq!(
            incoming(NoticeState::Ejecting, &device, 1).body,
            format!("Expulsando {}…", copy::STORAGE_FALLBACK_NAME)
        );
        assert_eq!(
            incoming(NoticeState::EjectFailed, &device, 1).body,
            format!("No se pudo expulsar {}", copy::STORAGE_FALLBACK_NAME)
        );
    }

    #[test]
    fn a_hostile_mount_path_is_cleaned_in_the_text_only() {
        let hostile = "/run/media/fake/A\u{202e}B\nC";
        let device = storage_device(
            "KINGSTON",
            Kind::Usb,
            FsState::Mounted(vec![hostile.into()]),
        );
        assert_eq!(
            incoming(NoticeState::Mounted, &device, 1).body,
            "Montado en /run/media/fake/ABC"
        );
        let state = state_of(device.clone());
        assert_eq!(
            open_target(&state, &device.drive),
            Some(PathBuf::from(hostile)),
            "the path opened is udisks' own"
        );
    }
}
