//! The wallpaper folder: what a typed path may be, the listing of its
//! pictures and the grid that asks the toolkit's picture loader for their
//! tiles.
//!
//! The folder is the person's, and so is every file in it: a file may be huge,
//! truncated, not an image, a symlink in a loop or a FIFO. The listing runs on
//! the scan's own worker, never on the loop; the tiles are decoded by
//! `celestina_app::pictures::Loader` (four at once, each bounded by
//! `celestina-image`: a size, a pixel budget, a regular file only). The limits
//! on a folder (`MAX_TILES`, `MAX_RAW_ENTRIES`) are this section's own.

use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    pictures::{self, Loader},
    ImageCx,
};
use celestina_image::EXTENSIONS;
use celestina_settings::shell_file::{plain_name, MAX_FOLDER_BYTES};

use super::{Failure, Msg};

/// The pixels a tile is decoded at: 16:9, a little over twice the preview's
/// 148 px tile so a scale of 2 stays sharp. Token candidate: none names it.
pub const TILE_PX: (u32, u32) = (256, 144);

/// The most pictures one folder offers: the first in name order. The shell's
/// own scan keeps 512; a grid that big costs 75 MiB of textures.
pub const MAX_TILES: usize = 256;

/// The most directory entries one scan reads, picture or not.
pub const MAX_RAW_ENTRIES: usize = 8192;

/// How many tiles decode at once (the loader's bound). `celestina-image`
/// bounds each tile decode at 384 MiB (`TILE_MAX_DECODE_BYTES`), so this
/// bounds the section at 1.5 GiB, reached only by four files at that bound.
pub const DECODERS: usize = 4;

/// How long the listing may take before the grid gives up.
pub const LISTING_DEADLINE: Duration = Duration::from_secs(10);

/// Why a typed path is not taken as the folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderError {
    Empty,
    /// The shell reads an absolute path only (`~` and `..` are not expanded).
    NotAbsolute,
    /// Over the shell's cap on a folder path ([`MAX_FOLDER_BYTES`]).
    TooLong,
    /// A control character, NUL included.
    BadCharacter,
}

/// The folder a typed `text` names, when the shell would keep it.
///
/// # Errors
///
/// [`FolderError`] naming the first thing wrong with it.
pub fn validate_folder(text: &str) -> Result<PathBuf, FolderError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(FolderError::Empty);
    }
    if text.len() > MAX_FOLDER_BYTES {
        return Err(FolderError::TooLong);
    }
    if text.chars().any(char::is_control) {
        return Err(FolderError::BadCharacter);
    }
    let path = PathBuf::from(text);
    if !path.is_absolute() {
        return Err(FolderError::NotAbsolute);
    }
    Ok(path)
}

/// The pictures of a folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listing {
    /// File names, sorted.
    pub names: Vec<String>,
    /// There were more than the grid offers.
    pub truncated: bool,
}

/// The pictures in `folder`: regular files whose name the shell's file can
/// hold and whose extension a decoder is built for. An entry that cannot be
/// inspected (a symlink loop, a dangling link, a permission) is skipped.
///
/// # Errors
///
/// [`Failure::FolderUnreadable`] when the directory cannot be read.
pub fn list(folder: &Path) -> Result<Listing, Failure> {
    let entries = fs::read_dir(folder).map_err(|error| {
        eprintln!("cuprita: wallpaper folder {}: {error}", folder.display());
        Failure::FolderUnreadable
    })?;
    let mut names = BTreeSet::new();
    let mut truncated = false;
    for (read, entry) in entries.enumerate() {
        if read == MAX_RAW_ENTRIES {
            truncated = true;
            break;
        }
        let Ok(entry) = entry else { continue };
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        if is_picture_name(&name) && fs::metadata(entry.path()).is_ok_and(|meta| meta.is_file()) {
            names.insert(name);
        }
    }
    if names.len() > MAX_TILES {
        truncated = true;
    }
    Ok(Listing {
        names: names.into_iter().take(MAX_TILES).collect(),
        truncated,
    })
}

/// A name the shell can store and a decoder can open by its extension.
fn is_picture_name(name: &str) -> bool {
    plain_name(name)
        && name.rsplit_once('.').is_some_and(|(stem, extension)| {
            !stem.is_empty()
                && EXTENSIONS
                    .iter()
                    .any(|ok| extension.eq_ignore_ascii_case(ok))
        })
}

/// Tells the section the scan's thread ended without finishing (it unwound).
struct Watchdog<'a, F: Fn(Msg)> {
    post: &'a F,
    scan: u64,
    clean: bool,
}

impl<F: Fn(Msg)> Drop for Watchdog<'_, F> {
    fn drop(&mut self) {
        if !self.clean {
            (self.post)(Msg::ScanLost { scan: self.scan });
        }
    }
}

/// Lists `folder` and tells the section the names (`Listed`); the grid asks
/// the loader for their tiles when it takes the listing.
pub fn scan(folder: &Path, scan: u64, post: impl Fn(Msg)) {
    let mut watchdog = Watchdog {
        post: &post,
        scan,
        clean: false,
    };
    post(Msg::Listed {
        scan,
        result: list(folder),
    });
    watchdog.clean = true;
}

/// The loader of a grid: [`DECODERS`] at once; `pause` is waited before each
/// decode (the fake mode slows it down so the loading tiles can be looked
/// at).
pub fn loader(pause: Duration) -> Loader {
    Loader::with_decode(DECODERS, move |path, target| {
        if !pause.is_zero() {
            thread::sleep(pause);
        }
        decode_tile(path, target)
    })
}

/// A picture of the folder as a tile, within the tile bounds (wider than the
/// wallpaper's: the grid shows a picture the shell would refuse).
fn decode_tile(path: &Path, target: (u32, u32)) -> Option<pictures::Decoded> {
    celestina_image::decode_tile_file(path, target)
        .ok()
        .map(|decoded| pictures::Decoded {
            size: (decoded.width, decoded.height),
            rgba: decoded.rgba,
        })
}

/// What the grid needs of the window's painter at the start of a frame: the
/// toolkit's [`ImageCx`], or a stand-in in the tests.
pub trait Pictures {
    /// Uploads a straight RGBA8 picture; `None` when it cannot be.
    fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle>;

    /// Frees an uploaded picture.
    fn release(&mut self, picture: ImageHandle);
}

impl Pictures for ImageCx<'_> {
    fn upload(&mut self, rgba: &[u8], size: (u32, u32)) -> Option<ImageHandle> {
        ImageCx::upload(self, rgba, size)
    }

    fn release(&mut self, picture: ImageHandle) {
        ImageCx::release(self, picture);
    }
}

/// What the grid has for one picture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Slot {
    /// Not decoded yet.
    Loading,
    /// Uploaded.
    Ready(ImageHandle),
    /// The file could not be decoded (or uploaded).
    Failed,
}

/// One picture of the folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub slot: Slot,
}

/// What the grid shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    /// No folder is chosen, or the settings are not read yet.
    Idle,
    /// The folder's listing has not come.
    Listing,
    /// The folder cannot be read.
    Failed(Failure),
    /// The folder's pictures, in name order; none, or only unreadable ones, is the empty folder.
    Ready {
        entries: Vec<Entry>,
        truncated: bool,
    },
}

/// A scan the grid asks the page to start.
#[derive(Debug)]
pub struct Begin {
    pub folder: PathBuf,
    pub scan: u64,
}

/// The folder's pictures as the window shows them, and the textures it holds
/// for them.
#[derive(Debug)]
pub struct Grid {
    folder: Option<PathBuf>,
    scan: u64,
    view: Shown,
    /// Since when the listing has been awaited (the first frame that saw it).
    waiting_since: Option<Instant>,
    /// Pictures no tile shows any more: freed at the next frame.
    release: Vec<ImageHandle>,
    /// Decodes the tiles of the listing: the key of a request is the
    /// picture's index in it.
    loader: Loader,
}

impl Default for Grid {
    fn default() -> Self {
        Grid::with_loader(loader(Duration::ZERO))
    }
}

impl Grid {
    /// A grid whose tiles `loader` decodes (the fake mode's and the tests').
    pub fn with_loader(loader: Loader) -> Grid {
        Grid {
            folder: None,
            scan: 0,
            view: Shown::Idle,
            waiting_since: None,
            release: Vec::new(),
            loader,
        }
    }

    /// Calls `wake`, from a decoder's thread, when a tile is ready for the
    /// next frame.
    pub fn set_wake(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.loader.set_wake(wake);
    }

    /// The folder the grid shows.
    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn view(&self) -> &Shown {
        &self.view
    }

    /// The scan whose answers count.
    pub fn scan(&self) -> u64 {
        self.scan
    }

    /// What the previous scan asked the loader for no longer counts.
    fn stop(&mut self) {
        self.loader.cancel_all();
    }

    /// The textures of every tile are freed at the next frame.
    fn drop_pictures(&mut self) {
        if let Shown::Ready { entries, .. } = &mut self.view {
            for entry in entries.drain(..) {
                if let Slot::Ready(handle) = entry.slot {
                    self.release.push(handle);
                }
            }
        }
    }

    /// Nothing to show: no folder.
    pub fn clear(&mut self) {
        self.stop();
        self.drop_pictures();
        self.folder = None;
        self.view = Shown::Idle;
        self.waiting_since = None;
    }

    /// The grid shows `folder` now, as scan `scan`: the previous scan stops
    /// (what it asked the loader for is dropped), and when the folder is the
    /// same the pictures already in the grid stay (the next listing does not
    /// decode them again); another folder's are freed.
    pub fn begin(&mut self, folder: PathBuf, scan: u64) -> Begin {
        self.stop();
        if self.folder.as_deref() != Some(folder.as_path()) {
            self.drop_pictures();
            self.view = Shown::Idle;
        }
        self.folder = Some(folder.clone());
        self.scan = scan;
        self.waiting_since = None;
        if !matches!(self.view, Shown::Ready { .. }) {
            self.view = Shown::Listing;
        }
        Begin { folder, scan }
    }

    /// The scan could not start: the grid says so.
    pub fn fail(&mut self, failure: Failure) {
        self.stop();
        self.drop_pictures();
        self.view = Shown::Failed(failure);
        self.waiting_since = None;
    }

    /// A frame at `now`: gives up when the listing takes longer than
    /// [`LISTING_DEADLINE`]. True while it is still waiting.
    pub fn expire(&mut self, now: Instant) -> bool {
        if self.view != Shown::Listing {
            self.waiting_since = None;
            return false;
        }
        let since = *self.waiting_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= LISTING_DEADLINE {
            self.fail(Failure::FolderUnreadable);
            return false;
        }
        true
    }

    /// Takes a scan's answer; nothing of an older scan counts.
    pub fn apply(&mut self, msg: Msg) {
        match msg {
            Msg::Listed { scan, result } if scan == self.scan => match result {
                Err(failure) => self.fail(failure),
                Ok(listing) => self.listed(listing),
            },
            Msg::ScanLost { scan } if scan == self.scan => match &mut self.view {
                Shown::Listing => self.fail(Failure::Worker),
                Shown::Ready { entries, .. } => {
                    for entry in entries {
                        if entry.slot == Slot::Loading {
                            entry.slot = Slot::Failed;
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }

    fn listed(&mut self, listing: Listing) {
        let mut old: Vec<Entry> = match &mut self.view {
            Shown::Ready { entries, .. } => std::mem::take(entries),
            _ => Vec::new(),
        };
        let entries = listing
            .names
            .into_iter()
            .map(|name| {
                let kept = old.iter().position(|e| {
                    e.name == name && matches!(e.slot, Slot::Ready(_) | Slot::Failed)
                });
                let slot = kept.map_or(Slot::Loading, |at| old.swap_remove(at).slot);
                Entry { name, slot }
            })
            .collect();
        // Whatever the new listing does not hold any more.
        for gone in old {
            if let Slot::Ready(handle) = gone.slot {
                self.release.push(handle);
            }
        }
        self.view = Shown::Ready {
            entries,
            truncated: listing.truncated,
        };
        self.waiting_since = None;
        self.request_tiles();
    }

    /// Asks the loader for the tile of every picture that has none.
    fn request_tiles(&mut self) {
        let (Some(folder), Shown::Ready { entries, .. }) = (&self.folder, &self.view) else {
            return;
        };
        for (index, entry) in entries.iter().enumerate() {
            if entry.slot == Slot::Loading {
                self.loader
                    .request(index as u64, folder.join(&entry.name), TILE_PX);
            }
        }
    }

    /// The start of a frame: frees what no tile shows and uploads what the
    /// loader decoded. An upload the window refuses is an unreadable tile.
    pub fn images(&mut self, cx: &mut dyn Pictures) {
        for handle in self.release.drain(..) {
            cx.release(handle);
        }
        for (index, state) in self.loader.poll_with(|rgba, size| cx.upload(rgba, size)) {
            let entry = match &mut self.view {
                Shown::Ready { entries, .. } => usize::try_from(index)
                    .ok()
                    .and_then(|index| entries.get_mut(index)),
                _ => None,
            };
            match (entry, state) {
                (Some(entry), ThumbState::Ready(handle)) => entry.slot = Slot::Ready(handle),
                (Some(entry), _) => entry.slot = Slot::Failed,
                // The tile of a picture the grid no longer shows.
                (None, ThumbState::Ready(handle)) => cx.release(handle),
                (None, _) => {}
            }
        }
    }

    /// The state of the picture named `name`, as a tile shows it.
    pub fn thumb_of(&self, name: &str) -> Option<ThumbState> {
        let Shown::Ready { entries, .. } = &self.view else {
            return None;
        };
        let entry = entries.iter().find(|e| e.name == name)?;
        Some(thumb(&entry.slot))
    }

    /// Whether a tile has been asked of the loader and not taken yet.
    pub fn decoding(&self) -> bool {
        self.loader.pending() > 0
    }

    /// Pictures waiting to be freed (the tests').
    pub fn releases_waiting(&self) -> usize {
        self.release.len()
    }
}

/// What the `thumbnail` control is told for a slot.
pub fn thumb(slot: &Slot) -> ThumbState {
    match slot {
        Slot::Loading => ThumbState::Loading,
        Slot::Ready(handle) => ThumbState::Ready(*handle),
        Slot::Failed => ThumbState::Failed,
    }
}
