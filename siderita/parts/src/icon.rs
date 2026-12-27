//! The one place an entry's icon is made: the filled `file_icon` control (folder tile or file shape).

use celestina_app::file_icon::{file_icon, FileShape, Glyph};
use celestina_app::{Key, View};
use celestina_paint::{Color, Theme};
use celestina_tokens::generated::{Rgba, DARK};

use siderita_model::entry::{Entry, EntryKind};

/// The glyph tones of one scheme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tones {
    pub directory: Rgba,
    pub symlink: Rgba,
    pub file: Rgba,
}

/// The tones on a light canvas (token candidates): the dark scheme's hues
/// darkened until they read on white.
const LIGHT: Tones = Tones {
    // style: allow colour from data
    directory: Rgba {
        r: 47,
        g: 111,
        b: 214,
        a: 1.0,
    },
    // style: allow colour from data
    symlink: Rgba {
        r: 124,
        g: 92,
        b: 214,
        a: 1.0,
    },
    // style: allow colour from data
    file: Rgba {
        r: 91,
        g: 107,
        b: 130,
        a: 1.0,
    },
};

/// The tones of the scheme `theme` is: the canvas's brightness tells light
/// from dark, since a theme does not carry its scheme's name.
pub fn tones(theme: &Theme) -> Tones {
    let Color(r, g, b, _) = theme.canvas;
    let luma = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    if luma > 128.0 {
        LIGHT
    } else {
        Tones {
            directory: DARK.glyph_directory,
            symlink: DARK.glyph_symlink,
            file: DARK.glyph_file,
        }
    }
}

/// The icon of `entry`, `size` px square, in the tones of `theme`; folders
/// wear the accent.
pub fn entry_icon(key: Key, entry: &Entry, size: f32, theme: &Theme) -> View {
    let Color(r, g, b, a) = theme.accent;
    let tones = Tones {
        directory: Rgba { r, g, b, a }, // style: allow colour from data
        ..tones(theme)
    };
    let glyph = match entry.kind {
        EntryKind::Folder => Glyph::Folder {
            tone: tones.directory,
            emblem: None,
        },
        EntryKind::Symlink => Glyph::File {
            shape: FileShape::Symlink,
            tone: tones.symlink,
        },
        EntryKind::File | EntryKind::Other => Glyph::File {
            shape: file_shape(entry),
            tone: tones.file,
        },
    };
    file_icon(key, &glyph, size)
}

/// The shape a file's extension picks.
pub fn file_shape(entry: &Entry) -> FileShape {
    let ext = entry
        .path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "txt" | "md" | "log" | "odt" => FileShape::FileText,
        "pdf" => FileShape::FilePdf,
        "doc" | "docx" => FileShape::FileDoc,
        "xls" | "xlsx" | "ods" => FileShape::FileXls,
        "ppt" | "pptx" | "odp" => FileShape::FilePpt,
        "csv" => FileShape::FileCsv,
        "jpg" | "jpeg" => FileShape::FileJpg,
        "png" => FileShape::FilePng,
        "svg" => FileShape::FileSvg,
        "gif" | "webp" | "bmp" | "psd" => FileShape::FileImage,
        "mp4" | "mkv" | "webm" | "avi" | "mov" => FileShape::FileVideoCamera,
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => FileShape::FileMusic,
        "zip" | "tar" | "gz" | "xz" | "7z" | "zst" | "deb" | "jar" | "apk" => {
            FileShape::FileArchive
        }
        "json" | "yaml" | "yml" | "toml" | "ini" | "conf" => FileShape::FileBraces,
        "lock" => FileShape::FileLock,
        "rs" => FileShape::FileRs,
        "js" => FileShape::FileJs,
        "ts" => FileShape::FileTs,
        "jsx" => FileShape::FileJsx,
        "tsx" => FileShape::FileTsx,
        "vue" => FileShape::FileVue,
        "html" => FileShape::FileHtml,
        "css" => FileShape::FileCss,
        "sql" => FileShape::FileSql,
        "c" | "h" | "cpp" | "go" | "java" | "py" | "rb" | "php" | "lua" | "qml" | "xml" | "sh"
        | "bash" | "zsh" => FileShape::FileCode,
        "iso" | "img" => FileShape::HardDrive,
        _ => FileShape::File,
    }
}

/// The semantic icon a file's extension picks (`glyphs.rs` of the Qt build,
/// reduced to the icons the style carries).
pub fn file_icon_name(entry: &Entry) -> &'static str {
    let ext = entry
        .path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match ext.as_str() {
        "txt" | "md" | "log" | "pdf" | "doc" | "docx" | "odt" => "file-text",
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "psd" => "file-image",
        "mp4" | "mkv" | "webm" | "avi" | "mov" => "file-video-camera",
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => "file-music",
        "zip" | "tar" | "gz" | "xz" | "7z" | "zst" | "deb" | "jar" | "apk" => "file-archive",
        "json" | "yaml" | "yml" | "toml" | "ini" | "conf" | "lock" => "file-braces",
        "rs" | "c" | "h" | "cpp" | "go" | "java" | "py" | "rb" | "php" | "lua" | "qml" | "js"
        | "ts" | "html" | "css" | "xml" => "file-code",
        "sh" | "bash" | "zsh" => "terminal",
        "exe" | "so" | "bin" | "appimage" => "binary",
        "desktop" => "app-window",
        "iso" | "img" => "hard-drive",
        "ttf" | "otf" | "woff" | "woff2" => "type",
        _ => "file",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_icons_follow_the_accent() {
        let entry = Entry::new("/a", EntryKind::Folder);
        let icon =
            |theme: &Theme| format!("{:?}", entry_icon(Key::named("i"), &entry, 20.0, theme));
        let mut pink = Theme::dark();
        pink.accent = Color(240, 90, 160, 1.0);
        assert_ne!(icon(&Theme::dark()), icon(&pink));
    }

    #[test]
    fn icon_tones_follow_the_theme() {
        let dark = Theme::dark();
        assert_eq!(tones(&dark).directory, DARK.glyph_directory);
        assert_eq!(tones(&dark).file, DARK.glyph_file);
        let mut light = Theme::dark();
        light.canvas = Color(245, 246, 248, 1.0);
        let on_light = tones(&light);
        assert_eq!(on_light, LIGHT);
        // Darker than the dark scheme's, so it reads on a light card.
        assert!(on_light.file.r < DARK.glyph_file.r);
        assert!(on_light.directory.b < DARK.glyph_directory.b);
        // The tone reaches the icon's drawing.
        let entry = Entry::new("/a", EntryKind::File);
        assert_ne!(
            format!("{:?}", entry_icon(Key::named("i"), &entry, 20.0, &dark)),
            format!("{:?}", entry_icon(Key::named("i"), &entry, 20.0, &light)),
        );
    }
}
