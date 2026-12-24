//! What each site was allowed (threat model 5.3): the "always" decisions kept
//! in `permisos.toml`, and the per-visit rules that silence a site that asks
//! too often, mute its dialogs and gate popups on a real gesture.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::store::{read_bounded, write_atomic, StoreError, MAX_FILE_BYTES};

/// A permission Berilo asks about.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Camera,
    Microphone,
    Notifications,
    PointerLock,
    /// Opening links of an external scheme (`mailto:` …) with `xdg-open`.
    ExternalProtocol,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Deny,
}

/// One site's "always" decisions; a table of `permisos.toml`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiteDecisions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub microphone: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notifications: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pointer_lock: Option<Decision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub external_protocol: Option<Decision>,
}

impl SiteDecisions {
    fn slot(&mut self, kind: Kind) -> &mut Option<Decision> {
        match kind {
            Kind::Camera => &mut self.camera,
            Kind::Microphone => &mut self.microphone,
            Kind::Notifications => &mut self.notifications,
            Kind::PointerLock => &mut self.pointer_lock,
            Kind::ExternalProtocol => &mut self.external_protocol,
        }
    }

    pub fn get(&self, kind: Kind) -> Option<Decision> {
        match kind {
            Kind::Camera => self.camera,
            Kind::Microphone => self.microphone,
            Kind::Notifications => self.notifications,
            Kind::PointerLock => self.pointer_lock,
            Kind::ExternalProtocol => self.external_protocol,
        }
    }
}

/// The decisions a person made "always", by site (`site::site_of`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Permissions {
    #[serde(default)]
    sites: BTreeMap<String, SiteDecisions>,
}

/// At most this many sites are kept; a file with more is refused.
pub const MAX_SITES: usize = 10_000;

impl Permissions {
    /// Reads `permisos.toml`; a missing file is no decision.
    pub fn load(path: &Path) -> Result<Self, StoreError> {
        let bytes = match read_bounded(path, MAX_FILE_BYTES) {
            Ok(bytes) => bytes,
            Err(StoreError::Io { source, .. }) if source.kind() == std::io::ErrorKind::NotFound => {
                return Ok(Self::default());
            }
            Err(err) => return Err(err),
        };
        let permissions: Self =
            toml::from_slice(&bytes).map_err(|source| StoreError::DecodeToml {
                path: path.to_path_buf(),
                source,
            })?;
        if permissions.sites.len() > MAX_SITES {
            return Err(StoreError::TooMany {
                path: path.to_path_buf(),
                cap: MAX_SITES,
            });
        }
        Ok(permissions)
    }

    pub fn save(&self, path: &Path) -> Result<(), StoreError> {
        let text = toml::to_string(self).map_err(StoreError::EncodeToml)?;
        write_atomic(path, text.as_bytes(), MAX_FILE_BYTES)
    }

    pub fn decided(&self, site: &str, kind: Kind) -> Option<Decision> {
        self.sites.get(site)?.get(kind)
    }

    /// Keeps an "always" answer. Past [`MAX_SITES`] the answer counts for
    /// this visit only.
    pub fn remember(&mut self, site: &str, kind: Kind, decision: Decision) -> bool {
        if !self.sites.contains_key(site) && self.sites.len() >= MAX_SITES {
            return false;
        }
        *self.sites.entry(site.to_owned()).or_default().slot(kind) = Some(decision);
        true
    }

    pub fn forget(&mut self, site: &str) {
        self.sites.remove(site);
    }

    /// Every site with a decision, for the settings list.
    pub fn sites(&self) -> impl Iterator<Item = (&str, &SiteDecisions)> {
        self.sites
            .iter()
            .map(|(site, kinds)| (site.as_str(), kinds))
    }
}

/// Refusals in one visit after which a kind is refused without asking.
pub const SILENT_AFTER: u8 = 3;
/// Dialogs a site may show in one visit before the rest are dropped.
pub const MUTE_AFTER: u8 = 3;
/// A popup needs real input to its view this recently (5.5).
pub const POPUP_GESTURE_MS: u64 = 1_000;
/// Fullscreen and pointer lock need real input this recently (5.3).
pub const FULLSCREEN_GESTURE_MS: u64 = 5_000;

/// What one tab's current visit has seen; a new top-level site starts a new
/// visit.
#[derive(Debug, Default)]
pub struct Visit {
    refusals: HashMap<Kind, u8>,
    dialogs: u8,
    /// When the person last gave real input to the view, in ms of a
    /// monotonic clock, and whether a popup already spent it.
    input_at: Option<u64>,
    input_spent: bool,
}

/// How to answer a permission request now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Answer(Decision),
    /// Show the sheet.
    Ask,
}

impl Visit {
    /// The answer to a request for `kind`: a stored decision, a silent
    /// refusal after [`SILENT_AFTER`], else the sheet.
    pub fn ask(&self, stored: &Permissions, site: &str, kind: Kind) -> Ask {
        if let Some(decision) = stored.decided(site, kind) {
            return Ask::Answer(decision);
        }
        if self.refusals.get(&kind).copied().unwrap_or(0) >= SILENT_AFTER {
            return Ask::Answer(Decision::Deny);
        }
        Ask::Ask
    }

    /// The person refused, or the sheet was dismissed.
    pub fn refused(&mut self, kind: Kind) {
        let count = self.refusals.entry(kind).or_default();
        *count = count.saturating_add(1);
    }

    /// Whether a dialog may show; counts it.
    pub fn dialog_allowed(&mut self) -> bool {
        self.dialogs = self.dialogs.saturating_add(1);
        self.dialogs <= MUTE_AFTER
    }

    /// Real input reached the view (a press or a key, not a move).
    pub fn input(&mut self, now_ms: u64) {
        self.input_at = Some(now_ms);
        self.input_spent = false;
    }

    /// Whether a popup may open now: real input within
    /// [`POPUP_GESTURE_MS`], one popup per input.
    pub fn take_popup_gesture(&mut self, now_ms: u64) -> bool {
        let fresh = self
            .input_at
            .is_some_and(|at| now_ms.saturating_sub(at) <= POPUP_GESTURE_MS);
        if fresh && !self.input_spent {
            self.input_spent = true;
            return true;
        }
        false
    }

    /// Whether fullscreen or pointer lock may start now.
    pub fn fullscreen_gesture(&self, now_ms: u64) -> bool {
        self.input_at
            .is_some_and(|at| now_ms.saturating_sub(at) <= FULLSCREEN_GESTURE_MS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_without_gesture_blocked() {
        let mut visit = Visit::default();
        assert!(!visit.take_popup_gesture(10_000));
        visit.input(10_000);
        assert!(visit.take_popup_gesture(10_500));
        assert!(!visit.take_popup_gesture(10_600), "one popup per input");
        visit.input(20_000);
        assert!(!visit.take_popup_gesture(21_500), "stale input");
    }

    #[test]
    fn external_protocol_asks() {
        let mut stored = Permissions::default();
        let visit = Visit::default();
        let site = "https://example.com";
        assert_eq!(visit.ask(&stored, site, Kind::ExternalProtocol), Ask::Ask);
        stored.remember(site, Kind::ExternalProtocol, Decision::Allow);
        assert_eq!(
            visit.ask(&stored, site, Kind::ExternalProtocol),
            Ask::Answer(Decision::Allow)
        );
        assert_eq!(
            visit.ask(&stored, "https://other.example", Kind::ExternalProtocol),
            Ask::Ask
        );
    }

    #[test]
    fn three_refusals_silence_a_kind_for_the_visit() {
        let stored = Permissions::default();
        let mut visit = Visit::default();
        for _ in 0..SILENT_AFTER {
            assert_eq!(
                visit.ask(&stored, "https://a.example", Kind::Camera),
                Ask::Ask
            );
            visit.refused(Kind::Camera);
        }
        assert_eq!(
            visit.ask(&stored, "https://a.example", Kind::Camera),
            Ask::Answer(Decision::Deny)
        );
        assert_eq!(
            visit.ask(&stored, "https://a.example", Kind::Microphone),
            Ask::Ask
        );
    }

    #[test]
    fn dialogs_mute_after_three() {
        let mut visit = Visit::default();
        let shown: Vec<bool> = (0..5).map(|_| visit.dialog_allowed()).collect();
        assert_eq!(shown, [true, true, true, false, false]);
    }

    #[test]
    fn decisions_round_trip_through_the_file() {
        let dir = std::env::temp_dir().join(format!("berilo-perm-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("permisos.toml");
        assert_eq!(Permissions::load(&path).unwrap(), Permissions::default());
        let mut stored = Permissions::default();
        stored.remember("https://meet.example", Kind::Camera, Decision::Allow);
        stored.remember("https://meet.example", Kind::Microphone, Decision::Deny);
        stored.save(&path).unwrap();
        assert_eq!(Permissions::load(&path).unwrap(), stored);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
