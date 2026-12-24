//! Scroll wheel: SmartShift ratchet (0x2110, or 0x2111 enhanced) and the hi-res wheel mode (0x2121).
use crate::error::HidppError;
use crate::link::Link;
use crate::root::FeatureTable;
use crate::transport::Transport;

pub const SMART_SHIFT: u16 = 0x2110;
pub const SMART_SHIFT_ENHANCED: u16 = 0x2111;
pub const HIRES_WHEEL: u16 = 0x2121;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmartShift {
    /// Mode 2; false is free spin (mode 1).
    pub ratchet: bool,
    /// Wheel speed at which a ratcheted wheel frees itself; `None` (byte `0xFF`) never does.
    pub auto_disengage: Option<u8>,
    pub default_disengage: u8,
}

/// Plain feature reads at fn 0 and writes at fn 1; the enhanced one at fn 1 and fn 2.
/// Fact: Solaar, settings_templates.py SmartShift (0x00/0x10) and SmartShiftEnhanced (0x10/0x20).
fn smartshift_feature(table: &FeatureTable) -> Result<(u8, u8, u8), HidppError> {
    if let Some(i) = table.index_of(SMART_SHIFT) {
        Ok((i, 0, 1))
    } else {
        Ok((table.require(SMART_SHIFT_ENHANCED)?, 1, 2))
    }
}

/// Answer: `[mode, auto-disengage, default auto-disengage]`.
pub fn get_smartshift<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<SmartShift, HidppError> {
    let (index, read, _) = smartshift_feature(table)?;
    let r = link.call(slot, index, read, &[])?;
    Ok(SmartShift {
        ratchet: r[0] == 2,
        auto_disengage: (r[1] != 0xFF).then_some(r[1]),
        default_disengage: r[2],
    })
}

/// Writes `[mode, auto-disengage]`; a mode or threshold of 0 would mean "unchanged", so a
/// `Some(0)` threshold is sent as 1.
pub fn set_smartshift<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    value: &SmartShift,
) -> Result<(), HidppError> {
    let (index, _, write) = smartshift_feature(table)?;
    let mode = if value.ratchet { 2 } else { 1 };
    let threshold = value.auto_disengage.map_or(0xFF, |t| t.clamp(1, 0xFE));
    link.call(slot, index, write, &[mode, threshold])?;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HiresMode {
    /// Wheel events come as HID++ notifications.
    pub divert: bool,
    pub high_res: bool,
    pub invert: bool,
}

/// Fn 1 mode: bit 0 divert, bit 1 high resolution, bit 2 invert.
/// Fact: Solaar, settings_templates.py HiresMode, HiresSmoothResolution, HiresSmoothInvert.
pub fn get_hires<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<HiresMode, HidppError> {
    let index = table.require(HIRES_WHEEL)?;
    let b = link.call(slot, index, 1, &[])?[0];
    Ok(HiresMode {
        divert: b & 0x01 != 0,
        high_res: b & 0x02 != 0,
        invert: b & 0x04 != 0,
    })
}

/// Fn 2 set. Reads the mode first so bits this crate does not know stay as the device has them.
pub fn set_hires<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    mode: &HiresMode,
) -> Result<(), HidppError> {
    let index = table.require(HIRES_WHEEL)?;
    let mut b = link.call(slot, index, 1, &[])?[0] & !0x07;
    b |= u8::from(mode.divert) | u8::from(mode.high_res) << 1 | u8::from(mode.invert) << 2;
    link.call(slot, index, 2, &[b])?;
    Ok(())
}
