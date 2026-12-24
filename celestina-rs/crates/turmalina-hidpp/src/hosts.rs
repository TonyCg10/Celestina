//! Multi-host devices: change host (0x1814) and host names (0x1815).
use crate::error::HidppError;
use crate::link::Link;
use crate::root::FeatureTable;
use crate::transport::Transport;
use turmalina_core::bounded::{self, NAME_MAX};
use turmalina_core::Host;

pub const CHANGE_HOST: u16 = 0x1814;
pub const HOSTS_INFO: u16 = 0x1815;
/// Hosts read at most.
const MAX_HOSTS: u8 = 8;
/// Characters per name chunk.
const NAME_CHUNK: usize = 14;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostsInfo {
    pub count: u8,
    pub current: u8,
}

/// Change host fn 0: `[count, current]`. Fact: Solaar, settings_templates.py ChangeHost.
pub fn list<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<HostsInfo, HidppError> {
    let index = table.require(CHANGE_HOST)?;
    let r = link.call(slot, index, 0, &[])?;
    Ok(HostsInfo {
        count: r[0].min(MAX_HOSTS),
        current: r[1],
    })
}

/// Fn 1 `[host]`; the device leaves for that host and never answers.
pub fn switch<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    host: u8,
) -> Result<(), HidppError> {
    let index = table.require(CHANGE_HOST)?;
    if host >= list(link, slot, table)?.count {
        return Err(HidppError::Malformed);
    }
    link.send_only(slot, index, 1, &[host])
}

/// Host info (0x1815): fn 0 `[flags, _, count, current]` (flag 0x01: names readable); fn 1 `[host]`
/// answers `[_, status, _, _, name length, max name length]`; fn 3 `[host, offset]` answers
/// `[host, offset, up to 14 characters]`. Without the feature, or without the flag, the hosts
/// have no names. Fact: Solaar, lib/logitech_receiver/hidpp20.py get_host_names.
pub fn names<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
    count: u8,
) -> Result<Vec<Host>, HidppError> {
    let mut hosts = vec![
        Host {
            name: None,
            bus: None,
            paired: true,
        };
        usize::from(count)
    ];
    let Some(index) = table.index_of(HOSTS_INFO) else {
        return Ok(hosts);
    };
    if link.call(slot, index, 0, &[])?[0] & 0x01 == 0 {
        return Ok(hosts);
    }
    for (i, h) in hosts.iter_mut().enumerate() {
        let info = link.call(slot, index, 1, &[i as u8])?;
        h.paired = info[1] != 0;
        let len = usize::from(info[4]).min(NAME_MAX);
        let mut bytes = Vec::with_capacity(len);
        while bytes.len() < len {
            let c = link.call(slot, index, 3, &[i as u8, bytes.len() as u8])?;
            let take = (len - bytes.len()).min(NAME_CHUNK);
            bytes.extend_from_slice(&c[2..2 + take]);
        }
        let end = bytes.iter().position(|b| *b == 0).unwrap_or(bytes.len());
        let name = bounded::text(&String::from_utf8_lossy(&bytes[..end]), NAME_MAX);
        h.name = (!name.is_empty()).then_some(name);
    }
    Ok(hosts)
}

/// The hosts with their names and the index of the current one.
pub fn read<T: Transport>(
    link: &mut Link<T>,
    slot: u8,
    table: &FeatureTable,
) -> Result<(Vec<Host>, u8), HidppError> {
    let info = list(link, slot, table)?;
    Ok((names(link, slot, table, info.count)?, info.current))
}
