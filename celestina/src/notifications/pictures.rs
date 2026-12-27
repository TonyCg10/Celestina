//! Which picture or icon each bus notification draws, chosen when a snapshot
//! arrives, and the textures of the pictures. In order: the message's picture
//! or themed name, the application's own, the icon of its desktop entry (the
//! `desktop-entry` hint, else the application's name); else none, and the card
//! draws the bell. The shell's own notices are left as they are.

use std::collections::{HashMap, HashSet};

use celestina_core::desktop_entry::DesktopEntry;
use celestina_paint::{IconKey, PixmapId};
use celestina_shell::{
    notification_picture::Pixels,
    notifications::{Image, Notification, Origin},
};

use crate::{island::pages::tray::Pixmaps, providers::notifications::NotificationsSnapshot};

/// The device size a themed name is looked up at.
const LOOKUP_PX: u32 = 64;
/// The most theme answers kept: the names are other programs' text.
const MAX_THEMED: usize = 256;

/// The uploaded pictures.
#[derive(Debug, Default)]
pub struct NoticePictures {
    held: HashMap<u32, (Pixels, PixmapId)>,
    /// Textures no notice uses any more, freed at the next snapshot: a card
    /// may still be fading out with one.
    retired: Vec<PixmapId>,
    /// The last snapshot as the server sent it, to dress again.
    raw: Option<NotificationsSnapshot>,
    /// Whether the icon theme has each name asked so far.
    themed: HashMap<String, bool>,
}

impl NoticePictures {
    /// Keeps the server's snapshot, before [`Self::dress`] rewrites it.
    pub fn keep(&mut self, snapshot: &NotificationsSnapshot) {
        self.raw = Some(snapshot.clone());
    }

    /// The kept snapshot dressed again: the painter now exists, or the
    /// desktop entries changed.
    pub fn redress(
        &mut self,
        index: &[DesktopEntry],
        pixmaps: &mut impl Pixmaps,
    ) -> Option<NotificationsSnapshot> {
        let mut snapshot = self.raw.clone()?;
        self.dress(&mut snapshot, index, pixmaps);
        Some(snapshot)
    }

    /// Forgets the theme's answers: an application was installed or removed.
    pub fn forget_names(&mut self) {
        self.themed.clear();
    }

    /// Whether the theme has `name`, asked once per name.
    fn has_theme(&mut self, name: &str, pixmaps: &impl Pixmaps) -> bool {
        if let Some(known) = self.themed.get(name) {
            return *known;
        }
        if self.themed.len() >= MAX_THEMED {
            self.themed.clear();
        }
        let known = pixmaps.has_theme_icon(name, LOOKUP_PX);
        self.themed.insert(name.to_owned(), known);
        known
    }

    /// Rewrites each bus notice's `image` to what it draws, uploading new
    /// pictures and letting go of those of notices that left the snapshot.
    pub fn dress(
        &mut self,
        snapshot: &mut NotificationsSnapshot,
        index: &[DesktopEntry],
        pixmaps: &mut impl Pixmaps,
    ) {
        for id in self.retired.drain(..) {
            pixmaps.release(id);
        }
        let mut used = HashSet::new();
        for notice in snapshot
            .toasts
            .iter_mut()
            .chain(&mut snapshot.live)
            .chain(&mut snapshot.history)
        {
            if notice.origin != Origin::Bus {
                continue;
            }
            notice.image = self.choose(notice, index, pixmaps);
            if let Some(Image::Texture(_)) = notice.image {
                used.insert(notice.id);
            }
        }
        let retired = &mut self.retired;
        self.held.retain(|id, (_, texture)| {
            let kept = used.contains(id);
            if !kept {
                retired.push(*texture);
            }
            kept
        });
    }

    fn choose(
        &mut self,
        notice: &Notification,
        index: &[DesktopEntry],
        pixmaps: &mut impl Pixmaps,
    ) -> Option<Image> {
        for candidate in [&notice.image, &notice.app_icon, &notice.last_picture] {
            match candidate {
                Some(Image::Pixels(pixels)) => {
                    if let Some(id) = self.texture(notice.id, pixels, pixmaps) {
                        return Some(Image::Texture(id.0));
                    }
                }
                Some(Image::Name(name)) if self.has_theme(name, pixmaps) => {
                    return candidate.clone();
                }
                _ => {}
            }
        }
        let by_hint = notice.desktop_entry.as_deref().and_then(|hint| {
            index.iter().find(|entry| {
                entry.id.eq_ignore_ascii_case(hint) || stem(entry).eq_ignore_ascii_case(hint)
            })
        });
        let by_name = || {
            let name = notice.app_name.as_str();
            index.iter().find(|entry| {
                stem(entry).eq_ignore_ascii_case(name) || entry.name.eq_ignore_ascii_case(name)
            })
        };
        match IconKey::desktop_icon(&by_hint.or_else(by_name)?.icon)? {
            IconKey::File(path) => Some(Image::File(path)),
            IconKey::Theme(name) => self.has_theme(&name, pixmaps).then_some(Image::Name(name)),
            IconKey::Semantic(_) | IconKey::Pixmap(_) => None,
        }
    }

    /// The texture of `pixels` for notice `id`, uploaded once.
    fn texture(
        &mut self,
        id: u32,
        pixels: &Pixels,
        pixmaps: &mut impl Pixmaps,
    ) -> Option<PixmapId> {
        if let Some((held, texture)) = self.held.get(&id) {
            if held == pixels {
                return Some(*texture);
            }
        }
        let argb: Vec<u8> = pixels
            .rgba()
            .chunks_exact(4)
            .flat_map(|p| [p[3], p[0], p[1], p[2]])
            .collect();
        let texture = pixmaps.upload(&argb, pixels.side(), pixels.side())?;
        if let Some((_, stale)) = self.held.insert(id, (pixels.clone(), texture)) {
            self.retired.push(stale);
        }
        Some(texture)
    }
}

/// The entry's id without its `.desktop`.
fn stem(entry: &DesktopEntry) -> &str {
    entry.id.strip_suffix(".desktop").unwrap_or(&entry.id)
}

#[cfg(test)]
mod tests {
    use celestina_shell::notifications::{Incoming, Notifications};

    use super::*;
    use crate::providers::notifications::snapshot;

    #[derive(Default)]
    struct Fake {
        next: u32,
        live: HashSet<PixmapId>,
        lookups: std::cell::Cell<u32>,
    }

    impl Pixmaps for Fake {
        fn upload(&mut self, _: &[u8], _: u32, _: u32) -> Option<PixmapId> {
            self.next += 1;
            self.live.insert(PixmapId(self.next));
            Some(PixmapId(self.next))
        }

        fn release(&mut self, id: PixmapId) {
            assert!(self.live.remove(&id), "released twice");
        }

        fn has_theme_icon(&self, name: &str, _: u32) -> bool {
            self.lookups.set(self.lookups.get() + 1);
            name == "themed"
        }
    }

    fn entry(id: &str, name: &str, icon: &str) -> DesktopEntry {
        DesktopEntry {
            id: id.to_owned(),
            name: name.to_owned(),
            icon: icon.to_owned(),
            ..DesktopEntry::default()
        }
    }

    fn drawn(incoming: Incoming) -> Option<Image> {
        let mut machine = Notifications::new();
        machine.post(&incoming, 0);
        let mut shot = snapshot(&machine);
        let index = [
            entry("org.mail.desktop", "Correo", "/usr/share/mail.png"),
            entry("chat.desktop", "Chat", "themed"),
        ];
        NoticePictures::default().dress(&mut shot, &index, &mut Fake::default());
        shot.live[0].image.clone()
    }

    fn pixels() -> Pixels {
        Pixels::from_rgba(&[1, 2, 3, 4], 1, 1).expect("pixels")
    }

    #[test]
    fn the_picture_wins_then_the_names_then_the_desktop_entry_then_nothing() {
        let all = Incoming {
            picture: Some(pixels()),
            app_icon: "themed".into(),
            ..Incoming::default()
        };
        assert_eq!(drawn(all), Some(Image::Texture(1)));
        let unknown_name = Incoming {
            image: Some("absent".into()),
            app_icon: "themed".into(),
            ..Incoming::default()
        };
        assert_eq!(drawn(unknown_name), Some(Image::Name("themed".into())));
        let by_hint = Incoming {
            app_name: "Chat".into(),
            desktop_entry: Some("org.mail".into()),
            ..Incoming::default()
        };
        assert_eq!(
            drawn(by_hint),
            Some(Image::File("/usr/share/mail.png".into()))
        );
        let by_name = Incoming {
            app_name: "chat".into(),
            app_icon: "/tmp/missing.svg".into(),
            ..Incoming::default()
        };
        assert_eq!(drawn(by_name), Some(Image::Name("themed".into())));
        let none = Incoming {
            app_name: "notify-send".into(),
            ..Incoming::default()
        };
        assert_eq!(drawn(none), None);
    }

    #[test]
    fn icon_data_is_drawn_only_when_nothing_above_it_can_be() {
        let last = |app_icon: &str| {
            drawn(Incoming {
                app_icon: app_icon.into(),
                last_picture: Some(pixels()),
                ..Incoming::default()
            })
        };
        assert_eq!(last("themed"), Some(Image::Name("themed".into())));
        assert_eq!(last("absent"), Some(Image::Texture(1)));
    }

    #[test]
    fn a_name_is_looked_up_once_until_the_entries_change() {
        let mut machine = Notifications::new();
        for _ in 0..3 {
            machine.post(
                &Incoming {
                    app_icon: "absent".into(),
                    ..Incoming::default()
                },
                0,
            );
        }
        let (mut store, mut host) = (NoticePictures::default(), Fake::default());
        store.dress(&mut snapshot(&machine), &[], &mut host);
        store.dress(&mut snapshot(&machine), &[], &mut host);
        assert_eq!(host.lookups.get(), 1);
        store.forget_names();
        store.dress(&mut snapshot(&machine), &[], &mut host);
        assert_eq!(host.lookups.get(), 2);
    }

    #[test]
    fn a_kept_snapshot_takes_the_icon_of_an_entry_that_arrives_later() {
        let mut machine = Notifications::new();
        machine.post(
            &Incoming {
                app_name: "Correo".into(),
                ..Incoming::default()
            },
            0,
        );
        let (mut store, mut host) = (NoticePictures::default(), Fake::default());
        assert!(store.redress(&[], &mut host).is_none(), "nothing kept");
        store.keep(&snapshot(&machine));
        let before = store.redress(&[], &mut host).expect("kept");
        assert_eq!(before.live[0].image, None);
        let index = [entry("org.mail.desktop", "Correo", "/usr/share/mail.png")];
        let after = store.redress(&index, &mut host).expect("kept");
        assert_eq!(
            after.live[0].image,
            Some(Image::File("/usr/share/mail.png".into()))
        );
    }

    #[test]
    fn a_texture_is_uploaded_once_and_freed_one_snapshot_after_its_notice_goes() {
        let mut machine = Notifications::new();
        machine.post(
            &Incoming {
                picture: Some(pixels()),
                ..Incoming::default()
            },
            0,
        );
        let (mut store, mut host) = (NoticePictures::default(), Fake::default());
        store.dress(&mut snapshot(&machine), &[], &mut host);
        store.dress(&mut snapshot(&machine), &[], &mut host);
        assert_eq!((host.next, host.live.len()), (1, 1));
        let mut empty = NotificationsSnapshot::default();
        store.dress(&mut empty, &[], &mut host);
        assert_eq!(host.live.len(), 1, "a card may still be fading");
        store.dress(&mut empty, &[], &mut host);
        assert!(host.live.is_empty());
    }
}
