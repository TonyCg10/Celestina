//! The file tray (CEL-D-050): references to the files dropped on the Island,
//! in memory only, and what a drag out of it offers. No file is moved, copied
//! or opened here. What a drop says is another program's: every line of it is
//! checked and what is shown of a name is cleaned and bounded.

use std::path::{Path, PathBuf};

use celestina_core::file_uri;
use celestina_paint::PixmapId;
use celestina_shell::display_text::{sanitise_display, Limit};
use celestina_wayland::SurfaceId;

/// The one type the Island takes and offers.
pub const URI_LIST: &str = "text/uri-list";
/// The longest path kept, in bytes: the kernel's `PATH_MAX`.
const MAX_PATH_BYTES: usize = 4096;
/// What is shown of a name, in letters and in bytes.
const NAME_LIMIT: Limit = Limit::new(64, 256);

/// A file on the tray.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrayFile {
    /// Never given to another file while the shell runs.
    pub id: u64,
    pub path: PathBuf,
    /// Its name, clean and cut for the screen.
    pub name: String,
    pub folder: bool,
    /// It was not there when last looked for.
    pub gone: bool,
    /// Its thumbnail was asked for.
    pictured: bool,
    /// Its thumbnail, uploaded, and the size in pixels.
    pub thumb: Option<(PixmapId, (u32, u32))>,
}

impl TrayFile {
    /// The glyph of its type, by its extension.
    #[must_use]
    pub fn glyph(&self) -> &'static str {
        if self.folder {
            return "folder";
        }
        let extension = self
            .path
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or_default()
            .to_ascii_lowercase();
        match extension.as_str() {
            "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif" | "heic" | "jxl" | "bmp"
            | "tif" | "tiff" => "file-image",
            "mp4" | "mkv" | "webm" | "mov" | "avi" => "file-video-camera",
            "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => "file-music",
            "zip" | "tar" | "gz" | "xz" | "zst" | "7z" | "rar" | "bz2" => "file-archive",
            "rs" | "py" | "js" | "ts" | "c" | "h" | "cpp" | "sh" | "html" | "css" | "json"
            | "toml" => "file-code",
            "txt" | "md" | "pdf" | "odt" | "doc" | "docx" | "rtf" => "file-text",
            _ => "file",
        }
    }
}

/// What the tray's activity says of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Held {
    pub count: usize,
    /// A file is there to be sent; a folder cannot be.
    pub sendable: bool,
    /// Something is there and Calisto takes scans.
    pub scannable: bool,
}

/// What a drop did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Kept {
    /// The files it named, for a worker to look at.
    pub look: Vec<(u64, PathBuf)>,
    /// How many did not fit.
    pub left_out: usize,
}

/// The files kept, the oldest first.
#[derive(Debug, Default)]
pub struct Files {
    list: Vec<TrayFile>,
    last_id: u64,
}

impl Files {
    #[must_use]
    pub fn list(&self) -> &[TrayFile] {
        &self.list
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Keeps the local files `bytes` (a `text/uri-list`) names, each once, up
    /// to `max` in all.
    pub fn keep(&mut self, bytes: &[u8], max: usize) -> Kept {
        let mut kept = Kept::default();
        for path in file_uri::from_uri_list(bytes) {
            if path.as_os_str().len() > MAX_PATH_BYTES {
                continue;
            }
            let Some(name) = path.file_name() else {
                continue;
            };
            if let Some(known) = self.list.iter().find(|file| file.path == path) {
                // Dropped again, it may be back.
                if kept.look.iter().all(|(id, _)| *id != known.id) {
                    kept.look.push((known.id, path));
                }
                continue;
            }
            if self.list.len() >= max {
                kept.left_out += 1;
                continue;
            }
            self.last_id += 1;
            kept.look.push((self.last_id, path.clone()));
            self.list.push(TrayFile {
                id: self.last_id,
                name: sanitise_display(&name.to_string_lossy(), NAME_LIMIT),
                path,
                folder: false,
                gone: false,
                pictured: false,
                thumb: None,
            });
        }
        kept
    }

    /// Every file, for a worker to look at.
    #[must_use]
    pub fn to_look(&self) -> Vec<(u64, PathBuf)> {
        let all = self.list.iter();
        all.map(|file| (file.id, file.path.clone())).collect()
    }

    /// File `id`, if it is still kept.
    pub fn get_mut(&mut self, id: u64) -> Option<&mut TrayFile> {
        self.list.iter_mut().find(|file| file.id == id)
    }

    /// Lets go of every file; the textures to free.
    pub fn empty(&mut self) -> Vec<PixmapId> {
        let list = std::mem::take(&mut self.list);
        list.into_iter()
            .filter_map(|file| file.thumb.map(|(id, _)| id))
            .collect()
    }

    /// What the activity says; `None` with no file. `scans` is whether
    /// Calisto takes scans.
    #[must_use]
    pub fn held(&self, scans: bool) -> Option<Held> {
        let here = |file: &&TrayFile| !file.gone;
        (!self.list.is_empty()).then(|| Held {
            count: self.list.len(),
            sendable: self.list.iter().filter(here).any(|file| !file.folder),
            scannable: scans && self.list.iter().any(|file| !file.gone),
        })
    }

    /// The files of `ids` that are still kept and there, and the folders too
    /// if `folders`.
    #[must_use]
    pub fn here(&self, ids: &[u64], folders: bool) -> Vec<&Path> {
        self.list
            .iter()
            .filter(|file| ids.contains(&file.id) && !file.gone && (folders || !file.folder))
            .map(|file| file.path.as_path())
            .collect()
    }

    /// The files whose thumbnail nobody has asked for: it is, from now on.
    pub fn to_picture(&mut self) -> Vec<(u64, PathBuf)> {
        self.list
            .iter_mut()
            .filter(|file| !file.gone && !file.folder && !file.pictured)
            .map(|file| {
                file.pictured = true;
                (file.id, file.path.clone())
            })
            .collect()
    }

    /// The `text/uri-list` of file `id`, or of all of them, with the glyph of
    /// its drag; `None` when nothing of it is there.
    #[must_use]
    pub fn offer(&self, id: Option<u64>) -> Option<(Vec<u8>, &'static str)> {
        let asked = self
            .list
            .iter()
            .filter(|file| !file.gone && id.is_none_or(|id| id == file.id));
        let mut bytes = Vec::new();
        let mut glyphs = Vec::new();
        for file in asked {
            let Some(uri) = file_uri::from_path(&file.path) else {
                continue;
            };
            bytes.extend_from_slice(uri.as_bytes());
            bytes.extend_from_slice(b"\r\n");
            glyphs.push(file.glyph());
        }
        match glyphs[..] {
            [] => None,
            [glyph] => Some((bytes, glyph)),
            _ => Some((bytes, "files")),
        }
    }
}

/// The drag that started on the tray: the Islands take no drop of it.
#[derive(Debug, Default)]
pub struct OwnDrag {
    from: Option<SurfaceId>,
    /// The drag last seen over an Island is that one. Its bytes can arrive
    /// after its end.
    over: bool,
}

impl OwnDrag {
    pub fn started(&mut self, from: SurfaceId) {
        self.from = Some(from);
    }

    /// A press reached an Island, which no drag lets through: a drag the
    /// compositor refused without saying so is forgotten.
    pub fn pressed(&mut self) {
        *self = Self::default();
    }

    /// The drag of `surface` is over, or `surface` is gone; whether it was
    /// this one.
    pub fn ended(&mut self, surface: SurfaceId) -> bool {
        self.from.take_if(|from| *from == surface).is_some()
    }

    /// A drag moves over an Island: whether it is another program's.
    pub fn moved(&mut self) -> bool {
        self.over = self.from.is_some();
        !self.over
    }

    /// Something was dropped on an Island: whether it is another program's.
    #[must_use]
    pub fn dropped(&self) -> bool {
        !self.over && self.from.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(files: &Files) -> Vec<&str> {
        files.list().iter().map(|f| f.name.as_str()).collect()
    }

    #[test]
    fn a_drop_keeps_references_only() {
        // None of them exists: nothing is opened, moved or refused for it.
        let mut files = Files::default();
        let drop = b"# a comment\r\nfile:///nowhere/a%20b.png\r\nfile:///nowhere/c.pdf\r\n";
        let kept = files.keep(drop, 20);
        assert_eq!(names(&files), ["a b.png", "c.pdf"]);
        assert_eq!(kept.look, files.to_look());
        assert_eq!(files.list()[0].path, Path::new("/nowhere/a b.png"));
        assert_eq!(files.list()[0].glyph(), "file-image");
        let (one, glyph) = files.offer(Some(kept.look[1].0)).expect("an offer");
        assert_eq!(
            (one.as_slice(), glyph),
            (&b"file:///nowhere/c.pdf\r\n"[..], "file-text")
        );
        let (all, glyph) = files.offer(None).expect("an offer");
        assert_eq!(all, &drop[13..]);
        assert_eq!(glyph, "files");
        assert!(files.empty().is_empty() && files.is_empty());
        assert_eq!(files.held(true), None);
        // An id is not used again.
        assert!(files.keep(drop, 20).look[0].0 > kept.look[1].0);
    }

    #[test]
    fn the_same_file_is_kept_once() {
        let mut files = Files::default();
        let twice = b"file:///n/a\nfile:///n/a\nfile://localhost/n/a/\n";
        assert_eq!(files.keep(twice, 20).look.len(), 1);
        let again = files.keep(twice, 1);
        assert_eq!((again.look.len(), again.left_out), (1, 0));
        assert_eq!(files.list().len(), 1);
    }

    #[test]
    fn a_remote_uri_is_refused() {
        let mut files = Files::default();
        let drop = b"https://example.org/a.png\nfile://server/share/a\nfile:///\nfile:///n/%zz\n/n/a\nfile:///n/a%00b\n";
        assert_eq!(files.keep(drop, 20), Kept::default());
        assert!(files.is_empty());
    }

    #[test]
    fn a_hostile_drop_is_bounded_and_what_does_not_fit_is_counted() {
        let mut files = Files::default();
        let long = format!("file:///{}\n", "n/".repeat(MAX_PATH_BYTES));
        assert_eq!(files.keep(long.as_bytes(), 20), Kept::default());
        let many: String = (0..5_000).map(|n| format!("file:///n/{n}\n")).collect();
        let kept = files.keep(many.as_bytes(), 20);
        assert_eq!((files.list().len(), kept.left_out), (20, 4_980));

        let mut files = Files::default();
        let name = format!("file:///n/%E2%80%AEgpj.%0A{}", "x".repeat(255));
        files.keep(name.as_bytes(), 20);
        let shown = &files.list()[0].name;
        assert!(shown.starts_with("gpj. x") && shown.chars().count() == 64);
    }

    #[test]
    fn a_file_that_is_gone_is_neither_offered_nor_sent() {
        let mut files = Files::default();
        let ids: Vec<u64> = files
            .keep(b"file:///n/a\nfile:///n/b\n", 20)
            .look
            .iter()
            .map(|(id, _)| *id)
            .collect();
        files.get_mut(ids[0]).expect("kept").gone = true;
        files.get_mut(ids[1]).expect("kept").folder = true;
        assert_eq!(files.offer(Some(ids[0])), None);
        let (bytes, _) = files.offer(None).expect("the other");
        assert_eq!(bytes, b"file:///n/b\r\n");
        assert_eq!(files.here(&ids, true), [Path::new("/n/b")]);
        assert!(files.here(&ids, false).is_empty(), "a folder is not sent");
        assert!(files.here(&[], true).is_empty());
        assert!(files.to_picture().is_empty());
        let held = files.held(true).expect("files");
        assert_eq!(
            (held.count, held.sendable, held.scannable),
            (2, false, true)
        );
        assert!(!files.held(false).expect("files").scannable);
    }

    #[test]
    fn the_island_ignores_its_own_drag() {
        let (here, other) = (SurfaceId(1), SurfaceId(2));
        let mut own = OwnDrag::default();
        assert!(own.moved() && own.dropped());
        own.started(here);
        assert!(!own.moved() && !own.dropped());
        assert!(!own.ended(other), "another surface's");
        assert!(own.ended(here));
        assert!(!own.dropped(), "its bytes come after its end");
        assert!(own.moved() && own.dropped(), "the next one is another's");
    }
}
