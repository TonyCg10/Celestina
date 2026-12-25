//! Permisos: the entries the editor lists even when they are off, in Flatseal's order, and their names.

use calisto_client::Permission;

use crate::copy;

/// An entry the editor always lists; `broad` marks the ones that leave the sandbox.
pub struct Known {
    pub entry: &'static str,
    pub broad: bool,
}

const fn known(entry: &'static str) -> Known {
    Known {
        entry,
        broad: false,
    }
}

const fn broad(entry: &'static str) -> Known {
    Known { entry, broad: true }
}

const SHARED: &[Known] = &[known("network"), known("ipc")];
const SOCKETS: &[Known] = &[
    known("wayland"),
    broad("x11"),
    known("fallback-x11"),
    known("pulseaudio"),
    broad("session-bus"),
    broad("system-bus"),
    known("ssh-auth"),
    known("pcsc"),
    known("cups"),
    known("gpg-agent"),
];
const DEVICES: &[Known] = &[
    known("dri"),
    known("input"),
    known("kvm"),
    known("shm"),
    broad("all"),
];
const FEATURES: &[Known] = &[
    known("devel"),
    known("multiarch"),
    known("bluetooth"),
    known("canbus"),
    known("per-app-dev-shm"),
];
const FILESYSTEMS: &[Known] = &[
    broad("host"),
    known("host-os"),
    known("host-etc"),
    broad("home"),
];

/// The groups of an override's `[Context]`, in the order the editor shows them.
pub fn order() -> [Permission; 6] {
    [
        Permission::Shared,
        Permission::Sockets,
        Permission::Devices,
        Permission::Features,
        Permission::Filesystems,
        Permission::Persistent,
    ]
}

/// The entries listed for `permission` whether or not the application uses them.
pub fn entries(permission: &Permission) -> &'static [Known] {
    match permission {
        Permission::Shared => SHARED,
        Permission::Sockets => SOCKETS,
        Permission::Devices => DEVICES,
        Permission::Features => FEATURES,
        Permission::Filesystems => FILESYSTEMS,
        _ => &[],
    }
}

/// What the row says: the Spanish name, or the entry as Calisto wrote it when this window has none.
pub fn label(permission: &Permission, entry: &str) -> String {
    copy::permissions::label(permission.as_str(), entry)
        .map_or_else(|| entry.to_owned(), str::to_owned)
}

/// The title of a group: the Spanish one, or the raw word of a permission this window does not know.
pub fn title(permission: &Permission) -> String {
    copy::permissions::group(permission.as_str())
        .map_or_else(|| permission.as_str().to_owned(), str::to_owned)
}

/// Whether the editor lists `entry` of `permission` on its own.
pub fn is_listed(permission: &Permission, entry: &str) -> bool {
    entries(permission).iter().any(|known| known.entry == entry)
}
