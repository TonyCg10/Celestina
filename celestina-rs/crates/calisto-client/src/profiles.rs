//! Isolated profiles (protocol 8): the `profiles` and `profile_candidates` areas, the folders
//! `profile_find` proposes, and the bounds of the profile actions.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::proto::{open_enum, Action};

open_enum!(PortalKey {
    FileChooser => "file-chooser",
    Camera => "camera",
    Screenshot => "screenshot",
    Screencast => "screencast",
    Notifications => "notifications",
    OpenUri => "open-uri",
});
open_enum!(PathMode { Ro => "ro", Rw => "rw" });
open_enum!(ProfileKey { Network => "network", Pulseaudio => "pulseaudio", Dri => "dri", Look => "look", X11 => "x11" });
open_enum!(ProfileBusPolicy { Own => "own", Talk => "talk" });

/// A profile or `AppImage` name: `[a-z0-9][a-z0-9-]{0,62}`.
#[must_use]
pub fn valid_profile_name(name: &str) -> bool {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    name.len() <= 63
        && name.bytes().next().is_some_and(plain)
        && name.bytes().all(|b| plain(b) || b == b'-')
}

/// A desktop entry's file name, 1 to 255 bytes, never a path.
#[must_use]
pub fn valid_entry_name(entry: &str) -> bool {
    (1..=255).contains(&entry.len()) && !entry.contains(['/', '\0'])
}

/// A session-bus name, 1 to 255 bytes.
#[must_use]
pub fn valid_bus_name(name: &str) -> bool {
    (1..=255).contains(&name.len()) && !name.contains('\0')
}

/// The switches of a profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileValues {
    pub network: bool,
    pub pulseaudio: bool,
    pub dri: bool,
    pub look: bool,
    /// v11: the profile has an X server of its own. Absent on the wire when it does not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub x11: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfilePathItem {
    pub path: String,
    pub mode: PathMode,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileBusItem {
    pub name: String,
    pub policy: ProfileBusPolicy,
}

/// Why the file cannot be used; `line` and `key` are `null` when the error has none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileError {
    pub line: Option<u32>,
    pub key: Option<String>,
    pub text: String,
}

/// The last launch the launcher refused.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileFailure {
    pub at: String,
    pub reason: String,
}

/// The menu entry and the hiding entry; `prior` says the person's own entry was replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileLauncher {
    pub menu: String,
    pub hides: String,
    pub prior: bool,
}

/// One profile; key = profile name. With `error` set the values may be empty.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileItem {
    pub key: String,
    pub id: String,
    pub name: String,
    pub entry: String,
    pub exec: Vec<String>,
    pub values: ProfileValues,
    pub paths: Vec<ProfilePathItem>,
    pub portals: Vec<PortalKey>,
    pub bus: Vec<ProfileBusItem>,
    pub home: String,
    pub hand_edited: bool,
    pub error: Option<ProfileError>,
    pub running: u32,
    pub last_failure: Option<ProfileFailure>,
    pub launcher: ProfileLauncher,
    pub mime: Vec<String>,
}

/// Why an entry needs X11, so it gets no profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum X11Rule {
    /// The word of the `Exec` line that forces X11.
    ExecForces(String),
    /// The binary names `libX11` and no Wayland-capable toolkit.
    LoadsX11Only,
    #[serde(untagged)]
    Other(String),
}

/// One system entry without a profile; key = its file name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CandidateItem {
    pub key: String,
    pub entry: String,
    pub name: String,
    pub icon: Option<String>,
    pub exec: Vec<String>,
    pub x11: Option<X11Rule>,
    pub shell_exec: bool,
    /// The person already has an entry of this name of their own.
    pub own_entry: bool,
    /// What shows it carries Chromium: a warning (it will probably exit), never a refusal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chromium: Option<String>,
}

/// One folder `profile_find` proposes, with the rule that matched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FoundFolder {
    pub path: String,
    pub why: String,
}

/// `overview.profiles`; `panic` is the state of the panic flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewProfiles {
    pub count: u32,
    pub running: u32,
    pub panic: bool,
    pub errors: u32,
    /// v11: whether the programs for an own X server are installed. `None` is a service below
    /// v11 (or an area that is not ready), never "they are missing".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x11_ready: Option<bool>,
}

/// Whether Calisto can give an application an X server of its own, from `overview.profiles`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum X11Support {
    /// It can.
    Ready,
    /// Calisto 0.12 or later without the programs for it (`xwayland-satellite`).
    BridgeMissing,
    /// The service says nothing of it: a Calisto before 0.12.
    Older,
    /// `overview.profiles` is not there: no link, no snapshot yet, or profiles not ready. Says
    /// nothing about the version or the programs.
    Unknown,
}

impl Action {
    /// The profile an action addresses by name.
    #[must_use]
    pub fn profile_name(&self) -> Option<&str> {
        match self {
            Action::ProfileSet { name, .. }
            | Action::ProfilePath { name, .. }
            | Action::ProfilePortal { name, .. }
            | Action::ProfileBus { name, .. }
            | Action::ProfileRemove { name }
            | Action::HandedWithdraw { name, .. } => Some(name),
            _ => None,
        }
    }
}
