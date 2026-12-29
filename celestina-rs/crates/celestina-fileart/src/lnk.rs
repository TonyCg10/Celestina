//! Windows shortcuts (`.lnk`): the target in their LinkInfo, read bounded, and
//! its host file under a Wine prefix's `drive_c`.

use std::fs;
use std::path::{Path, PathBuf};

use celestina_core::atomic_file;

/// The most bytes read from a `.lnk`.
pub const MAX_LNK_BYTES: u64 = 64 * 1024;

const HEADER_SIZE: usize = 0x4c;
const HAS_ID_LIST: u32 = 1;
const HAS_LINK_INFO: u32 = 1 << 1;
const LOCAL_PATH: u32 = 1;

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let end = at.checked_add(4)?;
    Some(u32::from_le_bytes(bytes.get(at..end)?.try_into().ok()?))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<usize> {
    let end = at.checked_add(2)?;
    Some(usize::from(u16::from_le_bytes(
        bytes.get(at..end)?.try_into().ok()?,
    )))
}

/// A NUL-ended ANSI string of `info` from `at`.
fn ansi_at(info: &[u8], at: usize) -> Option<String> {
    let rest = info.get(at..)?;
    let end = rest.iter().position(|b| *b == 0)?;
    let raw = &rest[..end];
    Some(match std::str::from_utf8(raw) {
        Ok(text) => text.to_owned(),
        Err(_) => raw.iter().map(|b| char::from(*b)).collect(),
    })
}

/// A NUL-ended UTF-16 string of `info` from `at`.
fn wide_at(info: &[u8], at: usize) -> Option<String> {
    let rest = info.get(at..)?;
    let units: Vec<u16> = rest
        .chunks_exact(2)
        .map(|pair| [pair[0], pair[1]])
        .map(u16::from_le_bytes)
        .take_while(|unit| *unit != 0)
        .collect();
    (units.len() * 2 < rest.len()).then(|| String::from_utf16_lossy(&units))
}

/// The local path a Windows shortcut points at (its LinkInfo's base path and
/// suffix); `None` for a shortcut with no local path, a damaged one, or one
/// over [`MAX_LNK_BYTES`].
#[must_use]
pub fn lnk_target(bytes: &[u8]) -> Option<String> {
    if bytes.len() as u64 > MAX_LNK_BYTES || u32_at(bytes, 0)? != HEADER_SIZE as u32 {
        return None;
    }
    let flags = u32_at(bytes, 0x14)?;
    let mut at = HEADER_SIZE;
    if flags & HAS_ID_LIST != 0 {
        at = at.checked_add(2)?.checked_add(u16_at(bytes, at)?)?;
    }
    if flags & HAS_LINK_INFO == 0 {
        return None;
    }
    let size = usize::try_from(u32_at(bytes, at)?).ok()?;
    let info = bytes.get(at..at.checked_add(size)?)?;
    let header = usize::try_from(u32_at(info, 4)?).ok()?;
    if u32_at(info, 8)? & LOCAL_PATH == 0 {
        return None;
    }
    let base = usize::try_from(u32_at(info, 16)?).ok()?;
    let suffix = usize::try_from(u32_at(info, 24)?).ok()?;
    let (base, suffix) = if header >= 0x24 {
        let base_wide = usize::try_from(u32_at(info, 28)?).ok()?;
        let suffix_wide = usize::try_from(u32_at(info, 32)?).ok()?;
        (wide_at(info, base_wide)?, wide_at(info, suffix_wide)?)
    } else {
        (ansi_at(info, base)?, ansi_at(info, suffix)?)
    };
    let path = format!("{base}{suffix}");
    (!path.is_empty()).then_some(path)
}

/// The target of the shortcut file `path`; a regular file of at most
/// [`MAX_LNK_BYTES`], else `None`.
#[must_use]
pub fn read_lnk(path: &Path) -> Option<String> {
    let bytes = atomic_file::read_bounded(path, MAX_LNK_BYTES).ok()??;
    lnk_target(&bytes)
}

/// The host file a Windows path of the prefix's `C:` drive names; each part
/// found by name or, failing that, ignoring case. `None` when it is not there
/// or the path climbs with `..`.
#[must_use]
pub fn windows_to_host(prefix: &Path, windows: &str) -> Option<PathBuf> {
    let rest = windows
        .get(..2)
        .filter(|drive| drive.eq_ignore_ascii_case("c:"))
        .and_then(|_| windows.get(2..))?;
    let mut path = prefix.join("drive_c");
    for part in rest.split(['\\', '/']).filter(|part| !part.is_empty()) {
        if part == ".." || part == "." {
            return None;
        }
        let exact = path.join(part);
        path = if fs::symlink_metadata(&exact).is_ok() {
            exact
        } else {
            fs::read_dir(&path)
                .ok()?
                .flatten()
                .take(4096)
                .find(|entry| {
                    entry
                        .file_name()
                        .to_string_lossy()
                        .eq_ignore_ascii_case(part)
                })
                .map(|entry| entry.path())?
        };
    }
    path.is_file().then_some(path)
}
