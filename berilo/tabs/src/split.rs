//! Split: two live tabs side by side, one of them focused.

use berilo_core::{Profile, TabId};

use super::{lifecycle::find_mut, Lifecycle, TabsError};
use berilo_engine::Engine;

/// The pair on screen and which side has the keyboard and the address bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Split {
    pub left: TabId,
    pub right: TabId,
    pub focused: TabId,
}

impl Lifecycle {
    pub fn split(&self) -> Option<Split> {
        self.split
    }

    /// Shows `left` and `right` together, focus on `left`; both rows of the
    /// model point at each other and the sidebar shows one row.
    pub fn start_split<E: Engine>(
        &mut self,
        engine: &mut E,
        profile: &mut Profile,
        left: TabId,
        right: TabId,
        now: u64,
    ) -> Result<(), TabsError> {
        if left == right {
            return Err(TabsError::SameTab);
        }
        for id in [left, right] {
            find_mut(profile, id).ok_or(TabsError::NoTab(id))?;
        }
        self.end_split(profile);
        for (id, partner) in [(left, right), (right, left)] {
            if let Some(tab) = find_mut(profile, id) {
                tab.split_partner = Some(partner);
            }
        }
        self.split = Some(Split {
            left,
            right,
            focused: left,
        });
        self.show(engine, profile, &[left, right], now)
    }

    /// Moves focus to `tab` if it is one side of the split.
    pub fn focus_split(&mut self, tab: TabId) {
        if let Some(split) = &mut self.split {
            if tab == split.left || tab == split.right {
                split.focused = tab;
            }
        }
    }

    /// Ends the split; both tabs stay, the views stay as they are.
    pub fn end_split(&mut self, profile: &mut Profile) {
        if let Some(split) = self.split.take() {
            for id in [split.left, split.right] {
                if let Some(tab) = find_mut(profile, id) {
                    tab.split_partner = None;
                }
            }
        }
    }

    /// The URL the address bar shows: the focused side of a split, else the
    /// one shown tab.
    pub fn address_url<'a>(&self, profile: &'a Profile) -> Option<&'a str> {
        let id = match self.split {
            Some(split) => split.focused,
            None => *self.shown.first()?,
        };
        super::lifecycle::find(profile, id).map(|tab| tab.url.as_str())
    }
}
