//! Thumb wheel (0x2150): diversion and direction, and its rotation events.
use crate::error::HidppError;
use crate::link::Link;
use crate::message::Event;
use crate::root::FeatureTable;
use crate::transport::Transport;

pub const THUMB_WHEEL: u16 = 0x2150;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThumbWheel {
    /// Rotation comes as events instead of scrolling.
    pub divert: bool,
    pub invert: bool,
}

/// Fn 1 status and fn 2 set: `[divert (bit 0), invert (bit 0)]`.
/// Fact: Solaar, settings_templates.py ThumbMode and ThumbInvert (read fn 1, write fn 2).
pub fn get<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<ThumbWheel, HidppError> {
    let index = table.require(THUMB_WHEEL)?;
    let r = link.call(slot, index, 1, &[])?;
    Ok(ThumbWheel {
        divert: r[0] & 0x01 != 0,
        invert: r[1] & 0x01 != 0,
    })
}

pub fn set<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    value: &ThumbWheel,
) -> Result<(), HidppError> {
    let index = table.require(THUMB_WHEEL)?;
    link.call(
        slot,
        index,
        2,
        &[u8::from(value.divert), u8::from(value.invert)],
    )?;
    Ok(())
}

/// Event 0: rotation as a big-endian i16 in the first two data bytes.
/// Fact: Solaar, lib/logitech_receiver/diversion.py thumb_wheel_up/down (`signed(d[0:2])`, address 0).
pub fn event(table: &FeatureTable, event: &Event) -> Option<i16> {
    let index = table.index_of(THUMB_WHEEL)?;
    let d = event.data();
    (event.index() == index && event.function() == 0 && event.sw() == 0 && d.len() >= 2)
        .then(|| i16::from_be_bytes([d[0], d[1]]))
}
