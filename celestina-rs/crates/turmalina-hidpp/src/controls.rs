//! Reprogrammable controls (0x1b04): the control list, diverting a control, press and raw-XY events.
use crate::error::HidppError;
use crate::link::Link;
use crate::message::Event;
use crate::root::FeatureTable;
use crate::transport::Transport;

pub const REPROG_CONTROLS_V4: u16 = 0x1b04;
/// Controls read from a device at most; the dumped devices have 8 and 21.
pub const MAX_CONTROLS: usize = 64;

pub type Cid = u16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    pub cid: Cid,
    pub task: u16,
    /// A mouse button (flag 0x01).
    pub mouse: bool,
    pub reprogrammable: bool,
    /// Can report its presses as events instead of acting (temporary divert).
    pub divertable: bool,
    pub virtual_: bool,
    /// Can report raw pointer motion while held.
    pub raw_xy: bool,
    pub force_raw_xy: bool,
    pub group: u8,
    pub group_mask: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlEvent {
    /// Diverted controls held now: up to four cids; empty when all are released.
    Pressed(Vec<Cid>),
    /// Pointer motion since the last report, while a raw-XY control is held.
    RawXy(i16, i16),
}

/// Fn 0 count, fn 1 info at index: cid(2) task(2) flags(1) position(1) group(1) group mask(1) flags2(1).
/// Fact: Solaar, lib/logitech_receiver/hidpp20.py KeysArrayV4._query_key and KeyFlag
/// (flags1 0x01 mouse, 0x10 reprogrammable, 0x20 divertable, 0x80 virtual; flags2 0x01 raw XY, 0x02 force raw XY).
pub fn list<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<Vec<Control>, HidppError> {
    let index = table.require(REPROG_CONTROLS_V4)?;
    let count = usize::from(link.call(slot, index, 0, &[])?[0]).min(MAX_CONTROLS);
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let r = link.call(slot, index, 1, &[i as u8])?;
        out.push(Control {
            cid: u16::from_be_bytes([r[0], r[1]]),
            task: u16::from_be_bytes([r[2], r[3]]),
            mouse: r[4] & 0x01 != 0,
            reprogrammable: r[4] & 0x10 != 0,
            divertable: r[4] & 0x20 != 0,
            virtual_: r[4] & 0x80 != 0,
            raw_xy: r[8] & 0x01 != 0,
            force_raw_xy: r[8] & 0x02 != 0,
            group: r[6],
            group_mask: r[7],
        });
    }
    Ok(out)
}

/// `setCidReporting` parameters: cid(2), flags, remap cid(2) = 0 (keep). Flag bit 0x01 divert,
/// 0x10 raw XY, each with its "valid" bit one position up (0x02, 0x20); a `None` leaves that flag alone.
/// Fact: Solaar, lib/logitech_receiver/hidpp20.py ReprogrammableKeyV4._setCidReporting and MappingFlag.
pub fn divert_params(cid: Cid, on: bool, raw_xy: Option<bool>) -> [u8; 5] {
    let mut flags = 0x02 | u8::from(on);
    if let Some(raw) = raw_xy {
        flags |= 0x20 | if raw { 0x10 } else { 0 };
    }
    let c = cid.to_be_bytes();
    [c[0], c[1], flags, 0, 0]
}

/// Fn 3 `setCidReporting`. Raw XY is touched only when the control has it; asking a control
/// without the capability is refused before anything is sent.
pub fn divert<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    control: &Control,
    on: bool,
    raw_xy: bool,
) -> Result<(), HidppError> {
    let index = table.require(REPROG_CONTROLS_V4)?;
    if (on && !control.divertable) || (raw_xy && !control.raw_xy) {
        return Err(HidppError::Malformed);
    }
    let raw = control.raw_xy.then_some(raw_xy && on);
    link.call(slot, index, 3, &divert_params(control.cid, on, raw))?;
    Ok(())
}

/// Event 0 holds up to four cids (u16 big-endian, zero-filled); event 1 raw XY (two i16 big-endian).
/// Fact: Solaar, lib/logitech_receiver/notifications.py, REPROG_CONTROLS_V4 (addresses 0x00 and 0x10).
pub fn event(table: &FeatureTable, event: &Event) -> Option<ControlEvent> {
    let index = table.index_of(REPROG_CONTROLS_V4)?;
    if event.index() != index || event.sw() != 0 {
        return None;
    }
    let d = event.data();
    match event.function() {
        0 if d.len() >= 8 => Some(ControlEvent::Pressed(
            d[..8]
                .chunks(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .filter(|c| *c != 0)
                .collect(),
        )),
        1 if d.len() >= 4 => Some(ControlEvent::RawXy(
            i16::from_be_bytes([d[0], d[1]]),
            i16::from_be_bytes([d[2], d[3]]),
        )),
        _ => None,
    }
}
