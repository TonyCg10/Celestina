//! The saved session: windows and profiles, sleeping spaces, the bottom row and restore.

use serde::{Deserialize, Serialize};

use crate::{
    profile::{Profile, ProfileId, MAX_SPACES, MAX_TABS},
    space::SpaceId,
    tab::{clamp_title, is_restorable_url, Tab, TabId, TabState},
};

/// The only schema this build reads and writes.
pub const SCHEMA: u32 = 1;
/// Spaces shown in the bottom row before the overflow count.
pub const BOTTOM_ROW_SLOTS: usize = 5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidebarMode {
    #[default]
    Full,
    /// The 64 px icon column.
    Rail,
    Compact,
}

/// The sidebar's width range in px, and the width a fresh window starts with.
pub const SIDEBAR_MIN: u16 = 240;
pub const SIDEBAR_MAX: u16 = 420;
pub const SIDEBAR_DEFAULT: u16 = 276;

/// Mode, last full width and the mode compact returns to, as a window keeps them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidebarLayout {
    pub mode: SidebarMode,
    pub width: u16,
    /// The mode before `Compact`; never `Compact` itself.
    pub back: SidebarMode,
}

impl Default for SidebarLayout {
    fn default() -> Self {
        Self {
            mode: SidebarMode::Full,
            width: SIDEBAR_DEFAULT,
            back: SidebarMode::Full,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Window {
    pub profile: ProfileId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_space: Option<SpaceId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_tab: Option<TabId>,
    #[serde(default)]
    pub sidebar: SidebarMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_width: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sidebar_back: Option<SidebarMode>,
    /// The window's last size while neither maximised nor fullscreen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub size: Option<(u32, u32)>,
    /// Keys this build does not know, written back untouched.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl Window {
    /// The saved layout; the width is clamped to its range and `back` is
    /// never `Compact`.
    pub fn layout(&self) -> SidebarLayout {
        let rail = self.sidebar_back == Some(SidebarMode::Rail);
        let back = if rail || self.sidebar == SidebarMode::Rail {
            SidebarMode::Rail
        } else {
            SidebarMode::Full
        };
        // The rail is written as `full` plus `sidebar_back: rail`, so an
        // older build, which has no `rail` mode, still reads the entry.
        let mode = match self.sidebar {
            SidebarMode::Full if rail => SidebarMode::Rail,
            mode => mode,
        };
        SidebarLayout {
            mode,
            width: self
                .sidebar_width
                .unwrap_or(SIDEBAR_DEFAULT)
                .clamp(SIDEBAR_MIN, SIDEBAR_MAX),
            back,
        }
    }

    /// Keeps `layout` in the entry; the default width and `back` stay unsaid.
    pub fn set_layout(&mut self, layout: SidebarLayout) {
        self.sidebar = match layout.mode {
            SidebarMode::Rail => SidebarMode::Full,
            mode => mode,
        };
        self.sidebar_width = (layout.width != SIDEBAR_DEFAULT).then_some(layout.width);
        let rail = layout.mode == SidebarMode::Rail
            || (layout.mode == SidebarMode::Compact && layout.back == SidebarMode::Rail);
        self.sidebar_back = rail.then_some(SidebarMode::Rail);
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub schema: u32,
    #[serde(default)]
    pub windows: Vec<Window>,
    #[serde(default)]
    pub profiles: Vec<Profile>,
    /// Keys this build does not know, written back untouched.
    #[serde(flatten)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

/// What `sleep_space` changed, to put back.
#[derive(Clone, Debug, PartialEq)]
pub struct Undo {
    space: SpaceId,
    slept: Vec<(TabId, TabState)>,
}

impl Default for Session {
    fn default() -> Self {
        Self {
            schema: SCHEMA,
            windows: Vec::new(),
            profiles: Vec::new(),
            extra: serde_json::Map::new(),
        }
    }
}

impl Session {
    /// Sleeps every live tab of the space except one playing audio.
    pub fn sleep_space(&mut self, space: SpaceId) -> Undo {
        let mut slept = Vec::new();
        let spaces = self.profiles.iter_mut().flat_map(|p| &mut p.spaces);
        for tab in spaces.filter(|s| s.id == space).flat_map(|s| &mut s.tabs) {
            if tab.state != TabState::Sleeping && !tab.audio {
                slept.push((tab.id, tab.state));
                tab.state = TabState::Sleeping;
            }
        }
        Undo { space, slept }
    }

    /// Puts back the states `sleep_space` changed.
    pub fn undo(&mut self, undo: Undo) {
        let spaces = self.profiles.iter_mut().flat_map(|p| &mut p.spaces);
        for tab in spaces
            .filter(|s| s.id == undo.space)
            .flat_map(|s| &mut s.tabs)
        {
            if let Some((_, state)) = undo.slept.iter().find(|(id, _)| *id == tab.id) {
                tab.state = *state;
            }
        }
    }

    /// The spaces the bottom row shows: the first five, plus `active` when it
    /// is further along, and how many spaces stay hidden.
    pub fn bottom_row(
        space_order: &[SpaceId],
        active: SpaceId,
        room: usize,
    ) -> (Vec<SpaceId>, usize) {
        let mut slots = BOTTOM_ROW_SLOTS.min(room);
        // The active chip past the slots takes one of the room's places.
        if space_order.iter().position(|s| *s == active) >= Some(slots) && slots == room {
            slots = slots.saturating_sub(1);
        }
        let mut visible: Vec<SpaceId> = space_order.iter().take(slots).copied().collect();
        if space_order.contains(&active) && !visible.contains(&active) {
            visible.push(active);
        }
        let overflow = space_order.len() - visible.len();
        (visible, overflow)
    }

    /// Makes a loaded session safe to open: drops tabs that are not web
    /// addresses, applies the size caps and leaves only each window's active
    /// tab live.
    pub fn restore(&mut self) {
        let active: Vec<TabId> = self.windows.iter().filter_map(|w| w.active_tab).collect();
        let mut kept: Vec<TabId> = Vec::new();
        for profile in &mut self.profiles {
            profile.spaces.truncate(MAX_SPACES);
            let mut budget = MAX_TABS;
            let mut admit = |tabs: &mut Vec<Tab>| {
                tabs.retain(|t| is_restorable_url(&t.url));
                tabs.truncate(budget);
                budget -= tabs.len();
                for tab in tabs.iter_mut() {
                    clamp_title(&mut tab.title);
                    tab.state = if active.contains(&tab.id) {
                        TabState::Live
                    } else {
                        TabState::Sleeping
                    };
                    kept.push(tab.id);
                }
            };
            admit(&mut profile.pinned);
            for space in &mut profile.spaces {
                admit(&mut space.tabs);
            }
        }
        for tab in self.profiles.iter_mut().flat_map(|p| {
            p.pinned
                .iter_mut()
                .chain(p.spaces.iter_mut().flat_map(|s| &mut s.tabs))
        }) {
            if tab.split_partner.is_some_and(|id| !kept.contains(&id)) {
                tab.split_partner = None;
            }
        }
        for window in &mut self.windows {
            if window.active_tab.is_some_and(|id| !kept.contains(&id)) {
                window.active_tab = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::space::Space;

    fn tab(id: u64, url: &str) -> Tab {
        Tab::new(TabId(id), url)
    }

    fn session_with(tabs: Vec<Tab>) -> Session {
        let mut space = Space::new(SpaceId(1), "one");
        space.tabs = tabs;
        let mut profile = Profile::new(ProfileId("personal".into()), "Personal");
        profile.spaces.push(space);
        Session {
            profiles: vec![profile],
            ..Session::default()
        }
    }

    fn tabs(s: &Session) -> &[Tab] {
        &s.profiles[0].spaces[0].tabs
    }

    #[test]
    fn sleep_space_keeps_audio_tab() {
        let mut playing = tab(2, "https://music.example/");
        playing.audio = true;
        let mut s = session_with(vec![tab(1, "https://a.example/"), playing]);
        s.sleep_space(SpaceId(1));
        assert_eq!(tabs(&s)[0].state, TabState::Sleeping);
        assert_eq!(tabs(&s)[1].state, TabState::Live);
    }

    #[test]
    fn sleep_space_undo_restores() {
        let mut crashed = tab(2, "https://b.example/");
        crashed.state = TabState::Crashed;
        let mut s = session_with(vec![tab(1, "https://a.example/"), crashed]);
        let before = s.clone();
        let undo = s.sleep_space(SpaceId(1));
        assert_ne!(s, before);
        s.undo(undo);
        assert_eq!(s, before);
    }

    #[test]
    fn bottom_row_shows_active_beyond_five() {
        let order: Vec<SpaceId> = (1..=8).map(SpaceId).collect();
        let (visible, overflow) = Session::bottom_row(&order, SpaceId(7), 6);
        let mut want: Vec<SpaceId> = (1..=5).map(SpaceId).collect();
        want.push(SpaceId(7));
        assert_eq!((visible, overflow), (want, 2));
        let (visible, overflow) = Session::bottom_row(&order, SpaceId(2), 6);
        assert_eq!((visible.len(), overflow), (5, 3));
        let (visible, overflow) = Session::bottom_row(&order[..3], SpaceId(1), 6);
        assert_eq!((visible.len(), overflow), (3, 0));
        let narrow = Session::bottom_row(&order, SpaceId(7), 3);
        assert_eq!(narrow, (vec![SpaceId(1), SpaceId(2), SpaceId(7)], 5));
    }

    fn window(sidebar: SidebarMode) -> Window {
        Window {
            profile: ProfileId("personal".into()),
            active_space: None,
            active_tab: None,
            sidebar,
            sidebar_width: None,
            sidebar_back: None,
            size: None,
            extra: serde_json::Map::new(),
        }
    }

    #[test]
    fn layout_round_trips_through_the_entry() {
        for layout in [
            SidebarLayout {
                mode: SidebarMode::Rail,
                width: 330,
                back: SidebarMode::Rail,
            },
            SidebarLayout {
                mode: SidebarMode::Compact,
                width: 400,
                back: SidebarMode::Rail,
            },
            SidebarLayout {
                mode: SidebarMode::Compact,
                width: 276,
                back: SidebarMode::Full,
            },
        ] {
            let mut w = window(SidebarMode::Full);
            w.set_layout(layout);
            let text = serde_json::to_string(&w).unwrap_or_default();
            // An older build has no `rail` mode: it must never read one there.
            assert!(!text.contains("\"sidebar\":\"rail\""), "{text}");
            let back: Result<Window, _> = serde_json::from_str(&text);
            assert_eq!(
                back.map(|w| w.layout()).ok(),
                Some(SidebarLayout {
                    back: if layout.mode == SidebarMode::Rail {
                        SidebarMode::Rail
                    } else {
                        layout.back
                    },
                    ..layout
                })
            );
        }
    }

    #[test]
    fn width_outside_the_range_clamps_on_read() {
        let mut w = window(SidebarMode::Full);
        w.sidebar_width = Some(100);
        assert_eq!(w.layout().width, SIDEBAR_MIN);
        w.sidebar_width = Some(900);
        assert_eq!(w.layout().width, SIDEBAR_MAX);
    }

    #[test]
    fn an_old_entry_reads_as_full_276() -> Result<(), serde_json::Error> {
        let w: Window = serde_json::from_str(r#"{"profile":"personal","sidebar":"compact"}"#)?;
        assert_eq!(w.layout().width, 276);
        assert_eq!(w.layout().back, SidebarMode::Full);
        let w: Window = serde_json::from_str(r#"{"profile":"personal"}"#)?;
        assert_eq!(w.layout(), SidebarLayout::default());
        Ok(())
    }

    #[test]
    fn restore_wakes_only_active_tab() {
        let mut s = session_with(vec![
            tab(1, "https://a.example/"),
            tab(2, "https://b.example/"),
            tab(3, "https://c.example/"),
        ]);
        s.profiles[0].pinned.push(tab(4, "https://p.example/"));
        s.windows.push(Window {
            profile: ProfileId("personal".into()),
            active_space: Some(SpaceId(1)),
            active_tab: Some(TabId(2)),
            sidebar: SidebarMode::Full,
            sidebar_width: None,
            sidebar_back: None,
            size: None,
            extra: serde_json::Map::new(),
        });
        s.restore();
        let live: Vec<u64> = tabs(&s)
            .iter()
            .chain(&s.profiles[0].pinned)
            .filter(|t| t.state == TabState::Live)
            .map(|t| t.id.0)
            .collect();
        assert_eq!(live, vec![2]);
    }

    #[test]
    fn restore_drops_non_http_urls() {
        let mut keeper = tab(5, "https://ok.example/");
        keeper.split_partner = Some(TabId(2));
        let mut s = session_with(vec![
            tab(1, "javascript:alert(1)"),
            tab(2, "file:///etc/passwd"),
            tab(3, "data:text/html,x"),
            tab(4, "HTTP://upper.example/"),
            keeper,
            tab(6, "about:blank"),
            tab(7, "chrome://settings"),
        ]);
        s.profiles[0].pinned.push(tab(8, "ftp://x.example/"));
        s.windows.push(Window {
            profile: ProfileId("personal".into()),
            active_space: None,
            active_tab: Some(TabId(2)),
            sidebar: SidebarMode::Full,
            sidebar_width: None,
            sidebar_back: None,
            size: None,
            extra: serde_json::Map::new(),
        });
        s.restore();
        let ids: Vec<u64> = tabs(&s).iter().map(|t| t.id.0).collect();
        assert_eq!(ids, vec![4, 5, 6]);
        assert_eq!(tabs(&s)[1].split_partner, None);
        assert!(s.profiles[0].pinned.is_empty());
        assert_eq!(s.windows[0].active_tab, None);
    }

    #[test]
    fn restore_applies_size_caps() {
        let long_url = format!("https://a.example/{}", "x".repeat(9000));
        let mut titled = tab(2, "https://b.example/");
        titled.title = "\u{e9}".repeat(1000);
        let mut s = session_with(vec![tab(1, &long_url), titled]);
        s.restore();
        assert_eq!(tabs(&s).len(), 1);
        assert!(tabs(&s)[0].title.len() <= 1024);
        assert!(tabs(&s)[0].title.is_char_boundary(tabs(&s)[0].title.len()));
    }
}
