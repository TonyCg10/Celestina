//! A profile: its identity, spaces, pinned tabs and settings.

use serde::{Deserialize, Serialize};

use crate::{
    space::{Space, SpaceId},
    tab::{Tab, TabId},
};

/// A profile's slug (`trabajo`, `personal`, user-made).
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ProfileId(pub String);

/// Most spaces and tabs a restored profile keeps (threat model 8.2).
pub const MAX_SPACES: usize = 100;
pub const MAX_TABS: usize = 5000;

/// Minutes of inactivity before a tab sleeps.
pub const DEFAULT_SLEEP_MINUTES: u32 = 30;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub search_engine: String,
    #[serde(default = "default_sleep")]
    pub sleep_minutes: u32,
    /// `None` asks on every download.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub download_folder: Option<String>,
    /// The person switched this profile's packages off. Absent in older files,
    /// whose unread `packages_enabled = false` stays in `extra`: they ran.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub packages_off: bool,
    /// Hosts the user removed from the start page.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub home_hidden: Vec<String>,
    /// The start page shows the search field alone, no sites.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hide_home_sites: bool,
    /// Keys this build does not know, written back untouched.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

fn default_sleep() -> u32 {
    DEFAULT_SLEEP_MINUTES
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            search_engine: String::new(),
            sleep_minutes: DEFAULT_SLEEP_MINUTES,
            download_folder: None,
            packages_off: false,
            home_hidden: Vec::new(),
            hide_home_sites: false,
            extra: serde_json::Map::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: ProfileId,
    pub name: String,
    #[serde(default)]
    pub colour: String,
    /// Folder of the profile's data, relative to Berilo's data directory.
    #[serde(default)]
    pub data_dir: String,
    #[serde(default)]
    pub spaces: Vec<Space>,
    #[serde(default)]
    pub pinned: Vec<Tab>,
    #[serde(default)]
    pub settings: Settings,
    /// Keys this build does not know, written back untouched.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Profile {
    pub fn new(id: ProfileId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            colour: String::new(),
            data_dir: String::new(),
            spaces: Vec::new(),
            pinned: Vec::new(),
            settings: Settings::default(),
            extra: serde_json::Map::new(),
        }
    }
}

/// Where a tab lives, for moves and removals.
enum Slot {
    Pinned(usize),
    Space(usize, usize),
}

impl Profile {
    fn slot_of(&self, id: TabId) -> Option<Slot> {
        if let Some(at) = self.pinned.iter().position(|t| t.id == id) {
            return Some(Slot::Pinned(at));
        }
        self.spaces.iter().enumerate().find_map(|(s, space)| {
            space
                .tabs
                .iter()
                .position(|t| t.id == id)
                .map(|t| Slot::Space(s, t))
        })
    }

    fn tab_count(&self) -> usize {
        self.pinned.len() + self.spaces.iter().map(|s| s.tabs.len()).sum::<usize>()
    }

    pub fn tab(&self, id: TabId) -> Option<&Tab> {
        match self.slot_of(id)? {
            Slot::Pinned(at) => self.pinned.get(at),
            Slot::Space(s, t) => self.spaces.get(s)?.tabs.get(t),
        }
    }

    pub fn space(&self, id: SpaceId) -> Option<&Space> {
        self.spaces.iter().find(|s| s.id == id)
    }

    /// The space holding `id`; `None` for a pinned or unknown tab.
    pub fn space_of(&self, id: TabId) -> Option<SpaceId> {
        match self.slot_of(id)? {
            Slot::Pinned(_) => None,
            Slot::Space(s, _) => self.spaces.get(s).map(|space| space.id),
        }
    }

    pub fn next_tab_id(&self) -> TabId {
        let top = self
            .pinned
            .iter()
            .chain(self.spaces.iter().flat_map(|s| &s.tabs));
        TabId(top.map(|t| t.id.0).max().map_or(1, |n| n + 1))
    }

    pub fn next_space_id(&self) -> SpaceId {
        SpaceId(
            self.spaces
                .iter()
                .map(|s| s.id.0)
                .max()
                .map_or(1, |n| n + 1),
        )
    }

    /// Takes the tab out of the profile; a split partner pointing at it is
    /// freed.
    pub fn remove_tab(&mut self, id: TabId) -> Option<Tab> {
        let tab = match self.slot_of(id)? {
            Slot::Pinned(at) => self.pinned.remove(at),
            Slot::Space(s, t) => self.spaces.get_mut(s)?.tabs.remove(t),
        };
        for other in self
            .pinned
            .iter_mut()
            .chain(self.spaces.iter_mut().flat_map(|s| &mut s.tabs))
        {
            if other.split_partner == Some(id) {
                other.split_partner = None;
            }
        }
        Some(tab)
    }

    /// Puts the tab at index `at` (clamped) of space `to`, from wherever it
    /// was: another space, the pinned row, or the same space (a reorder).
    pub fn move_tab(&mut self, id: TabId, to: SpaceId, at: usize) -> bool {
        if self.space(to).is_none() {
            return false;
        }
        let Some(tab) = self.remove_tab(id) else {
            return false;
        };
        let Some(space) = self.spaces.iter_mut().find(|s| s.id == to) else {
            return false;
        };
        let at = at.min(space.tabs.len());
        space.tabs.insert(at, tab);
        true
    }

    /// Moves a space tab to the end of the pinned row (the profile's, so
    /// every space shows it). False when it is not in a space.
    pub fn pin_tab(&mut self, id: TabId) -> bool {
        if self.space_of(id).is_none() {
            return false;
        }
        match self.remove_tab(id) {
            Some(tab) => {
                self.pinned.push(tab);
                true
            }
            None => false,
        }
    }

    /// Takes a pinned tab out of the row, to the end of space `to`.
    pub fn unpin_tab(&mut self, id: TabId, to: SpaceId) -> bool {
        if !self.pinned.iter().any(|t| t.id == id) {
            return false;
        }
        self.move_tab(id, to, usize::MAX)
    }

    /// A sleeping copy of the tab right after it (or at the end of the pinned
    /// row); `None` at the tab cap or for an unknown tab.
    pub fn duplicate_tab(&mut self, id: TabId) -> Option<TabId> {
        if self.tab_count() >= MAX_TABS {
            return None;
        }
        let new = self.next_tab_id();
        let mut copy = self.tab(id)?.clone();
        copy.id = new;
        copy.state = crate::tab::TabState::Sleeping;
        copy.split_partner = None;
        copy.audio = false;
        match self.slot_of(id)? {
            Slot::Pinned(at) => self.pinned.insert(at + 1, copy),
            Slot::Space(s, t) => self.spaces.get_mut(s)?.tabs.insert(t + 1, copy),
        }
        Some(new)
    }

    /// Moves a space to index `to` (clamped) of the order.
    pub fn move_space(&mut self, id: SpaceId, to: usize) -> bool {
        let Some(from) = self.spaces.iter().position(|s| s.id == id) else {
            return false;
        };
        let space = self.spaces.remove(from);
        self.spaces.insert(to.min(self.spaces.len()), space);
        true
    }

    /// Removes the space with its tabs.
    pub fn remove_space(&mut self, id: SpaceId) -> Option<Space> {
        let at = self.spaces.iter().position(|s| s.id == id)?;
        let space = self.spaces.remove(at);
        for other in self
            .pinned
            .iter_mut()
            .chain(self.spaces.iter_mut().flat_map(|s| &mut s.tabs))
        {
            if other
                .split_partner
                .is_some_and(|p| space.tabs.iter().any(|t| t.id == p))
            {
                other.split_partner = None;
            }
        }
        Some(space)
    }

    /// An empty space at the end; `None` at the spaces cap.
    pub fn add_space(
        &mut self,
        name: impl Into<String>,
        icon: impl Into<String>,
    ) -> Option<SpaceId> {
        if self.spaces.len() >= MAX_SPACES {
            return None;
        }
        let id = self.next_space_id();
        let mut space = Space::new(id, name);
        space.icon = icon.into();
        self.spaces.push(space);
        Some(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn profile() -> Profile {
        let mut p = Profile::new(ProfileId("p".into()), "P");
        for s in 1..=2u64 {
            let mut space = Space::new(SpaceId(s), format!("s{s}"));
            for t in 0..3u64 {
                space
                    .tabs
                    .push(Tab::new(TabId(s * 10 + t), "https://a.example/"));
            }
            p.spaces.push(space);
        }
        p.pinned.push(Tab::new(TabId(1), "https://pin.example/"));
        p
    }

    fn ids(p: &Profile, space: usize) -> Vec<u64> {
        p.spaces[space].tabs.iter().map(|t| t.id.0).collect()
    }

    #[test]
    fn move_tab_reorders_and_changes_space() {
        let mut p = profile();
        assert!(p.move_tab(TabId(10), SpaceId(1), 2));
        assert_eq!(ids(&p, 0), vec![11, 12, 10]);
        assert!(p.move_tab(TabId(12), SpaceId(2), 0));
        assert_eq!(ids(&p, 0), vec![11, 10]);
        assert_eq!(ids(&p, 1), vec![12, 20, 21, 22]);
        assert_eq!(p.space_of(TabId(12)), Some(SpaceId(2)));
        assert!(!p.move_tab(TabId(99), SpaceId(1), 0));
        assert!(!p.move_tab(TabId(11), SpaceId(9), 0));
    }

    #[test]
    fn pin_and_unpin_round_trip() {
        let mut p = profile();
        assert!(p.pin_tab(TabId(11)));
        assert_eq!(
            p.pinned.iter().map(|t| t.id.0).collect::<Vec<_>>(),
            vec![1, 11]
        );
        assert_eq!(p.space_of(TabId(11)), None);
        assert!(!p.pin_tab(TabId(1)));
        assert!(p.unpin_tab(TabId(11), SpaceId(2)));
        assert_eq!(ids(&p, 1).last(), Some(&11));
    }

    #[test]
    fn duplicate_goes_next_to_the_original_with_a_new_id() {
        let mut p = profile();
        let copy = p.duplicate_tab(TabId(20)).unwrap_or(TabId(0));
        assert_eq!(copy, TabId(23));
        assert_eq!(ids(&p, 1), vec![20, 23, 21, 22]);
        assert_eq!(
            p.tab(copy).map(|t| t.state),
            Some(crate::tab::TabState::Sleeping)
        );
    }

    #[test]
    fn spaces_reorder_and_go_with_their_tabs() {
        let mut p = profile();
        assert!(p.move_space(SpaceId(2), 0));
        assert_eq!(p.spaces[0].id, SpaceId(2));
        let id = p.add_space("new", "star").unwrap_or(SpaceId(0));
        assert_eq!(id, SpaceId(3));
        let gone = p.remove_space(SpaceId(1));
        assert_eq!(gone.map(|s| s.tabs.len()), Some(3));
        assert!(p.tab(TabId(10)).is_none());
    }

    #[test]
    fn home_hidden_round_trips_and_old_files_read_empty() {
        let old: Settings = serde_json::from_str("{}").unwrap_or_default();
        assert!(old.home_hidden.is_empty());
        let s = Settings {
            home_hidden: vec!["a.com".into()],
            ..Settings::default()
        };
        let text = serde_json::to_string(&s).unwrap_or_default();
        let back: Settings = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!(back.home_hidden, ["a.com"]);
    }

    #[test]
    fn empty_home_hidden_is_not_written() {
        let text = serde_json::to_string(&Settings::default()).unwrap_or_default();
        assert!(!text.contains("home_hidden"));
        assert!(!text.contains("hide_home_sites"));
    }

    #[test]
    fn hidden_home_sites_round_trip_and_old_files_show_them() {
        let old: Settings = serde_json::from_str("{}").unwrap_or_default();
        assert!(!old.hide_home_sites);
        let s = Settings {
            hide_home_sites: true,
            ..Settings::default()
        };
        let text = serde_json::to_string(&s).unwrap_or_default();
        let back: Settings = serde_json::from_str(&text).unwrap_or_default();
        assert!(back.hide_home_sites);
    }

    #[test]
    fn an_older_profile_keeps_its_packages_running() -> Result<(), serde_json::Error> {
        let old: Settings = serde_json::from_str(r#"{"packages_enabled":false}"#)?;
        assert!(!old.packages_off);
        Ok(())
    }
}
