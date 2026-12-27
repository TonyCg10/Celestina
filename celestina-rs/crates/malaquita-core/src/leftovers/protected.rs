//! The roots applications leave folders in, and the list of what is never offered.

use std::path::{Component, Path, PathBuf};

/// A folder whose direct children are elements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Root(pub &'static str);

impl Root {
    #[must_use]
    pub fn under(self, home: &Path) -> PathBuf {
        if self.0.is_empty() {
            home.to_path_buf()
        } else {
            home.join(self.0)
        }
    }
}

/// The roots; `""` is the home itself.
pub const ROOTS: [Root; 10] = [
    Root(".config"),
    Root(".local/share"),
    Root(".local/state"),
    Root(".cache"),
    Root(".var/app"),
    Root(""),
    Root(".config/autostart"),
    Root(".config/systemd/user"),
    Root(".local/share/applications"),
    Root(".local/bin"),
];

/// Parents of roots, protected like the roots themselves.
const HOLDERS: [&str; 3] = [".local", ".var", ".config/systemd"];

/// Components that are never offered, wherever they sit.
const NEVER: [&str; 20] = [
    "gnupg",
    "pki",
    "password-store",
    ".ssh",
    ".gnupg",
    ".pki",
    ".password-store",
    "keyrings",
    "trash",
    ".trash",
    "dconf",
    "fontconfig",
    "mimeapps.list",
    "niri",
    "celestina",
    "melibea",
    "calisto",
    "barita",
    "siderita",
    "malaquita",
];

/// The rest of the suite's applications.
const SUITE: [&str; 10] = [
    "berilo",
    "calcita",
    "cuprita",
    "fluorita",
    "grafita",
    "hematita",
    "magnetita",
    "pirita",
    "selenita",
    "turmalina",
];

/// Component prefixes that are never offered.
const NEVER_PREFIX: [&str; 9] = [
    "calisto-",
    "org.calisto.",
    "niri-",
    "gtk-",
    ".gtkrc",
    "user-dirs.",
    "org.celestina.",
    "celestina-",
    "melibea-",
];

/// Folders and files every application shares: never offered by their own name, dot or not.
const SHARED: [&str; 22] = [
    "icons",
    "themes",
    "fonts",
    "mime",
    "flatpak",
    "containers",
    "applications",
    "menus",
    "desktop-directories",
    "environment.d",
    "systemd",
    "pulse",
    "pipewire",
    "wireplumber",
    "bashrc",
    "bash_profile",
    "profile",
    "zshrc",
    "zshenv",
    "git",
    "gitconfig",
    "bash_logout",
];

/// Unit and entry endings that are not part of a program's name.
const UNIT_ENDINGS: [&str; 8] = [
    ".d",
    ".wants",
    ".requires",
    ".service",
    ".timer",
    ".socket",
    ".desktop",
    ".target",
];

fn without_endings(mut name: &str) -> &str {
    while let Some(cut) = UNIT_ENDINGS.iter().find_map(|end| name.strip_suffix(end)) {
        name = cut;
    }
    name
}

/// Whether `path` is a direct child of a root, written plainly.
#[must_use]
pub fn element(home: &Path, path: &Path) -> bool {
    let plain = path
        .components()
        .all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
    plain
        && path.file_name().is_some()
        && ROOTS
            .iter()
            .any(|root| path.parent() == Some(root.under(home).as_path()))
}

/// Whether `path` is a folder or file of the person's documents: in the home without a dot.
#[must_use]
pub fn is_document(home: &Path, path: &Path) -> bool {
    path.parent() == Some(home)
        && path
            .file_name()
            .is_some_and(|name| !name.to_string_lossy().starts_with('.'))
}

/// Whether `path` is never offered. `own_box` names the `AppImage` being removed, whose home is
/// the one thing of Calisto that may go.
#[must_use]
pub fn is_protected(home: &Path, path: &Path, own_box: Option<&str>) -> bool {
    let Ok(rest) = path.strip_prefix(home) else {
        return true;
    };
    if !rest.components().all(|c| matches!(c, Component::Normal(_))) {
        return true;
    }
    if let Some(name) = own_box {
        let own = Path::new(super::BOX_HOMES).join(format!("{}{name}", super::BOX_PREFIX));
        if !name.is_empty() && !name.contains('/') && rest == own {
            return false;
        }
    }
    if rest.as_os_str().is_empty()
        || ROOTS.iter().any(|root| rest == Path::new(root.0))
        || HOLDERS.iter().any(|holder| rest == Path::new(holder))
    {
        return true;
    }
    let last = rest
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let last_bare = last.strip_prefix('.').unwrap_or(&last);
    if SHARED.contains(&last_bare) || last.ends_with(".wants") || last.ends_with(".requires") {
        return true;
    }
    rest.components().any(|part| {
        let part = part.as_os_str().to_string_lossy().to_lowercase();
        let bare = part.strip_prefix('.').unwrap_or(&part);
        let program = without_endings(bare);
        // A daemon of the suite is its name and a `d`.
        let names = [
            Some(part.as_str()),
            Some(bare),
            Some(program),
            program.strip_suffix('d'),
        ];
        names
            .into_iter()
            .flatten()
            .any(|name| NEVER.contains(&name) || SUITE.contains(&name))
            || NEVER_PREFIX
                .iter()
                .any(|n| part.starts_with(n) || bare.starts_with(n))
    })
}
