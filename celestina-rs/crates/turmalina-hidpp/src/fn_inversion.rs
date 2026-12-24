//! Fn-key inversion on multi-host keyboards (0x40a3): whether F1..F12 act as media keys.
use crate::error::HidppError;
use crate::hosts;
use crate::link::Link;
use crate::root::FeatureTable;
use crate::transport::Transport;

pub const FN_INVERSION_MULTI_HOST: u16 = 0x40a3;
/// Host byte for "the current host". The MX Keys S answers it (`ff 00 01 01`) but Solaar avoids
/// it for this feature because of a firmware bug; use `current_host` for writes.
pub const HOST_CURRENT: u8 = 0xFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FnInversion {
    /// F-keys act as their special function without Fn held.
    pub on: bool,
}

/// Fn 0 `[host]` answers `[host, state, ..]`; fn 1 `[host, state]` sets. State 1 is inverted.
/// The two bytes after the state in the dump are left unread.
/// Fact: Solaar, lib/logitech_receiver/settings_templates.py K375sFnSwap (skips the host byte;
/// true value 1, false value 0).
pub fn get<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    host: u8,
) -> Result<FnInversion, HidppError> {
    let index = table.require(FN_INVERSION_MULTI_HOST)?;
    let r = link.call(slot, index, 0, &[host])?;
    Ok(FnInversion { on: r[1] == 1 })
}

pub fn set<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    host: u8,
    on: bool,
) -> Result<(), HidppError> {
    let index = table.require(FN_INVERSION_MULTI_HOST)?;
    link.call(slot, index, 1, &[host, u8::from(on)])?;
    Ok(())
}

/// Index of the host the keyboard is on now, from change host (0x1814).
pub fn current_host<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<u8, HidppError> {
    Ok(hosts::list(link, slot, table)?.current)
}
