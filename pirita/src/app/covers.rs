//! Covers: the pictures of programs the picture loader decodes at the size a
//! view shows them, the textures they become, and their release when no view
//! shows them any more.

use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{Hash, Hasher},
    path::Path,
    sync::Mutex,
    time::{Duration, Instant},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    pictures::Loader,
    worker::Delivery,
    ImageCx,
};
use pirita_core::{Program, ProgramId};

use super::Message;

/// What a cover shows: the program's cover, or its executable's icon,
/// small and centred, when it has no cover.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    Cover(ImageHandle),
    /// A cover that just arrived: it fades in.
    Fresh(ImageHandle),
    Icon(ImageHandle),
}

/// The side of an icon drawn on a cover of `logical` px.
pub fn icon_side(logical: (f32, f32)) -> f32 {
    super::ui::COVER_ICON.min(logical.0.min(logical.1) * 0.75)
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
    state: ThumbState,
    seen: u64,
}

struct Inner {
    loader: Loader,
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
        Covers::with_loader(Loader::new(DECODERS))
    }
}

fn key_of(id: &ProgramId, version: u32, path: &Path, px: (u32, u32)) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    id.0.hash(&mut hasher);
    version.hash(&mut hasher);
    // A new file under the same id is a new picture.
    path.hash(&mut hasher);
    px.hash(&mut hasher);
    hasher.finish()
}

fn pixels(logical: (f32, f32), scale: f32) -> (u32, u32) {
    let side = |length: f32| ((length * scale).ceil().max(1.0) as u32).min(MAX_SIDE);
    (side(logical.0), side(logical.1))
}

impl Covers {
    /// Covers decoded by `loader` (the tests' stand-in).
    pub fn with_loader(loader: Loader) -> Covers {
        Covers {
            inner: RefCell::new(Inner {
                loader,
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
    pub fn connect(&self, delivery: Delivery<Message>) {
        let delivery = Mutex::new(delivery);
        self.inner.borrow_mut().loader.set_wake(move || {
            if let Ok(post) = delivery.lock() {
                let _ = post(Message::CoverReady);
            }
        });
    }

    /// The picture of program `id` at `path`, shown `logical` px big on a
    /// screen of `scale`; `None` while it decodes or when it cannot, which a
    /// view draws as the placeholder. Asking starts the decode.
    pub fn show(
        &self,
        id: &ProgramId,
        path: &Path,
        logical: (f32, f32),
        scale: f32,
    ) -> Option<ImageHandle> {
        let px = pixels(logical, scale);
        let mut inner = self.inner.borrow_mut();
        let version = inner.versions.get(&id.0).copied().unwrap_or(0);
        let key = key_of(id, version, path, px);
        let epoch = inner.epoch;
        if let Some(slot) = inner.slots.get_mut(&key) {
            slot.seen = epoch;
            return match slot.state {
                ThumbState::Ready(handle) => Some(handle),
                ThumbState::Loading | ThumbState::Failed => None,
            };
        }
        inner.slots.insert(
            key,
            Slot {
                state: ThumbState::Loading,
                seen: epoch,
            },
        );
        inner.loader.request(key, path.to_path_buf(), px);
        None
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
        let path = program.icon.as_deref()?;
        let side = icon_side(logical);
        // Its own key: an icon and a cover of one size are two pictures.
        let id = ProgramId(format!("{}#icon", program.id.0));
        self.show(&id, path, (side, side), scale).map(Art::Icon)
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
        for (key, state) in inner.loader.poll_with(upload) {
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
        self.inner.borrow().loader.pending() > 0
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

    /// Frames until the loader has nothing left to decode.
    fn settle(covers: &Covers, uploaded: &Cell<u32>) -> Result<(), Box<dyn std::error::Error>> {
        let until = Instant::now() + Duration::from_secs(5);
        while Instant::now() < until {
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
        settle(&covers, &uploaded)?;
        let shown = covers.show(&id(), &path, (96.0, 144.0), 1.5);
        assert_eq!(shown, handle((144, 216)));
        assert_eq!(uploaded.get(), 1);
        Ok(())
    }

    #[test]
    fn a_cover_that_cannot_be_decoded_stays_a_placeholder() -> Result<(), Box<dyn std::error::Error>>
    {
        let covers = covers(false);
        let path = PathBuf::from("/art/a.png");
        assert_eq!(covers.show(&id(), &path, (26.0, 36.0), 1.0), None);
        settle(&covers, &Cell::new(0))?;
        assert_eq!(covers.show(&id(), &path, (26.0, 36.0), 1.0), None);
        Ok(())
    }

    #[test]
    fn sizes_are_separate_pictures_and_unseen_ones_are_released(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let covers = covers(true);
        let path = PathBuf::from("/art/a.png");
        covers.show(&id(), &path, (26.0, 36.0), 1.0);
        covers.show(&id(), &path, (96.0, 144.0), 1.0);
        settle(&covers, &Cell::new(0))?;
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

    #[test]
    fn a_picture_is_never_wider_than_the_painter_takes() {
        assert_eq!(pixels((4000.0, 10.0), 2.0), (MAX_SIDE, 20));
        assert_eq!(pixels((0.0, 0.0), 1.0), (1, 1));
    }
}
