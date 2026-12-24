//! HID++ 2.0 root feature (0x0000) and the feature table (feature set 0x0001).
use crate::error::HidppError;
use crate::link::Link;
use crate::transport::Transport;

pub const ROOT: u16 = 0x0000;
pub const FEATURE_SET: u16 = 0x0001;
/// Entries read from a device's table at most; the dumped devices have 33 and 37.
pub const MAX_FEATURES: usize = 128;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FeatureEntry {
    pub id: u16,
    pub index: u8,
    pub flags: u8,
    pub version: u8,
}

/// Feature ids and indices of one device, as read from its feature set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FeatureTable {
    entries: Vec<FeatureEntry>,
}

impl FeatureTable {
    /// Table from entries, for tests and callers that already know them.
    pub fn from_entries(entries: Vec<FeatureEntry>) -> FeatureTable {
        FeatureTable { entries }
    }

    /// Root fn 0 finds the feature-set index, feature set fn 0 gives the count, fn 1 each entry.
    /// Fact: dump.txt (spike), Solaar lib/logitech_receiver/hidpp20.py FeaturesArray.
    pub fn read<T: Transport>(link: &mut Link<T>, slot: u8) -> Result<FeatureTable, HidppError> {
        let set = feature_index(link, slot, FEATURE_SET)?.ok_or(HidppError::Malformed)?;
        let count = usize::from(link.call(slot, set, 0, &[])?[0]);
        let mut entries = Vec::new();
        for index in 0..=count.min(MAX_FEATURES - 1) {
            let r = link.call(slot, set, 1, &[index as u8])?;
            entries.push(FeatureEntry {
                id: u16::from_be_bytes([r[0], r[1]]),
                index: index as u8,
                flags: r[2],
                version: r[3],
            });
        }
        Ok(FeatureTable { entries })
    }

    pub fn entries(&self) -> &[FeatureEntry] {
        &self.entries
    }

    pub fn index_of(&self, id: u16) -> Option<u8> {
        self.entries.iter().find(|e| e.id == id).map(|e| e.index)
    }

    pub fn version_of(&self, id: u16) -> Option<u8> {
        self.entries.iter().find(|e| e.id == id).map(|e| e.version)
    }

    pub fn has(&self, id: u16) -> bool {
        self.index_of(id).is_some()
    }

    /// Index of a feature the caller needs; `Malformed` when the device lacks it.
    pub fn require(&self, id: u16) -> Result<u8, HidppError> {
        self.index_of(id).ok_or(HidppError::Malformed)
    }
}

/// Root fn 0 `getFeature(id)`: the index, or `None` when the device lacks the feature (index 0).
pub fn feature_index<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    id: u16,
) -> Result<Option<u8>, HidppError> {
    let r = link.call(slot, 0, 0, &id.to_be_bytes())?;
    Ok((r[0] != 0 || id == ROOT).then_some(r[0]))
}

/// Root fn 1 ping: `(major, minor)` of the protocol, e.g. `(4, 5)`.
pub fn ping<T: Transport>(link: &mut Link<T>, slot: u8) -> Result<(u8, u8), HidppError> {
    let r = link.call(slot, 0, 1, &[0, 0, 0xAA])?;
    if r[2] != 0xAA {
        return Err(HidppError::Malformed);
    }
    Ok((r[0], r[1]))
}
