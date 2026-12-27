//! The saved session file of the data directory: what a start restores and what a save writes (`sesion.json`, 0600).

use std::{
    collections::BTreeMap,
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex, MutexGuard,
    },
};

pub mod icons;

use berilo_core::{
    load_session, save_session, Profile, ProfileId, Session, SidebarLayout, Space, SpaceId, Tab,
    TabId, Window,
};

pub const SESSION_FILE: &str = "sesion.json";

/// Load-modify-save of the file by two workers (a save and an import) must not
/// interleave; the value is the newest save ticket written per data directory.
static FILE_LOCK: Mutex<BTreeMap<PathBuf, u64>> = Mutex::new(BTreeMap::new());
static TICKETS: AtomicU64 = AtomicU64::new(1);

/// A number for a snapshot just taken: a save with an older one never
/// overwrites a newer save, whatever order the workers run in.
pub fn ticket() -> u64 {
    TICKETS.fetch_add(1, Ordering::Relaxed)
}

fn locked() -> MutexGuard<'static, BTreeMap<PathBuf, u64>> {
    FILE_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn session_path(data: &Path) -> PathBuf {
    data.join(SESSION_FILE)
}

/// How the window starts.
#[derive(Debug)]
pub struct Start {
    pub profile: Profile,
    pub active_tab: Option<TabId>,
    pub layout: SidebarLayout,
    /// No session file existed: the import screen is offered.
    pub first_start: bool,
    /// The window's size when it was last kept.
    pub size: Option<(u32, u32)>,
}

/// What a start shows (the `start` setting).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Opening {
    #[default]
    Resume,
    /// Pinned tabs only: every space's tabs are dropped.
    Pinned,
    /// The sidebar as it was, with a blank tab (the home page) in front.
    Home,
}

/// The size a window opens at: the last one when `remember`, never under
/// `min`; else `open`.
pub fn window_size(
    last: Option<(u32, u32)>,
    remember: bool,
    open: (u32, u32),
    min: (u32, u32),
) -> (u32, u32) {
    match last {
        Some((w, h)) if remember => (w.max(min.0), h.max(min.1)),
        _ => open,
    }
}

/// The copy of the file taken before a start drops its tabs.
pub const PREVIOUS_FILE: &str = "sesion-anterior.json";

/// Reads and restores the session file; a missing or unreadable file gives
/// `None`.
pub fn load(data: &Path) -> Option<Session> {
    let mut session = load_session(&session_path(data)).ok()?;
    session.restore();
    Some(session)
}

/// What the window starts with: the saved profile `id` (a new empty one when
/// the file has none) plus `urls`, Berilo's own command line, as new tabs
/// (already filtered by the caller); with no tab at all, one blank.
/// `default_space` names the space a profile starts with, and any saved
/// without a name.
pub fn start(
    data: &Path,
    id: &str,
    urls: Vec<String>,
    default_space: &str,
    opening: Opening,
) -> Start {
    let first_start = !session_path(data).exists();
    if opening == Opening::Pinned {
        drop_space_tabs(data);
    }
    let blank = opening == Opening::Home && urls.is_empty();
    let mut start = from_session(load(data), id, urls, default_space);
    start.first_start = first_start;
    if blank {
        start.active_tab = blank_tab(&mut start.profile, start.active_tab);
    }
    start
}

/// Empties every space in the file, after copying the file aside; the file is
/// left as it is when there is no tab to drop or the copy fails.
fn drop_space_tabs(data: &Path) {
    let Some(session) = load(data) else { return };
    let tabs = |p: &Profile| p.spaces.iter().any(|s| !s.tabs.is_empty());
    if !session.profiles.iter().any(tabs) {
        return;
    }
    if std::fs::copy(session_path(data), data.join(PREVIOUS_FILE)).is_err() {
        return;
    }
    let _ = update(data, |session| {
        for space in session.profiles.iter_mut().flat_map(|p| &mut p.spaces) {
            space.tabs.clear();
        }
    });
}

/// A blank tab of the space `near` is in (the first one without it), made
/// when that space has none.
fn blank_tab(profile: &mut Profile, near: Option<TabId>) -> Option<TabId> {
    let at = near
        .and_then(|t| profile.space_of(t))
        .and_then(|s| profile.spaces.iter().position(|x| x.id == s))
        .unwrap_or(0);
    let id = profile.next_tab_id();
    let space = profile.spaces.get_mut(at)?;
    if let Some(tab) = space.tabs.iter().find(|t| t.url == "about:blank") {
        return Some(tab.id);
    }
    space.tabs.push(Tab::new(id, "about:blank"));
    Some(id)
}

/// The colours a profile can have. A file keeps the chosen one as text.
pub const COLOURS: [&str; 6] = [
    "#6cabff", "#8ee0b4", "#f3cf8e", "#f7b27f", "#c4b5fd", "#95a3b3",
];
/// Those a profile saved without one takes in turn: green, then blue.
const PROFILE_COLOURS: [&str; 2] = [COLOURS[1], COLOURS[0]];

/// The colour of a profile saved without one, at `place` among the profiles.
pub fn fallback_colour(place: usize) -> &'static str {
    PROFILE_COLOURS[place % PROFILE_COLOURS.len()]
}

pub fn from_session(
    session: Option<Session>,
    id: &str,
    urls: Vec<String>,
    default_space: &str,
) -> Start {
    let mut session = session.unwrap_or_default();
    let window = session.windows.iter().find(|w| w.profile.0 == id).cloned();
    let at = session.profiles.iter().position(|p| p.id.0 == id);
    let place = at.unwrap_or(session.profiles.len());
    let mut profile = match at {
        Some(i) => session.profiles.swap_remove(i),
        None => Profile::new(ProfileId(id.to_owned()), id),
    };
    if profile.colour.trim().is_empty() {
        profile.colour = fallback_colour(place).to_owned();
    }
    if profile.spaces.is_empty() {
        let id = SpaceId(profile.next_space_id().0);
        profile.spaces.push(Space::new(id, default_space));
    }
    for space in profile
        .spaces
        .iter_mut()
        .filter(|s| s.name.trim().is_empty())
    {
        space.name = default_space.to_owned();
    }
    let wanted = window
        .as_ref()
        .and_then(|w| w.active_tab)
        .filter(|t| profile.tab(*t).is_some());
    let mut opened = None;
    for url in urls {
        let tab = profile.next_tab_id();
        let at = window
            .as_ref()
            .and_then(|w| w.active_space)
            .and_then(|s| profile.spaces.iter().position(|x| x.id == s))
            .unwrap_or(0);
        if let Some(space) = profile.spaces.get_mut(at) {
            space.tabs.push(Tab::new(tab, url));
            opened.get_or_insert(tab);
        }
    }
    if profile.pinned.is_empty() && profile.spaces.iter().all(|s| s.tabs.is_empty()) {
        let tab = profile.next_tab_id();
        if let Some(space) = profile.spaces.first_mut() {
            space.tabs.push(Tab::new(tab, "about:blank"));
            opened = Some(tab);
        }
    }
    let in_space = window
        .as_ref()
        .and_then(|w| w.active_space)
        .and_then(|s| profile.space(s))
        .and_then(|s| s.tabs.first())
        .map(|t| t.id);
    let any = profile
        .spaces
        .iter()
        .flat_map(|s| &s.tabs)
        .chain(&profile.pinned)
        .map(|t| t.id)
        .next();
    Start {
        active_tab: opened.or(wanted).or(in_space).or(any),
        size: window.as_ref().and_then(|w| w.size),
        layout: window.map_or_else(SidebarLayout::default, |w| w.layout()),
        profile,
        first_start: false,
    }
}

/// The window's entry for the file.
pub fn window_of(
    profile: &Profile,
    space: SpaceId,
    tab: Option<TabId>,
    layout: SidebarLayout,
) -> Window {
    let mut window = Window {
        profile: profile.id.clone(),
        active_space: Some(space),
        active_tab: tab,
        sidebar: layout.mode,
        sidebar_width: None,
        sidebar_back: None,
        size: None,
        extra: serde_json::Map::new(),
    };
    window.set_layout(layout);
    window
}

/// Puts `profile` and `window` into the file, keeping every other profile
/// and window; skipped when a newer `ticket` was already written. Blocking:
/// workers only.
pub fn save_merged(
    data: &Path,
    profile: &Profile,
    window: &Window,
    ticket: u64,
) -> std::io::Result<()> {
    let mut newest = locked();
    let last = newest.entry(data.to_path_buf()).or_insert(0);
    if ticket < *last {
        return Ok(());
    }
    *last = ticket;
    update_with(data, |session| {
        match session.profiles.iter_mut().find(|p| p.id == profile.id) {
            Some(slot) => *slot = profile.clone(),
            None => session.profiles.push(profile.clone()),
        }
        match session
            .windows
            .iter_mut()
            .find(|w| w.profile == window.profile)
        {
            Some(slot) => *slot = window.clone(),
            None => session.windows.push(window.clone()),
        }
    })
}

/// Reads the file (a missing or damaged one counts as empty), applies `change`
/// and writes it back. Blocking: workers only.
pub fn update(data: &Path, change: impl FnOnce(&mut Session)) -> std::io::Result<()> {
    let _guard = locked();
    update_with(data, change)
}

fn update_with(data: &Path, change: impl FnOnce(&mut Session)) -> std::io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(data)?;
    let path = session_path(data);
    let mut session = load_session(&path).unwrap_or_default();
    change(&mut session);
    save_session(&path, &session).map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    const SPACE: &str = "Default";
    use super::*;
    use berilo_core::SidebarMode;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir() -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "berilo-session-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn model() -> Profile {
        let mut profile = Profile::new(ProfileId("personal".into()), "personal");
        let mut space = Space::new(SpaceId(1), "uno");
        space.tabs.push(Tab::new(TabId(1), "https://a.example/"));
        space.tabs.push(Tab::new(TabId(2), "file:///etc/passwd"));
        space.tabs.push(Tab::new(TabId(3), "https://b.example/"));
        profile.spaces.push(space);
        profile
    }

    #[test]
    fn the_model_round_trips_through_the_file() {
        let data = temp_dir();
        let profile = model();
        let layout = SidebarLayout {
            mode: SidebarMode::Compact,
            width: 400,
            back: SidebarMode::Rail,
        };
        let window = window_of(&profile, SpaceId(1), Some(TabId(3)), layout);
        assert!(save_merged(&data, &profile, &window, ticket()).is_ok());
        let mode = std::fs::metadata(session_path(&data))
            .map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o777);
        assert_eq!(mode.ok(), Some(0o600));
        let start = start(&data, "personal", Vec::new(), SPACE, Opening::Resume);
        assert!(!start.first_start);
        assert_eq!(start.active_tab, Some(TabId(3)));
        assert_eq!(start.layout, layout);
        let urls: Vec<&str> = start.profile.spaces[0]
            .tabs
            .iter()
            .map(|t| t.url.as_str())
            .collect();
        assert_eq!(
            urls,
            ["https://a.example/", "https://b.example/"],
            "a non-web tab does not survive"
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn urls_open_after_the_saved_tabs_and_show_first() {
        let start = from_session(None, "personal", vec!["https://x.example/".into()], SPACE);
        assert!(!start.first_start);
        assert_eq!(start.profile.spaces[0].tabs.len(), 1);
        assert_eq!(start.active_tab, Some(TabId(1)));
    }

    #[test]
    fn a_space_without_a_name_takes_the_default_one() {
        let fresh = from_session(None, "personal", Vec::new(), SPACE);
        assert_eq!(fresh.profile.spaces[0].name, SPACE);
        let mut profile = Profile::new(ProfileId("personal".into()), "personal");
        profile.spaces.push(Space::new(SpaceId(1), ""));
        profile.spaces.push(Space::new(SpaceId(2), "Trabajo"));
        let session = Session {
            profiles: vec![profile],
            ..Session::default()
        };
        let saved = from_session(Some(session), "personal", Vec::new(), SPACE);
        let names: Vec<&str> = saved
            .profile
            .spaces
            .iter()
            .map(|s| s.name.as_str())
            .collect();
        assert_eq!(names, [SPACE, "Trabajo"]);
    }

    #[test]
    fn a_profile_without_a_colour_takes_the_previews_by_place() {
        let fresh = from_session(None, "personal", Vec::new(), SPACE);
        assert_eq!(fresh.profile.colour, PROFILE_COLOURS[0]);
        let mut chosen = Profile::new(ProfileId("trabajo".into()), "trabajo");
        chosen.colour = "#ff0000".into();
        let session = Session {
            profiles: vec![
                Profile::new(ProfileId("personal".into()), "personal"),
                Profile::new(ProfileId("ocio".into()), "ocio"),
                chosen,
            ],
            ..Session::default()
        };
        let second = from_session(Some(session.clone()), "ocio", Vec::new(), SPACE);
        assert_eq!(second.profile.colour, PROFILE_COLOURS[1]);
        let kept = from_session(Some(session), "trabajo", Vec::new(), SPACE);
        assert_eq!(kept.profile.colour, "#ff0000");
    }

    #[test]
    fn a_corrupt_file_starts_empty() {
        let data = temp_dir();
        std::fs::create_dir_all(&data).ok();
        std::fs::write(session_path(&data), b"{ not json").ok();
        let start = start(&data, "personal", Vec::new(), SPACE, Opening::Resume);
        assert!(
            !start.first_start,
            "the file exists, so this is not a first start"
        );
        assert_eq!(start.profile.spaces.len(), 1);
        assert_eq!(start.profile.spaces[0].tabs.len(), 1);
        assert_eq!(start.profile.spaces[0].tabs[0].url, "about:blank");
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn an_older_snapshot_never_overwrites_a_newer_one() {
        let data = temp_dir();
        let old = ticket();
        let new = ticket();
        let mut profile = model();
        let window = window_of(&profile, SpaceId(1), None, SidebarLayout::default());
        profile.name = "new".into();
        assert!(save_merged(&data, &profile, &window, new).is_ok());
        profile.name = "old".into();
        assert!(save_merged(&data, &profile, &window, old).is_ok());
        assert_eq!(
            load(&data).and_then(|s| s.profiles.first().map(|p| p.name.clone())),
            Some("new".to_owned())
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn saving_keeps_the_other_profiles() {
        let data = temp_dir();
        let other = Profile::new(ProfileId("trabajo".into()), "trabajo");
        update(&data, |s| s.profiles.push(other.clone())).ok();
        let profile = model();
        let window = window_of(&profile, SpaceId(1), None, SidebarLayout::default());
        save_merged(&data, &profile, &window, ticket()).ok();
        let session = load(&data);
        assert_eq!(session.map(|s| s.profiles.len()), Some(2));
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_pinned_start_drops_the_spaces_tabs_and_keeps_a_copy() {
        let data = temp_dir();
        let mut profile = Profile::new(ProfileId("personal".into()), "Personal");
        profile.spaces.push(Space::new(SpaceId(1), SPACE));
        profile.spaces[0]
            .tabs
            .push(Tab::new(TabId(1), "https://a.example/"));
        profile
            .pinned
            .push(Tab::new(TabId(2), "https://p.example/"));
        let window = window_of(
            &profile,
            SpaceId(1),
            Some(TabId(1)),
            SidebarLayout::default(),
        );
        assert!(save_merged(&data, &profile, &window, ticket()).is_ok());

        let resumed = start(&data, "personal", Vec::new(), SPACE, Opening::Resume);
        assert_eq!(resumed.active_tab, Some(TabId(1)));

        let pinned = start(&data, "personal", Vec::new(), SPACE, Opening::Pinned);
        assert!(pinned.profile.spaces[0].tabs.is_empty());
        assert_eq!(pinned.active_tab, Some(TabId(2)));
        let kept = load_session(&data.join(PREVIOUS_FILE)).unwrap_or_default();
        assert_eq!(kept.profiles[0].spaces[0].tabs.len(), 1);
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_home_start_keeps_the_tabs_and_shows_a_blank_one() {
        let data = temp_dir();
        let mut profile = Profile::new(ProfileId("personal".into()), "Personal");
        profile.spaces.push(Space::new(SpaceId(1), SPACE));
        profile.spaces[0]
            .tabs
            .push(Tab::new(TabId(1), "https://a.example/"));
        let window = window_of(
            &profile,
            SpaceId(1),
            Some(TabId(1)),
            SidebarLayout::default(),
        );
        assert!(save_merged(&data, &profile, &window, ticket()).is_ok());
        let home = start(&data, "personal", Vec::new(), SPACE, Opening::Home);
        assert_eq!(home.profile.spaces[0].tabs.len(), 2);
        assert_eq!(
            home.active_tab
                .and_then(|t| home.profile.tab(t))
                .map(|t| t.url.as_str()),
            Some("about:blank")
        );
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_remembered_size_is_used_only_when_set_and_never_under_the_minimum() {
        let (open, min) = ((1248, 768), (640, 420));
        assert_eq!(window_size(Some((900, 100)), true, open, min), (900, 420));
        assert_eq!(window_size(Some((900, 700)), false, open, min), open);
        assert_eq!(window_size(None, true, open, min), open);
    }

    #[test]
    fn the_window_size_comes_back_with_the_start() {
        let data = temp_dir();
        let profile = Profile::new(ProfileId("personal".into()), "Personal");
        let mut window = window_of(&profile, SpaceId(1), None, SidebarLayout::default());
        window.size = Some((1600, 900));
        assert!(save_merged(&data, &profile, &window, ticket()).is_ok());
        let next = start(&data, "personal", Vec::new(), SPACE, Opening::Resume);
        assert_eq!(next.size, Some((1600, 900)));
        let _ = std::fs::remove_dir_all(&data);
    }
    #[test]
    fn stored_space_colours_still_read() {
        for colour in ["#8ee0b4", "#f3cf8e", "#123456"] {
            let mut saved = Profile::new(ProfileId("a".into()), "a");
            saved.colour = colour.to_owned();
            let session = Session {
                profiles: vec![saved],
                ..Session::default()
            };
            let start = from_session(Some(session), "a", Vec::new(), "Home");
            assert_eq!(start.profile.colour, colour);
        }
        assert_eq!(PROFILE_COLOURS, ["#8ee0b4", "#6cabff"]);
    }
}
