//! Tab favicons: the page icons the engine decoded, uploaded at the next frame and kept per tab while it lives, and the icon a tab row, pin or rail tile draws.

use std::collections::HashMap;

use berilo_core::TabId;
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

    /// Every icon goes: the window shows another profile.
    pub fn clear(&mut self) {
        self.arrived.clear();
        self.dropped
            .extend(self.shown.drain().map(|(_, image)| image));
    }

    pub fn of(&self, tab: TabId) -> Option<ImageHandle> {
        self.shown.get(&tab).copied()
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

/// A tab's icon: its page's favicon, `side` px with the preview's corner
/// (a quarter of the side), or while it has none the home glyph for a
/// `blank` tab and the globe for any other.
pub fn tab_icon(ui: &Ui, key: Key, tab: TabId, blank: bool, side: f32) -> View {
    // Home keeps no page icon: the one of the page before it may linger.
    if blank {
        return glyph(key, "go-home", ICON_SIZE, Role::TextLo);
    }
    match ui.favicons.of(tab) {
        Some(icon) => view::picture(key, icon.id, icon.size, side / 4.0).size(side, side),
        None => glyph(key, "globe", ICON_SIZE, Role::TextLo),
    }
}
