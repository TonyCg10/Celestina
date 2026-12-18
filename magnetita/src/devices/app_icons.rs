//! The app picker's icons: asked of the daemon with the versions already
//! held, decoded on the worker, uploaded on the frame, and let go when the
//! picker closes.

use std::collections::HashMap;

use celestina_app::{controls::ImageHandle, ImageCx};
use celestina_image::{decode_png_icon, Icon};

use crate::source::Source;

/// The side an icon arrives at, and the most the window decodes.
const SIDE: u32 = 96;
/// Icons held at most; the list shows more apps than that only on a phone
/// with thousands, and the rest keep their initial.
const MAX_ICONS: usize = 1024;

/// One icon decoded on the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fetched {
    pub package: String,
    pub version: u64,
    pub icon: Icon,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held {
    version: u64,
    handle: ImageHandle,
}

/// The icons of one open picker.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Icons {
    held: HashMap<String, Held>,
    /// Decoded, waiting for the frame that uploads them.
    arrived: Vec<Fetched>,
    /// A read is out; its answer or a change then reads again.
    pub reading: bool,
    /// A change came while a read was out.
    pub again: bool,
}

impl Icons {
    /// The version held for each of `packages`, 0 for none: what the daemon
    /// is told so it answers only with what is new.
    pub fn known<'a>(&self, packages: impl Iterator<Item = &'a str>) -> HashMap<String, u64> {
        packages
            .map(|package| {
                let version = self.held.get(package).map_or(0, |held| held.version);
                (package.to_owned(), version)
            })
            .collect()
    }

    /// The packages whose icons are decoded and wait for a frame.
    pub fn waiting(&self) -> Vec<&str> {
        self.arrived.iter().map(|f| f.package.as_str()).collect()
    }

    /// The icon of `package`, if it arrived.
    pub fn handle(&self, package: &str) -> Option<ImageHandle> {
        self.held.get(package).map(|held| held.handle)
    }

    /// A read's answer: the icons wait for the next frame.
    pub fn arrive(&mut self, fetched: Vec<Fetched>) -> bool {
        self.reading = false;
        let room = MAX_ICONS.saturating_sub(self.held.len() + self.arrived.len());
        let any = !fetched.is_empty() && room > 0;
        self.arrived.extend(fetched.into_iter().take(room));
        any
    }

    /// Uploads what arrived, giving back the pictures it replaces.
    pub fn upload(&mut self, cx: &mut ImageCx<'_>) {
        for fetched in self.arrived.drain(..) {
            let size = (fetched.icon.width, fetched.icon.height);
            let Some(handle) = cx.upload(&fetched.icon.rgba, size) else {
                continue;
            };
            let held = Held {
                version: fetched.version,
                handle,
            };
            if let Some(old) = self.held.insert(fetched.package, held) {
                cx.release(old.handle);
            }
        }
    }

    /// Every uploaded picture, for the page to release: the picker closed.
    pub fn take_handles(&mut self) -> Vec<ImageHandle> {
        self.arrived.clear();
        self.held.drain().map(|(_, held)| held.handle).collect()
    }
}

/// The worker's job: asks for what is newer than `known` and decodes it.
/// A PNG that does not decode within the icon's bounds is left out, so one
/// bad icon costs only its own initial.
pub fn fetch(source: &dyn Source, known: &HashMap<String, u64>) -> Result<Vec<Fetched>, String> {
    Ok(source
        .app_icons(known)?
        .into_iter()
        .filter_map(|(package, version, png)| {
            let icon = decode_png_icon(&png, SIDE).ok()?;
            Some(Fetched {
                package,
                version,
                icon,
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{copy, fake::FakeSource};

    fn known_of(icons: &Icons) -> HashMap<String, u64> {
        icons.known(copy::fake::APPS.iter().map(|(_, package)| *package))
    }

    #[test]
    fn the_script_gives_some_apps_an_icon_and_a_read_asks_only_for_news() {
        let fake = FakeSource::new();
        let mut icons = Icons::default();
        let known = known_of(&icons);
        assert_eq!(known.len(), copy::fake::APPS.len());
        assert!(known.values().all(|version| *version == 0));
        let fetched = fetch(&fake, &known).unwrap_or_default();
        // Seven have one; the rest, the long name among them, keep an initial.
        assert_eq!(fetched.len(), 7);
        assert!(fetched
            .iter()
            .all(|f| (f.icon.width, f.icon.height) == (96, 96)));
        assert!(!fetched.iter().any(|f| f.package == "org.example.gestor"));
        icons.reading = true;
        assert!(icons.arrive(fetched));
        assert!(!icons.reading);
        assert_eq!(icons.waiting().len(), 7);
        // What the daemon already sent at the version held is not sent again.
        let held: HashMap<String, u64> = known
            .keys()
            .map(|package| (package.clone(), crate::fake::ICON_VERSION))
            .collect();
        assert!(fetch(&fake, &held).unwrap_or_default().is_empty());
    }

    #[test]
    fn a_picker_holds_a_bounded_number_of_icons() {
        let mut icons = Icons::default();
        let one = |n: usize| Fetched {
            package: format!("a.b{n}"),
            version: 1,
            icon: Icon {
                rgba: vec![0; 4],
                width: 1,
                height: 1,
            },
        };
        icons.arrive((0..MAX_ICONS + 50).map(one).collect());
        assert_eq!(icons.waiting().len(), MAX_ICONS);
        assert!(!icons.arrive(vec![one(MAX_ICONS + 60)]));
        assert!(icons.take_handles().is_empty());
        assert!(icons.waiting().is_empty());
    }
}
