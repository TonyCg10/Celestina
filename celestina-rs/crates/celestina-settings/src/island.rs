//! The Island's live activities as `shell.json` knows them: the `island`
//! section (places, trace, times and measures) and the kinds it names.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// What an activity is. The declaration order is the priority, highest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Call,
    /// A window that asks for attention.
    Attention,
    Recording,
    Transfer,
    /// An antivirus scan.
    Scan,
    Eject,
    /// A live notification.
    Progress,
    /// A long terminal command.
    Command,
    /// A new kernel waits for a restart.
    Restart,
    /// The files dropped on the Island.
    Files,
    Music,
    Windows,
}

impl Kind {
    /// Every kind, by priority.
    pub const ALL: [Self; 12] = [
        Self::Call,
        Self::Attention,
        Self::Recording,
        Self::Transfer,
        Self::Scan,
        Self::Eject,
        Self::Progress,
        Self::Command,
        Self::Restart,
        Self::Files,
        Self::Music,
        Self::Windows,
    ];

    /// Whether the bar can hold it, the only way it can be sent there.
    #[must_use]
    pub const fn has_capsule(self) -> bool {
        matches!(
            self,
            Self::Recording
                | Self::Transfer
                | Self::Scan
                | Self::Eject
                | Self::Progress
                | Self::Command
                | Self::Restart
                | Self::Music
        )
    }
}

/// Where an activity shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    #[default]
    Island,
    Bar,
    Hidden,
}

fn lenient<'de, D, T>(deserializer: D) -> Result<T, D::Error>
where
    D: Deserializer<'de>,
    T: DeserializeOwned + Default,
{
    let raw = Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(raw).unwrap_or_default())
}

/// The place chosen for each kind; the Island where nothing was chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Places {
    #[serde(deserialize_with = "lenient")]
    call: Place,
    #[serde(deserialize_with = "lenient")]
    attention: Place,
    #[serde(deserialize_with = "lenient")]
    recording: Place,
    #[serde(deserialize_with = "lenient")]
    transfer: Place,
    #[serde(deserialize_with = "lenient")]
    scan: Place,
    #[serde(deserialize_with = "lenient")]
    eject: Place,
    #[serde(deserialize_with = "lenient")]
    progress: Place,
    #[serde(deserialize_with = "lenient")]
    command: Place,
    #[serde(deserialize_with = "lenient")]
    restart: Place,
    #[serde(deserialize_with = "lenient")]
    files: Place,
    #[serde(deserialize_with = "lenient")]
    music: Place,
    #[serde(deserialize_with = "lenient")]
    windows: Place,
}

impl Places {
    /// The place in force: `Bar` on a kind without a capsule is the Island, so
    /// a hand edit cannot make an activity disappear.
    #[must_use]
    pub fn get(&self, kind: Kind) -> Place {
        let chosen = match kind {
            Kind::Call => self.call,
            Kind::Attention => self.attention,
            Kind::Recording => self.recording,
            Kind::Transfer => self.transfer,
            Kind::Scan => self.scan,
            Kind::Eject => self.eject,
            Kind::Progress => self.progress,
            Kind::Command => self.command,
            Kind::Restart => self.restart,
            Kind::Files => self.files,
            Kind::Music => self.music,
            Kind::Windows => self.windows,
        };
        if chosen == Place::Bar && !kind.has_capsule() {
            Place::Island
        } else {
            chosen
        }
    }

    /// Chooses `place` for `kind`; `Bar` on a kind without a capsule changes
    /// nothing.
    pub fn set(&mut self, kind: Kind, place: Place) {
        if place == Place::Bar && !kind.has_capsule() {
            return;
        }
        let slot = match kind {
            Kind::Call => &mut self.call,
            Kind::Attention => &mut self.attention,
            Kind::Recording => &mut self.recording,
            Kind::Transfer => &mut self.transfer,
            Kind::Scan => &mut self.scan,
            Kind::Eject => &mut self.eject,
            Kind::Progress => &mut self.progress,
            Kind::Command => &mut self.command,
            Kind::Restart => &mut self.restart,
            Kind::Files => &mut self.files,
            Kind::Music => &mut self.music,
            Kind::Windows => &mut self.windows,
        };
        *slot = place;
    }
}

/// What stays on the collapsed Island of an activity with progress.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Trace {
    /// A progress ring around the capsule.
    #[default]
    Ring,
    /// A dot.
    Dot,
    /// Nothing; written `none`.
    #[serde(rename = "none")]
    Off,
}

/// The `island` section. Times are milliseconds, measures logical pixels.
/// Each key is read on its own: one of the wrong type is its default, a number
/// outside its range is the nearest bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct IslandSettings {
    pub places: Places,
    pub trace: Trace,
    /// How long a new activity's card stays open.
    pub announce_ms: u32,
    pub hover_open_ms: u32,
    pub hover_close_ms: u32,
    pub card_w: u32,
    /// The widest a side of the time line gets before its text is cut.
    pub segment_max_w: u32,
    pub segment_gap: u32,
    pub row_gap: u32,
    pub card_padding: u32,
    pub grow_ms: u32,
    pub windows_thumb_w: u32,
    pub windows_thumb_h: u32,
    /// Between two kept windows, each with its title.
    pub windows_gap: u32,
    /// From the Island down to them.
    pub windows_offset_y: u32,
    /// Read and ignored since the thumbnails are a menu (CEL-D-056).
    pub scrim_margin: u32,
    /// How long a live notification runs before the Island shows it.
    pub progress_after_ms: u32,
    /// How long one that only gives a percentage stays without news.
    pub progress_idle_ms: u32,
    /// The kept windows' icons on their segment.
    pub kept_icon: u32,
    pub kept_overlap: u32,
    pub kept_max: u32,
    pub drop_enabled: bool,
    /// The slot a dragged window is dropped on.
    pub drop_slot_w: u32,
    pub drop_slot_h: u32,
    /// How near a dragged window opens the slot.
    pub drop_reach: u32,
    pub restart_enabled: bool,
    pub scan_enabled: bool,
    pub camera_dot: bool,
    pub attention_enabled: bool,
    pub command_enabled: bool,
    /// How long a command runs before the Island shows it.
    pub command_after_ms: u32,
    /// How long a finished one stays.
    pub command_done_ms: u32,
    pub files_max: u32,
    /// How far the pointer moves before a segment is dragged.
    pub drag_start_px: u32,
    /// How many live activities the bar shows at once.
    pub bar_live_max: u32,
}

impl Default for IslandSettings {
    fn default() -> Self {
        Self {
            places: Places::default(),
            trace: Trace::default(),
            announce_ms: 4000,
            hover_open_ms: 120,
            hover_close_ms: 400,
            card_w: 420,
            segment_max_w: 180,
            segment_gap: 0,
            row_gap: 10,
            card_padding: 14,
            grow_ms: 300,
            windows_thumb_w: 220,
            windows_thumb_h: 140,
            windows_gap: 8,
            windows_offset_y: 8,
            scrim_margin: 120,
            progress_after_ms: 3000,
            progress_idle_ms: 120_000,
            kept_icon: 18,
            kept_overlap: 6,
            kept_max: 3,
            drop_enabled: true,
            drop_slot_w: 240,
            drop_slot_h: 56,
            drop_reach: 120,
            restart_enabled: true,
            scan_enabled: true,
            camera_dot: true,
            attention_enabled: true,
            command_enabled: true,
            command_after_ms: 10_000,
            command_done_ms: 8000,
            files_max: 20,
            drag_start_px: 8,
            bar_live_max: 2,
        }
    }
}

impl IslandSettings {
    /// Every number inside its range, so a hand edit cannot ask for a surface
    /// no output holds or a card that never closes.
    pub(crate) fn clamped(mut self) -> Self {
        for (value, min, max) in [
            (&mut self.announce_ms, 500, 30_000),
            (&mut self.hover_open_ms, 0, 2000),
            (&mut self.hover_close_ms, 0, 5000),
            (&mut self.card_w, 240, 960),
            (&mut self.segment_max_w, 60, 480),
            (&mut self.segment_gap, 0, 64),
            (&mut self.row_gap, 0, 64),
            (&mut self.card_padding, 0, 64),
            (&mut self.grow_ms, 0, 2000),
            (&mut self.windows_thumb_w, 80, 640),
            (&mut self.windows_thumb_h, 60, 480),
            (&mut self.windows_gap, 0, 128),
            (&mut self.windows_offset_y, 0, 128),
            (&mut self.scrim_margin, 0, 480),
            (&mut self.progress_after_ms, 0, 60_000),
            (&mut self.progress_idle_ms, 10_000, 3_600_000),
            (&mut self.kept_icon, 12, 24),
            (&mut self.kept_overlap, 0, 16),
            (&mut self.kept_max, 1, 5),
            (&mut self.drop_slot_w, 160, 480),
            (&mut self.drop_slot_h, 40, 120),
            (&mut self.drop_reach, 0, 400),
            (&mut self.command_after_ms, 1000, 600_000),
            (&mut self.command_done_ms, 0, 60_000),
            (&mut self.files_max, 1, 50),
            (&mut self.drag_start_px, 4, 32),
            (&mut self.bar_live_max, 1, 4),
        ] {
            *value = (*value).clamp(min, max);
        }
        self
    }
}

impl<'de> Deserialize<'de> for IslandSettings {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let raw = Value::deserialize(deserializer)?;
        let mut read = Self::default();
        // Only an object: serde would read an array positionally.
        if let Some(places @ Value::Object(_)) = raw.get("places") {
            read.places = serde_json::from_value(places.clone()).unwrap_or_default();
        }
        if let Some(trace) = raw.get("trace") {
            read.trace = serde_json::from_value(trace.clone()).unwrap_or_default();
        }
        for (key, value) in [
            ("announce_ms", &mut read.announce_ms),
            ("hover_open_ms", &mut read.hover_open_ms),
            ("hover_close_ms", &mut read.hover_close_ms),
            ("card_w", &mut read.card_w),
            ("segment_max_w", &mut read.segment_max_w),
            ("segment_gap", &mut read.segment_gap),
            ("row_gap", &mut read.row_gap),
            ("card_padding", &mut read.card_padding),
            ("grow_ms", &mut read.grow_ms),
            ("windows_thumb_w", &mut read.windows_thumb_w),
            ("windows_thumb_h", &mut read.windows_thumb_h),
            ("windows_gap", &mut read.windows_gap),
            ("windows_offset_y", &mut read.windows_offset_y),
            ("scrim_margin", &mut read.scrim_margin),
            ("progress_after_ms", &mut read.progress_after_ms),
            ("progress_idle_ms", &mut read.progress_idle_ms),
            ("kept_icon", &mut read.kept_icon),
            ("kept_overlap", &mut read.kept_overlap),
            ("kept_max", &mut read.kept_max),
            ("drop_slot_w", &mut read.drop_slot_w),
            ("drop_slot_h", &mut read.drop_slot_h),
            ("drop_reach", &mut read.drop_reach),
            ("command_after_ms", &mut read.command_after_ms),
            ("command_done_ms", &mut read.command_done_ms),
            ("files_max", &mut read.files_max),
            ("drag_start_px", &mut read.drag_start_px),
            ("bar_live_max", &mut read.bar_live_max),
        ] {
            if let Some(number) = raw.get(key).and_then(Value::as_u64) {
                *value = u32::try_from(number).unwrap_or(u32::MAX);
            }
        }
        for (key, value) in [
            ("drop_enabled", &mut read.drop_enabled),
            ("restart_enabled", &mut read.restart_enabled),
            ("scan_enabled", &mut read.scan_enabled),
            ("camera_dot", &mut read.camera_dot),
            ("attention_enabled", &mut read.attention_enabled),
            ("command_enabled", &mut read.command_enabled),
        ] {
            if let Some(on) = raw.get(key).and_then(Value::as_bool) {
                *value = on;
            }
        }
        Ok(read.clamped())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> IslandSettings {
        serde_json::from_str(text).expect("reads")
    }

    #[test]
    fn island_v2_keys_are_clamped() {
        let ranges = [
            ("progress_after_ms", 0, 60_000),
            ("progress_idle_ms", 10_000, 3_600_000),
            ("kept_icon", 12, 24),
            ("kept_overlap", 0, 16),
            ("kept_max", 1, 5),
            ("drop_slot_w", 160, 480),
            ("drop_slot_h", 40, 120),
            ("drop_reach", 0, 400),
            ("command_after_ms", 1000, 600_000),
            ("command_done_ms", 0, 60_000),
            ("files_max", 1, 50),
            ("drag_start_px", 4, 32),
            ("bar_live_max", 1, 4),
        ];
        for (key, min, max) in ranges {
            let of = |value: u64| {
                let read = read(&format!("{{\"{key}\":{value}}}"));
                let written = serde_json::to_value(read).expect("writes");
                written[key].as_u64()
            };
            assert_eq!(of(0), Some(min), "{key}");
            assert_eq!(of(u64::MAX), Some(max), "{key}");
            assert_eq!(of(max - 1), Some(max - 1), "{key}");
        }
        for key in [
            "drop_enabled",
            "restart_enabled",
            "scan_enabled",
            "camera_dot",
            "attention_enabled",
            "command_enabled",
        ] {
            let of = |value: &str| {
                let read = read(&format!("{{\"{key}\":{value}}}"));
                let written = serde_json::to_value(read).expect("writes");
                written[key].as_bool()
            };
            assert_eq!(of("false"), Some(false), "{key}");
            assert_eq!(of("0"), Some(true), "{key}: not a boolean");
        }
    }

    #[test]
    fn old_island_section_reads_with_defaults() {
        let old = read(r#"{"places":{"music":"bar"},"card_w":500}"#);
        let mut wanted = IslandSettings {
            card_w: 500,
            ..IslandSettings::default()
        };
        wanted.places.set(Kind::Music, Place::Bar);
        assert_eq!(old, wanted);
        assert_eq!(wanted.clamped(), wanted, "every default is in its range");
    }

    #[test]
    fn every_island_kind_has_its_own_place() {
        assert!(Kind::ALL.is_sorted());
        for kind in Kind::ALL {
            let mut places = Places::default();
            places.set(kind, Place::Hidden);
            for other in Kind::ALL {
                assert_eq!(places.get(other) == Place::Hidden, other == kind);
            }
        }
    }
}
