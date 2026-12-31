//! Covers and program icons (the executable's own): decoded at the size a view
//! shows them, made into textures, released when no view shows them.

use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    pictures::{decode_fitted, Decoded, Loader},
    worker::Delivery,
    ImageCx,
};
use pirita_core::{Program, ProgramId};

/// What a cover shows: the program's cover, or, small and centred, when it has
/// none, the icon its executable carries, else the imported one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    Cover(ImageHandle),
    /// A cover that just arrived: it fades in.
    Fresh(ImageHandle),
    Icon(ImageHandle),
}

/// The icon's share of a cover's short side. Token candidate.
const ICON_SHARE: f32 = 0.66;

/// The side of an icon drawn on a cover of `logical` px: no cap, so it grows
/// with the cover. The placeholder glyph uses it too.
pub fn icon_side(logical: (f32, f32)) -> f32 {
    logical.0.min(logical.1) * ICON_SHARE
}

/// [`icon_side`], but at most twice the logical size of a source picture of
/// `source_px` on a screen of `scale`: a small icon is not stretched far.
pub fn icon_draw_side(logical: (f32, f32), source_px: (u32, u32), scale: f32) -> f32 {
    at_most_twice_native(icon_side(logical), source_px, scale)
}

/// `side`, but at most twice the logical size of a source picture of
/// `source_px` on a screen of `scale`.
pub fn at_most_twice_native(side: f32, source_px: (u32, u32), scale: f32) -> f32 {
    let native = source_px.0.min(source_px.1) as f32 / scale.max(1.0);
    side.min(2.0 * native)
}

/// How long after it arrives a cover counts as new: the fade (200 ms) and
/// the decode that may come first.
const ARRIVAL: Duration = Duration::from_secs(2);

/// Covers decoded at once.
const DECODERS: usize = 2;
/// The largest side of a decoded picture, which the painter accepts.
const MAX_SIDE: u32 = 2048;

/// Frames a texture outlives the last view that showed it, so a page that is
/// built twice between two frames does not drop and reload it.
const GRACE: u64 = 2;

struct Slot {
    /// The picture at any size: what stands in while a new size decodes.
    source: u64,
    state: ThumbState,
    seen: u64,
}

struct Inner {
    loader: Loader,
    /// Executable icons: decoded at most at their own size, so the draw
    /// side can cap a small source.
    icons: Loader,
    slots: HashMap<u64, Slot>,
    release: Vec<ImageHandle>,
    epoch: u64,
    /// Bumped when a program's file is replaced under the same path.
    versions: HashMap<String, u32>,
    /// Programs whose cover arrived lately, and when.
    arrived: HashMap<String, Instant>,
}

/// The decoded covers. Views ask through `&self` (asking is what requests a
/// decode); the frame's [`Covers::images`] uploads and frees.
pub struct Covers {
    inner: RefCell<Inner>,
}

impl std::fmt::Debug for Covers {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Covers").finish_non_exhaustive()
    }
}

impl Default for Covers {
    fn default() -> Self {
        Covers::with_loaders(Loader::new(DECODERS), Loader::with_decode(1, decode_icon))
    }
}

/// An icon's decode: the picture a file carries about itself, without the
/// padding, so the draw side sees its real size; a picture file as it is.
fn decode_icon(path: &Path, max: (u32, u32)) -> Option<Decoded> {
    if !celestina_fileart::handles(path) {
        return decode_fitted(path, max);
    }
    let art = celestina_fileart::art(path, max.0.min(max.1))
        .ok()??
        .trimmed();
    Some(Decoded {
        size: (art.side, art.side),
        rgba: art.rgba,
    })
}

fn source_of(id: &ProgramId, version: u32, path: &Path) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.0.hash(&mut hasher);
    version.hash(&mut hasher);
    // A new file under the same id is a new picture.
    path.hash(&mut hasher);
    hasher.finish()
}

fn key_of(source: u64, px: (u32, u32)) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    source.hash(&mut hasher);
    px.hash(&mut hasher);
    hasher.finish()
}

/// The largest picture of `source` already decoded, kept alive by being shown.
fn stand_in(slots: &mut HashMap<u64, Slot>, source: u64, epoch: u64) -> Option<ImageHandle> {
    let (slot, handle) = slots
        .values_mut()
        .filter(|slot| slot.source == source)
        .filter_map(|slot| match slot.state {
            ThumbState::Ready(handle) => Some((slot, handle)),
            _ => None,
        })
        .max_by_key(|(_, handle)| u64::from(handle.size.0) * u64::from(handle.size.1))?;
    slot.seen = epoch;
    Some(handle)
}

fn pixels(logical: (f32, f32), scale: f32) -> (u32, u32) {
    let side = |length: f32| ((length * scale).ceil().max(1.0) as u32).min(MAX_SIDE);
    (side(logical.0), side(logical.1))
}

impl Covers {
    /// Covers decoded by `loader` (the tests' stand-in).
    pub fn with_loader(loader: Loader) -> Covers {
        Covers::with_loaders(loader, Loader::with_decode(1, decode_icon))
    }

    /// [`Covers::with_loader`] with the loader of the icons too.
    pub fn with_loaders(loader: Loader, icons: Loader) -> Covers {
        Covers {
            inner: RefCell::new(Inner {
                loader,
                icons,
                slots: HashMap::new(),
                release: Vec::new(),
                epoch: 0,
                versions: HashMap::new(),
                arrived: HashMap::new(),
            }),
        }
    }

    /// Wakes the window when a cover is decoded; `delivery` is one worker's
    /// way into the loop.
    pub fn connect<M: Send + 'static>(&self, delivery: Delivery<M>, ready: fn() -> M) {
        let delivery = Mutex::new(delivery);
        let wake = Arc::new(move || {
            if let Ok(post) = delivery.lock() {
                let _ = post(ready());
            }
        });
        let mut inner = self.inner.borrow_mut();
        let again = Arc::clone(&wake);
        inner.loader.set_wake(move || again());
        inner.icons.set_wake(move || wake());
    }

    /// The picture of program `id` at `path`, shown `logical` px big on a
    /// screen of `scale`. While that size decodes, a size already decoded
    /// stands in; `None` when there is none, or the file cannot be decoded,
    /// which a view draws as the placeholder. Asking starts the decode.
    pub fn show(
        &self,
        id: &ProgramId,
        path: &Path,
        logical: (f32, f32),
        scale: f32,
    ) -> Option<ImageHandle> {
        self.load(id, path, logical, scale, false)
    }

    fn load(
        &self,
        id: &ProgramId,
        path: &Path,
        logical: (f32, f32),
        scale: f32,
        icon: bool,
    ) -> Option<ImageHandle> {
        let px = pixels(logical, scale);
        let mut inner = self.inner.borrow_mut();
        let version = inner.versions.get(&id.0).copied().unwrap_or(0);
        let source = source_of(id, version, path);
        let key = key_of(source, px);
        let epoch = inner.epoch;
        if let Some(slot) = inner.slots.get_mut(&key) {
            slot.seen = epoch;
            return match slot.state {
                ThumbState::Ready(handle) => Some(handle),
                ThumbState::Loading => stand_in(&mut inner.slots, source, epoch),
                ThumbState::Failed => None,
            };
        }
        inner.slots.insert(
            key,
            Slot {
                source,
                state: ThumbState::Loading,
                seen: epoch,
            },
        );
        let loader = if icon {
            &mut inner.icons
        } else {
            &mut inner.loader
        };
        loader.request(key, path.to_path_buf(), px);
        stand_in(&mut inner.slots, source, epoch)
    }

    /// `id`'s file changed (a new cover under the same path): the old picture
    /// is dropped and the new one fades in when it decodes.
    pub fn replaced(&self, id: &ProgramId) {
        let mut inner = self.inner.borrow_mut();
        *inner.versions.entry(id.0.clone()).or_insert(0) += 1;
        inner.arrived.insert(id.0.clone(), Instant::now());
    }

    /// Whether `id`'s cover arrived within the fade's window.
    fn arriving(&self, id: &ProgramId) -> bool {
        self.inner
            .borrow()
            .arrived
            .get(&id.0)
            .is_some_and(|at| at.elapsed() < ARRIVAL)
    }

    /// [`Covers::show`] for `program`'s cover or, without one, its icon.
    pub fn of(&self, program: &Program, logical: (f32, f32), scale: f32) -> Option<Art> {
        if let Some(path) = program.cover.as_deref() {
            let picture = self.show(&program.id, path, logical, scale)?;
            return Some(if self.arriving(&program.id) {
                Art::Fresh(picture)
            } else {
                Art::Cover(picture)
            });
        }
        let side = icon_side(logical);
        self.icon_of(program, (side, side), scale).map(Art::Icon)
    }

    /// `program`'s own icon, whatever its cover: the executable's, else the
    /// imported one.
    pub fn icon_of(&self, program: &Program, size: (f32, f32), scale: f32) -> Option<ImageHandle> {
        // Each file has its own key: an icon and a cover of one size are two
        // pictures.
        if celestina_fileart::handles(&program.exe) {
            let id = ProgramId(format!("{}#exe", program.id.0));
            let shown = self.load(&id, &program.exe, size, scale, true);
            // Only an executable that gave nothing leaves it to the import's.
            if shown.is_some() || !self.failed(&id, &program.exe, size, scale) {
                return shown;
            }
        }
        let id = ProgramId(format!("{}#icon", program.id.0));
        self.load(&id, program.icon.as_deref()?, size, scale, true)
    }

    /// Whether the decode [`Covers::load`] asked for came to nothing.
    fn failed(&self, id: &ProgramId, path: &Path, logical: (f32, f32), scale: f32) -> bool {
        let inner = self.inner.borrow();
        let version = inner.versions.get(&id.0).copied().unwrap_or(0);
        let key = key_of(source_of(id, version, path), pixels(logical, scale));
        inner
            .slots
            .get(&key)
            .is_some_and(|slot| matches!(slot.state, ThumbState::Failed))
    }

    /// The start of a frame: takes what the loader decoded (`upload` makes a
    /// texture of it), then frees the textures no view showed lately
    /// (`release`). An upload the window refuses is a cover that failed.
    pub fn images_with(
        &self,
        upload: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
        mut release: impl FnMut(ImageHandle),
    ) {
        let mut inner = self.inner.borrow_mut();
        inner.epoch += 1;
        let epoch = inner.epoch;
        let mut upload = upload;
        let mut arrived = inner.loader.poll_with(&mut upload);
        arrived.extend(inner.icons.poll_with(&mut upload));
        for (key, state) in arrived {
            match (inner.slots.get_mut(&key), state) {
                (Some(slot), state) => slot.state = state,
                (None, ThumbState::Ready(handle)) => release(handle),
                (None, _) => {}
            }
        }
        let stale: Vec<u64> = inner
            .slots
            .iter()
            .filter(|(_, slot)| epoch.saturating_sub(slot.seen) > GRACE)
            .map(|(key, _)| *key)
            .collect();
        for key in stale {
            inner.loader.cancel(key);
            inner.icons.cancel(key);
            if let Some(Slot {
                state: ThumbState::Ready(handle),
                ..
            }) = inner.slots.remove(&key)
            {
                inner.release.push(handle);
            }
        }
        for handle in inner.release.drain(..) {
            release(handle);
        }
    }

    /// [`Covers::images_with`] over the window's painter.
    pub fn images(&self, cx: &mut ImageCx<'_>) {
        let cx = RefCell::new(cx);
        self.images_with(
            |rgba, size| cx.borrow_mut().upload(rgba, size),
            |handle| cx.borrow_mut().release(handle),
        );
    }

    /// Whether a cover is still being decoded.
    pub fn decoding(&self) -> bool {
        {
            let inner = self.inner.borrow();
            inner.loader.pending() + inner.icons.pending() > 0
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        cell::Cell,
        path::PathBuf,
        time::{Duration, Instant},
    };

    use celestina_app::pictures::Decoded;
    use celestina_paint::PixmapId;

    use super::*;

    fn id() -> ProgramId {
        ProgramId("a".to_owned())
    }

    fn covers(works: bool) -> Covers {
        Covers::with_loader(Loader::with_decode(1, move |_, size| {
            works.then(|| Decoded {
                rgba: vec![255; (size.0 * size.1 * 4) as usize],
                size,
            })
        }))
    }

    fn handle(size: (u32, u32)) -> Option<ImageHandle> {
        Some(ImageHandle {
            id: PixmapId(7),
            size,
        })
    }

    /// Frames until the loader has nothing left to decode. Each one asks first,
    /// as a view does: a slot nobody asks for is dropped after a few.
    fn settle(
        covers: &Covers,
        uploaded: &Cell<u32>,
        ask: impl Fn(),
    ) -> Result<(), Box<dyn std::error::Error>> {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
            ask();
            covers.images_with(
                |_, size| {
                    uploaded.set(uploaded.get() + 1);
                    handle(size)
                },
                |_| {},
            );
            if !covers.decoding() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Err("the cover never decoded".into())
    }

    #[test]
    fn a_cover_is_a_placeholder_until_it_decodes_then_a_picture(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let covers = covers(true);
        let path = PathBuf::from("/art/a.png");
        assert_eq!(covers.show(&id(), &path, (96.0, 144.0), 1.5), None);
        let uploaded = Cell::new(0);
        settle(&covers, &uploaded, || {
            covers.show(&id(), &path, (96.0, 144.0), 1.5);
        })?;
        let shown = covers.show(&id(), &path, (96.0, 144.0), 1.5);
        assert_eq!(shown, handle((144, 216)));
        assert_eq!(uploaded.get(), 1);
        Ok(())
    }

    #[test]
    fn a_new_size_keeps_showing_the_old_picture_until_it_decodes(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let covers = covers(true);
        let path = PathBuf::from("/art/a.png");
        covers.show(&id(), &path, (96.0, 144.0), 1.0);
        settle(&covers, &Cell::new(0), || {
            covers.show(&id(), &path, (96.0, 144.0), 1.0);
        })?;
        // A window being resized asks for a new size on every frame.
        let mut freed = Vec::new();
        for width in 97..130 {
            let shown = covers.show(&id(), &path, (width as f32, 144.0), 1.0);
            assert!(shown.is_some(), "placeholder at {width}");
            covers.images_with(|_, size| handle(size), |h| freed.push(h.size));
        }
        // A view keeps asking; a size nobody asks for is dropped.
        let until = Instant::now() + Duration::from_secs(5);
        while covers.show(&id(), &path, (129.0, 144.0), 1.0) != handle((129, 144)) {
            assert!(Instant::now() < until, "the last size never decoded");
            covers.images_with(|_, size| handle(size), |_| {});
            std::thread::sleep(Duration::from_millis(5));
        }
        // Another file is another picture: it does not borrow the old one.
        let other = PathBuf::from("/art/b.png");
        assert_eq!(covers.show(&id(), &other, (96.0, 144.0), 1.0), None);
        Ok(())
    }

    #[test]
    fn a_cover_that_cannot_be_decoded_stays_a_placeholder() -> Result<(), Box<dyn std::error::Error>>
    {
        let covers = covers(false);
        let path = PathBuf::from("/art/a.png");
        assert_eq!(covers.show(&id(), &path, (26.0, 36.0), 1.0), None);
        settle(&covers, &Cell::new(0), || {
            covers.show(&id(), &path, (26.0, 36.0), 1.0);
        })?;
        assert_eq!(covers.show(&id(), &path, (26.0, 36.0), 1.0), None);
        Ok(())
    }

    #[test]
    fn sizes_are_separate_pictures_and_unseen_ones_are_released(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let covers = covers(true);
        let path = PathBuf::from("/art/a.png");
        let both = || {
            covers.show(&id(), &path, (26.0, 36.0), 1.0);
            covers.show(&id(), &path, (96.0, 144.0), 1.0);
        };
        both();
        settle(&covers, &Cell::new(0), both)?;
        let small = covers.show(&id(), &path, (26.0, 36.0), 1.0);
        assert_eq!(small, handle((26, 36)));
        assert_eq!(
            covers.show(&id(), &path, (96.0, 144.0), 1.0),
            handle((96, 144))
        );
        // Only the small one stays in view.
        let mut freed = Vec::new();
        for _ in 0..=GRACE + 1 {
            covers.show(&id(), &path, (26.0, 36.0), 1.0);
            covers.images_with(|_, _| None, |h| freed.push(h.size));
        }
        assert_eq!(freed, [(96, 144)]);
        Ok(())
    }

    /// A solid RGBA PNG of `side` px: one stored deflate block.
    fn png(side: u32) -> Vec<u8> {
        fn crc(bytes: &[u8]) -> u32 {
            let mut crc = !0u32;
            for byte in bytes {
                crc ^= u32::from(*byte);
                for _ in 0..8 {
                    crc = (crc >> 1) ^ (0xEDB8_8320 & (!(crc & 1)).wrapping_add(1));
                }
            }
            !crc
        }
        fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
            out.extend((data.len() as u32).to_be_bytes());
            let mut body = kind.to_vec();
            body.extend(data);
            out.extend(&body);
            out.extend(crc(&body).to_be_bytes());
        }
        let mut raw = Vec::new();
        for _ in 0..side {
            raw.push(0);
            raw.extend(std::iter::repeat_n([200u8, 100, 50, 255], side as usize).flatten());
        }
        let (mut a, mut b) = (1u32, 0u32);
        for byte in &raw {
            a = (a + u32::from(*byte)) % 65521;
            b = (b + a) % 65521;
        }
        let mut z = vec![0x78, 0x01, 0x01];
        z.extend((raw.len() as u16).to_le_bytes());
        z.extend((!(raw.len() as u16)).to_le_bytes());
        z.extend(&raw);
        z.extend(((b << 16) | a).to_be_bytes());
        let mut ihdr = Vec::new();
        ihdr.extend(side.to_be_bytes());
        ihdr.extend(side.to_be_bytes());
        ihdr.extend([8, 6, 0, 0, 0]);
        let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
        chunk(&mut out, b"IHDR", &ihdr);
        chunk(&mut out, b"IDAT", &z);
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn a_small_exe_icon_keeps_its_own_size_and_is_drawn_at_most_twice_it(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("pirita-icon-{}", std::process::id()));
        std::fs::create_dir_all(&dir)?;
        let path = dir.join("icon.png");
        std::fs::write(&path, png(32))?;
        let covers = Covers::default();
        let side = icon_side((160.0, 240.0));
        assert!(covers.load(&id(), &path, (side, side), 1.0, true).is_none());
        let until = Instant::now() + Duration::from_secs(5);
        let mut shown = None;
        while shown.is_none() && Instant::now() < until {
            covers.images_with(|_, size| handle(size), |_| {});
            shown = covers.load(&id(), &path, (side, side), 1.0, true);
            std::thread::sleep(Duration::from_millis(5));
        }
        std::fs::remove_dir_all(&dir)?;
        let shown = shown.ok_or("the icon never decoded")?;
        assert_eq!(shown.size, (32, 32));
        assert_eq!(icon_draw_side((160.0, 240.0), shown.size, 1.0), 64.0);
        Ok(())
    }

    /// A program with no cover, its executable at `/games/a.exe` and an
    /// imported icon.
    fn coverless() -> Program {
        Program {
            id: id(),
            name: "a".to_owned(),
            exe: PathBuf::from("/games/a.exe"),
            cwd: None,
            args: String::new(),
            cover: None,
            cover_origin: None,
            icon: Some(PathBuf::from("/art/a.icon.png")),
            home: pirita_core::Home::Loose,
            settings: Default::default(),
            broken: false,
            native: false,
            hidden_in: Default::default(),
        }
    }

    /// The icon shown once the loader settles, and the files it was asked for;
    /// `exe` says whether the executable yields a picture.
    fn icon_of(exe: bool) -> Result<(Option<Art>, Vec<PathBuf>), Box<dyn std::error::Error>> {
        let asked = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&asked);
        let icons = Loader::with_decode(1, move |path, _| {
            if let Ok(mut seen) = seen.lock() {
                seen.push(path.to_path_buf());
            }
            let works = exe || path.extension().is_some_and(|ext| ext == "png");
            works.then(|| Decoded {
                rgba: vec![255; 4],
                size: (1, 1),
            })
        });
        let covers = Covers::with_loaders(Loader::new(1), icons);
        let program = coverless();
        let until = Instant::now() + Duration::from_secs(5);
        let mut shown = covers.of(&program, (160.0, 240.0), 1.0);
        while shown.is_none() && Instant::now() < until {
            covers.images_with(|_, size| handle(size), |_| {});
            shown = covers.of(&program, (160.0, 240.0), 1.0);
            std::thread::sleep(Duration::from_millis(5));
        }
        // Frames after it settled ask for nothing again.
        for _ in 0..=GRACE + 1 {
            covers.images_with(|_, size| handle(size), |_| {});
            covers.of(&program, (160.0, 240.0), 1.0);
        }
        let asked = asked.lock().map_err(|_| "poisoned")?.clone();
        Ok((shown, asked))
    }

    #[test]
    fn a_program_without_cover_shows_the_icon_of_its_executable(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (shown, asked) = icon_of(true)?;
        assert!(matches!(shown, Some(Art::Icon(_))));
        assert_eq!(asked, [PathBuf::from("/games/a.exe")]);
        Ok(())
    }

    #[test]
    fn an_executable_with_no_picture_leaves_the_imported_icon(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let (shown, asked) = icon_of(false)?;
        assert!(matches!(shown, Some(Art::Icon(_))));
        assert_eq!(
            asked,
            [
                PathBuf::from("/games/a.exe"),
                PathBuf::from("/art/a.icon.png")
            ]
        );
        Ok(())
    }

    #[test]
    fn a_picture_is_never_wider_than_the_painter_takes() {
        assert_eq!(pixels((4000.0, 10.0), 2.0), (MAX_SIDE, 20));
        assert_eq!(pixels((0.0, 0.0), 1.0), (1, 1));
    }
}
