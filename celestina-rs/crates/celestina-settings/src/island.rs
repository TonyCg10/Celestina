//! The Island's live activities as `shell.json` knows them: the `island`
//! section (places, trace, times and measures) and the kinds it names.

use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// What an activity is. The declaration order is the priority, highest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Call,
    Recording,
    Transfer,
    Eject,
    Progress,
    Music,
    Windows,
}

impl Kind {
    /// Whether the bar already has a capsule for it, the only way it can be
    /// sent there.
    #[must_use]
    pub const fn has_capsule(self) -> bool {
        matches!(self, Self::Recording | Self::Transfer | Self::Music)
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
    recording: Place,
    #[serde(deserialize_with = "lenient")]
    transfer: Place,
    #[serde(deserialize_with = "lenient")]
    eject: Place,
    #[serde(deserialize_with = "lenient")]
    progress: Place,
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
            Kind::Recording => self.recording,
            Kind::Transfer => self.transfer,
            Kind::Eject => self.eject,
            Kind::Progress => self.progress,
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
            Kind::Recording => &mut self.recording,
            Kind::Transfer => &mut self.transfer,
            Kind::Eject => &mut self.eject,
            Kind::Progress => &mut self.progress,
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
    pub windows_gap: u32,
    pub windows_offset_y: u32,
    /// How far the blurred scrim reaches past the thumbnails.
    pub scrim_margin: u32,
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
            windows_gap: 16,
            windows_offset_y: 8,
            scrim_margin: 120,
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
        ] {
            if let Some(number) = raw.get(key).and_then(Value::as_u64) {
                *value = u32::try_from(number).unwrap_or(u32::MAX);
            }
        }
        Ok(read.clamped())
    }
}
