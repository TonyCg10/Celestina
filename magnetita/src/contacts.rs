//! The phone's contacts: the index pages read names from, the photos decoded
//! for avatars, and the avatar view (photo, initials or a glyph).

use std::{
    collections::{hash_map::DefaultHasher, HashMap, HashSet},
    hash::{Hash, Hasher},
    io::Write,
    os::unix::fs::OpenOptionsExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
};

use celestina_app::{
    controls::{ImageHandle, ThumbState},
    pictures::{decode_file, Decoded, Loader},
    ImageCx, View, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key};
use magnetita_client::messages::{Contact, ContactIndex};
use taffy::{AlignItems, JustifyContent};

use crate::{app::Message, app::Workers, look::style};

/// The side of an avatar. Token candidate.
pub const AVATAR: f32 = 36.0;
/// Photos are decoded at this size: sharp on a scaled screen.
const PHOTO_PX: (u32, u32) = (96, 96);
/// Photos asked for at most; the rest show initials.
const MAX_PHOTOS: usize = 256;

type Jobs = Arc<Mutex<HashMap<u64, Vec<u8>>>>;

/// A contact's photo bytes keyed by themselves: the same face is decoded once.
fn photo_key(bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    hasher.finish()
}

/// The contacts, their photos and the pictures decoded from them.
#[derive(Default)]
pub struct Contacts {
    index: ContactIndex,
    loader: Option<Loader>,
    /// The bytes a decoder thread reads, by photo key.
    jobs: Jobs,
    asked: HashSet<u64>,
    ready: HashMap<u64, ImageHandle>,
    /// Textures to give back at the next frame.
    stale: Vec<ImageHandle>,
    /// A read of the index is out: another waits for it.
    reading: bool,
}

/// What a page posts when a read of the contacts of a device ends.
pub type ContactsRead = (String, Result<ContactIndex, String>);

/// What a finished read did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrival {
    /// The index of the current device changed hands: rebuild the rows.
    Changed,
    Unchanged,
    /// The read was of another device, and a read for the current one may
    /// have been skipped while it was out: the page reads again.
    Stale,
}

impl Contacts {
    /// The index, for naming rows.
    pub fn index(&self) -> &ContactIndex {
        &self.index
    }

    /// The contact whose number is `address`.
    pub fn lookup(&self, address: &str) -> Option<&Contact> {
        self.index.lookup(address)
    }

    /// Reads the index of `device` on a worker, unless a read is out.
    pub fn read(
        &mut self,
        device: Option<&str>,
        workers: &Workers,
        done: fn(ContactsRead) -> Message,
    ) {
        let Some(device) = device.map(str::to_owned) else {
            return;
        };
        if self.reading {
            return;
        }
        self.reading = workers.spawn(
            move |source| {
                let read = source.contacts(&device);
                (device, read)
            },
            done,
        );
    }

    /// Whether the index holds nothing yet.
    pub fn is_empty(&self) -> bool {
        self.index == ContactIndex::default()
    }

    /// Takes a finished read of `current`'s contacts or of another device's.
    pub fn arrived(&mut self, (device, read): ContactsRead, current: Option<&str>) -> Arrival {
        self.reading = false;
        if current != Some(device.as_str()) {
            return if current.is_some() {
                Arrival::Stale
            } else {
                Arrival::Unchanged
            };
        }
        match read {
            Ok(index) => {
                self.replace(index);
                Arrival::Changed
            }
            Err(error) => {
                eprintln!("magnetita: contacts unavailable: {error}");
                Arrival::Unchanged
            }
        }
    }

    /// Replaces the index: the photos of the old one are let go.
    pub fn replace(&mut self, index: ContactIndex) {
        if index == self.index {
            return;
        }
        self.index = index;
        self.asked.clear();
        self.jobs
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        self.stale
            .extend(self.ready.drain().map(|(_, handle)| handle));
        if let Some(loader) = &mut self.loader {
            loader.cancel_all();
        }
    }

    /// Asks for the photos of the contacts behind `addresses` that are not
    /// decoded yet; `wake` is what the loop gets when one is ready.
    pub fn want<'a>(
        &mut self,
        addresses: impl IntoIterator<Item = &'a str>,
        wake: fn() -> Message,
        workers: &Workers,
    ) {
        for address in addresses {
            if self.asked.len() >= MAX_PHOTOS {
                return;
            }
            let Some(bytes) = self.index.lookup(address).and_then(|c| c.photo.as_ref()) else {
                continue;
            };
            let key = photo_key(bytes);
            if !self.asked.insert(key) {
                continue;
            }
            self.jobs
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .insert(key, bytes.clone());
            let loader = self.loader.get_or_insert_with(|| {
                let jobs = Arc::clone(&self.jobs);
                let mut loader =
                    Loader::with_decode(1, move |path, px| decode_job(&jobs, path, px));
                if let Some(delivery) = workers.delivery() {
                    let delivery = Mutex::new(delivery);
                    loader.set_wake(move || {
                        if let Ok(post) = delivery.lock() {
                            let _ = post(wake());
                        }
                    });
                }
                loader
            });
            loader.request(key, PathBuf::from(key.to_string()), PHOTO_PX);
        }
    }

    /// The decoded photo of the contact behind `address`, if it is ready.
    pub fn photo(&self, address: &str) -> Option<ImageHandle> {
        let bytes = self.index.lookup(address)?.photo.as_ref()?;
        self.ready.get(&photo_key(bytes)).copied()
    }

    /// The start of a frame: gives back what is let go and uploads what is
    /// decoded.
    pub fn images(&mut self, cx: &mut ImageCx<'_>) {
        for stale in self.stale.drain(..) {
            cx.release(stale);
        }
        let Some(loader) = &mut self.loader else {
            return;
        };
        for (key, state) in loader.poll(cx) {
            if let ThumbState::Ready(handle) = state {
                if let Some(old) = self.ready.insert(key, handle) {
                    cx.release(old);
                }
            }
        }
    }
}

/// Decodes the photo whose key is the file name of `path`. The decoder reads
/// files, so the bytes go through a private file that is gone after the decode.
fn decode_job(jobs: &Jobs, path: &Path, px: (u32, u32)) -> Option<Decoded> {
    let key: u64 = path.file_name()?.to_str()?.parse().ok()?;
    let bytes = jobs
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(&key)
        .cloned()?;
    let dir = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    let file = dir.join(format!("magnetita-photo-{}-{key}.jpg", std::process::id()));
    let _ = std::fs::remove_file(&file);
    let written = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&file)
        .and_then(|mut out| out.write_all(&bytes));
    let decoded = written.ok().and_then(|()| decode_file(&file, px));
    let _ = std::fs::remove_file(&file);
    decoded
}

/// What an avatar shows.
pub enum Face {
    Photo(ImageHandle),
    Initials(String),
    /// A glyph in `Role` on the control fill.
    Glyph(&'static str, Role),
}

/// A round avatar keyed `key`; `at` numbers its inner nodes.
pub fn avatar(key: Key, at: u64, face: Face, cx: &ViewCx<'_>) -> View {
    let mut disc = view::row(key).size(AVATAR, AVATAR).radius(AVATAR / 2.0);
    disc.style.align_items = AlignItems::CENTER;
    disc.style.justify_content = JustifyContent::CENTER;
    disc.style.flex_shrink = 0.0;
    match face {
        Face::Photo(handle) => disc.clip().child(
            view::picture(
                Key::indexed("magnetita-avatar-photo", at),
                handle.id,
                handle.size,
                AVATAR / 2.0,
            )
            .size(AVATAR, AVATAR),
        ),
        Face::Initials(text) => disc.fill(Role::AccentSoft).child(view::text(
            Key::indexed("magnetita-avatar-initials", at),
            &text,
            style(
                cx.theme.type_scale.caption,
                Weight::Semibold,
                Role::AccentLink,
            ),
        )),
        Face::Glyph(name, role) => disc.fill(Role::ControlFill).child(
            view::icon(Key::indexed("magnetita-avatar-glyph", at), name, icon::SM).tint(role),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_photo_is_decoded_through_a_private_file_and_left_nothing_behind() {
        let index = ContactIndex::from_vcards(&crate::fake::vcards());
        let bytes = index
            .lookup("+14165550101")
            .and_then(|c| c.photo.clone())
            .unwrap_or_default();
        assert!(!bytes.is_empty());
        let key = photo_key(&bytes);
        let jobs: Jobs = Arc::default();
        jobs.lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key, bytes);
        let decoded = decode_job(&jobs, Path::new(&key.to_string()), PHOTO_PX);
        assert_eq!(decoded.map(|d| d.size), Some(PHOTO_PX));
        // A key nobody asked for is no job.
        assert!(decode_job(&jobs, Path::new("7"), PHOTO_PX).is_none());
        assert!(decode_job(&jobs, Path::new("not-a-key"), PHOTO_PX).is_none());
    }

    #[test]
    fn a_read_of_the_old_device_asks_for_the_new_ones() {
        let mut contacts = Contacts {
            reading: true,
            ..Contacts::default()
        };
        let read = ("old".to_owned(), Ok(ContactIndex::default()));
        assert_eq!(contacts.arrived(read, Some("new")), Arrival::Stale);
        assert!(!contacts.reading, "the next read may start");
        let read = ("new".to_owned(), Ok(ContactIndex::default()));
        assert_eq!(contacts.arrived(read, Some("new")), Arrival::Changed);
        let read = ("new".to_owned(), Ok(ContactIndex::default()));
        assert_eq!(contacts.arrived(read, None), Arrival::Unchanged);
    }

    #[test]
    fn the_same_face_has_the_same_key() {
        assert_eq!(photo_key(b"abc"), photo_key(b"abc"));
        assert_ne!(photo_key(b"abc"), photo_key(b"abd"));
    }
}
