//! What the tab preview asks of the interface: the tab under the pointer and whether something of
//! Berilo's keeps the card away.

use berilo_core::{Profile, TabId};
use celestina_ui::Key;

use super::{k_pin, k_tab, Ui};

impl Ui {
    /// The tab whose row, pin or tile has the pointer, and that control's key.
    pub fn hovered_tab(&self, profile: &Profile) -> Option<(TabId, Key)> {
        let hover = self.hover?;
        profile
            .pinned
            .iter()
            .chain(profile.spaces.iter().flat_map(|s| &s.tabs))
            .find_map(|tab| {
                let keys = [k_tab(tab.id), k_pin(tab.id)];
                keys.contains(&hover).then_some((tab.id, hover))
            })
    }

    /// Whether a press, a drag, a dialog or the finder keeps the card away.
    pub fn preview_off(&self) -> bool {
        self.press.is_some()
            || self.resize.is_some()
            || self.dialog.is_some()
            || self.profile_dialog.is_some()
            || self.finder_open()
            || self.safety.dim
    }
}
