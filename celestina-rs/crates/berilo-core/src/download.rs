//! Download naming, classification and folders (threat model 5.6): a safe
//! file name from what the page suggests, the class that decides whether
//! "open" is offered, and the folders a download may never go to.

use std::path::{Component, Path};

/// What a download is, for its row's actions and warning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    Document,
    Archive,
    Media,
    /// Saved without the exec bit, never offered "open".
    Executable,
    Unknown,
}

/// The longest name kept, in bytes.
pub const MAX_NAME_BYTES: usize = 200;
/// The name used when nothing of the suggested one is left.
pub const FALLBACK_NAME: &str = "download";

/// The file name for a suggested one: its last path component, without
/// control characters, bidi controls, leading dots or trailing dots and
/// spaces, cut at [`MAX_NAME_BYTES`] on a character boundary.
pub fn safe_name(suggested: &str) -> String {
    let last = suggested.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = last
        .chars()
        .filter(|c| !c.is_control() && !is_bidi_control(*c))
        .collect();
    let trimmed = cleaned
        .trim_start_matches(['.', ' '])
        .trim_end_matches(['.', ' ']);
    let mut name = String::new();
    for c in trimmed.chars() {
        if name.len() + c.len_utf8() > MAX_NAME_BYTES {
            break;
        }
        name.push(c);
    }
    if name.is_empty() {
        FALLBACK_NAME.to_owned()
    } else {
        name
    }
}

/// [`safe_name`] of `stem` with `ext` after it: the stem is the part cut to fit,
/// so the extension survives whole. `ext` is a short one of the caller's own.
pub fn safe_name_as(stem: &str, ext: &str) -> String {
    let mut name = safe_name(stem);
    while name.len() + 1 + ext.len() > MAX_NAME_BYTES {
        name.pop();
    }
    format!("{}.{ext}", name.trim_end_matches(['.', ' ']))
}

fn is_bidi_control(c: char) -> bool {
    matches!(
        c,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

/// The `n`-th alternative of `name` for a collision: `"a (1).pdf"`.
pub fn numbered(name: &str, n: u32) -> String {
    let (stem, ext) = split_ext(name);
    if ext.is_empty() {
        format!("{stem} ({n})")
    } else {
        format!("{stem} ({n}).{ext}")
    }
}

/// Splits the extension off, keeping `.tar.*` together.
fn split_ext(name: &str) -> (&str, &str) {
    let lower = name.to_ascii_lowercase();
    if let Some(at) = lower.rfind(".tar.") {
        if at > 0 {
            return (&name[..at], &name[at + 1..]);
        }
    }
    match name.rfind('.') {
        Some(at) if at > 0 && at + 1 < name.len() => (&name[..at], &name[at + 1..]),
        _ => (name, ""),
    }
}

const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "sh", "run", "bin", "appimage", "desktop", "py", "pl", "rb", "jar", "deb", "rpm", "apk", "exe",
    "msi", "bat", "cmd", "ps1", "scr", "vbs",
];
const ARCHIVE_EXTENSIONS: &[&str] = &["zip", "7z", "rar", "tar", "gz", "xz", "zst", "bz2", "tgz"];
const MEDIA_EXTENSIONS: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "webp", "avif", "heic", "svg", "mp3", "ogg", "opus", "flac",
    "wav", "m4a", "mp4", "webm", "mkv", "mov",
];
const DOCUMENT_EXTENSIONS: &[&str] = &[
    "pdf", "txt", "md", "odt", "ods", "odp", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "csv",
    "epub", "rtf",
];

/// The class of a download from its name, MIME type and first bytes (ELF
/// or `#!` make it executable whatever the name says).
pub fn classify(name: &str, mime: &str, head: &[u8]) -> Class {
    if head.starts_with(b"\x7fELF") || head.starts_with(b"#!") {
        return Class::Executable;
    }
    let lower = name.to_ascii_lowercase();
    if lower.contains(".pkg.tar.") {
        return Class::Executable;
    }
    let ext = split_ext(&lower).1;
    let ext = ext.rsplit('.').next().unwrap_or(ext);
    if EXECUTABLE_EXTENSIONS.contains(&ext) || mime.starts_with("application/x-executable") {
        Class::Executable
    } else if ARCHIVE_EXTENSIONS.contains(&ext) {
        Class::Archive
    } else if MEDIA_EXTENSIONS.contains(&ext)
        || mime.starts_with("image/")
        || mime.starts_with("audio/")
        || mime.starts_with("video/")
    {
        Class::Media
    } else if DOCUMENT_EXTENSIONS.contains(&ext)
        || mime.starts_with("text/")
        || mime == "application/pdf"
    {
        Class::Document
    } else {
        Class::Unknown
    }
}

/// Whether a chosen fixed download folder is refused: hidden, inside
/// Berilo's data, `~/.config`, `~/.local/share/applications` or
/// `~/.local/bin`. `folder` must be absolute.
pub fn folder_refused(folder: &Path, home: &Path, berilo_data: &Path) -> bool {
    if !folder.is_absolute() {
        return true;
    }
    let hidden = folder.components().any(|c| match c {
        Component::Normal(part) => part.to_str().is_none_or(|p| p.starts_with('.')),
        Component::ParentDir => true,
        _ => false,
    });
    let forbidden = [
        berilo_data.to_path_buf(),
        home.join(".config"),
        home.join(".local/share/applications"),
        home.join(".local/bin"),
    ];
    hidden || forbidden.iter().any(|f| folder.starts_with(f))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn names_lose_paths_controls_and_dots() {
        assert_eq!(safe_name("../../etc/passwd"), "passwd");
        assert_eq!(safe_name("C:\\x\\y.exe"), "y.exe");
        assert_eq!(safe_name("..bashrc"), "bashrc");
        assert_eq!(safe_name("a.txt. . "), "a.txt");
        assert_eq!(safe_name("evil\u{202E}fdp.sh"), "evilfdp.sh");
        assert_eq!(safe_name("x\ny\u{7}.pdf"), "xy.pdf");
        assert_eq!(safe_name("..."), FALLBACK_NAME);
        let long = "\u{e1}".repeat(150);
        assert!(safe_name(&long).len() <= MAX_NAME_BYTES);
        let cut = safe_name_as(&long, "png");
        assert!(
            cut.len() <= MAX_NAME_BYTES && cut.ends_with(".png"),
            "{cut}"
        );
    }

    #[test]
    fn collisions_number_before_the_extension() {
        assert_eq!(numbered("a.pdf", 1), "a (1).pdf");
        assert_eq!(numbered("x.tar.gz", 2), "x (2).tar.gz");
        assert_eq!(numbered("README", 1), "README (1)");
    }

    #[test]
    fn executables_by_name_or_content() {
        assert_eq!(classify("x.sh", "", b""), Class::Executable);
        assert_eq!(classify("X.AppImage", "", b""), Class::Executable);
        assert_eq!(classify("yay.pkg.tar.zst", "", b""), Class::Executable);
        assert_eq!(
            classify("photo.jpg", "image/jpeg", b"#!/bin/sh"),
            Class::Executable
        );
        assert_eq!(classify("notes.txt", "", b"\x7fELF\x02"), Class::Executable);
        assert_eq!(
            classify("a.pdf", "application/pdf", b"%PDF"),
            Class::Document
        );
        assert_eq!(classify("a.tar.gz", "", b"\x1f\x8b"), Class::Archive);
        assert_eq!(classify("song", "audio/ogg", b"OggS"), Class::Media);
        assert_eq!(
            classify("blob", "application/octet-stream", b"\0"),
            Class::Unknown
        );
    }

    #[test]
    fn refused_folders() {
        let home = PathBuf::from("/home/u");
        let data = home.join(".local/share/berilo");
        let refused = |p: &str| folder_refused(Path::new(p), &home, &data);
        assert!(refused("/home/u/.config/autostart"));
        assert!(refused("/home/u/.local/bin"));
        assert!(refused("/home/u/.local/share/applications"));
        assert!(refused("/home/u/.local/share/berilo/perfiles"));
        assert!(refused("/home/u/.hidden"));
        assert!(refused("/home/u/Descargas/../.config"));
        assert!(refused("Descargas"));
        assert!(!refused("/home/u/Descargas"));
        assert!(!refused("/mnt/datos/descargas"));
    }
}
