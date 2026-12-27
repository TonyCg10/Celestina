//! Calisto wire types (protocol v1 to v10): requests, messages, area items, actions and results.
//! Own serde types; open enums keep unknown words as `Other` so a newer Calisto never breaks a page.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

pub use crate::appimages::*;
pub use crate::footprint::*;
pub use crate::handed::*;
use crate::net::{NetRulesItem, RuleDest};
pub use crate::profiles::*;

pub const MAX_REQUEST_BYTES: usize = 64 * 1024;
pub const MAX_MESSAGE_BYTES: usize = 1024 * 1024;
pub const MAX_ACTIONS: usize = 64;
pub const MAX_SUBSCRIBE_AREAS: usize = 8;

/// Defines an enum of wire words with a catch-all `Other` for words this client does not know.
macro_rules! open_enum {
    ($(#[$meta:meta])* $name:ident { $($variant:ident => $word:literal),+ $(,)? }) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $name {
            $($variant,)+
            Other(String),
        }

        impl $name {
            #[must_use]
            pub fn as_str(&self) -> &str {
                match self {
                    $(Self::$variant => $word,)+
                    Self::Other(word) => word,
                }
            }

            #[must_use]
            pub fn from_word(word: &str) -> Self {
                match word {
                    $($word => Self::$variant,)+
                    other => Self::Other(other.to_owned()),
                }
            }
        }

        impl Serialize for $name {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.serialize_str(self.as_str())
            }
        }

        impl<'de> Deserialize<'de> for $name {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let word = String::deserialize(deserializer)?;
                Ok(Self::from_word(&word))
            }
        }
    };
}

pub(crate) use open_enum;

fn is_zero(n: &u32) -> bool {
    *n == 0
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// The areas of all versions. Closed: the client only asks for areas it knows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    Overview,
    Vulnerabilities,
    Sensors,
    Permissions,
    Reviews,
    Listeners,
    Services,
    Drift,
    Flatpak,
    Journal,
    Connections,
    Destinations,
    /// v4: the AUR reviews waiting for the person.
    AurPending,
    Scans,
    Quarantine,
    /// v6: the network rules, the open window and the undone changes.
    NetRules,
    /// v8: one item per isolated profile.
    Profiles,
    /// v8: system entries without a profile.
    ProfileCandidates,
    /// v9: the installed `AppImage`s.
    Appimages,
}

impl Area {
    /// The areas a subscription thread asks for. `Destinations` is not here: it is served per
    /// application through the focus (`Source::focus_destinations`).
    pub const ALL: [Area; 18] = [
        Area::Overview,
        Area::Vulnerabilities,
        Area::Sensors,
        Area::Permissions,
        Area::Reviews,
        Area::Listeners,
        Area::Services,
        Area::Drift,
        Area::Flatpak,
        Area::Journal,
        Area::Connections,
        Area::AurPending,
        Area::Scans,
        Area::Quarantine,
        Area::NetRules,
        Area::Profiles,
        Area::ProfileCandidates,
        Area::Appimages,
    ];

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Area::Overview => "overview",
            Area::Vulnerabilities => "vulnerabilities",
            Area::Sensors => "sensors",
            Area::Permissions => "permissions",
            Area::Reviews => "reviews",
            Area::Listeners => "listeners",
            Area::Services => "services",
            Area::Drift => "drift",
            Area::Flatpak => "flatpak",
            Area::Journal => "journal",
            Area::Connections => "connections",
            Area::Destinations => "destinations",
            Area::AurPending => "aur_pending",
            Area::Scans => "scans",
            Area::Quarantine => "quarantine",
            Area::NetRules => "net_rules",
            Area::Profiles => "profiles",
            Area::ProfileCandidates => "profile_candidates",
            Area::Appimages => "appimages",
        }
    }

    #[must_use]
    pub fn from_name(name: &str) -> Option<Area> {
        Area::ALL
            .into_iter()
            .chain([Area::Destinations])
            .find(|area| area.name() == name)
    }

    /// The first protocol version that serves the area.
    #[must_use]
    pub fn min_version(self) -> u32 {
        match self {
            Area::Flatpak | Area::Journal => 2,
            Area::Connections | Area::Destinations => 3,
            Area::AurPending => 4,
            Area::NetRules => 6,
            Area::Scans | Area::Quarantine => 7,
            Area::Profiles | Area::ProfileCandidates => 8,
            Area::Appimages => 9,
            _ => 1,
        }
    }
}

open_enum!(AreaState { Ready => "ready", Starting => "starting", Unavailable => "unavailable", Disabled => "disabled" });
open_enum!(Mode {
    Observe => "observe",
    Manage => "manage",
    Disabled => "disabled",
    // v6: `calistod` while rules apply.
    Enforce => "enforce",
});
open_enum!(ErrorCode {
    IncompatibleVersion => "incompatible_version",
    InvalidRequest => "invalid_request",
    UnknownArea => "unknown_area",
    Unavailable => "unavailable",
    Unauthorized => "unauthorized",
    Busy => "busy",
    // v6: see `ProtocolError::reason`.
    Refused => "refused",
});
open_enum!(RefusalReason {
    Protected => "protected",
    SelfApp => "self",
    UnblockableKind => "unblockable_kind",
    NeverDestination => "never_destination",
    BadName => "bad_name",
    Limit => "limit",
    Duplicate => "duplicate",
});
open_enum!(RuleState { Kept => "kept", Pending => "pending" });
open_enum!(RevertWhy { Timeout => "timeout", Reverted => "reverted" });
open_enum!(BlockWhy { Protected => "protected", Exe => "exe" });
// The `detail` of the `net_rules` area in `hello`.
open_enum!(NetDetail { Paused => "paused", BadFile => "bad_file" });
open_enum!(AppKind {
    Flatpak => "flatpak",
    Profile => "profile",
    Desktop => "desktop",
    Unit => "unit",
    Exe => "exe",
    Unknown => "unknown",
});
open_enum!(Severity { Critical => "critical", High => "high", Medium => "medium", Low => "low", Unknown => "unknown" });
open_enum!(VulnSource { ArchTracker => "arch_tracker", Aur => "aur", Flatpak => "flatpak" });
open_enum!(Scope { System => "system", User => "user" });
open_enum!(Proto { Tcp => "tcp", Udp => "udp" });
open_enum!(Reach { Internet => "internet", Lan => "lan", Multicast => "multicast" });
open_enum!(Exposure { Loopback => "loopback", Lan => "lan", Any => "any" });
open_enum!(Attribution { Full => "full", OwnOnly => "own_only" });
open_enum!(SensorKind { Camera => "camera", Microphone => "microphone", Screen => "screen" });
open_enum!(SensorVia { Pipewire => "pipewire", V4l2 => "v4l2", Portal => "portal" });
open_enum!(PermSource { Flatpak => "flatpak", Portal => "portal" });
open_enum!(SetBy { App => "app", User => "user", Global => "global" });
open_enum!(ReviewState { Approved => "approved", Stale => "stale", Never => "never" });
open_enum!(DriftKind {
    UnitAdded => "unit_added",
    UnitEnabled => "unit_enabled",
    ListenerAdded => "listener_added",
    AutostartAdded => "autostart_added",
    ForeignPackageAdded => "foreign_package_added",
    SetuidAdded => "setuid_added",
    PermissionGranted => "permission_granted",
});
// Sections of `[Context]` that hold lists of entries.
open_enum!(Permission {
    Shared => "shared",
    Sockets => "sockets",
    Devices => "devices",
    Features => "features",
    Filesystems => "filesystems",
    Persistent => "persistent",
});
open_enum!(EntryMode { Ro => "ro", Rw => "rw", Create => "create" });
open_enum!(Bus { Session => "session", System => "system" });
// `Default` only appears in actions: remove the name from the override.
open_enum!(BusPolicy { Talk => "talk", Own => "own", See => "see", None => "none", Default => "default" });
// The last layer that set a value.
open_enum!(Origin { App => "app", Global => "global", User => "user" });
open_enum!(EntryState { Grant => "grant", Deny => "deny", Default => "default" });
open_enum!(JournalState { Applied => "applied", Undone => "undone" });
open_enum!(ActionKind {
    FlatpakEntry => "flatpak_entry",
    FlatpakBus => "flatpak_bus",
    FlatpakEnv => "flatpak_env",
    FlatpakReset => "flatpak_reset",
    PortalSet => "portal_set",
    PortalDelete => "portal_delete",
    DriftAck => "drift_ack",
    ConnectionNotify => "connection_notify",
    DestinationAck => "destination_ack",
    UnitDisable => "unit_disable",
    UnitMask => "unit_mask",
    UnitStop => "unit_stop",
    AurApprove => "aur_approve",
    AurReject => "aur_reject",
    QuarantineRestore => "quarantine_restore",
    QuarantineMove => "quarantine_move",
    ScanAllowRevoke => "scan_allow_revoke",
    ScanPathAdd => "scan_path_add",
    ScanPathRemove => "scan_path_remove",
    ProfileCreate => "profile_create",
    ProfileSet => "profile_set",
    ProfilePath => "profile_path",
    ProfilePortal => "profile_portal",
    ProfileBus => "profile_bus",
    ProfileRemove => "profile_remove",
    Panic => "panic",
    AppimageInstall => "appimage_install",
    AppimageUpdate => "appimage_update",
    AppimageRollback => "appimage_rollback",
    AppimageRemove => "appimage_remove",
    AppimageKeyAccept => "appimage_key_accept",
    AppimageKeyReject => "appimage_key_reject",
    AppimageCancel => "appimage_cancel",
    AppimageDismiss => "appimage_dismiss",
    HandedWithdraw => "handed_withdraw",
});

impl ActionKind {
    /// The first protocol version that accepts the kind; an unknown one reads as 2.
    #[must_use]
    pub fn min_version(&self) -> u32 {
        match self {
            Self::ConnectionNotify | Self::DestinationAck => 3,
            Self::AurApprove | Self::AurReject => 4,
            Self::UnitDisable | Self::UnitMask | Self::UnitStop => 5,
            Self::QuarantineRestore
            | Self::QuarantineMove
            | Self::ScanAllowRevoke
            | Self::ScanPathAdd
            | Self::ScanPathRemove => 7,
            Self::ProfileCreate
            | Self::ProfileSet
            | Self::ProfilePath
            | Self::ProfilePortal
            | Self::ProfileBus
            | Self::ProfileRemove
            | Self::Panic => 8,
            Self::AppimageInstall
            | Self::AppimageUpdate
            | Self::AppimageRollback
            | Self::AppimageRemove
            | Self::AppimageKeyAccept
            | Self::AppimageKeyReject
            | Self::AppimageCancel
            | Self::AppimageDismiss => 9,
            Self::HandedWithdraw => 10,
            _ => 2,
        }
    }
}
open_enum!(EngineState {
    Idle => "idle",
    Running => "running",
    Unavailable => "unavailable",
    Missing => "missing",
    Off => "off",
});
open_enum!(ScanKind { Arrival => "arrival", Daily => "daily", Quick => "quick", Path => "path" });
open_enum!(WatchKind { Default => "default", Added => "added" });
open_enum!(QuarantineState { Quarantined => "quarantined", Held => "held", Gone => "gone" });
open_enum!(ScanWord { Quick => "quick", Daily => "daily", Path => "path" });
open_enum!(UnitOp { Disable => "disable", Mask => "mask", Stop => "stop" });
open_enum!(ResultStatus {
    Applied => "applied",
    Already => "already",
    Refused => "refused",
    Denied => "denied",
    NoAgent => "no_agent",
    Failed => "failed",
    // v9: a long job was started; see `ActionResult::job`.
    Accepted => "accepted",
});
open_enum!(Reason {
    Disabled => "disabled",
    InvalidTarget => "invalid_target",
    TooLarge => "too_large",
    ChangedSince => "changed_since",
    Io => "io",
    Bus => "bus",
    Protected => "protected",
    // v4: `changed` is the package not being the one the person reviewed.
    Changed => "changed",
    // `typed_mismatch`: a serious report needs the package name typed.
    TypedMismatch => "typed_mismatch",
    // `not_pending`: no review waits for that package base.
    NotPending => "not_pending",
    Busy => "busy",
    // v8 and v9 (PROTOCOL-V8 and V9, section 5).
    X11Required => "x11_required",
    ShellExec => "shell_exec",
    FlatpakId => "flatpak_id",
    ForbiddenPath => "forbidden_path",
    NotOffered => "not_offered",
    Exists => "exists",
    NotAppimage => "not_appimage",
    Type1 => "type1",
    WrongArch => "wrong_arch",
    PayloadUnsupported => "payload_unsupported",
    BadSignature => "bad_signature",
    ReviewNeeded => "review_needed",
    Detected => "detected",
    NoUpdate => "no_update",
    DownloadFailed => "download_failed",
    Mismatch => "mismatch",
    Appimage => "appimage",
});
open_enum!(Warning { Broad => "broad", Stopping => "stopping", InstallDiffers => "install_differs" });
open_enum!(PendingKind { Gate => "gate", Payload => "payload" });
open_enum!(WarningSeverity { Serious => "serious", Mild => "mild" });

/// The application every area names (PROTOCOL.md section 6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRef {
    pub kind: AppKind,
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub exe: Option<String>,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub package: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewItem {
    pub key: String,
    pub vulnerabilities: OverviewVulnerabilities,
    pub sensors: OverviewSensors,
    pub listeners: OverviewListeners,
    pub permissions: OverviewPermissions,
    pub drift: OverviewDrift,
    pub services: OverviewServices,
    #[serde(default)]
    pub reviews: OverviewReviews,
    /// v3 only. `null` and absent both read as `None` (and a `None` is written as absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub connections: Option<OverviewConnections>,
    /// v7 only. `null` (not ready) and absent both read as `None` (and a `None` is written as absent).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub antivirus: Option<OverviewAntivirus>,
    /// v8 only; `null` (not ready) and absent both read as `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profiles: Option<OverviewProfiles>,
    /// v9 only; `null` (not ready) and absent both read as `None`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub appimages: Option<OverviewAppimages>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewAntivirus {
    pub state: EngineState,
    pub quarantined: u32,
    pub old: bool,
    pub late: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewConnections {
    pub apps: u32,
    pub destinations: u32,
    pub new: u32,
    pub learning: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewVulnerabilities {
    pub total: Option<u32>,
    pub fixable: Option<u32>,
    pub data_as_of: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewSensors {
    pub camera: Option<u32>,
    pub microphone: Option<u32>,
    pub screen: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewListeners {
    pub any: Option<u32>,
    pub lan: Option<u32>,
    pub loopback: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewPermissions {
    pub broad: Option<u32>,
    pub orphan: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewDrift {
    pub last_day: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewServices {
    pub system_at_boot: Option<u32>,
    pub user_at_boot: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewReviews {
    pub never: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VulnerabilityItem {
    pub key: String,
    pub package: String,
    pub installed: String,
    pub fixed: Option<String>,
    pub severity: Severity,
    pub kinds: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub kinds_more: u32,
    pub advisories: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub advisories_more: u32,
    pub source: VulnSource,
    pub data_as_of: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceItem {
    pub key: String,
    pub unit: String,
    pub scope: Scope,
    pub description: String,
    pub package: Option<String>,
    pub enabled: String,
    pub active: String,
    pub at_boot: bool,
    pub required_by: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub required_by_more: u32,
    pub listens: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub listens_more: u32,
    pub protected: bool,
    /// v5 only: absent below 5, present at 5 even when empty.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected_by: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub protected_by_more: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triggered_by: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub triggered_by_more: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListenerItem {
    pub key: String,
    pub proto: Proto,
    pub address: String,
    pub port: u16,
    pub exposure: Exposure,
    pub app: Option<AppRef>,
    pub pid: Option<u32>,
    pub attribution: Attribution,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SensorItem {
    pub key: String,
    pub kind: SensorKind,
    pub app: AppRef,
    pub pid: Option<u32>,
    pub since: String,
    pub via: SensorVia,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PermissionItem {
    pub key: String,
    pub app: AppRef,
    pub source: PermSource,
    pub permission: String,
    pub value: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub value_more: u32,
    pub set_by: SetBy,
    pub broad: bool,
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DriftItem {
    pub key: String,
    pub kind: DriftKind,
    pub subject: String,
    pub detail: String,
    pub first_seen: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewItem {
    pub key: String,
    pub pkgbase: String,
    pub installed: Option<String>,
    pub approved: Option<String>,
    pub approved_at: Option<String>,
    pub state: ReviewState,
    pub accepted: Vec<String>,
    pub network_in_build: bool,
    pub payload: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextEntry {
    pub permission: Permission,
    pub entry: String,
    pub mode: Option<EntryMode>,
    pub on: bool,
    pub declared: bool,
    pub origin: Origin,
    pub broad: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BusEntry {
    pub bus: Bus,
    pub name: String,
    pub policy: BusPolicy,
    pub origin: Origin,
    pub broad: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EnvEntry {
    pub name: String,
    pub value: String,
    pub origin: Origin,
}

/// One application, leftover override or `global` (key = application id, or `global`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlatpakItem {
    pub key: String,
    pub app: AppRef,
    pub installed: bool,
    pub version: Option<String>,
    pub runtime: Option<String>,
    pub has_override: bool,
    pub context: Vec<ContextEntry>,
    pub bus: Vec<BusEntry>,
    pub env: Vec<EnvEntry>,
    pub raw: Option<String>,
    pub raw_truncated: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalSummary {
    pub kind: ActionKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub app: Option<String>,
    /// `<scope>:<unit>` for the unit kinds (v5).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// One recorded change; key = record id (`j-000042`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JournalItem {
    pub key: String,
    pub at: String,
    pub summary: Vec<JournalSummary>,
    pub state: JournalState,
    pub undoable: bool,
}

/// An executable seen in an application's cgroup; `exact` says the path is its own and not a guess.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Program {
    pub exe: String,
    pub package: Option<String>,
    pub exact: bool,
}

/// One application with destinations in memory; key = `<kind>:<id>`, `user:` or `system:` before a unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConnectionItem {
    pub key: String,
    pub app: AppRef,
    pub destinations: u32,
    pub new: u32,
    pub loopback: u32,
    pub last_seen: String,
    /// The effective notice switch; `notify_default` is what it would be without the person's choice.
    pub notify: bool,
    pub notify_default: bool,
    pub learning_until: Option<String>,
    pub programs: Vec<Program>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub programs_more: u32,
    /// v6: the kept or pending rule that cuts the application's whole network.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cut: Option<String>,
    /// v6: false when no rule can name the application; absent reads as true.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub blockable: bool,
    /// v6: why `blockable` is false.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<BlockWhy>,
}

/// One destination of one application; key = `<app key>|<name or address>:<port>/<proto>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestinationItem {
    pub key: String,
    /// The key of the `connections` item.
    pub app: String,
    pub name: Option<String>,
    pub addresses: Vec<String>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub addresses_more: u32,
    pub port: u16,
    pub proto: Proto,
    pub reach: Reach,
    pub count: u64,
    pub first_seen: String,
    pub last_seen: String,
    pub new: bool,
    /// v6: the rule of this application that matches the destination.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocked: Option<String>,
}

/// One finding of a pending review. `file` and `line` are `null` when the rule has no place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewWarning {
    pub rule: String,
    pub severity: WarningSeverity,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub text: String,
}

/// One source host of a pending review; `new` says Calisto had not seen it for the package.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewHost {
    pub name: String,
    pub new: bool,
}

/// One AUR review that waits for the person (v4); key = package base. At most 32 warnings and 32
/// hosts come; the `_more` counts say how many were left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingReview {
    pub key: String,
    pub pkgbase: String,
    pub version: String,
    pub kind: PendingKind,
    /// The package directory the review looked at.
    pub dir: String,
    pub content_hash: String,
    pub warnings: Vec<ReviewWarning>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub warnings_more: u32,
    pub hosts: Vec<ReviewHost>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hosts_more: u32,
    pub payload_kinds: Vec<String>,
    pub maintainer: Option<String>,
    pub created: String,
}

impl PendingReview {
    /// Whether any finding is serious: the approval then needs the package name typed.
    #[must_use]
    pub fn is_serious(&self) -> bool {
        self.warnings
            .iter()
            .any(|w| w.severity == WarningSeverity::Serious)
    }

    /// The action that approves this review as it was read. `typed` is what the person typed;
    /// Calisto only checks it for a review with a serious finding.
    #[must_use]
    pub fn approve_action(&self, typed: Option<&str>) -> Action {
        Action::AurApprove {
            pkgbase: self.pkgbase.clone(),
            content_hash: self.content_hash.clone(),
            typed: typed.map(str::to_owned),
        }
    }

    /// The action that rejects this review as it was read.
    #[must_use]
    pub fn reject_action(&self) -> Action {
        Action::AurReject {
            pkgbase: self.pkgbase.clone(),
            content_hash: self.content_hash.clone(),
        }
    }

    /// Calisto refuses to approve a review whose hosts do not all fit (`invalid_target`): only a
    /// terminal approves it.
    #[must_use]
    pub fn needs_terminal(&self) -> bool {
        self.hosts_more > 0
    }
}

/// ClamAV's database as the engine item reports it; the words are `null` with no database.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Signatures {
    pub built: Option<String>,
    pub fetched: Option<String>,
    pub count: u64,
    pub daily: Option<u32>,
}

/// One watched folder; `files` is 0 when `exists` is false.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Watched {
    pub path: String,
    pub kind: WatchKind,
    pub exists: bool,
    pub files: u64,
}

/// The running job; `total` is `null` while files are still being counted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Job {
    pub kind: ScanKind,
    pub done: u64,
    pub total: Option<u64>,
    pub current: Option<String>,
    pub paused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DailyPass {
    pub last: Option<String>,
    pub late: bool,
}

/// The single `engine` item of the `scans` area.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineItem {
    pub key: String,
    pub state: EngineState,
    /// With `unavailable`: the last stderr line of `clamd`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub clamav: Option<String>,
    pub signatures: Signatures,
    pub old: bool,
    pub watched: Vec<Watched>,
    /// Folders left without a watch past the cap; absent when 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unwatched: Option<u32>,
    /// Arrivals dropped from a full queue since the service started; absent when 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dropped: Option<u64>,
    /// Written as `null` when idle, never left out.
    #[serde(default)]
    pub job: Option<Job>,
    pub daily: DailyPass,
}

/// One finished job of the history (key `s-NNNNNN`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanRunItem {
    pub key: String,
    pub at: String,
    pub kind: ScanKind,
    /// A path or a word (`watched`, `quick`).
    pub scope: String,
    pub files: u64,
    pub found: u32,
    pub allowed: u32,
    pub errors: u32,
    pub seconds: u64,
    pub stopped: bool,
}

/// An item of the `scans` area: the engine (key `engine`) or one history entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScansItem {
    Engine(EngineItem),
    Run(ScanRunItem),
}

/// The key of the single engine item.
pub const ENGINE_KEY: &str = "engine";

impl ScansItem {
    fn decode(value: Value) -> Result<ScansItem, serde_json::Error> {
        if value.get("key").and_then(Value::as_str) == Some(ENGINE_KEY) {
            Ok(ScansItem::Engine(serde_json::from_value(value)?))
        } else {
            Ok(ScansItem::Run(serde_json::from_value(value)?))
        }
    }

    #[must_use]
    pub fn key(&self) -> &str {
        match self {
            ScansItem::Engine(i) => &i.key,
            ScansItem::Run(i) => &i.key,
        }
    }

    fn to_value(&self) -> Result<Value, serde_json::Error> {
        match self {
            ScansItem::Engine(i) => serde_json::to_value(i),
            ScansItem::Run(i) => serde_json::to_value(i),
        }
    }
}

/// One file in Calisto's quarantine (key `q-NNNNNN`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct QuarantineEntry {
    pub key: String,
    pub name: String,
    pub from: String,
    pub size: u64,
    pub sha256: String,
    pub signature: String,
    pub how: ScanKind,
    pub at: String,
    pub state: QuarantineState,
    /// A short English diagnostic: why a detection was not moved or, on a `quarantined` item, a
    /// fact about the move; absent when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

/// An exemption (key `allow:<sha256>:<signature>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllowItem {
    pub key: String,
    pub name: String,
    pub from: String,
    pub at: String,
}

impl AllowItem {
    /// The hash and signature the key names.
    #[must_use]
    pub fn parts(&self) -> Option<(&str, &str)> {
        self.key.strip_prefix(ALLOW_PREFIX)?.split_once(':')
    }
}

/// The key prefix of the exemption items.
pub const ALLOW_PREFIX: &str = "allow:";

/// An item of the `quarantine` area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuarantineItem {
    Entry(QuarantineEntry),
    Allow(AllowItem),
}

impl QuarantineItem {
    fn decode(value: Value) -> Result<QuarantineItem, serde_json::Error> {
        let allow = value
            .get("key")
            .and_then(Value::as_str)
            .is_some_and(|key| key.starts_with(ALLOW_PREFIX));
        if allow {
            Ok(QuarantineItem::Allow(serde_json::from_value(value)?))
        } else {
            Ok(QuarantineItem::Entry(serde_json::from_value(value)?))
        }
    }

    #[must_use]
    pub fn key(&self) -> &str {
        match self {
            QuarantineItem::Entry(i) => &i.key,
            QuarantineItem::Allow(i) => &i.key,
        }
    }

    fn to_value(&self) -> Result<Value, serde_json::Error> {
        match self {
            QuarantineItem::Entry(i) => serde_json::to_value(i),
            QuarantineItem::Allow(i) => serde_json::to_value(i),
        }
    }
}

/// One item of any area.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Overview(OverviewItem),
    Vulnerability(VulnerabilityItem),
    Sensor(SensorItem),
    Permission(PermissionItem),
    Review(ReviewItem),
    Listener(ListenerItem),
    Service(ServiceItem),
    Drift(DriftItem),
    Flatpak(FlatpakItem),
    Journal(JournalItem),
    Connection(ConnectionItem),
    Destination(DestinationItem),
    AurPending(PendingReview),
    Scans(ScansItem),
    Quarantine(QuarantineItem),
    NetRules(NetRulesItem),
    Profile(ProfileItem),
    Candidate(CandidateItem),
    /// Boxed: far larger than the other items.
    Appimage(Box<AppimageItem>),
}

impl Item {
    /// Reads one wire item of `area`.
    ///
    /// # Errors
    /// The item does not have the shape its area promises.
    pub fn decode(area: Area, value: Value) -> Result<Item, serde_json::Error> {
        Ok(match area {
            Area::Overview => Item::Overview(serde_json::from_value(value)?),
            Area::Vulnerabilities => Item::Vulnerability(serde_json::from_value(value)?),
            Area::Sensors => Item::Sensor(serde_json::from_value(value)?),
            Area::Permissions => Item::Permission(serde_json::from_value(value)?),
            Area::Reviews => Item::Review(serde_json::from_value(value)?),
            Area::Listeners => Item::Listener(serde_json::from_value(value)?),
            Area::Services => Item::Service(serde_json::from_value(value)?),
            Area::Drift => Item::Drift(serde_json::from_value(value)?),
            Area::Flatpak => Item::Flatpak(serde_json::from_value(value)?),
            Area::Journal => Item::Journal(serde_json::from_value(value)?),
            Area::Connections => Item::Connection(serde_json::from_value(value)?),
            Area::Destinations => Item::Destination(serde_json::from_value(value)?),
            Area::AurPending => Item::AurPending(serde_json::from_value(value)?),
            Area::Scans => Item::Scans(ScansItem::decode(value)?),
            Area::Quarantine => Item::Quarantine(QuarantineItem::decode(value)?),
            Area::NetRules => Item::NetRules(NetRulesItem::decode(value)?),
            Area::Profiles => Item::Profile(serde_json::from_value(value)?),
            Area::ProfileCandidates => Item::Candidate(serde_json::from_value(value)?),
            Area::Appimages => Item::Appimage(serde_json::from_value(value)?),
        })
    }

    #[must_use]
    pub fn key(&self) -> &str {
        match self {
            Item::Overview(i) => &i.key,
            Item::Vulnerability(i) => &i.key,
            Item::Sensor(i) => &i.key,
            Item::Permission(i) => &i.key,
            Item::Review(i) => &i.key,
            Item::Listener(i) => &i.key,
            Item::Service(i) => &i.key,
            Item::Drift(i) => &i.key,
            Item::Flatpak(i) => &i.key,
            Item::Journal(i) => &i.key,
            Item::Connection(i) => &i.key,
            Item::Destination(i) => &i.key,
            Item::AurPending(i) => &i.key,
            Item::Scans(i) => i.key(),
            Item::Quarantine(i) => i.key(),
            Item::NetRules(i) => i.key(),
            Item::Profile(i) => &i.key,
            Item::Candidate(i) => &i.key,
            Item::Appimage(i) => &i.key,
        }
    }

    #[must_use]
    pub fn area(&self) -> Area {
        match self {
            Item::Overview(_) => Area::Overview,
            Item::Vulnerability(_) => Area::Vulnerabilities,
            Item::Sensor(_) => Area::Sensors,
            Item::Permission(_) => Area::Permissions,
            Item::Review(_) => Area::Reviews,
            Item::Listener(_) => Area::Listeners,
            Item::Service(_) => Area::Services,
            Item::Drift(_) => Area::Drift,
            Item::Flatpak(_) => Area::Flatpak,
            Item::Journal(_) => Area::Journal,
            Item::Connection(_) => Area::Connections,
            Item::Destination(_) => Area::Destinations,
            Item::AurPending(_) => Area::AurPending,
            Item::Scans(_) => Area::Scans,
            Item::Quarantine(_) => Area::Quarantine,
            Item::NetRules(_) => Area::NetRules,
            Item::Profile(_) => Area::Profiles,
            Item::Candidate(_) => Area::ProfileCandidates,
            Item::Appimage(_) => Area::Appimages,
        }
    }

    /// The item as wire JSON.
    #[must_use]
    pub fn to_value(&self) -> Value {
        let value = match self {
            Item::Overview(i) => serde_json::to_value(i),
            Item::Vulnerability(i) => serde_json::to_value(i),
            Item::Sensor(i) => serde_json::to_value(i),
            Item::Permission(i) => serde_json::to_value(i),
            Item::Review(i) => serde_json::to_value(i),
            Item::Listener(i) => serde_json::to_value(i),
            Item::Service(i) => serde_json::to_value(i),
            Item::Drift(i) => serde_json::to_value(i),
            Item::Flatpak(i) => serde_json::to_value(i),
            Item::Journal(i) => serde_json::to_value(i),
            Item::Connection(i) => serde_json::to_value(i),
            Item::Destination(i) => serde_json::to_value(i),
            Item::AurPending(i) => serde_json::to_value(i),
            Item::Scans(i) => i.to_value(),
            Item::Quarantine(i) => i.to_value(),
            Item::NetRules(i) => i.to_value(),
            Item::Profile(i) => serde_json::to_value(i),
            Item::Candidate(i) => serde_json::to_value(i),
            Item::Appimage(i) => serde_json::to_value(i),
        };
        value.unwrap_or(Value::Null)
    }
}

/// One change. `app` is an application id or `global`; the service checks it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Action {
    FlatpakEntry {
        app: String,
        permission: Permission,
        entry: String,
        mode: Option<EntryMode>,
        state: EntryState,
    },
    FlatpakBus {
        app: String,
        bus: Bus,
        name: String,
        policy: BusPolicy,
    },
    FlatpakEnv {
        app: String,
        name: String,
        value: Option<String>,
    },
    FlatpakReset {
        app: String,
    },
    PortalSet {
        table: String,
        id: String,
        app: String,
        value: Vec<String>,
    },
    PortalDelete {
        table: String,
        id: String,
        app: String,
    },
    DriftAck {
        key: String,
    },
    /// `on: None` clears the person's choice; it is written as `null`, never left out.
    ConnectionNotify {
        app: String,
        on: Option<bool>,
    },
    /// `keys: None` acknowledges every new destination of `app`; otherwise 1 to 64 keys.
    DestinationAck {
        app: String,
        keys: Option<Vec<String>>,
    },
    UnitDisable {
        scope: Scope,
        unit: String,
    },
    UnitMask {
        scope: Scope,
        unit: String,
    },
    UnitStop {
        scope: Scope,
        unit: String,
    },
    /// v4. `typed` is the package base the person typed (`null` when none), needed for a review
    /// with a serious finding. `content_hash` is the one of the review the person read.
    AurApprove {
        pkgbase: String,
        content_hash: String,
        typed: Option<String>,
    },
    /// v4.
    AurReject {
        pkgbase: String,
        content_hash: String,
    },
    /// `id` is `q-` and six digits; with `allow` the exemption is added in the same record.
    QuarantineRestore {
        id: String,
        allow: bool,
    },
    /// Moves a `held` item into quarantine.
    QuarantineMove {
        id: String,
    },
    ScanAllowRevoke {
        sha256: String,
        signature: String,
    },
    ScanPathAdd {
        path: String,
    },
    ScanPathRemove {
        path: String,
    },
    /// v8: `entry` is the file name of a candidate.
    ProfileCreate {
        entry: String,
    },
    /// v8.
    ProfileSet {
        name: String,
        key: ProfileKey,
        value: bool,
    },
    /// v8: `mode: None` removes the path.
    ProfilePath {
        name: String,
        path: String,
        mode: Option<PathMode>,
    },
    /// v8.
    ProfilePortal {
        name: String,
        portal: PortalKey,
        on: bool,
    },
    /// v8: `policy: None` removes the bus name.
    ProfileBus {
        name: String,
        bus_name: String,
        policy: Option<ProfileBusPolicy>,
    },
    /// v8: the profile's home stays.
    ProfileRemove {
        name: String,
    },
    /// v8: writes or removes the panic flag of the profiles, nothing else.
    Panic {
        on: bool,
    },
    /// v9: `sha256` is the one `appimage_inspect` gave.
    AppimageInstall {
        path: String,
        sha256: String,
        replace: bool,
        grants: Grants,
    },
    /// v9.
    AppimageUpdate {
        name: String,
    },
    /// v9.
    AppimageRollback {
        name: String,
    },
    /// v9.
    AppimageRemove {
        name: String,
    },
    /// v9: `fingerprint: None` clears the pin; `typed` must equal `name`.
    AppimageKeyAccept {
        name: String,
        fingerprint: Option<String>,
        typed: String,
    },
    /// v9.
    AppimageKeyReject {
        name: String,
    },
    /// v9.
    AppimageCancel {
        name: String,
    },
    /// v9: forgets `last_failure`.
    AppimageDismiss {
        name: String,
    },
    /// v10: `ids: None` is every document the application holds; written as `null`, never left out.
    HandedWithdraw {
        name: String,
        ids: Option<Vec<String>>,
    },
}

/// PROTOCOL-V5 section 2: at most 256 bytes of `[A-Za-z0-9:_.\@-]`, ending in `.service`, `.socket`
/// or `.timer` after a non-empty stem, and no template (`@.`).
#[must_use]
pub fn valid_unit_name(name: &str) -> bool {
    let stem = [".service", ".socket", ".timer"]
        .iter()
        .find_map(|suffix| name.strip_suffix(suffix));
    name.len() <= 256
        && stem.is_some_and(|stem| !stem.is_empty())
        && !name.contains("@.")
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_.\\@-".contains(&b))
}

impl Action {
    /// The scope and unit of a unit action.
    #[must_use]
    pub fn unit(&self) -> Option<(&Scope, &str)> {
        match self {
            Action::UnitDisable { scope, unit }
            | Action::UnitMask { scope, unit }
            | Action::UnitStop { scope, unit } => Some((scope, unit)),
            _ => None,
        }
    }

    #[must_use]
    pub fn kind(&self) -> ActionKind {
        match self {
            Action::FlatpakEntry { .. } => ActionKind::FlatpakEntry,
            Action::FlatpakBus { .. } => ActionKind::FlatpakBus,
            Action::FlatpakEnv { .. } => ActionKind::FlatpakEnv,
            Action::FlatpakReset { .. } => ActionKind::FlatpakReset,
            Action::PortalSet { .. } => ActionKind::PortalSet,
            Action::PortalDelete { .. } => ActionKind::PortalDelete,
            Action::DriftAck { .. } => ActionKind::DriftAck,
            Action::ConnectionNotify { .. } => ActionKind::ConnectionNotify,
            Action::DestinationAck { .. } => ActionKind::DestinationAck,
            Action::UnitDisable { .. } => ActionKind::UnitDisable,
            Action::UnitMask { .. } => ActionKind::UnitMask,
            Action::UnitStop { .. } => ActionKind::UnitStop,
            Action::AurApprove { .. } => ActionKind::AurApprove,
            Action::AurReject { .. } => ActionKind::AurReject,
            Action::QuarantineRestore { .. } => ActionKind::QuarantineRestore,
            Action::QuarantineMove { .. } => ActionKind::QuarantineMove,
            Action::ScanAllowRevoke { .. } => ActionKind::ScanAllowRevoke,
            Action::ScanPathAdd { .. } => ActionKind::ScanPathAdd,
            Action::ScanPathRemove { .. } => ActionKind::ScanPathRemove,
            Action::ProfileCreate { .. } => ActionKind::ProfileCreate,
            Action::ProfileSet { .. } => ActionKind::ProfileSet,
            Action::ProfilePath { .. } => ActionKind::ProfilePath,
            Action::ProfilePortal { .. } => ActionKind::ProfilePortal,
            Action::ProfileBus { .. } => ActionKind::ProfileBus,
            Action::ProfileRemove { .. } => ActionKind::ProfileRemove,
            Action::Panic { .. } => ActionKind::Panic,
            Action::AppimageInstall { .. } => ActionKind::AppimageInstall,
            Action::AppimageUpdate { .. } => ActionKind::AppimageUpdate,
            Action::AppimageRollback { .. } => ActionKind::AppimageRollback,
            Action::AppimageRemove { .. } => ActionKind::AppimageRemove,
            Action::AppimageKeyAccept { .. } => ActionKind::AppimageKeyAccept,
            Action::AppimageKeyReject { .. } => ActionKind::AppimageKeyReject,
            Action::AppimageCancel { .. } => ActionKind::AppimageCancel,
            Action::AppimageDismiss { .. } => ActionKind::AppimageDismiss,
            Action::HandedWithdraw { .. } => ActionKind::HandedWithdraw,
        }
    }

    /// Whether the action is one of protocol 7 (antivirus).
    #[must_use]
    pub fn is_antivirus(&self) -> bool {
        matches!(
            self,
            Action::QuarantineRestore { .. }
                | Action::QuarantineMove { .. }
                | Action::ScanAllowRevoke { .. }
                | Action::ScanPathAdd { .. }
                | Action::ScanPathRemove { .. }
        )
    }
}

/// `q-` and six ASCII digits (PROTOCOL-V7 section 5).
#[must_use]
pub fn valid_quarantine_id(id: &str) -> bool {
    id.strip_prefix("q-")
        .is_some_and(|digits| digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// 64 lowercase hex digits.
#[must_use]
pub fn valid_sha256(hash: &str) -> bool {
    hash.len() == 64 && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// 1 to 512 bytes.
#[must_use]
pub fn valid_signature(signature: &str) -> bool {
    (1..=512).contains(&signature.len())
}

/// 1 to 4096 bytes with no NUL.
#[must_use]
pub fn valid_scan_path(path: &str) -> bool {
    (1..=4096).contains(&path.len()) && !path.contains('\0')
}

/// What a `scan` request asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScanWhat {
    Quick,
    Daily,
    Path(String),
}

impl ScanWhat {
    /// The request that carries it.
    #[must_use]
    pub fn request(&self) -> Request {
        match self {
            ScanWhat::Quick => Request::Scan {
                what: ScanWord::Quick,
                path: None,
            },
            ScanWhat::Daily => Request::Scan {
                what: ScanWord::Daily,
                path: None,
            },
            ScanWhat::Path(path) => Request::Scan {
                what: ScanWord::Path,
                path: Some(path.clone()),
            },
        }
    }
}

/// Whether `op` applies to a unit in this state (the table of Calisto's F6 spec, section 6); the
/// service refuses the rest with `invalid_target`.
#[must_use]
pub fn unit_op_applies(op: &UnitOp, enabled: &str, active: &str) -> bool {
    let enabled_like = matches!(enabled, "enabled" | "enabled-runtime" | "indirect");
    match op {
        UnitOp::Disable => enabled_like,
        UnitOp::Mask => enabled_like || matches!(enabled, "static" | "disabled"),
        UnitOp::Stop => active == "active",
        UnitOp::Other(_) => false,
    }
}

/// A unit's `enabled` and `active` words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitState {
    pub enabled: String,
    pub active: String,
}

/// What an action changes, with whole before and after values (`null` = absent).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "target", rename_all = "snake_case")]
pub enum Effect {
    FlatpakOverride {
        app: String,
        path: String,
        before: Option<String>,
        after: Option<String>,
    },
    Portal {
        table: String,
        id: String,
        app: String,
        before: Option<Vec<String>>,
        after: Option<Vec<String>>,
    },
    Drift {
        key: String,
    },
    /// One unit the batch changes; the lists hold units outside the batch (PROTOCOL-V5 section 4).
    Unit {
        scope: Scope,
        unit: String,
        ops: Vec<UnitOp>,
        before: UnitState,
        after: UnitState,
        #[serde(default)]
        stops_with: Vec<String>,
        #[serde(default, skip_serializing_if = "is_zero")]
        stops_with_more: u32,
        #[serde(default)]
        cannot_start: Vec<String>,
        #[serde(default, skip_serializing_if = "is_zero")]
        cannot_start_more: u32,
        #[serde(default)]
        wanted_by: Vec<String>,
        #[serde(default, skip_serializing_if = "is_zero")]
        wanted_by_more: u32,
        #[serde(default)]
        triggered_by: Vec<String>,
        #[serde(default, skip_serializing_if = "is_zero")]
        triggered_by_more: u32,
    },
    /// v4: the approval record an approval wrote.
    AurApproval {
        pkgbase: String,
        version: String,
        accepted: Vec<String>,
        payload: Vec<String>,
    },
    /// v4: the pending review that was dropped.
    AurPending {
        pkgbase: String,
    },
    /// A file moved between Calisto's quarantine and its place.
    Quarantine {
        id: String,
        from: String,
        to: String,
    },
    /// An exemption added (`before: null`) or removed (`after: null`).
    ScanAllow {
        sha256: String,
        signature: String,
        before: Option<AllowRecord>,
        after: Option<AllowRecord>,
    },
    ScanPath {
        path: String,
        before: bool,
        after: bool,
    },
    /// v8: the profile file's whole text.
    Profile {
        name: String,
        path: String,
        before: Option<String>,
        after: Option<String>,
    },
    /// v8: a launcher file of the person's applications.
    DesktopEntry {
        path: String,
        before: Option<String>,
        after: Option<String>,
    },
    /// v8: the panic flag.
    Panic {
        before: bool,
        after: bool,
    },
    /// v9: the versions an `AppImage` holds (`None` = not installed).
    Appimage {
        name: String,
        before: Option<AppimageVersions>,
        after: Option<AppimageVersions>,
    },
    /// v9: a file moved to the trash.
    Trash {
        path: String,
        trashed_as: String,
    },
    /// v10: one document the profile's application no longer reads.
    Handed {
        profile: String,
        path: String,
        mode: PathMode,
    },
    /// A target a newer Calisto added.
    #[serde(other)]
    Unknown,
}

/// What an exemption remembers about the file it came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllowRecord {
    pub name: String,
    pub from: String,
    pub at: String,
}

/// The answer to `act` and `undo`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResult {
    pub status: ResultStatus,
    pub dry_run: bool,
    pub undo_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<Reason>,
    /// With reason `protected`: the protected entries the rule reaches.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub protected_by: Vec<String>,
    #[serde(default)]
    pub warnings: Vec<Warning>,
    #[serde(default)]
    pub effects: Vec<Effect>,
    /// v9, with status `accepted`: the name of the `AppImage` job.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub job: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AreaStatus {
    pub state: AreaState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// A word at v1 and v2; `calistod` sends an object (dropped events, loaded programs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub service: String,
    pub calisto_version: String,
    pub supported_versions: Vec<u32>,
    pub mode: Mode,
    /// Keyed by wire name so an area a newer Calisto adds does not break the message.
    pub areas: BTreeMap<String, AreaStatus>,
    /// Action kinds accepted; absent at v1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<ActionKind>,
}

impl Hello {
    #[must_use]
    pub fn status(&self, area: Area) -> Option<&AreaStatus> {
        self.areas.get(area.name())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProtocolError {
    pub code: ErrorCode,
    pub message: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub supported_versions: Vec<u32>,
    /// v6: with code `refused`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<RefusalReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Change {
    Upsert { key: String, item: Value },
    Remove { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Message {
    Hello(Hello),
    Snapshot {
        area: Area,
        revision: u64,
        truncated: bool,
        items: Vec<Value>,
    },
    Changes {
        area: Area,
        revision: u64,
        changes: Vec<Change>,
    },
    Unavailable {
        area: Area,
        revision: u64,
        reason: String,
    },
    Result(ActionResult),
    /// v6: the answer to a net request.
    NetResult {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        change: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rule: Option<String>,
    },
    /// v8: the answer to `profile_find`.
    FoundFolders {
        folders: Vec<FoundFolder>,
    },
    /// v9: the answer to `appimage_inspect` (a refusal is a `result`).
    Inspected(Box<Inspected>),
    /// v9: the answer to `appimage_check`.
    Checked {
        results: Vec<CheckResult>,
    },
    /// v10: the answer to `handed`.
    Handed {
        items: Vec<HandedItem>,
        more: u32,
    },
    /// v12: one page of the inventory; `next` is absent on the last.
    Footprint {
        observing: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        since: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        next: Option<u32>,
        items: Vec<FootprintItem>,
    },
    Error(ProtocolError),
    /// A message type a newer Calisto added.
    #[serde(other)]
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Request {
    Hello,
    /// `app` is valid with `Destinations` only (protocol 3) and is left out when `None`.
    Get {
        area: Area,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
    },
    Subscribe {
        areas: Vec<Area>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        app: Option<String>,
    },
    Act {
        dry_run: bool,
        actions: Vec<Action>,
    },
    Undo {
        id: String,
    },
    /// v7. `path` is present with `what: path` and with no other.
    Scan {
        what: ScanWord,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        path: Option<String>,
    },
    /// v7. Stops the running job; no fields.
    ScanStop,
    /// v6. `dest` is written as `null` for the whole network, never left out.
    NetRuleAdd {
        app: String,
        dest: Option<RuleDest>,
    },
    /// v6.
    NetRuleRemove {
        id: String,
    },
    /// v6.
    NetKeep {
        change: String,
    },
    /// v6.
    NetRevert {
        change: String,
    },
    /// v6.
    NetResume,
    /// v8: folders an application of that name keeps; changes nothing.
    ProfileFind {
        name: String,
    },
    /// v9: what installing the file would do; changes nothing.
    AppimageInspect {
        path: String,
    },
    /// v9: `name` is written as `null` for all, never left out.
    AppimageCheck {
        name: Option<String>,
    },
    /// v10: what the document portal lets a profile's application read; changes nothing.
    Handed {
        name: String,
    },
    /// v12: the footprint inventory from item `from`; changes nothing.
    Footprint {
        from: u32,
    },
}

#[derive(Serialize)]
struct RequestOut<'a> {
    version: u32,
    request: &'a Request,
}

#[derive(Deserialize)]
struct RequestIn {
    version: u32,
    request: Request,
}

#[derive(Serialize)]
struct MessageOut<'a> {
    version: u32,
    message: &'a Message,
}

#[derive(Deserialize)]
struct MessageIn {
    version: u32,
    message: Message,
}

/// One request line, ending in `\n`.
///
/// # Errors
/// The request cannot be written as JSON, or is over the 64 KiB bound.
pub fn encode_request(version: u32, request: &Request) -> Result<Vec<u8>, serde_json::Error> {
    let mut line = serde_json::to_vec(&RequestOut { version, request })?;
    line.push(b'\n');
    Ok(line)
}

/// Reads one request line (fixtures and fake services).
///
/// # Errors
/// The line is not a request of this protocol.
pub fn decode_request(line: &[u8]) -> Result<(u32, Request), serde_json::Error> {
    let envelope: RequestIn = serde_json::from_slice(line)?;
    Ok((envelope.version, envelope.request))
}

/// One message line, ending in `\n`.
///
/// # Errors
/// The message cannot be written as JSON.
pub fn encode_message(version: u32, message: &Message) -> Result<Vec<u8>, serde_json::Error> {
    let mut line = serde_json::to_vec(&MessageOut { version, message })?;
    line.push(b'\n');
    Ok(line)
}

/// Reads one message line, with or without its newline. Unknown fields are ignored.
///
/// # Errors
/// The line is not a message of this protocol.
pub fn decode_message(line: &[u8]) -> Result<(u32, Message), serde_json::Error> {
    let envelope: MessageIn = serde_json::from_slice(line)?;
    Ok((envelope.version, envelope.message))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_words_are_kept_and_written_back() {
        let severity: Severity = serde_json::from_str("\"catastrophic\"").unwrap_or(Severity::Low);
        assert_eq!(severity, Severity::Other("catastrophic".to_owned()));
        assert_eq!(
            serde_json::to_string(&severity).unwrap_or_default(),
            "\"catastrophic\""
        );
    }

    #[test]
    fn unknown_fields_and_messages_are_ignored() {
        let line = br#"{"version":2,"message":{"type":"future_thing","x":1}}"#;
        assert_eq!(
            decode_message(line).map(|(_, m)| m).ok(),
            Some(Message::Unknown)
        );
        let line = br#"{"version":1,"message":{"type":"changes","area":"drift","revision":3,"extra":true,"changes":[{"type":"remove","key":"k"}]}}"#;
        assert!(matches!(
            decode_message(line),
            Ok((1, Message::Changes { revision: 3, .. }))
        ));
    }

    #[test]
    fn a_newer_area_in_hello_does_not_break_it() {
        let line = br#"{"version":2,"message":{"type":"hello","service":"s","calisto_version":"9","supported_versions":[1,2,3],"mode":"lockdown","areas":{"scans":{"state":"ready"},"flatpak":{"state":"warming"}},"actions":["quarantine"]}}"#;
        let Ok((_, Message::Hello(hello))) = decode_message(line) else {
            panic!("hello must parse");
        };
        assert_eq!(hello.mode, Mode::Other("lockdown".to_owned()));
        assert_eq!(
            hello.status(Area::Flatpak).map(|s| s.state.clone()),
            Some(AreaState::Other("warming".to_owned()))
        );
        assert_eq!(
            hello.actions,
            vec![ActionKind::Other("quarantine".to_owned())]
        );
    }
}
