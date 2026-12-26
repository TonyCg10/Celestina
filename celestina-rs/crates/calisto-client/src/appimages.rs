//! `AppImage` programs (protocol 9): the `appimages` area, what `appimage_inspect` and
//! `appimage_check` answer, and the key review's two actions.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::profiles::{ProfileKey, X11Rule};
use crate::proto::{open_enum, Action, Reason};

open_enum!(SignatureState { Signed => "signed", Unsigned => "unsigned" });
open_enum!(UpdateKind { Zsync => "zsync", Github => "github", None => "none" });
open_enum!(ReviewKind { KeyChanged => "key_changed", UnsignedAfterSigned => "unsigned_after_signed" });
open_enum!(AppimageScanState { Clean => "clean", NotScanned => "not_scanned", Detected => "detected" });
open_enum!(AppimageJobKind { Install => "install", Update => "update", Rollback => "rollback" });
open_enum!(JobPhase {
    Download => "download",
    Verify => "verify",
    Extract => "extract",
    Scan => "scan",
    Switch => "switch",
});
open_enum!(PinRelation { New => "new", Same => "same", Changed => "changed", None => "none" });
open_enum!(VersionRelation { Newer => "newer", Older => "older", Same => "same" });

/// The pinned signature; every field but `state` is `null` when unsigned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageSignature {
    pub state: SignatureState,
    pub fingerprint: Option<String>,
    pub uid: Option<String>,
    pub pinned_at: Option<String>,
    pub since_version: Option<String>,
}

/// Update information and the last check; `where` is the host a download comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageUpdateInfo {
    pub kind: UpdateKind,
    pub line: Option<String>,
    pub r#where: Option<String>,
    pub checked_at: Option<String>,
    pub available: Option<String>,
    pub error: Option<String>,
}

/// The version a rollback returns to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimagePrevious {
    pub version: Option<String>,
    pub file_bytes: u64,
}

/// A download waiting for the person because its signature does not match the pin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageReview {
    pub version: Option<String>,
    pub kind: ReviewKind,
    pub fingerprint: Option<String>,
    pub uid: Option<String>,
    pub since: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageScan {
    pub state: AppimageScanState,
    pub at: Option<String>,
    pub detail: Option<String>,
}

/// A grant the image's files suggest, never applied by itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageProposal {
    pub key: ProfileKey,
    pub why: String,
}

/// The running job; `total` is `null` when unknown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageJob {
    pub kind: AppimageJobKind,
    pub phase: JobPhase,
    pub done: u64,
    pub total: Option<u64>,
}

/// Why the last job failed, kept until `appimage_dismiss` or the next try.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageFailure {
    pub at: String,
    pub reason: Reason,
    pub detail: Option<String>,
}

/// One installed `AppImage`; key = name. During a first install `version` and `installed_at`
/// are `null`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageItem {
    pub key: String,
    pub name: String,
    pub profile: String,
    pub entry: String,
    pub icon: Option<String>,
    pub version: Option<String>,
    pub installed_at: Option<String>,
    pub file_bytes: u64,
    pub tree_bytes: u64,
    pub signature: AppimageSignature,
    pub update: AppimageUpdateInfo,
    pub previous: Option<AppimagePrevious>,
    pub review: Option<AppimageReview>,
    pub scan: AppimageScan,
    pub electron: bool,
    pub proposals: Vec<AppimageProposal>,
    pub running: u32,
    pub cleanup_pending: bool,
    pub job: Option<AppimageJob>,
    pub last_failure: Option<AppimageFailure>,
}

impl AppimageItem {
    /// The action that pins the waiting download's key and installs it; `typed` is what the
    /// person typed, which must be the item's key. `None` when no review waits.
    #[must_use]
    pub fn accept_key_action(&self, typed: &str) -> Option<Action> {
        let review = self.review.as_ref()?;
        Some(Action::AppimageKeyAccept {
            name: self.key.clone(),
            fingerprint: review.fingerprint.clone(),
            typed: typed.to_owned(),
        })
    }

    /// The action that drops the waiting download.
    #[must_use]
    pub fn reject_key_action(&self) -> Action {
        Action::AppimageKeyReject {
            name: self.key.clone(),
        }
    }
}

/// The grants an install writes into the new profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Grants {
    pub network: bool,
    pub dri: bool,
    pub pulseaudio: bool,
}

/// The versions an `AppImage` effect holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppimageVersions {
    pub current: Option<String>,
    pub previous: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectSignature {
    pub state: SignatureState,
    pub fingerprint: Option<String>,
    pub uid: Option<String>,
    pub pin: PinRelation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectUpdate {
    pub kind: UpdateKind,
    pub line: Option<String>,
    pub r#where: Option<String>,
}

/// The installed `AppImage` of the same name; `relation` is the inspected file's to it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectInstalled {
    pub version: Option<String>,
    pub relation: VersionRelation,
}

/// The answer to `appimage_inspect`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Inspected {
    pub name: String,
    pub display: String,
    pub sha256: String,
    pub version: Option<String>,
    pub file_bytes: u64,
    pub tree_bytes_estimate: u64,
    pub signature: InspectSignature,
    pub update: InspectUpdate,
    pub electron: bool,
    pub x11: Option<X11Rule>,
    pub proposals: Vec<AppimageProposal>,
    pub exists: Option<InspectInstalled>,
}

/// One entry of `checked`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CheckResult {
    pub name: String,
    pub available: Option<String>,
    pub error: Option<String>,
}

/// `overview.appimages`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewAppimages {
    pub count: u32,
    pub updates: u32,
    pub reviews: u32,
}

impl Action {
    /// The `AppImage` an action addresses by name.
    #[must_use]
    pub fn appimage_name(&self) -> Option<&str> {
        match self {
            Action::AppimageUpdate { name }
            | Action::AppimageRollback { name }
            | Action::AppimageRemove { name }
            | Action::AppimageKeyAccept { name, .. }
            | Action::AppimageKeyReject { name }
            | Action::AppimageCancel { name }
            | Action::AppimageDismiss { name } => Some(name),
            _ => None,
        }
    }
}
