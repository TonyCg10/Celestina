//! Device identity from HID++ 2.0: name (0x0005), unit id (0x0003) and kind from the features it has.
use crate::error::HidppError;
use crate::link::Link;
use crate::root::FeatureTable;
use crate::transport::Transport;
use turmalina_core::bounded::{self, NAME_MAX};
use turmalina_core::Kind;

pub const FIRMWARE_INFO: u16 = 0x0003;
pub const DEVICE_NAME: u16 = 0x0005;
pub const ADJUSTABLE_DPI: u16 = 0x2201;
const KEYBOARD_FEATURES: [u16; 3] = [0x40a3, 0x4521, 0x4540];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// At most `NAME_MAX` bytes.
    pub name: String,
    pub unit_id: Option<[u8; 4]>,
    pub kind: Kind,
}

impl Identity {
    /// Unit id as 8 lowercase hex digits.
    pub fn unit_id_hex(&self) -> Option<String> {
        self.unit_id
            .map(|u| u.iter().map(|b| format!("{b:02x}")).collect())
    }
}

/// Keyboard when it has fn inversion, disable keys or keyboard layout; mouse when it has
/// adjustable DPI; otherwise other.
pub fn kind_of(table: &FeatureTable) -> Kind {
    if KEYBOARD_FEATURES.iter().any(|f| table.has(*f)) {
        Kind::Keyboard
    } else if table.has(ADJUSTABLE_DPI) {
        Kind::Mouse
    } else {
        Kind::Other
    }
}

pub fn identify<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<Identity, HidppError> {
    Ok(Identity {
        name: read_name(link, slot, table)?,
        unit_id: unit_id(link, slot, table)?,
        kind: kind_of(table),
    })
}

/// Name feature: fn 0 length, fn 1 up to 16 characters from an offset. Reads at most `NAME_MAX` bytes.
pub fn read_name<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<String, HidppError> {
    let index = table.require(DEVICE_NAME)?;
    let len = usize::from(link.call(slot, index, 0, &[])?[0]).min(NAME_MAX);
    let mut bytes = Vec::with_capacity(len);
    while bytes.len() < len {
        let chunk = link.call(slot, index, 1, &[bytes.len() as u8])?;
        let take = (len - bytes.len()).min(chunk.len());
        bytes.extend_from_slice(&chunk[..take]);
    }
    let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
    Ok(bounded::text(
        &String::from_utf8_lossy(&bytes[..end]),
        NAME_MAX,
    ))
}

/// Firmware info fn 0: byte 0 entity count, bytes 1..5 the unit id.
/// Fact: Solaar, lib/logitech_receiver/hidpp20.py get_ids (`ids[1:5]`).
pub fn unit_id<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<Option<[u8; 4]>, HidppError> {
    let Some(index) = table.index_of(FIRMWARE_INFO) else {
        return Ok(None);
    };
    let r = link.call(slot, index, 0, &[])?;
    Ok(Some([r[1], r[2], r[3], r[4]]))
}
