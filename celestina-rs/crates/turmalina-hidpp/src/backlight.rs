//! Keyboard backlight (0x1982, Backlight2): on, automatic, level, number of levels, fade delay.
use crate::error::HidppError;
use crate::link::Link;
use crate::root::FeatureTable;
use crate::transport::Transport;

pub const BACKLIGHT2: u16 = 0x1982;
/// Fade delays are counted in 5-second units.
const DELAY_UNIT_S: u16 = 5;
const MODE_AUTO: u8 = 1;
const MODE_MANUAL: u8 = 3;

/// What the capability shows, plus the bytes a write must send back unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Backlight {
    pub on: bool,
    /// Automatic brightness from the ambient sensor; false is manual.
    pub auto: bool,
    /// Manual level, counted from 0.
    pub level: u8,
    /// Number of manual levels (info fn 2, byte 0).
    pub levels: u8,
    /// Delay until the light fades with hands away; `None` when it cannot be placed.
    pub timeout_s: Option<u16>,
    options: u8,
    supported: u8,
    delay_hands_out: u16,
    delay_hands_in: u16,
    delay_powered: u16,
}

/// Fn 0 config, little-endian: enabled(1) options(1) supported(1) effects(2) level(1) delay hands
/// out(2) hands in(2) powered(2); effects is left unread. `options` bits 3..4 are the mode (1 auto, 3 manual); `supported`
/// bits 0x08 auto, 0x10 temporary, 0x20 permanent. Fn 1 writes enabled, options, 0xFF, level
/// (0 unless manual), the three delays. Fn 2 info byte 0 is the level count; its other bytes
/// (`01 05 00 03 00 06 00 3c` on the MX Keys S) are left unread.
/// Fact: Solaar, lib/logitech_receiver/hidpp20.py Backlight, settings_templates.py Backlight2*.
pub fn get<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<Backlight, HidppError> {
    let index = table.require(BACKLIGHT2)?;
    let c = link.call(slot, index, 0, &[])?;
    let levels = link.call(slot, index, 2, &[])?[0];
    let le = |i: usize| u16::from_le_bytes([c[i], c[i + 1]]);
    let mode = (c[1] >> 3) & 0x03;
    let delay_hands_out = le(6);
    Ok(Backlight {
        on: c[0] != 0,
        auto: mode == MODE_AUTO,
        level: c[5],
        levels,
        timeout_s: delay_hands_out.checked_mul(DELAY_UNIT_S),
        options: c[1],
        supported: c[2],
        delay_hands_out,
        delay_hands_in: le(8),
        delay_powered: le(10),
    })
}

pub fn set<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    value: &Backlight,
) -> Result<(), HidppError> {
    let index = table.require(BACKLIGHT2)?;
    let mode = if value.auto && value.supported & 0x08 != 0 {
        MODE_AUTO
    } else if value.supported & 0x20 != 0 {
        MODE_MANUAL
    } else {
        (value.options >> 3) & 0x03
    };
    let options = (value.options & 0x07) | (mode << 3);
    let level = if mode == MODE_MANUAL {
        value.level.min(value.levels.saturating_sub(1))
    } else {
        0
    };
    let hands_out = match value.timeout_s {
        Some(s) => s.div_ceil(DELAY_UNIT_S),
        None => value.delay_hands_out,
    };
    let mut p = [0u8; 10];
    p[0] = u8::from(value.on);
    p[1] = options;
    p[2] = 0xFF;
    p[3] = level;
    p[4..6].copy_from_slice(&hands_out.to_le_bytes());
    p[6..8].copy_from_slice(&value.delay_hands_in.to_le_bytes());
    p[8..10].copy_from_slice(&value.delay_powered.to_le_bytes());
    link.call(slot, index, 1, &p)?;
    Ok(())
}
