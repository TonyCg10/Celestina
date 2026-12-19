//! The app-local file clipboard after a paste: a consumed cut empties it,
//! a cut that left sources behind keeps only those, and the cut marks (the
//! entries drawn ghosted) follow it. The system clipboard's two file types
//! (`x-special/gnome-copied-files`, `text/uri-list`): encoding, decoding, and
//! the cut a foreign app leaves behind, read once.

use std::{collections::BTreeSet, path::PathBuf};

use celestina_core::file_uri;

use super::CutSettle;
use crate::actions::FileClipboard;

/// Settles `clipboard` after a cut paste, only when the paste consumed the
/// clipboard's own cut: a drop-move, a foreign cut or a newer copy leave it
/// alone. Cut entries the paste never took (same folder) stay on it.
pub fn settle(clipboard: &mut FileClipboard, settle: CutSettle) {
    let own = clipboard.is_cut()
        && !settle.sources.is_empty()
        && settle
            .sources
            .iter()
            .all(|source| clipboard.paths().contains(source));
    if !own {
        return;
    }
    let mut left: Vec<PathBuf> = clipboard
        .paths()
        .iter()
        .filter(|path| !settle.sources.contains(path))
        .cloned()
        .collect();
    left.extend(settle.unmoved);
    if left.is_empty() {
        clipboard.clear();
    } else {
        clipboard.set(left, true);
    }
}

/// The entries drawn as cut: the clipboard's while it holds a cut.
pub fn marks(clipboard: &FileClipboard) -> BTreeSet<PathBuf> {
    if clipboard.is_cut() {
        clipboard.paths().iter().cloned().collect()
    } else {
        BTreeSet::new()
    }
}

/// What GNOME-family file managers copy and cut with: `copy\n` or `cut\n`,
/// then one URI per line.
pub const GNOME: &str = "x-special/gnome-copied-files";
/// What every file manager reads: one URI per CRLF line.
pub const URI_LIST: &str = "text/uri-list";
/// The types a paste asks for, the one that tells copy from cut first.
pub const PREFER: [&str; 2] = [GNOME, URI_LIST];

/// Whether `mime` is one of the two file types.
pub fn is_file_type(mime: &str) -> bool {
    PREFER.contains(&mime)
}

/// The `text/uri-list` of `paths` (CRLF after each URI). A path with no
/// absolute URI is left out.
pub fn uri_list(paths: &[PathBuf]) -> Vec<u8> {
    let mut out = String::new();
    for uri in paths.iter().filter_map(|p| file_uri::from_path(p)) {
        out.push_str(&uri);
        out.push_str("\r\n");
    }
    out.into_bytes()
}

/// The offers of a copy or cut of `paths`: both file types.
pub fn offers(paths: &[PathBuf], cut: bool) -> Vec<(String, Vec<u8>)> {
    let mut gnome = String::from(if cut { "cut" } else { "copy" });
    for uri in paths.iter().filter_map(|p| file_uri::from_path(p)) {
        gnome.push('\n');
        gnome.push_str(&uri);
    }
    gnome.push('\n');
    vec![
        (GNOME.to_owned(), gnome.into_bytes()),
        (URI_LIST.to_owned(), uri_list(paths)),
    ]
}

/// The local paths a URI list names: blank lines, `#` comments and URIs
/// that are not local files are skipped.
pub fn from_uri_list(bytes: &[u8]) -> Vec<PathBuf> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| file_uri::to_path(line).ok())
        .collect()
}

/// The files `bytes` of `mime` name and whether they were cut; `None` when
/// they name none. A plain URI list is a copy.
pub fn decode(mime: &str, bytes: &[u8]) -> Option<(Vec<PathBuf>, bool)> {
    let (paths, cut) = if mime == GNOME {
        let text = String::from_utf8_lossy(bytes);
        let (verb, rest) = text.split_once('\n').unwrap_or((&text, ""));
        (from_uri_list(rest.as_bytes()), verb.trim() == "cut")
    } else if mime == URI_LIST {
        (from_uri_list(bytes), false)
    } else {
        return None;
    };
    (!paths.is_empty()).then_some((paths, cut))
}

/// The foreign cut already pasted: the owner's clipboard still offers it
/// after the move, so a second paste of the same bytes does nothing.
#[derive(Debug, Default)]
pub struct Intake {
    consumed: Option<Vec<u8>>,
}

impl Intake {
    /// What to paste for the clipboard's `bytes` of `mime`, if anything.
    pub fn take(&mut self, mime: &str, bytes: &[u8]) -> Option<(Vec<PathBuf>, bool)> {
        let (paths, cut) = decode(mime, bytes)?;
        if cut {
            if self.consumed.as_deref() == Some(bytes) {
                return None;
            }
            self.consumed = Some(bytes.to_vec());
        } else {
            self.consumed = None;
        }
        Some((paths, cut))
    }
}

#[cfg(test)]
mod tests;
