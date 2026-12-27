//! The freedesktop thumbnail cache, read and written by Rust: a picture's
//! `large` entry is made here from `celestina-image`'s bounded decode, a
//! film's poster and a track's cover by the engine's artwork pass. Names and
//! keys are `fluorita-core`'s (the contract Siderita reads); an entry is
//! judged by its recorded mtime, never by the cache file's own date.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    pictures::{decode_file, Loader},
};
use celestina_app_kit::image::Upload;
use fluorita_core::{
    thumbnail_keys, with_thumbnail_keys, ArtworkPublication, ArtworkValidity, MediaKind,
    LARGE_THUMBNAIL_PIXELS,
};
use image::{codecs::png::PngEncoder, ExtendedColorType, ImageEncoder};

/// How much of an entry is read to find its keys: they sit ahead of the image
/// data, a few hundred bytes in.
const KEYS_PREFIX_BYTES: u64 = 4 * 1024;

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

    /// The user's cache; `None` when there is no `XDG_CACHE_HOME` or `HOME`.
    pub fn user() -> Option<Thumbs> {
        celestina_core::xdg::cache_home().map(|cache| Thumbs::at(cache.join("thumbnails")))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The entry of `source` if it exists and still describes it. Reads the
    /// first bytes of the entry only; makes nothing.
    pub fn cached(&self, source: &Path) -> Option<PathBuf> {
        let entry = fluorita_core::large_thumbnail_path(&self.root, source)?;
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

    /// The entry of the picture `source`, made first when it is missing or
    /// stale. A hit decodes nothing.
    pub fn ensure(&self, source: &Path) -> Result<PathBuf, ThumbError> {
        self.ensure_with(source, |path| {
            celestina_image::decode_thumbnail_file(path, LARGE_THUMBNAIL_PIXELS)
                // style: allow a decoded pixel buffer, not a colour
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
        let modified = fs::metadata(source)
            .and_then(|meta| meta.modified())
            .map_err(ThumbError::Source)?;
        static UNIQUE: AtomicU64 = AtomicU64::new(0);
        let uniquifier =
            (u64::from(std::process::id()) << 32) | UNIQUE.fetch_add(1, Ordering::Relaxed);
        let plan = ArtworkPublication::prepare(&self.root, source, modified, uniquifier)
            .ok_or(ThumbError::NoUri)?;
        let picture = decode(source)?;
        let png = encode_png(&picture)?;
        let keyed = with_thumbnail_keys(&png, &plan.thumb_uri, plan.thumb_mtime_seconds)
            .ok_or(ThumbError::Encode)?;
        publish(&plan, &keyed).map_err(ThumbError::Write)?;
        Ok(plan.final_path)
    }

    /// Where the entry of `source` would be, made or not.
    pub fn entry_path(&self, source: &Path) -> Option<PathBuf> {
        fluorita_core::large_thumbnail_path(&self.root, source)
    }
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

/// How many pictures decode at once.
const DECODERS: usize = 2;

/// One picture the window shows: the loader's key, the file, and the size
/// in px it is covered into.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub key: u64,
    pub path: PathBuf,
    pub target: (u32, u32),
}

/// The pictures of the built cells, decoded lazily: a cell asks when it is
/// built (or about to be), asks no more when it scrolls away, and its decode
/// reads the cache entry and writes one only for a picture with none. A film
/// or a track without a poster has no state of its own here: it waits for the
/// poster pass.
pub struct Pictures {
    loader: Loader,
    states: HashMap<u64, ThumbState>,
    wanted: HashSet<u64>,
}

impl Pictures {
    /// The window's pictures over the user's cache.
    pub fn new() -> Pictures {
        Pictures::with_loader(Loader::with_decode(DECODERS, |path, target| {
            let thumbs = Thumbs::user()?;
            let entry = match MediaKind::classify_path(path) {
                Some(MediaKind::Image) => thumbs.ensure(path).ok()?,
                _ => thumbs.cached(path)?,
            };
            decode_file(&entry, target)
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

    /// How many decodes are asked for and not given out.
    pub fn pending(&self) -> usize {
        self.loader.pending()
    }

    /// The pictures to have now: asks for the new ones, cancels the ones that
    /// scrolled away, and answers the handles of the pictures dropped, for
    /// the window to release.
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
    pub fn poll(&mut self, up: &mut impl Upload) -> bool {
        let done = self.loader.poll(up);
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

    /// Every handle held, for the window to release; nothing is asked again.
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

#[cfg(test)]
mod tests {
    use std::{cell::Cell, time::SystemTime};

    use super::*;
    use crate::test_support::Scratch;

    fn one_pixel(_: &Path) -> Result<Rgba, ThumbError> {
        Ok(Rgba {
            rgba: vec![10, 20, 30, 255],
            size: (1, 1),
        })
    }

    #[test]
    fn a_miss_decodes_once_and_a_hit_never_decodes() {
        let scratch = Scratch::new("thumbs");
        let thumbs = Thumbs::at(scratch.path().join("cache"));
        let source = scratch.write("photo.png", b"not really a picture");
        let decodes = Cell::new(0);
        let counted = |path: &Path| {
            decodes.set(decodes.get() + 1);
            one_pixel(path)
        };

        assert_eq!(thumbs.cached(&source), None);
        let made = thumbs.ensure_with(&source, counted);
        assert_eq!(decodes.get(), 1);
        assert_eq!(made.as_ref().ok(), thumbs.entry_path(&source).as_ref());
        assert_eq!(thumbs.cached(&source), thumbs.entry_path(&source));

        let again = thumbs.ensure_with(&source, |_| {
            decodes.set(decodes.get() + 1);
            Err(ThumbError::Encode)
        });
        assert_eq!(decodes.get(), 1, "a fresh entry is not decoded again");
        assert_eq!(again.ok(), made.ok());
    }

    #[test]
    fn cache_hits_never_decode() {
        let scratch = Scratch::new("hits");
        let thumbs = Thumbs::at(scratch.path().to_path_buf());
        let source = scratch.write("film.mkv", b"x");
        // An entry another producer left, keyed with the source's mtime.
        let entry = thumbs.entry_path(&source);
        let made = thumbs.ensure_with(&source, one_pixel);
        assert_eq!(made.ok(), entry);
        let failing = thumbs.ensure_with(&source, |_| Err(ThumbError::Decode("never".into())));
        assert!(failing.is_ok(), "a hit must not reach the decoder");
    }

    #[test]
    fn an_entry_of_another_mtime_is_stale_and_remade() {
        let scratch = Scratch::new("stale");
        let thumbs = Thumbs::at(scratch.path().join("cache"));
        let source = scratch.write("photo.jpg", b"x");
        assert!(thumbs.ensure_with(&source, one_pixel).is_ok());
        // The file is replaced by one with another mtime.
        let later = SystemTime::now() + std::time::Duration::from_secs(3600);
        let touched = fs::File::options()
            .write(true)
            .open(&source)
            .and_then(|file| file.set_modified(later));
        assert!(touched.is_ok());
        assert_eq!(thumbs.cached(&source), None);
        let remade = thumbs.ensure_with(&source, one_pixel);
        assert!(remade.is_ok());
        assert_eq!(thumbs.cached(&source), thumbs.entry_path(&source));
    }

    #[test]
    fn a_film_without_a_poster_has_no_entry() {
        let scratch = Scratch::new("poster");
        let thumbs = Thumbs::at(scratch.path().join("cache"));
        let source = scratch.write("clip.mkv", b"x");
        assert_eq!(thumbs.cached(&source), None);
        let gone = scratch.path().join("gone.png");
        assert!(matches!(
            thumbs.ensure_with(&gone, one_pixel),
            Err(ThumbError::Source(_))
        ));
    }
}
