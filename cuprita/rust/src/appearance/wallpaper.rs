//! The wallpaper folder: what a typed path may be, the listing of its
//! pictures and the pool that decodes their tiles.
//!
//! The folder is the person's, and so is every file in it: a file may be huge,
//! truncated, not an image, a symlink in a loop or a FIFO. Listing and
//! decoding run on the scan's own worker, never on the loop, and every file is
//! bounded by `celestina-image` (a size, a pixel budget, a regular file only).

use std::{
    collections::{BTreeSet, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::channel,
        Arc,
    },
    thread,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    ImageCx,
};
use celestina_image::{decode_cover_file, EXTENSIONS};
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

/// How many tiles decode at once. `celestina-image` bounds each decode at
/// 96 MiB, so this bounds the section at 384 MiB.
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
        eprintln!(
            "cuprita-rust: wallpaper folder {}: {error}",
            folder.display()
        );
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

/// A decoded tile, straight RGBA8, waiting for the window's next frame to
/// upload it.
#[derive(Clone, PartialEq, Eq)]
pub struct Tile {
    pub rgba: Vec<u8>,
    pub size: (u32, u32),
}

impl std::fmt::Debug for Tile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tile").field("size", &self.size).finish()
    }
}

/// How a scan runs: the tests and the fake mode slow it down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScanConfig {
    pub decoders: usize,
    /// Waited before each decode.
    pub pause: Duration,
}

impl Default for ScanConfig {
    fn default() -> Self {
        ScanConfig {
            decoders: DECODERS,
            pause: Duration::ZERO,
        }
    }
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

/// Lists `folder`, tells the section the names (`Listed`) and decodes the
/// tile of each name not in `skip` on up to `config.decoders` threads,
/// telling it each one as it is done (`Thumb`). Stops decoding once `cancel`
/// is set: a picture already being decoded finishes (its bounds are the
/// decoder's), and its answer is dropped.
pub fn scan(
    folder: &Path,
    scan: u64,
    skip: &HashSet<String>,
    cancel: &AtomicBool,
    config: ScanConfig,
    post: impl Fn(Msg),
) {
    scan_with(folder, scan, skip, cancel, config, decode, post);
}

/// [`scan`] over any way of decoding a tile (the tests').
pub fn scan_with(
    folder: &Path,
    scan: u64,
    skip: &HashSet<String>,
    cancel: &AtomicBool,
    config: ScanConfig,
    decode: impl Fn(&Path) -> Result<Tile, Failure> + Sync,
    post: impl Fn(Msg),
) {
    let mut watchdog = Watchdog {
        post: &post,
        scan,
        clean: false,
    };
    match list(folder) {
        Err(failure) => post(Msg::Listed {
            scan,
            result: Err(failure),
        }),
        Ok(listing) => {
            let todo: Vec<(usize, PathBuf)> = listing
                .names
                .iter()
                .enumerate()
                .filter(|(_, name)| !skip.contains(*name))
                .map(|(index, name)| (index, folder.join(name)))
                .collect();
            post(Msg::Listed {
                scan,
                result: Ok(listing),
            });
            decode_all(&todo, scan, cancel, config, &decode, &post);
        }
    }
    watchdog.clean = true;
}

fn decode_all(
    todo: &[(usize, PathBuf)],
    scan: u64,
    cancel: &AtomicBool,
    config: ScanConfig,
    decode: &(impl Fn(&Path) -> Result<Tile, Failure> + Sync),
    post: &impl Fn(Msg),
) {
    let next = AtomicUsize::new(0);
    let (results, done) = channel();
    thread::scope(|scope| {
        for _ in 0..config.decoders.min(todo.len()) {
            let results = results.clone();
            let next = &next;
            let decode = &decode;
            scope.spawn(move || {
                while let Some((index, path)) = todo.get(next.fetch_add(1, Ordering::Relaxed)) {
                    if !config.pause.is_zero() {
                        thread::sleep(config.pause);
                    }
                    if cancel.load(Ordering::Relaxed) {
                        break;
                    }
                    if results.send((*index, decode(path))).is_err() {
                        break;
                    }
                }
            });
        }
        drop(results);
        for (index, result) in done {
            if !cancel.load(Ordering::Relaxed) {
                post(Msg::Thumb {
                    scan,
                    index,
                    result,
                });
            }
        }
    });
}

fn decode(path: &Path) -> Result<Tile, Failure> {
    match decode_cover_file(path, TILE_PX) {
        Ok(decoded) => Ok(Tile {
            size: (decoded.width, decoded.height),
            rgba: decoded.rgba,
        }),
        Err(_) => Err(Failure::PictureUnreadable),
    }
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
    /// Decoded, waiting for the next frame to upload it.
    Decoded(Tile),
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
    /// The folder's pictures, in name order; none is the empty folder.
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
    /// Names already decoded or known unreadable: the scan skips them.
    pub skip: HashSet<String>,
    pub cancel: Arc<AtomicBool>,
}

/// The folder's pictures as the window shows them, and the textures it holds
/// for them.
#[derive(Debug)]
pub struct Grid {
    folder: Option<PathBuf>,
    scan: u64,
    cancel: Option<Arc<AtomicBool>>,
    view: Shown,
    /// Since when the listing has been awaited (the first frame that saw it).
    waiting_since: Option<Instant>,
    /// Pictures no tile shows any more: freed at the next frame.
    release: Vec<ImageHandle>,
}

impl Default for Grid {
    fn default() -> Self {
        Grid {
            folder: None,
            scan: 0,
            cancel: None,
            view: Shown::Idle,
            waiting_since: None,
            release: Vec::new(),
        }
    }
}

impl Grid {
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

    fn stop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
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

    /// The grid shows `folder` now, as scan `scan`: the previous scan stops,
    /// and when the folder is the same the pictures already in the grid stay
    /// (the scan does not decode them again); another folder's are freed.
    pub fn begin(&mut self, folder: PathBuf, scan: u64) -> Begin {
        self.stop();
        let same = self.folder.as_deref() == Some(folder.as_path());
        let mut skip = HashSet::new();
        if same {
            if let Shown::Ready { entries, .. } = &self.view {
                skip = entries
                    .iter()
                    .filter(|e| matches!(e.slot, Slot::Ready(_) | Slot::Failed))
                    .map(|e| e.name.clone())
                    .collect();
            }
        } else {
            self.drop_pictures();
            self.view = Shown::Idle;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(Arc::clone(&cancel));
        self.folder = Some(folder.clone());
        self.scan = scan;
        self.waiting_since = None;
        if !matches!(self.view, Shown::Ready { .. }) {
            self.view = Shown::Listing;
        }
        Begin {
            folder,
            scan,
            skip,
            cancel,
        }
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
            Msg::Thumb {
                scan,
                index,
                result,
            } if scan == self.scan => {
                if let Shown::Ready { entries, .. } = &mut self.view {
                    if let Some(entry) = entries.get_mut(index) {
                        entry.slot = match result {
                            Ok(tile) => Slot::Decoded(tile),
                            Err(_) => Slot::Failed,
                        };
                    }
                }
            }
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
    }

    /// The start of a frame: frees what no tile shows and uploads what
    /// the scan decoded. An upload the window refuses is an unreadable tile.
    pub fn images(&mut self, cx: &mut dyn Pictures) {
        for handle in self.release.drain(..) {
            cx.release(handle);
        }
        if let Shown::Ready { entries, .. } = &mut self.view {
            for entry in entries {
                if let Slot::Decoded(tile) = &entry.slot {
                    entry.slot = cx
                        .upload(&tile.rgba, tile.size)
                        .map_or(Slot::Failed, Slot::Ready);
                }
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

    /// Whether a decoded tile waits for its upload.
    pub fn uploads_waiting(&self) -> bool {
        matches!(&self.view, Shown::Ready { entries, .. }
            if entries.iter().any(|e| matches!(e.slot, Slot::Decoded(_))))
    }

    /// Pictures waiting to be freed (the tests').
    pub fn releases_waiting(&self) -> usize {
        self.release.len()
    }
}

/// What the `thumbnail` control is told for a slot.
pub fn thumb(slot: &Slot) -> ThumbState {
    match slot {
        // A decoded tile is uploaded before the view of its frame is built;
        // until then it is as good as loading.
        Slot::Loading | Slot::Decoded(_) => ThumbState::Loading,
        Slot::Ready(handle) => ThumbState::Ready(*handle),
        Slot::Failed => ThumbState::Failed,
    }
}
