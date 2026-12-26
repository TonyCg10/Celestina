//! A profile's favicon cache (`iconos.bin`, 0600): the decoded pictures of the last hosts, so a sleeping tab keeps its page's icon.

use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::{Arc, Mutex},
};

pub const ICONS_FILE: &str = "iconos.bin";
const MAGIC: &[u8] = b"BRIC1";
const MAX_HOSTS: usize = 512;
const MAX_BYTES: usize = 8 * 1024 * 1024;
const MAX_SIDE: u32 = 256;
const MAX_HOST: usize = 255;

/// Two workers' read-modify-write of the file must not interleave.
static LOCK: Mutex<()> = Mutex::new(());

/// The key an icon is kept under: the authority of an http or https URL,
/// without any user name.
pub fn host_of(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    (!host.is_empty() && host.len() <= MAX_HOST).then_some(host)
}

/// Straight RGBA pixels as CEF decoded them; never the page's image file.
#[derive(Clone, Debug, PartialEq)]
pub struct Icon {
    pub size: (u32, u32),
    pub rgba: Arc<[u8]>,
}

fn fits((w, h): (u32, u32), len: usize) -> bool {
    let side = |px| (1..=MAX_SIDE).contains(&px);
    side(w) && side(h) && len == (w * h * 4) as usize
}

fn record_len(host: &str, icon: &Icon) -> usize {
    1 + host.len() + 4 + icon.rgba.len()
}

/// The icons by host, oldest first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconCache {
    entries: Vec<(String, Icon)>,
}

impl IconCache {
    pub fn get(&self, host: &str) -> Option<&Icon> {
        self.entries
            .iter()
            .find(|(h, _)| h == host)
            .map(|(_, icon)| icon)
    }

    /// Keeps the icon as the newest; true when `host` had another or none.
    pub fn put(&mut self, host: &str, rgba: &[u8], size: (u32, u32)) -> bool {
        if host.is_empty() || host.len() > MAX_HOST || !fits(size, rgba.len()) {
            return false;
        }
        let old = self
            .entries
            .iter()
            .position(|(h, _)| h == host)
            .map(|at| self.entries.remove(at).1);
        let changed = old
            .as_ref()
            .is_none_or(|o| o.size != size || *o.rgba != *rgba);
        let icon = match old {
            Some(old) if !changed => old,
            _ => Icon {
                size,
                rgba: rgba.into(),
            },
        };
        self.entries.push((host.to_owned(), icon));
        self.trim();
        changed
    }

    /// `newer`'s icons on top of these.
    pub fn extend(&mut self, newer: IconCache) {
        for (host, icon) in newer.entries {
            self.put(&host, &icon.rgba, icon.size);
        }
    }

    fn trim(&mut self) {
        let mut bytes = MAGIC.len()
            + 2
            + self
                .entries
                .iter()
                .map(|(h, i)| record_len(h, i))
                .sum::<usize>();
        let mut drop = 0;
        for (host, icon) in &self.entries {
            if bytes <= MAX_BYTES && self.entries.len() - drop <= MAX_HOSTS {
                break;
            }
            bytes -= record_len(host, icon);
            drop += 1;
        }
        self.entries.drain(..drop);
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        // At most `MAX_HOSTS` entries and `MAX_SIDE` px: both fit.
        out.extend((self.entries.len() as u16).to_le_bytes());
        for (host, icon) in &self.entries {
            out.push(host.len() as u8);
            out.extend(host.as_bytes());
            out.extend((icon.size.0 as u16).to_le_bytes());
            out.extend((icon.size.1 as u16).to_le_bytes());
            out.extend(icon.rgba.iter());
        }
        out
    }

    fn decode(mut bytes: &[u8]) -> Option<IconCache> {
        fn take<'a>(bytes: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
            let (head, rest) = bytes.split_at_checked(n)?;
            *bytes = rest;
            Some(head)
        }
        fn number(bytes: &mut &[u8]) -> Option<u16> {
            take(bytes, 2)?.try_into().ok().map(u16::from_le_bytes)
        }
        if bytes.len() > MAX_BYTES || take(&mut bytes, MAGIC.len())? != MAGIC {
            return None;
        }
        let count = usize::from(number(&mut bytes)?);
        if count > MAX_HOSTS {
            return None;
        }
        let mut cache = IconCache::default();
        for _ in 0..count {
            let len = usize::from(*take(&mut bytes, 1)?.first()?);
            let host = std::str::from_utf8(take(&mut bytes, len)?).ok()?;
            let size = (
                u32::from(number(&mut bytes)?),
                u32::from(number(&mut bytes)?),
            );
            if host.is_empty() || size.0 > MAX_SIDE || size.1 > MAX_SIDE {
                return None;
            }
            let rgba = take(&mut bytes, (size.0 * size.1 * 4) as usize)?;
            if !fits(size, rgba.len()) {
                return None;
            }
            cache.entries.push((
                host.to_owned(),
                Icon {
                    size,
                    rgba: rgba.into(),
                },
            ));
        }
        bytes.is_empty().then_some(cache)
    }

    /// The file's icons; a missing, oversized or damaged one is empty. Blocks.
    pub fn load(path: &Path) -> IconCache {
        let read = || -> io::Result<Vec<u8>> {
            let mut bytes = Vec::new();
            File::open(path)?
                .take(MAX_BYTES as u64 + 1)
                .read_to_end(&mut bytes)?;
            Ok(bytes)
        };
        read()
            .ok()
            .and_then(|bytes| IconCache::decode(&bytes))
            .unwrap_or_default()
    }
}

/// Adds one icon to the file, keeping what another window saved. Blocks.
pub fn remember(path: &Path, host: &str, rgba: &[u8], size: (u32, u32)) -> io::Result<()> {
    let _one = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut cache = IconCache::load(path);
    cache.put(host, rgba, size);
    berilo_core::store::write_private(path, &cache.encode())
}

/// Drops from the file the icons of the hosts `keep` refuses; a missing
/// file stays missing. Blocks.
pub fn retain(path: &Path, keep: &dyn Fn(&str) -> bool) -> io::Result<()> {
    let _one = LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    if !path.exists() {
        return Ok(());
    }
    let mut cache = IconCache::load(path);
    cache.entries.retain(|(host, _)| keep(host));
    berilo_core::store::write_private(path, &cache.encode())
}

#[cfg(test)]
#[path = "icons_tests.rs"]
mod tests;
