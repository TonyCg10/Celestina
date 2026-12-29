//! The picture a file carries about itself (thumbnail, file art, program icon):
//! by name what has one, and the bounded reading of it. Blocking; workers only.

use std::io;
use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};

use celestina_core::atomic_file::{self, ReadError};

mod appimage;
mod desktop;
pub mod icons;
pub mod lnk;
mod pdf;
mod pe;
mod picture;
mod programs;
mod squash;
#[cfg(test)]
mod tests;
pub mod worker;
mod zipped;

/// The largest side [`art`] makes.
pub const MAX_SIDE: u32 = 2048;
/// The largest picture file (`.ico`, an `Icon=` file) read.
const MAX_PICTURE_BYTES: u64 = 16 * 1024 * 1024;

/// Square RGBA8, the picture centred on transparency, never scaled up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Art {
    /// `side * side * 4` bytes, row-major.
    pub rgba: Vec<u8>,
    pub side: u32,
}

impl Art {
    /// The smallest centred square that still holds every visible pixel: the
    /// padding [`art`] puts around a small picture goes, its own size stays.
    #[must_use]
    pub fn trimmed(self) -> Art {
        let side = self.side as usize;
        // The widest distance from the centre, in half pixels.
        let reach = self
            .rgba
            .chunks_exact(4)
            .enumerate()
            .filter(|(_, pixel)| pixel[3] != 0)
            .map(|(at, _)| {
                let from_centre = |x: usize| (2 * x + 1).abs_diff(side) + 1;
                from_centre(at % side).max(from_centre(at / side))
            })
            .max()
            .unwrap_or(side);
        // Same parity as the canvas, so the centre stays where it is.
        let kept = (reach + (side - reach.min(side)) % 2).min(side);
        if kept == side {
            return self;
        }
        let margin = (side - kept) / 2;
        let rgba = self
            .rgba
            .chunks_exact(side * 4)
            .skip(margin)
            .take(kept)
            .flat_map(|row| &row[margin * 4..(margin + kept) * 4])
            .copied()
            .collect();
        Art {
            rgba,
            side: u32::try_from(kept).unwrap_or(self.side),
        }
    }
}

/// Why a file could not be read. A file that is readable but holds no usable
/// picture is not an error.
#[derive(Debug, thiserror::Error)]
pub enum ArtError {
    #[error("a picture of side {0} cannot be made")]
    Side(u32),
    #[error("the file cannot be read")]
    File(#[source] ReadError),
    #[error("the file cannot be read")]
    Io(#[from] io::Error),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Pe,
    Ico,
    Desktop,
    /// An ELF or shell program, told apart from anything else by its content.
    Program,
    Lnk,
    /// A picture kept as a member of a ZIP.
    Zipped(zipped::Container),
    Pdf,
    AppImage,
}

fn kind_of(path: &Path) -> Option<Kind> {
    path.file_name()?;
    let Some(extension) = path.extension() else {
        // Linux programs mostly have no extension.
        return Some(Kind::Program);
    };
    match extension.to_str()?.to_ascii_lowercase().as_str() {
        "exe" | "dll" => Some(Kind::Pe),
        "ico" => Some(Kind::Ico),
        "desktop" => Some(Kind::Desktop),
        "sh" | "elf" | "bin" | "x86" | "x86_64" => Some(Kind::Program),
        "lnk" => Some(Kind::Lnk),
        "odt" | "ods" | "odp" => Some(Kind::Zipped(zipped::Container::OpenDocument)),
        "docx" | "xlsx" | "pptx" => Some(Kind::Zipped(zipped::Container::Office)),
        "epub" => Some(Kind::Zipped(zipped::Container::Epub)),
        "cbz" => Some(Kind::Zipped(zipped::Container::Comic)),
        "apk" => Some(Kind::Zipped(zipped::Container::Apk)),
        "pdf" => Some(Kind::Pdf),
        "appimage" => Some(Kind::AppImage),
        _ => None,
    }
}

/// Whether [`art`] is worth asking about this file, by name only. A name
/// without extension qualifies: it may be a program. So does any folder named
/// that way: callers filter directories out before asking.
#[must_use]
pub fn handles(path: &Path) -> bool {
    kind_of(path).is_some()
}

/// The type tag drawn over a document's picture; `None` for anything else.
#[must_use]
pub fn tag(path: &Path) -> Option<&'static str> {
    const TAGS: [&str; 9] = [
        "PDF", "ODT", "ODS", "ODP", "DOCX", "XLSX", "PPTX", "EPUB", "CBZ",
    ];
    let extension = path.extension()?.to_str()?;
    TAGS.into_iter()
        .find(|tag| extension.eq_ignore_ascii_case(tag))
}

/// The picture of `path` in a square of `side` pixels; `Ok(None)` when the
/// file has none that can be used.
///
/// # Errors
///
/// [`ArtError`] when `side` is zero or over [`MAX_SIDE`], or the file cannot
/// be read or is not a regular file.
pub fn art(path: &Path, side: u32) -> Result<Option<Art>, ArtError> {
    // The files are hostile: a parser that gives up leaves the glyph.
    panic::catch_unwind(AssertUnwindSafe(|| {
        art_in(path, side, &icons::Dirs::user(), programs::user_index)
    }))
    .unwrap_or(Ok(None))
}

fn art_in<'a>(
    path: &Path,
    side: u32,
    dirs: &icons::Dirs,
    programs: impl FnOnce() -> &'a programs::Index,
) -> Result<Option<Art>, ArtError> {
    if side == 0 || side > MAX_SIDE {
        return Err(ArtError::Side(side));
    }
    let Some(mut kind) = kind_of(path) else {
        return Ok(None);
    };
    let mut path = path.to_path_buf();
    // A shortcut shows what a program or icon file it points at would.
    if kind == Kind::Lnk {
        let Some((target, found)) =
            lnk_target_file(&path).and_then(|target| kind_of(&target).map(|kind| (target, kind)))
        else {
            return Ok(None);
        };
        if !matches!(found, Kind::Pe | Kind::Ico) {
            return Ok(None);
        }
        (path, kind) = (target, found);
    }
    let path = path.as_path();
    match kind {
        Kind::Lnk => Ok(None),
        Kind::Zipped(container) => zipped::art(path, side, container),
        Kind::Pdf => pdf::art(path, side),
        Kind::AppImage => appimage::art(path, side),
        Kind::Pe => pe::art(path, side),
        Kind::Ico => {
            Ok(read(path, MAX_PICTURE_BYTES)?.and_then(|bytes| picture::from_ico(&bytes, side)))
        }
        Kind::Desktop => desktop::art(path, side, dirs),
        Kind::Program => {
            if !programs::is_program(path)? {
                return Ok(None);
            }
            match programs().icon_of(path) {
                Some(icon) => desktop::icon_art(icon, side, dirs),
                None => Ok(None),
            }
        }
    }
}

/// The host file a shortcut inside a Wine prefix points at.
fn lnk_target_file(path: &Path) -> Option<PathBuf> {
    let drive_c = path
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "drive_c"))?;
    lnk::windows_to_host(drive_c.parent()?, &lnk::read_lnk(path)?)
}

/// A whole file; `None` when it is over `limit`.
fn read(path: &Path, limit: u64) -> Result<Option<Vec<u8>>, ArtError> {
    match atomic_file::read_bounded(path, limit) {
        Ok(Some(bytes)) => Ok(Some(bytes)),
        Ok(None) => Err(io::Error::from(io::ErrorKind::NotFound).into()),
        Err(ReadError::TooLarge { .. }) => Ok(None),
        Err(error) => Err(ArtError::File(error)),
    }
}
