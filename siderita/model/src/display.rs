//! Display text: the words a person reads about an entry.
//!
//! ADR 0008 splits identity from text. The byte-exact identity of a file is a
//! path key (`crate::pathkey`); everything here is the other half — the lossy
//! conversion, with U+FFFD standing in for bytes no font can show. It is never
//! an argument to anything and never returns to Rust as a path. The Spanish
//! itself is in `crate::copy`; `kind_key`'s values are English tokens, a
//! vocabulary, not prose.

use std::path::Path;

use siderita_core::EntryKind;

use crate::copy;

/// The final path component, for a compact per-entry line in a batch error.
/// Falls back to the full lossy path when there is no file name (e.g. `/`).
pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned())
}

/// The batch line for an entry that a copy across filesystems (a move, a
/// Trash into another disk's Trash, a restore from one) finished only in
/// part: `count` entries arrived or changed while it was copied, so they were
/// not taken and are still where they were.
pub fn left_behind_line(path: &Path, count: usize) -> String {
    copy::left_behind(&display_name(path), count)
}

/// The stable token a row's kind is published under. A vocabulary the QML maps
/// to a glyph, not prose, so it stays English on both sides of the seam.
pub const fn kind_key(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Directory => "directory",
        EntryKind::File => "file",
        EntryKind::Symlink => "symlink",
        EntryKind::Other => "other",
    }
}

pub const fn kind_label(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::Directory => copy::KIND_FOLDER,
        EntryKind::File => copy::KIND_FILE,
        EntryKind::Symlink => copy::KIND_SYMLINK,
        EntryKind::Other => copy::KIND_OTHER,
    }
}

pub fn row_subtitle(kind: EntryKind, size: u64) -> String {
    if kind == EntryKind::Directory {
        return copy::KIND_FOLDER.to_owned();
    }

    copy::kind_and_size(kind_label(kind), &crate::format::size(size))
}

/// What a paste made of nothing but cuts into the folder those entries already
/// live in has to say. There is no work to do, but Ctrl+V must never be a
/// silent no-op: the person asked for something and deserves to be told why
/// nothing moved.
pub fn same_folder_cut_status(count: usize) -> &'static str {
    if count == 1 {
        copy::ALREADY_HERE_ONE
    } else {
        copy::ALREADY_HERE_MANY
    }
}

/// The containing folder of a search hit, shown as its subtitle so a result
/// carries where it lives (the one thing a flat folder row doesn't need).
pub fn search_hit_parent(path: &Path) -> String {
    path.parent()
        .map(|parent| parent.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    #[test]
    fn a_partial_copy_names_the_entry_and_the_count() {
        let line = super::left_behind_line(Path::new("/media/usb/fotos"), 3);
        assert!(line.starts_with("fotos: 3 "), "{line}");
    }

    #[test]
    fn display_name_uses_the_final_component() {
        assert_eq!(
            super::display_name(Path::new("/home/u/nota.txt")),
            "nota.txt"
        );
        assert_eq!(super::display_name(Path::new("/home/u/folder")), "folder");
        // No file name (root) falls back to the whole path.
        assert_eq!(super::display_name(Path::new("/")), "/");
    }

    #[test]
    fn the_same_folder_cut_status_agrees_with_the_number_of_entries() {
        assert_eq!(
            super::same_folder_cut_status(1),
            crate::copy::ALREADY_HERE_ONE
        );
        assert_eq!(
            super::same_folder_cut_status(2),
            crate::copy::ALREADY_HERE_MANY
        );
    }

    #[test]
    fn a_non_utf8_name_is_shown_with_a_replacement_character() {
        let path = PathBuf::from(OsStr::from_bytes(b"/tmp/na\xffme"));
        assert_eq!(super::display_name(&path), "na\u{fffd}me");
    }
}

/// Where the name's extension starts, for a name shown to rename: the byte
/// the part to select ends at. A folder, a name with no dot, a leading dot
/// only (`.bashrc`) and a trailing dot select all of it.
pub fn stem_end(name: &str, folder: bool) -> usize {
    match name.rfind('.') {
        Some(dot) if !folder && dot > 0 && dot + 1 < name.len() => dot,
        _ => name.len(),
    }
}

#[cfg(test)]
mod stem_tests {
    use super::stem_end;

    #[test]
    fn the_extension_is_left_out_of_a_files_selection() {
        assert_eq!(stem_end("report.final.pdf", false), 12);
        assert_eq!(stem_end("notes", false), 5);
        assert_eq!(stem_end(".bashrc", false), 7);
        assert_eq!(stem_end("trailing.", false), 9);
        assert_eq!(stem_end("v1.2", true), 4);
    }
}
