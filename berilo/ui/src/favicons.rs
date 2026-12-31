//! Tab favicons: the page icons the engine decoded, uploaded at the next frame and kept per tab while it lives, and the icon a tab row, pin or rail tile draws.

use std::{collections::HashMap, sync::Arc};

use berilo_core::{Profile, ProfileId, Tab, TabId};
use berilo_session_io::icons::{host_of, IconCache};
use celestina_app::controls::ImageHandle;
use celestina_paint::Role;
use celestina_ui::{view, View};

use super::{glyph, Key, Ui, ICON_SIZE};

/// The favicons shown, and the ones that arrived since the last frame.
#[derive(Debug, Default)]
pub struct Favicons {
    shown: HashMap<TabId, ImageHandle>,
    arrived: Vec<(TabId, Vec<u8>, (u32, u32))>,
    /// Handles dropped since the last upload, released there.
    dropped: Vec<ImageHandle>,
    /// The icons by host, of the profile `owner` only.
    cache: IconCache,
    owner: Option<ProfileId>,
    /// The cached icons uploaded, with the pixels each was made from.
    hosts: HashMap<String, (ImageHandle, Arc<[u8]>)>,
}

impl Favicons {
    /// A page's icon for `tab`; a later one replaces it.
    pub fn arrived(&mut self, tab: TabId, rgba: Vec<u8>, size: (u32, u32)) {
        self.arrived.push((tab, rgba, size));
    }

    /// `tab`'s page has no icon any more: the globe again.
    pub fn forget(&mut self, tab: TabId) {
        self.arrived.retain(|(t, ..)| *t != tab);
        self.dropped.extend(self.shown.remove(&tab));
    }

    /// The host cache becomes `profile`'s, empty when it was another's.
    fn own(&mut self, profile: &ProfileId) {
        if self.owner.as_ref() != Some(profile) {
            self.dropped
                .extend(self.hosts.drain().map(|(_, (image, _))| image));
            self.cache = IconCache::default();
            self.owner = Some(profile.clone());
        }
    }

    /// `profile`'s cache as read from its file, under what arrived since.
    pub fn load_cache(&mut self, profile: &ProfileId, mut saved: IconCache) {
        self.own(profile);
        saved.extend(std::mem::take(&mut self.cache));
        self.cache = saved;
    }

    /// The cache another window of the same profile holds.
    pub fn share_cache(&mut self, other: &Favicons) {
        if let Some(owner) = &other.owner {
            self.load_cache(owner, other.cache.clone());
        }
    }

    /// Keeps a page's icon for its host; the host when the file needs it.
    pub fn remember(
        &mut self,
        profile: &ProfileId,
        url: &str,
        rgba: &[u8],
        size: (u32, u32),
    ) -> Option<String> {
        let host = host_of(url)?;
        self.own(profile);
        self.cache.put(host, rgba, size).then(|| host.to_owned())
    }

    /// Uploads the cached icons that `profile`'s tabs without their own need,
    /// and gives back those no tab needs any more.
    pub fn upload_hosts(
        &mut self,
        profile: &Profile,
        mut upload: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<ImageHandle> {
        let mut wanted = HashMap::new();
        if self.owner.as_ref() == Some(&profile.id) {
            let tabs = profile
                .pinned
                .iter()
                .chain(profile.spaces.iter().flat_map(|s| &s.tabs));
            for tab in tabs.filter(|t| !self.shown.contains_key(&t.id)) {
                let Some(host) = host_of(&tab.url) else {
                    continue;
                };
                if let Some(icon) = self.cache.get(host) {
                    wanted.insert(host, icon);
                }
            }
        }
        let mut released = Vec::new();
        self.hosts.retain(|host, (image, rgba)| {
            let keep = wanted
                .get(host.as_str())
                .is_some_and(|icon| Arc::ptr_eq(&icon.rgba, rgba));
            if !keep {
                released.push(*image);
            }
            keep
        });
        for (host, icon) in wanted {
            if !self.hosts.contains_key(host) {
                if let Some(image) = upload(&icon.rgba, icon.size) {
                    let kept = (image, Arc::clone(&icon.rgba));
                    self.hosts.insert(host.to_owned(), kept);
                }
            }
        }
        released
    }

    /// Every tab icon goes: the window shows `profile`, another one.
    pub fn clear(&mut self, profile: &ProfileId) {
        self.own(profile);
        self.arrived.clear();
        self.dropped
            .extend(self.shown.drain().map(|(_, image)| image));
    }

    pub fn of(&self, tab: TabId) -> Option<ImageHandle> {
        self.shown.get(&tab).copied()
    }

    /// The tab's own icon, else the one kept for its page's host.
    fn shown_for(&self, tab: &Tab) -> Option<ImageHandle> {
        self.of(tab.id).or_else(|| {
            host_of(&tab.url)
                .and_then(|host| self.hosts.get(host))
                .map(|(image, _)| *image)
        })
    }

    /// Uploads what arrived through `upload` and gives back the handles to
    /// release: the replaced ones and those of tabs `live` no longer holds.
    pub fn upload(
        &mut self,
        live: impl Fn(TabId) -> bool,
        mut upload: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<ImageHandle> {
        let mut released = std::mem::take(&mut self.dropped);
        for (tab, rgba, size) in std::mem::take(&mut self.arrived) {
            if !live(tab) {
                continue;
            }
            if let Some(image) = upload(&rgba, size) {
                released.extend(self.shown.insert(tab, image));
            }
        }
        self.shown.retain(|tab, image| {
            let keep = live(*tab);
            if !keep {
                released.push(*image);
            }
            keep
        });
        released
    }
}

/// A favicon in a tab row (preview: 16 px, 4 px corner).
pub const ROW_FAVICON: f32 = 16.0;
/// A favicon in a pin or a rail tile (preview: 20 px, 5 px corner).
pub const TILE_FAVICON: f32 = 20.0;

/// A tab's icon: its page's favicon (or its host's cached one), `side` px
/// with the preview's corner (a quarter of the side), else the home glyph for
/// a blank tab and the globe for any other.
pub fn tab_icon(ui: &Ui, key: Key, tab: &Tab, side: f32) -> View {
    // Home keeps no page icon: the one of the page before it may linger.
    if super::home::is_blank_url(&tab.url) {
        return glyph(key, "go-home", ICON_SIZE, Role::TextLo);
    }
    match ui.favicons.shown_for(tab) {
        Some(icon) => view::picture(key, icon.id, icon.size, side / 4.0).size(side, side),
        None => glyph(key, "globe", ICON_SIZE, Role::TextLo),
    }
}
