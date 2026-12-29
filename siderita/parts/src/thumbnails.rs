//! Thumbnails of the file views: the freedesktop `large` cache Fluorita
//! writes (same names, keys and bucket, read and written here), pictures
//! decoded on workers, films and covers made by `fluorita-engine`'s artwork
//! pass on a worker of its own. Nothing here runs on the loop.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    thread,
    time::{Duration, SystemTime},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    pictures::{decode_file, Loader},
    ImageCx,
};
use celestina_core::CancellationToken;
use fluorita_core::{
    thumbnail_keys, with_thumbnail_keys, ArtworkPublication, ArtworkValidity, MediaId, MediaKind,
    LARGE_THUMBNAIL_PIXELS,
};
use fluorita_engine::{ArtworkAttempt, ArtworkPass, PendingArtwork};
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};

/// By name, the files that carry a picture of their own, and the type tag of
/// the documents among them.
pub use celestina_fileart::{handles as has_art, tag as art_tag};

/// How much of an entry is read to find its keys: they sit ahead of the
/// image data.
const KEYS_PREFIX_BYTES: u64 = 4 * 1024;
/// How many pictures decode at once.
const DECODERS: usize = 2;
/// Posters and covers asked for per pass, and the engine's time for one.
const POSTERS_PER_PASS: usize = 100;
const POSTER_TIMEOUT: Duration = Duration::from_secs(30);
/// The most files remembered as having no picture.
const MAX_MISSES: usize = 8192;

/// Why a thumbnail could not be made.
#[derive(Debug, thiserror::Error)]
pub enum ThumbError {
    #[error("the source cannot be inspected")]
    Source(#[source] std::io::Error),
    #[error("the source has no canonical file URI")]
    NoUri,
    #[error("the source cannot be decoded: {0}")]
    Decode(String),
    #[error("the thumbnail cannot be encoded")]
    Encode,
    #[error("the thumbnail cannot be written")]
    Write(#[source] std::io::Error),
    #[error("the source is in the thumbnail cache")]
    InCache,
}

/// A decoded picture: RGBA8 and its size.
pub struct Rgba {
    pub rgba: Vec<u8>,
    pub size: (u32, u32),
}

/// The cache of one root (`$XDG_CACHE_HOME/thumbnails`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Thumbs {
    root: PathBuf,
}

impl Thumbs {
    pub fn at(root: PathBuf) -> Thumbs {
        Thumbs { root }
    }

    /// The user's cache; `None` without `XDG_CACHE_HOME` or `HOME`.
    pub fn user() -> Option<Thumbs> {
        celestina_core::xdg::cache_home().map(|cache| Thumbs::at(cache.join("thumbnails")))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where the entry of `source` is, made or not.
    pub fn entry_path(&self, source: &Path) -> Option<PathBuf> {
        fluorita_core::large_thumbnail_path(&self.root, source)
    }

    /// The entry of `source` if it exists and still describes it (judged by
    /// its recorded mtime, never by the cache file's own date). Reads the
    /// first bytes of the entry only.
    pub fn cached(&self, source: &Path) -> Option<PathBuf> {
        let entry = self.entry_path(source)?;
        let modified = fs::metadata(source).ok()?.modified().ok()?;
        let mut prefix = Vec::new();
        fs::File::open(&entry)
            .ok()?
            .take(KEYS_PREFIX_BYTES)
            .read_to_end(&mut prefix)
            .ok()?;
        let keys = thumbnail_keys(&prefix)?;
        (ArtworkValidity::evaluate(modified, Some(&keys)) == ArtworkValidity::Fresh)
            .then_some(entry)
    }

    /// The entry of the picture `source` carries or is, made first when it is
    /// missing or stale. A hit decodes nothing.
    pub fn ensure(&self, source: &Path) -> Result<PathBuf, ThumbError> {
        if has_art(source) {
            return self.ensure_with(source, file_art);
        }
        self.ensure_with(source, |path| {
            celestina_image::decode_thumbnail_file(path, LARGE_THUMBNAIL_PIXELS)
                // style: allow colour from data
                .map(|decoded| Rgba {
                    rgba: decoded.rgba,
                    size: (decoded.width, decoded.height),
                })
                .map_err(|error| ThumbError::Decode(error.to_string()))
        })
    }

    /// [`Thumbs::ensure`] over any decode.
    pub fn ensure_with(
        &self,
        source: &Path,
        decode: impl FnOnce(&Path) -> Result<Rgba, ThumbError>,
    ) -> Result<PathBuf, ThumbError> {
        if let Some(entry) = self.cached(source) {
            return Ok(entry);
        }
        // The thumbnail spec: nothing in the cache itself is thumbnailed.
        if source.starts_with(&self.root) {
            return Err(ThumbError::InCache);
        }
        let modified = fs::metadata(source)
            .and_then(|meta| meta.modified())
            .map_err(ThumbError::Source)?;
        static UNIQUE: AtomicU64 = AtomicU64::new(0);
        let uniquifier =
            (u64::from(std::process::id()) << 32) | UNIQUE.fetch_add(1, Ordering::Relaxed);
        let plan = ArtworkPublication::prepare(&self.root, source, modified, uniquifier)
            .ok_or(ThumbError::NoUri)?;
        let png = encode_png(&decode(source)?)?;
        let keyed = with_thumbnail_keys(&png, &plan.thumb_uri, plan.thumb_mtime_seconds)
            .ok_or(ThumbError::Encode)?;
        publish(&plan, &keyed).map_err(ThumbError::Write)?;
        Ok(plan.final_path)
    }
}

/// The picture a file carries about itself, at its own size when smaller than
/// the entry.
fn file_art(path: &Path) -> Result<Rgba, ThumbError> {
    let art = celestina_fileart::art(path, LARGE_THUMBNAIL_PIXELS)
        .map_err(|error| ThumbError::Decode(error.to_string()))?
        .ok_or_else(|| ThumbError::Decode("no picture inside".to_owned()))?
        .trimmed();
    // style: allow colour from data
    Ok(Rgba {
        size: (art.side, art.side),
        rgba: art.rgba,
    })
}

/// The files that gave no picture, by path and mtime: a cell built again does
/// not read them again.
type Misses = Mutex<HashSet<(PathBuf, SystemTime)>>;

/// The entry to show for `path`, made when the file allows it here.
fn entry_of(thumbs: &Thumbs, misses: &Misses, path: &Path) -> Option<PathBuf> {
    if !has_art(path) {
        return match media_kind(path) {
            Some(MediaKind::Image) => thumbs.ensure(path).ok(),
            _ => thumbs.cached(path),
        };
    }
    let seen = (
        path.to_path_buf(),
        fs::metadata(path).ok()?.modified().ok()?,
    );
    if lock(misses).contains(&seen) {
        return None;
    }
    let entry = thumbs.ensure(path).ok();
    if entry.is_none() {
        let mut misses = lock(misses);
        if misses.len() >= MAX_MISSES {
            misses.clear();
        }
        misses.insert(seen);
    }
    entry
}

fn encode_png(picture: &Rgba) -> Result<Vec<u8>, ThumbError> {
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(
            &picture.rgba,
            picture.size.0,
            picture.size.1,
            ExtendedColorType::Rgba8,
        )
        .map_err(|_| ThumbError::Encode)?;
    Ok(png)
}

/// Writes `bytes` to the plan's temporary name inside the cache, then renames
/// it into place: a reader sees the old entry or the whole new one.
fn publish(plan: &ArtworkPublication, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};

    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(plan.parent_directory())?;
    let written = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(plan.mode)
        .open(&plan.temporary_path)
        .and_then(|mut file| file.write_all(bytes));
    let renamed = written.and_then(|()| fs::rename(&plan.temporary_path, &plan.final_path));
    if renamed.is_err() {
        let _ = fs::remove_file(&plan.temporary_path);
    }
    renamed
}

/// The kind of media a thumbnail can be made for, by its name.
pub fn media_kind(path: &Path) -> Option<MediaKind> {
    MediaKind::classify_path(path)
}

/// A film or a track: its thumbnail is a poster or a cover the engine makes.
pub fn is_poster_kind(path: &Path) -> bool {
    matches!(media_kind(path), Some(MediaKind::Video | MediaKind::Audio))
}

/// One picture the window shows: the loader's key, the file, and the size
/// in px it is covered into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub key: u64,
    pub path: PathBuf,
    pub target: (u32, u32),
}

/// The pictures of the built cells, decoded lazily: a cell asks when it is
/// built, asks no more when it scrolls away. A picture's decode reads the
/// cache entry and writes one when there is none; a film or a track only
/// reads (its poster is made by [`Posters`]).
pub struct Pictures {
    loader: Loader,
    states: HashMap<u64, ThumbState>,
    wanted: HashSet<u64>,
}

impl std::fmt::Debug for Pictures {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pictures")
            .field("wanted", &self.wanted.len())
            .finish()
    }
}

impl Pictures {
    pub fn new() -> Pictures {
        let misses = Misses::default();
        Pictures::with_loader(Loader::with_decode(DECODERS, move |path, target| {
            decode_file(&entry_of(&Thumbs::user()?, &misses, path)?, target)
        }))
    }

    /// Over any loader: the tests' stand-in.
    pub fn with_loader(loader: Loader) -> Pictures {
        Pictures {
            loader,
            states: HashMap::new(),
            wanted: HashSet::new(),
        }
    }

    /// Calls `wake` from a worker's thread each time a picture is ready.
    pub fn set_wake(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        self.loader.set_wake(wake);
    }

    pub fn state(&self, key: u64) -> ThumbState {
        self.states
            .get(&key)
            .copied()
            .unwrap_or(ThumbState::Loading)
    }

    /// The pictures to have now: asks for the new ones, cancels those that
    /// scrolled away, and answers the handles dropped, for the window to
    /// release.
    pub fn sync(&mut self, want: &[Want]) -> Vec<ImageHandle> {
        let keep: HashSet<u64> = want.iter().map(|want| want.key).collect();
        let mut released = Vec::new();
        for gone in self.wanted.difference(&keep).copied().collect::<Vec<_>>() {
            self.loader.cancel(gone);
            self.wanted.remove(&gone);
            if let Some(ThumbState::Ready(handle)) = self.states.remove(&gone) {
                released.push(handle);
            }
        }
        for want in want {
            if self.wanted.insert(want.key) {
                self.states.insert(want.key, ThumbState::Loading);
                self.loader
                    .request(want.key, want.path.clone(), want.target);
            }
        }
        released
    }

    /// Uploads what decoded since the last frame; true when anything did.
    pub fn poll(&mut self, cx: &mut ImageCx<'_>) -> bool {
        let done = self.loader.poll(cx);
        self.settle(done)
    }

    /// [`Pictures::poll`] over any way of uploading (the tests have no
    /// window).
    pub fn poll_with(
        &mut self,
        upload: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> bool {
        let done = self.loader.poll_with(upload);
        self.settle(done)
    }

    fn settle(&mut self, done: Vec<(u64, ThumbState)>) -> bool {
        let any = !done.is_empty();
        for (key, state) in done {
            self.states.insert(key, state);
        }
        any
    }

    /// Forgets the unreadable ones so the next sync asks again: a poster the
    /// engine just wrote is now readable.
    pub fn retry_failed(&mut self) {
        let failed: Vec<u64> = self
            .states
            .iter()
            .filter(|(_, state)| matches!(state, ThumbState::Failed))
            .map(|(key, _)| *key)
            .collect();
        for key in failed {
            self.states.remove(&key);
            self.wanted.remove(&key);
        }
    }

    /// Every handle held, for the window to release.
    pub fn drain(&mut self) -> Vec<ImageHandle> {
        self.loader.cancel_all();
        self.wanted.clear();
        self.states
            .drain()
            .filter_map(|(_, state)| match state {
                ThumbState::Ready(handle) => Some(handle),
                _ => None,
            })
            .collect()
    }
}

impl Default for Pictures {
    fn default() -> Pictures {
        Pictures::new()
    }
}

/// The poster and cover pass for the films and tracks of the folder on
/// screen: one worker thread at a time, the earlier one cancelled when the
/// folder changes. A file that gave nothing is not asked again until its
/// mtime changes.
#[derive(Debug, Default)]
pub struct Posters {
    tried: Arc<Mutex<HashSet<(PathBuf, SystemTime)>>>,
    token: Option<CancellationToken>,
}

impl Posters {
    /// The films and tracks of `files` with no fresh poster and not tried.
    pub fn pending(&self, thumbs: &Thumbs, files: &[PathBuf]) -> Vec<PathBuf> {
        let tried = lock(&self.tried);
        files
            .iter()
            .filter(|path| is_poster_kind(path))
            .filter(|path| thumbs.cached(path).is_none())
            .filter(|path| {
                fs::metadata(path)
                    .and_then(|meta| meta.modified())
                    .is_ok_and(|mtime| !tried.contains(&((*path).clone(), mtime)))
            })
            .take(POSTERS_PER_PASS)
            .cloned()
            .collect()
    }

    /// Starts the pass over `files` on a worker, `produced` called from it
    /// when posters were made. Cancels the pass before it.
    pub fn start(
        &mut self,
        thumbs: &Thumbs,
        files: Vec<PathBuf>,
        produced: impl Fn() -> bool + Send + 'static,
    ) {
        if let Some(token) = self.token.take() {
            token.cancel();
        }
        let files = self.pending(thumbs, &files);
        if files.is_empty() {
            return;
        }
        let token = CancellationToken::new();
        self.token = Some(token.clone());
        let tried = Arc::clone(&self.tried);
        let root = thumbs.root().to_path_buf();
        let started = thread::Builder::new()
            .name("siderita-artwork".to_owned())
            .spawn(move || run_posters(&files, &root, &tried, &token, &produced));
        if let Err(error) = started {
            eprintln!("siderita: no poster worker: {error}");
        }
    }

    /// The folder changed or the window closes: stop the pass.
    pub fn stop(&mut self) {
        if let Some(token) = self.token.take() {
            token.cancel();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn run_posters(
    files: &[PathBuf],
    root: &Path,
    tried: &Mutex<HashSet<(PathBuf, SystemTime)>>,
    token: &CancellationToken,
    produced: &dyn Fn() -> bool,
) {
    let items: Vec<PendingArtwork> = files
        .iter()
        .filter_map(|path| {
            let meta = fs::metadata(path).ok()?;
            Some(PendingArtwork {
                media: MediaId::filesystem(meta.dev(), meta.ino()),
                source: path.clone(),
                origin: media_kind(path)?.artwork_origin(),
                source_mtime: meta.modified().ok()?,
            })
        })
        .collect();
    if items.is_empty() {
        return;
    }
    let Ok(worker) = fluorita_engine::worker::EngineWorker::start() else {
        return;
    };
    let mut pass = ArtworkPass::new(&worker);
    let made = pass.run(items, root, POSTER_TIMEOUT, token, |item, attempt| {
        if matches!(attempt, ArtworkAttempt::Failed | ArtworkAttempt::Unanswered) {
            lock(tried).insert((item.source.clone(), item.source_mtime));
        }
    });
    if made > 0 {
        let _ = produced();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(label: &str) -> Scratch {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let path = std::env::temp_dir().join(format!(
                "siderita-thumbs-{label}-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&path);
            let _ = fs::create_dir_all(&path);
            Scratch(path)
        }

        fn write(&self, name: &str, bytes: &[u8]) -> PathBuf {
            let path = self.0.join(name);
            let _ = fs::write(&path, bytes);
            path
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn one_pixel(_: &Path) -> Result<Rgba, ThumbError> {
        Ok(Rgba {
            rgba: vec![10, 20, 30, 255],
            size: (1, 1),
        })
    }

    #[test]
    fn thumbnails_share_fluorita_keys() {
        let scratch = Scratch::new("keys");
        let cache = scratch.0.join("cache");
        let thumbs = Thumbs::at(cache.clone());
        let source = scratch.write("photo.png", b"x");
        let entry = thumbs.ensure_with(&source, one_pixel);
        // The name is Fluorita's: the `large` bucket and the URI's hash.
        let expected = fluorita_core::large_thumbnail_path(&cache, &source);
        assert_eq!(entry.ok(), expected);
        let path = thumbs.entry_path(&source);
        assert!(path.is_some(), "an absolute source has an entry path");
        let path = path.unwrap_or_default();
        assert!(path.starts_with(cache.join("large")));
        // Its keys name the source's URI and mtime, as Fluorita judges them.
        let bytes = fs::read(&path).unwrap_or_default();
        let keys = thumbnail_keys(&bytes);
        assert_eq!(
            keys.as_ref().and_then(|k| k.uri.clone()),
            fluorita_core::file_uri(&source)
        );
        let mtime = fs::metadata(&source)
            .and_then(|m| m.modified())
            .ok()
            .and_then(fluorita_core::artwork::unix_seconds);
        assert_eq!(keys.and_then(|k| k.mtime), mtime);
        assert_eq!(thumbs.cached(&source), Some(path));
    }

    #[test]
    fn a_missing_thumbnail_is_written_once() {
        let scratch = Scratch::new("once");
        let thumbs = Thumbs::at(scratch.0.join("cache"));
        let source = scratch.write("photo.jpg", b"x");
        let decodes = Cell::new(0);
        assert_eq!(thumbs.cached(&source), None);
        let first = thumbs.ensure_with(&source, |path| {
            decodes.set(decodes.get() + 1);
            one_pixel(path)
        });
        let second = thumbs.ensure_with(&source, |_| {
            decodes.set(decodes.get() + 1);
            Err(ThumbError::Encode)
        });
        assert_eq!(decodes.get(), 1, "a fresh entry is not decoded again");
        assert!(first.is_ok());
        assert_eq!(first.ok(), second.ok());
        // A changed file is stale and made again.
        let later = SystemTime::now() + Duration::from_secs(3600);
        let touched = fs::File::options()
            .write(true)
            .open(&source)
            .and_then(|file| file.set_modified(later));
        assert!(touched.is_ok());
        assert_eq!(thumbs.cached(&source), None);
    }

    #[test]
    fn nothing_in_the_cache_is_thumbnailed() {
        let scratch = Scratch::new("incache");
        let thumbs = Thumbs::at(scratch.0.join("cache"));
        let inside = scratch.write("cache/large/abc.png", b"x");
        let made = thumbs.ensure_with(&inside, one_pixel);
        assert!(matches!(made, Err(ThumbError::InCache)));
    }

    #[test]
    fn a_file_with_no_picture_inside_is_read_once() {
        let scratch = Scratch::new("misses");
        let thumbs = Thumbs::at(scratch.0.join("cache"));
        let source = scratch.write("broken.exe", b"MZ");
        let misses = Misses::default();
        assert_eq!(entry_of(&thumbs, &misses, &source), None);
        assert_eq!(lock(&misses).len(), 1);
        assert_eq!(entry_of(&thumbs, &misses, &source), None);
        assert_eq!(lock(&misses).len(), 1);
    }

    #[test]
    fn posters_are_asked_for_films_without_one_and_once() {
        let scratch = Scratch::new("posters");
        let thumbs = Thumbs::at(scratch.0.join("cache"));
        let film = scratch.write("clip.mkv", b"x");
        let photo = scratch.write("photo.png", b"x");
        let posters = Posters::default();
        let files = vec![film.clone(), photo];
        assert_eq!(posters.pending(&thumbs, &files), vec![film.clone()]);
        let mtime = fs::metadata(&film).and_then(|m| m.modified());
        if let Ok(mtime) = mtime {
            lock(&posters.tried).insert((film, mtime));
        }
        assert!(posters.pending(&thumbs, &files).is_empty());
    }
}
