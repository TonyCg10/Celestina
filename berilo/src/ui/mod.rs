//! Berilo's interface: sidebar, pins, spaces, menus, space dialog and compact mode, and the state they keep beside the profile.

pub mod address;
pub mod compact;
pub mod favicons;
pub mod home;
pub mod import;
pub mod panels;
pub mod pins;
pub mod profile_dialog;
pub mod profile_menu;
pub mod rail;
pub mod resize;
pub mod safety;
pub mod settings;
pub mod sheets;
pub mod sidebar;
pub mod space_dialog;
pub mod spaces;
pub mod suggestions;
pub mod tabs;
pub mod vault;
pub mod window;

#[cfg(test)]
mod tests;

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use berilo_core::{
    Profile, Session, SidebarLayout, SidebarMode, SpaceId, TabId, SIDEBAR_DEFAULT, SIDEBAR_MAX,
    SIDEBAR_MIN,
};
use celestina_app::{Key, MenuItem};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, PointerButton, PointerEvent, PointerPhase, UiEvent, View};

use address::Address;
use profile_dialog::ProfileDialog;
use profile_menu::{ProfileEntry, ProfileState};
use space_dialog::SpaceDialog;

// Token candidates: the preview's measures, none named by the tokens yet.
/// The full sidebar's width range and default, in px (D1).
pub const MIN_WIDTH: f32 = SIDEBAR_MIN as f32;
pub const MAX_WIDTH: f32 = SIDEBAR_MAX as f32;
pub const DEFAULT_WIDTH: f32 = SIDEBAR_DEFAULT as f32;
/// The icon column's width, its tiles' width and the drag band's width.
pub const RAIL_WIDTH: f32 = 64.0;
pub const RAIL_TILE: f32 = 44.0;
pub const HANDLE_WIDTH: f32 = 8.0;
/// Padding between the sidebar's edge and its content.
pub const SIDE_PAD: f32 = 6.0;
pub const TOP_ROW: f32 = 48.0;
pub const ADDRESS_HEIGHT: f32 = 40.0;
pub const ADDRESS_RADIUS: f32 = 12.0;
pub const PIN_COLUMNS: usize = 4;
pub const PIN_HEIGHT: f32 = 44.0;
pub const SPACE_HEADER: f32 = 32.0;
pub const TAB_ROW: f32 = 36.0;
pub const TAB_RADIUS: f32 = 10.0;
pub const TAB_GAP: f32 = 2.0;
pub const BOTTOM_ROW: f32 = 40.0;
pub const SPACE_CHIP: f32 = 28.0;
pub const CHIP_GAP: f32 = 4.0;
pub const PROFILE_LINE: f32 = 3.0;
pub const POPOVER_RADIUS: f32 = 20.0;
pub const POPOVER_PAD: f32 = 8.0;
pub const POPOVER_ROW: f32 = 40.0;
pub const POPOVER_WIDTH: f32 = 330.0;
pub const COMPACT_IN: Duration = Duration::from_millis(250);
pub const COMPACT_OUT: Duration = Duration::from_millis(150);
/// The pointer this close to the page's left edge shows the compact sidebar.
pub const EDGE_REVEAL: f32 = 6.0;
/// Horizontal travel of a two-finger swipe that changes space.
pub const SWIPE_STEP: f32 = 60.0;
/// A press that moves this far is a drag.
pub const DRAG_SLOP: f32 = 6.0;
/// How long "Dormir el espacio" can be undone.
pub const UNDO_WINDOW: Duration = Duration::from_secs(5);
pub const ICON_SIZE: f32 = 18.0;

pub fn k_tab(id: TabId) -> Key {
    Key::indexed("tab", id.0)
}
pub fn k_pin(id: TabId) -> Key {
    Key::indexed("pin", id.0)
}
pub fn k_close(id: TabId) -> Key {
    Key::indexed("tab-close", id.0)
}
pub fn k_chip(id: SpaceId) -> Key {
    Key::indexed("space-chip", id.0)
}
pub fn k_row(id: SpaceId) -> Key {
    Key::indexed("space-row", id.0)
}
pub fn k_row_edit(id: SpaceId) -> Key {
    Key::indexed("space-row-edit", id.0)
}
pub fn k_row_sleep(id: SpaceId) -> Key {
    Key::indexed("space-row-sleep", id.0)
}
pub fn k_profile_row(i: usize) -> Key {
    Key::indexed("profile-row", i as u64)
}
pub fn k_profile_window(i: usize) -> Key {
    Key::indexed("profile-window", i as u64)
}
pub fn k_dialog_icon(i: usize) -> Key {
    Key::indexed("dialog-icon", i as u64)
}
pub fn k_back() -> Key {
    Key::named("nav-back")
}
pub fn k_forward() -> Key {
    Key::named("nav-forward")
}
pub fn k_home() -> Key {
    Key::named("home")
}
pub fn k_reload() -> Key {
    Key::named("nav-reload")
}
pub fn k_profile() -> Key {
    Key::named("profile-chip")
}
pub fn k_header() -> Key {
    Key::named("space-header")
}
pub fn k_sleep_space() -> Key {
    Key::named("sleep-space")
}
pub fn k_downloads() -> Key {
    Key::named("downloads")
}
pub fn k_settings() -> Key {
    Key::named("settings")
}
pub fn k_overflow() -> Key {
    Key::named("space-overflow")
}
pub fn k_add_space() -> Key {
    Key::named("space-add")
}
pub fn k_new_tab() -> Key {
    Key::named("tab-new")
}
pub fn k_undo() -> Key {
    Key::named("undo-sleep")
}
pub fn k_notice() -> Key {
    Key::named("undo-notice")
}
pub fn k_notice_close() -> Key {
    Key::named("notice-close")
}
pub fn k_sidebar() -> Key {
    Key::named("sidebar")
}
pub fn k_popover() -> Key {
    Key::named("popover")
}
pub fn k_new_profile() -> Key {
    Key::named("profile-new")
}
pub fn k_dialog_ok() -> Key {
    Key::named("dialog-ok")
}
pub fn k_dialog_cancel() -> Key {
    Key::named("dialog-cancel")
}
pub fn k_dialog_delete() -> Key {
    Key::named("dialog-delete")
}
pub fn k_dialog_name() -> Key {
    Key::named("dialog-name")
}
pub fn k_dialog_profile() -> Key {
    Key::named("dialog-profile")
}

pub fn text_style(size: f32, weight: Weight, role: Role) -> TextStyle {
    TextStyle {
        size,
        weight,
        tabular: false,
        role,
    }
}

/// A one-line label cut with an ellipsis for `room` px at `size`.
pub fn line(key: Key, text: &str, room: f32, size: f32, weight: Weight, role: Role) -> View {
    let shown = celestina_ui::fit_end(text, room, |s| s.chars().count() as f32 * size * 0.56);
    view::text(key, &shown, text_style(size, weight, role))
}

/// What the interface asks of the window; the browser does these because they
/// touch the engine, the clock or the window.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Show this tab, or an empty page.
    Show(Option<TabId>),
    /// Close the tab for good, then show `next`.
    Close {
        tab: TabId,
        next: Option<TabId>,
    },
    Sleep(TabId),
    SleepSpace(SpaceId),
    Wake(Vec<TabId>),
    DeleteSpace(SpaceId),
    Back,
    Forward,
    Reload,
    Menu(Key, Vec<MenuItem>),
    /// The dialog opened: fill its name field and focus it.
    OpenDialog,
    /// Create or save: the browser reads the name field and calls `submit_dialog`.
    SubmitDialog,
    SwitchProfile(berilo_core::ProfileId),
    /// The profile dialog's create: a new profile the window switches to.
    CreateProfile {
        name: String,
        colour: String,
    },
    /// The profile dialog's save of an existing profile.
    EditProfile {
        id: berilo_core::ProfileId,
        name: String,
        colour: String,
    },
    /// The confirmed delete of a profile no window shows.
    DeleteProfile(berilo_core::ProfileId),
    NewWindow(berilo_core::ProfileId),
    Settings,
    /// Editing began: fill the address field with this text, selected, and focus it.
    FocusAddress(String),
    /// Move the keyboard focus to the control keyed so.
    FocusKey(Key),
    /// The address field's text changed: the browser reads it.
    ReadAddress,
    /// Enter in the address field: the browser reads it and the modifiers.
    SubmitAddress,
    /// Load this address in the active tab (a new tab when there is none).
    Navigate(String),
    /// Open this address in a glance over the page.
    OpenGlance(String),
    /// The person chose on the sheet in front.
    Sheet(crate::guard::SheetId, safety::SheetChoice),
    /// The shield's switch: the blocker is off (true) or on for the site.
    BlockingOff(bool),
    /// The shield's dark mode switch: off (true) or on for the site.
    DarkOff(bool),
    DownloadAction(berilo_engine::DownloadId, crate::downloads::Action),
    /// Open the downloads folder.
    DownloadsFolder,
    /// Drop the finished rows of the list.
    DownloadsClear,
    /// A click in the vault panel or on its key; Ctrl+Shift+L toggles.
    Vault(vault::VaultClick),
    /// The sharing indicator was clicked: the shown tab's share ends.
    StopShare,
    /// Ctrl+P: print the shown page to PDF and open it in Calcita.
    Print,
    /// Count what Zen and Floorp hold and show the import card.
    ImportScan,
    /// "Importar": read these browsers and merge them into their profiles.
    ImportRun(Vec<berilo_core::import::Browser>),
    /// A General choice changed: the window applies and keeps it.
    SettingsChanged(crate::settings_io::Settings),
    /// "Hacer predeterminado": set Berilo as the default browser.
    DefaultBrowser,
    /// The vault page's "Conectar": the window reads the email field and calls `vault_connect`.
    ReadVaultEmail,
    VaultConnect(String),
    VaultLockNow,
    VaultDisconnect,
    /// Lock the vault after this many minutes without use (1 to 60).
    VaultLockAfter(u32),
    VaultReset,
    /// Pick a package file; the parent opens the chooser.
    PackageInstallFile,
    /// Pick a package folder (development); the parent opens the chooser.
    PackageInstallFolder,
    PackageConfirm,
    PackageCancel,
    PackageRemove(String),
    PackageKeepOld,
    PackageUpdate,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Popover {
    Spaces,
    Profiles,
}

/// What a context menu item does, by its index in the opened menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAction {
    CloseTab(TabId),
    SleepTab(TabId),
    Duplicate(TabId),
    MoveTo(TabId, SpaceId),
    Pin(TabId),
    Unpin(TabId),
    SleepSpace(SpaceId),
    EditSpace(SpaceId),
    DeleteSpace(SpaceId),
    NewSpace,
    /// The search engine at this index of `omnibox::ENGINES`.
    Engine(usize),
    /// The vault's lock time, in minutes.
    LockAfter(u32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Held {
    Tab(TabId),
    Pin(TabId),
    Chip(SpaceId),
}

/// A left press on a row, and how far it has become a drag.
#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub(crate) held: Held,
    pub(crate) from: usize,
    pub(crate) over: usize,
    pub(crate) active: bool,
}

/// Tabs put to sleep by "Dormir el espacio", for the undo notice.
#[derive(Clone, Debug)]
pub struct Slept {
    pub tabs: Vec<TabId>,
    pub at: Instant,
}

pub struct Ui {
    pub(crate) space: SpaceId,
    /// Whether the page in front can go back and forward.
    pub(crate) history: (bool, bool),
    /// The pages' icons, per tab.
    pub(crate) favicons: favicons::Favicons,
    pub(crate) mode: SidebarMode,
    /// The full sidebar's width: the live one while it is dragged, else the
    /// last one (the compact overlay and a return from the rail use it).
    pub(crate) width: f32,
    /// The mode `Compact` returns to; never `Compact`.
    pub(crate) back: SidebarMode,
    pub(crate) resize: Option<resize::Drag>,
    pub(crate) compact_open: bool,
    pub(crate) popover: Option<Popover>,
    pub(crate) dialog: Option<SpaceDialog>,
    pub(crate) profile_dialog: Option<ProfileDialog>,
    /// A plain notice (profile created, deleted…) and when it appeared.
    pub(crate) notice: Option<(String, Instant)>,
    pub(crate) import: Option<import::ImportCard>,
    pub(crate) settings: settings::State,
    pub(crate) slept: Option<Slept>,
    /// The profile `switch_profile` left, until the next `adopt_profile`.
    pub(crate) leaving: Option<berilo_core::ProfileId>,
    /// The pointer is over a notice: none of them runs out meanwhile.
    pub(crate) notice_held: bool,
    pub(crate) press: Option<Press>,
    pub(crate) press_origin: Option<(f32, f32)>,
    pub(crate) hover: Option<Key>,
    pub(crate) swipe: f32,
    pub(crate) active: Option<TabId>,
    /// The tab each space last showed.
    pub(crate) remembered: HashMap<SpaceId, TabId>,
    pub(crate) profiles: Vec<ProfileEntry>,
    pub(crate) current: berilo_core::ProfileId,
    pub(crate) saved: HashMap<berilo_core::ProfileId, ProfileState>,
    pub(crate) menu: Option<Vec<Option<MenuAction>>>,
    pub(crate) address: Address,
    pub(crate) home: home::State,
    pub(crate) safety: safety::Safety,
}

impl Ui {
    pub fn new(profile: &Profile) -> Self {
        Self {
            space: profile.spaces.first().map_or(SpaceId(0), |s| s.id),
            history: (false, false),
            favicons: favicons::Favicons::default(),
            mode: SidebarMode::Full,
            width: DEFAULT_WIDTH,
            back: SidebarMode::Full,
            resize: None,
            compact_open: false,
            popover: None,
            dialog: None,
            profile_dialog: None,
            notice: None,
            import: None,
            settings: settings::State::default(),
            slept: None,
            notice_held: false,
            leaving: None,
            press: None,
            press_origin: None,
            hover: None,
            swipe: 0.0,
            active: None,
            remembered: HashMap::new(),
            profiles: vec![ProfileEntry::of(profile, false)],
            current: profile.id.clone(),
            saved: HashMap::new(),
            menu: None,
            address: Address::new(),
            home: home::State::default(),
            safety: safety::Safety::new(),
        }
    }

    pub fn space(&self) -> SpaceId {
        self.space
    }

    pub fn mode(&self) -> SidebarMode {
        self.mode
    }

    /// The full sidebar's width (the overlay's too).
    pub fn width(&self) -> f32 {
        self.width
    }

    /// The width the content of the full sidebar has.
    pub fn inner_width(&self) -> f32 {
        self.width - 2.0 * SIDE_PAD
    }

    /// The width the window keeps for the sidebar: none in compact mode.
    pub fn sidebar_width(&self) -> f32 {
        match self.mode {
            SidebarMode::Full => self.width,
            SidebarMode::Rail => RAIL_WIDTH,
            SidebarMode::Compact => 0.0,
        }
    }

    /// Mode, width and the mode compact returns to, for the session file.
    pub fn layout(&self) -> SidebarLayout {
        SidebarLayout {
            mode: self.mode,
            width: self.width.round() as u16,
            back: self.back,
        }
    }

    pub fn set_layout(&mut self, layout: SidebarLayout) {
        self.width = f32::from(layout.width).clamp(MIN_WIDTH, MAX_WIDTH);
        self.back = layout.back;
        self.set_mode(layout.mode);
    }

    pub fn popover(&self) -> Option<Popover> {
        self.popover
    }

    /// The name the open dialog's field starts with (space or profile
    /// dialog; they share the field `space_dialog::FIELD`).
    pub fn dialog_initial(&self) -> Option<String> {
        if let Some(d) = &self.profile_dialog {
            return (!d.confirm).then(|| d.initial.clone());
        }
        self.dialog.as_ref().map(|d| d.initial.clone())
    }

    /// The key to focus when `Effect::OpenDialog` opened the delete
    /// confirm: «Cancelar». Otherwise the name field takes the focus.
    pub fn dialog_focus(&self) -> Option<Key> {
        self.profile_dialog
            .as_ref()
            .filter(|d| d.confirm)
            .map(|_| k_dialog_cancel())
    }

    pub fn profile_dialog(&self) -> Option<&ProfileDialog> {
        self.profile_dialog.as_ref()
    }

    /// A short plain notice at the lower left, gone after `UNDO_WINDOW`.
    pub fn profile_notice(&mut self, text: String) {
        self.notice = Some((text, Instant::now()));
    }

    pub fn notice(&self) -> Option<&str> {
        self.notice.as_ref().map(|(t, _)| t.as_str())
    }

    pub fn dialog(&self) -> Option<&SpaceDialog> {
        self.dialog.as_ref()
    }

    pub fn slept(&self) -> Option<&Slept> {
        self.slept.as_ref()
    }

    pub fn compact_open(&self) -> bool {
        self.compact_open
    }

    /// The browser shows `tab`: remember it for its space.
    pub fn note_active(&mut self, profile: &Profile, tab: Option<TabId>) {
        self.active = tab;
        if let Some(tab) = tab {
            if let Some(space) = profile.space_of(tab) {
                self.remembered.insert(space, tab);
                self.space = space;
            }
        }
    }

    /// Drops the undo notice once its time is up; true when the view changed.
    pub fn tick(&mut self, now: Instant) -> bool {
        // A notice that went under the pointer sends no hover change.
        let shown = self.notice.is_some() || self.slept.is_some() || self.home_notice_shown();
        self.notice_held &= shown;
        if self.notice_held {
            return false;
        }
        if self
            .notice
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_duration_since(*at) >= UNDO_WINDOW)
        {
            self.notice = None;
            return true;
        }
        if self
            .slept
            .as_ref()
            .is_some_and(|s| now.saturating_duration_since(s.at) >= UNDO_WINDOW)
        {
            self.slept = None;
            return true;
        }
        self.home_tick(now)
    }

    /// The pointer came over a notice (or left it): their time stops, and
    /// starts again in full once it leaves.
    pub(crate) fn hold_notices(&mut self, over: bool, now: Instant) {
        self.notice_held = over;
        if over {
            return;
        }
        if let Some((_, at)) = &mut self.notice {
            *at = now;
        }
        if let Some(slept) = &mut self.slept {
            slept.at = now;
        }
        self.home_notice_restart(now);
    }

    pub fn set_slept(&mut self, tabs: Vec<TabId>, now: Instant) {
        self.slept = if tabs.is_empty() {
            None
        } else {
            Some(Slept { tabs, at: now })
        };
    }

    /// The spaces the bottom row shows and how many stay behind "+N".
    pub fn bottom_row(&self, profile: &Profile) -> (Vec<SpaceId>, usize) {
        let order: Vec<SpaceId> = profile.spaces.iter().map(|s| s.id).collect();
        Session::bottom_row(&order, self.space)
    }

    /// The tabs of the active space in the order the sidebar shows them
    /// (a tab being dragged sits at its drop place).
    pub fn shown_tabs(&self, profile: &Profile) -> Vec<TabId> {
        let mut ids: Vec<TabId> = profile
            .space(self.space)
            .map(|s| s.tabs.iter().map(|t| t.id).collect())
            .unwrap_or_default();
        if let Some(Press {
            held: Held::Tab(id),
            from,
            over,
            active: true,
        }) = self.press
        {
            if ids.get(from) == Some(&id) {
                ids.remove(from);
                ids.insert(over.min(ids.len()), id);
            }
        }
        ids
    }

    /// The chips of the bottom row, a chip being dragged at its drop place.
    pub fn shown_chips(&self, profile: &Profile) -> Vec<SpaceId> {
        let (mut ids, _) = self.bottom_row(profile);
        if let Some(Press {
            held: Held::Chip(id),
            from,
            over,
            active: true,
        }) = self.press
        {
            if ids.get(from) == Some(&id) {
                ids.remove(from);
                ids.insert(over.min(ids.len()), id);
            }
        }
        ids
    }

    /// Switches to `mode`; a mode other than `Compact` is the one compact
    /// returns to.
    pub fn set_mode(&mut self, mode: SidebarMode) {
        self.mode = mode;
        if mode != SidebarMode::Compact {
            self.back = mode;
        }
        self.compact_open = false;
        self.popover = None;
        self.resize = None;
    }

    /// Ctrl+Alt+S (D5): to compact from the full sidebar or the rail, and
    /// from compact back to the mode it left.
    pub fn toggle_compact(&mut self) {
        if self.mode == SidebarMode::Compact {
            self.set_mode(self.back);
        } else {
            let back = self.mode;
            self.set_mode(SidebarMode::Compact);
            self.back = back;
        }
    }

    /// The pointer moved over the page at `x` px from its left edge: at the
    /// edge it reveals the compact sidebar, past the sidebar it hides it.
    /// True when that changed the view.
    pub fn page_pointer(&mut self, x: f32) -> bool {
        if self.mode != SidebarMode::Compact {
            return false;
        }
        let was = self.compact_open;
        if x < EDGE_REVEAL {
            self.compact_open = true;
        } else if x > self.width + 8.0 && self.popover.is_none() && self.resize.is_none() {
            self.compact_open = false;
        }
        was != self.compact_open
    }

    pub fn switch_space(&mut self, id: SpaceId, profile: &Profile) -> Vec<Effect> {
        let Some(space) = profile.space(id) else {
            return Vec::new();
        };
        self.space = id;
        self.popover = None;
        let tab = self
            .remembered
            .get(&id)
            .copied()
            .filter(|t| space.tabs.iter().any(|x| x.id == *t))
            .or_else(|| space.tabs.first().map(|t| t.id));
        vec![Effect::Show(tab)]
    }

    /// Steps `by` spaces from the active one, wrapping.
    pub fn step_space(&mut self, by: isize, profile: &Profile) -> Vec<Effect> {
        let n = profile.spaces.len() as isize;
        let Some(at) = profile.spaces.iter().position(|s| s.id == self.space) else {
            return Vec::new();
        };
        if n < 2 {
            return Vec::new();
        }
        let to = (at as isize + by).rem_euclid(n) as usize;
        self.switch_space(profile.spaces[to].id, profile)
    }

    pub fn space_number(&mut self, n: usize, profile: &Profile) -> Vec<Effect> {
        match profile.spaces.get(n.wrapping_sub(1)) {
            Some(space) => self.switch_space(space.id, profile),
            None => Vec::new(),
        }
    }

    /// The tab to show once `id` closes: the one below it, else above, in the
    /// same list; only when `id` is the active one.
    fn neighbour(&self, profile: &Profile, id: TabId) -> Option<TabId> {
        if self.active != Some(id) {
            return self.active;
        }
        let list: Vec<TabId> = match profile.space_of(id) {
            Some(space) => profile.space(space)?.tabs.iter().map(|t| t.id).collect(),
            None => profile.pinned.iter().map(|t| t.id).collect(),
        };
        let at = list.iter().position(|t| *t == id)?;
        list.get(at + 1)
            .or_else(|| at.checked_sub(1).and_then(|i| list.get(i)))
            .copied()
    }

    pub fn close_tab(&self, profile: &Profile, id: TabId) -> Vec<Effect> {
        vec![Effect::Close {
            tab: id,
            next: self.neighbour(profile, id),
        }]
    }

    pub fn new_tab(&mut self, profile: &mut Profile) -> Vec<Effect> {
        let id = profile.next_tab_id();
        let Some(space) = profile.spaces.iter_mut().find(|s| s.id == self.space) else {
            return Vec::new();
        };
        space.tabs.push(berilo_core::Tab::new(id, "about:blank"));
        vec![
            Effect::Show(Some(id)),
            self.begin_editing(String::new(), true),
        ]
    }

    /// The `n`th tab (1 to 9; 9 is the last) of the active space, for Ctrl+n.
    pub fn nth_tab(&self, n: usize, profile: &Profile) -> Vec<Effect> {
        let tabs = self.shown_tabs(profile);
        let pick = if n >= 9 {
            tabs.last()
        } else {
            tabs.get(n.wrapping_sub(1))
        };
        pick.map_or_else(Vec::new, |t| vec![Effect::Show(Some(*t))])
    }

    /// Ctrl+Tab: the next (or previous) tab of the active space.
    pub fn cycle_tab(&self, back: bool, profile: &Profile) -> Vec<Effect> {
        let tabs = self.shown_tabs(profile);
        if tabs.is_empty() {
            return Vec::new();
        }
        let at = tabs.iter().position(|t| Some(*t) == self.active);
        let n = tabs.len();
        let to = match (at, back) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        vec![Effect::Show(Some(tabs[to]))]
    }

    pub fn sleep_space(&self) -> Vec<Effect> {
        vec![Effect::SleepSpace(self.space)]
    }

    pub fn undo_sleep(&mut self) -> Vec<Effect> {
        self.notice_held = false;
        match self.slept.take() {
            Some(s) => vec![Effect::Wake(s.tabs)],
            None => Vec::new(),
        }
    }

    pub fn shortcut(&mut self, action: Shortcut, profile: &mut Profile) -> Vec<Effect> {
        let effects = self.shortcut_effects(action, profile);
        self.leaving(effects)
    }

    fn shortcut_effects(&mut self, action: Shortcut, profile: &mut Profile) -> Vec<Effect> {
        match action {
            Shortcut::NewTab => self.new_tab(profile),
            Shortcut::CloseTab => self
                .active
                .map_or_else(Vec::new, |t| self.close_tab(profile, t)),
            Shortcut::NextTab => self.cycle_tab(false, profile),
            Shortcut::PrevTab => self.cycle_tab(true, profile),
            Shortcut::Tab(n) => self.nth_tab(n, profile),
            Shortcut::Space(n) => self.space_number(n, profile),
            Shortcut::SpacePrev => self.step_space(-1, profile),
            Shortcut::SpaceNext => self.step_space(1, profile),
            Shortcut::ToggleCompact => {
                self.toggle_compact();
                Vec::new()
            }
            Shortcut::SleepSpace => self.sleep_space(),
            Shortcut::NewSpace => self.open_dialog(SpaceDialog::create(profile)),
            Shortcut::FocusAddress => self.begin_address(profile),
            Shortcut::Vault => {
                self.toggle_panel(safety::Panel::Vault);
                vec![Effect::Vault(vault::VaultClick::Toggle)]
            }
            Shortcut::Print => vec![Effect::Print],
            Shortcut::Home => self.home_button(profile),
        }
    }

    /// Escape: closes the popover, then the dialog.
    pub fn escape(&mut self) -> bool {
        if self.address_cancel() {
            return true;
        }
        if self.safety.panel.take().is_some() {
            return true;
        }
        if self.import.take().is_some() {
            return true;
        }
        if self.profile_dialog.take().is_some() {
            return true;
        }
        if self.dialog.take().is_some() {
            return true;
        }
        self.popover.take().is_some() || self.close_settings()
    }

    /// A click or activation on a keyed control.
    pub fn click(&mut self, key: Key, profile: &mut Profile) -> Vec<Effect> {
        if let Some(effects) = self.import_click(key) {
            return effects;
        }
        if let Some(effects) = self.settings_click(key) {
            return effects;
        }
        if let Some(effects) = self.home_click(key, profile) {
            return effects;
        }
        if let Some(effects) = self.profile_dialog_click(key) {
            return effects;
        }
        if let Some(effects) = self.dialog_click(key, profile) {
            return effects;
        }
        if let Some(effects) = self.safety_click(key) {
            return effects;
        }
        if key == k_back() {
            return if self.history.0 {
                vec![Effect::Back]
            } else {
                Vec::new()
            };
        }
        if key == k_forward() {
            return if self.history.1 {
                vec![Effect::Forward]
            } else {
                Vec::new()
            };
        }
        if key == k_reload() {
            return vec![Effect::Reload];
        }
        if key == address::k_address() {
            return self.begin_address(profile);
        }
        if let Some(i) = (0..suggestions::MAX_ROWS).find(|i| key == address::k_suggestion(*i)) {
            return self.pick_suggestion(i);
        }
        if key == k_new_tab() {
            return self.new_tab(profile);
        }
        if key == k_sleep_space() {
            return self.sleep_space();
        }
        if key == k_undo() {
            return self.undo_sleep();
        }
        if key == k_notice() || key == k_notice_close() {
            self.notice = None;
            self.slept = None;
            self.notice_held = false;
            return Vec::new();
        }
        if key == k_settings() {
            return self.toggle_settings();
        }
        if key == k_header() || key == k_overflow() {
            return self.toggle_popover(Popover::Spaces);
        }
        if key == k_profile() {
            return self.toggle_popover(Popover::Profiles);
        }
        if key == k_add_space() || key == k_new_space_row() {
            return self.open_dialog(SpaceDialog::create(profile));
        }
        if let Some(effects) = self.profile_click(key, profile) {
            return effects;
        }
        for tab in profile
            .pinned
            .iter()
            .chain(profile.spaces.iter().flat_map(|s| &s.tabs))
        {
            if key == k_close(tab.id) {
                return self.close_tab(profile, tab.id);
            }
        }
        let rows: Vec<SpaceId> = profile.spaces.iter().map(|s| s.id).collect();
        for id in rows {
            if key == k_row(id) {
                return self.switch_space(id, profile);
            }
            if key == k_row_edit(id) {
                self.popover = None;
                return self.open_dialog(SpaceDialog::edit(profile, id));
            }
            if key == k_row_sleep(id) {
                self.popover = None;
                return vec![Effect::SleepSpace(id)];
            }
        }
        Vec::new()
    }

    fn toggle_popover(&mut self, which: Popover) -> Vec<Effect> {
        self.popover = if self.popover == Some(which) {
            None
        } else {
            Some(which)
        };
        Vec::new()
    }

    fn open_dialog(&mut self, dialog: Option<SpaceDialog>) -> Vec<Effect> {
        self.popover = None;
        match dialog {
            Some(d) => {
                self.dialog = Some(d);
                vec![Effect::OpenDialog]
            }
            None => Vec::new(),
        }
    }

    /// The pointer area events of tab rows, pins and space chips.
    pub fn pointer(&mut self, key: Key, ev: &PointerEvent, profile: &mut Profile) -> Vec<Effect> {
        match ev.phase {
            PointerPhase::Enter | PointerPhase::Move => self.hover = Some(key),
            PointerPhase::Leave => {
                if self.hover == Some(key) {
                    self.hover = None;
                }
            }
            PointerPhase::Cancel => self.press = None,
            PointerPhase::Press => return self.press_on(key, ev, profile),
            PointerPhase::Drag => self.drag_to(ev),
            PointerPhase::Release => return self.release(ev, profile),
            _ => {}
        }
        Vec::new()
    }

    fn held_at(&self, key: Key, profile: &Profile) -> Option<(Held, usize)> {
        if let Some(i) = profile.pinned.iter().position(|t| k_pin(t.id) == key) {
            return Some((Held::Pin(profile.pinned[i].id), i));
        }
        if let Some(i) = self
            .shown_tabs(profile)
            .iter()
            .position(|t| k_tab(*t) == key)
        {
            return Some((Held::Tab(self.shown_tabs(profile)[i]), i));
        }
        let chips = self.shown_chips(profile);
        chips
            .iter()
            .position(|s| k_chip(*s) == key)
            .map(|i| (Held::Chip(chips[i]), i))
    }

    fn press_on(&mut self, key: Key, ev: &PointerEvent, profile: &Profile) -> Vec<Effect> {
        let Some((held, from)) = self.held_at(key, profile) else {
            return Vec::new();
        };
        match ev.button {
            Some(PointerButton::Right) => self.open_menu(key, held, profile),
            Some(PointerButton::Middle) => match held {
                Held::Tab(t) | Held::Pin(t) => self.close_tab(profile, t),
                Held::Chip(_) => Vec::new(),
            },
            _ => {
                self.press = Some(Press {
                    held,
                    from,
                    over: from,
                    active: false,
                });
                self.press_origin = Some(ev.pos);
                Vec::new()
            }
        }
    }

    fn drag_to(&mut self, ev: &PointerEvent) {
        let (Some(press), Some(origin)) = (self.press.as_mut(), self.press_origin) else {
            return;
        };
        let (dx, dy) = (ev.pos.0 - origin.0, ev.pos.1 - origin.1);
        if !press.active && dx.abs().max(dy.abs()) < DRAG_SLOP {
            return;
        }
        let (pitch, delta) = match press.held {
            Held::Tab(_) => (TAB_ROW + TAB_GAP, dy),
            Held::Chip(_) => (SPACE_CHIP + CHIP_GAP, dx),
            Held::Pin(_) => return,
        };
        press.active = true;
        let steps = (delta / pitch).round() as isize;
        press.over = (press.from as isize + steps).max(0) as usize;
    }

    fn release(&mut self, ev: &PointerEvent, profile: &mut Profile) -> Vec<Effect> {
        let Some(press) = self.press.take() else {
            return Vec::new();
        };
        self.press_origin = None;
        if ev.button.is_some_and(|b| b != PointerButton::Left) {
            return Vec::new();
        }
        if press.active {
            match press.held {
                Held::Tab(id) => {
                    let space = self.space;
                    profile.move_tab(id, space, press.over);
                }
                Held::Chip(id) => {
                    let (visible, _) = self.bottom_row(profile);
                    let target = visible.get(press.over.min(visible.len().saturating_sub(1)));
                    let to = target.and_then(|t| profile.spaces.iter().position(|s| s.id == *t));
                    if let Some(to) = to {
                        profile.move_space(id, to);
                    }
                }
                Held::Pin(_) => {}
            }
            return Vec::new();
        }
        match press.held {
            Held::Tab(id) | Held::Pin(id) => vec![Effect::Show(Some(id))],
            Held::Chip(id) => self.switch_space(id, profile),
        }
    }

    /// Menu item `index` of the open menu was chosen.
    pub fn menu_picked(&mut self, index: usize, profile: &mut Profile) -> Vec<Effect> {
        let effects = self.menu_effects(index, profile);
        self.leaving(effects)
    }

    fn menu_effects(&mut self, index: usize, profile: &mut Profile) -> Vec<Effect> {
        let Some(actions) = self.menu.take() else {
            return Vec::new();
        };
        let Some(Some(action)) = actions.into_iter().nth(index) else {
            return Vec::new();
        };
        match action {
            MenuAction::CloseTab(t) => self.close_tab(profile, t),
            MenuAction::SleepTab(t) => vec![Effect::Sleep(t)],
            MenuAction::Duplicate(t) => profile
                .duplicate_tab(t)
                .map_or_else(Vec::new, |n| vec![Effect::Show(Some(n))]),
            MenuAction::MoveTo(t, space) => {
                profile.move_tab(t, space, usize::MAX);
                if self.active == Some(t) {
                    self.switch_space(space, profile)
                } else {
                    Vec::new()
                }
            }
            MenuAction::Pin(t) => {
                profile.pin_tab(t);
                Vec::new()
            }
            MenuAction::Unpin(t) => {
                let space = self.space;
                profile.unpin_tab(t, space);
                Vec::new()
            }
            MenuAction::SleepSpace(s) => vec![Effect::SleepSpace(s)],
            MenuAction::EditSpace(s) => self.open_dialog(SpaceDialog::edit(profile, s)),
            MenuAction::DeleteSpace(s) => self.delete_space(s, profile),
            MenuAction::NewSpace => self.open_dialog(SpaceDialog::create(profile)),
            action @ (MenuAction::Engine(_) | MenuAction::LockAfter(_)) => {
                self.settings_menu(&action).unwrap_or_default()
            }
        }
    }

    /// The last space cannot be deleted.
    pub(crate) fn delete_space(&mut self, id: SpaceId, profile: &Profile) -> Vec<Effect> {
        if profile.spaces.len() < 2 || profile.space(id).is_none() {
            return Vec::new();
        }
        self.dialog = None;
        vec![Effect::DeleteSpace(id)]
    }

    /// The browser deleted a space: pick another.
    pub fn space_deleted(&mut self, gone: SpaceId, profile: &Profile) -> Vec<Effect> {
        self.remembered.remove(&gone);
        if self.space != gone {
            return Vec::new();
        }
        match profile.spaces.first() {
            Some(first) => self.switch_space(first.id, profile),
            None => Vec::new(),
        }
    }

    /// The scroll over the sidebar: a horizontal two-finger swipe steps the space.
    pub fn scroll(&mut self, dx: f32, dy: f32, profile: &Profile) -> Vec<Effect> {
        if dx.abs() <= dy.abs() {
            return Vec::new();
        }
        self.swipe += dx;
        if self.swipe.abs() < SWIPE_STEP {
            return Vec::new();
        }
        let by = if self.swipe > 0.0 { 1 } else { -1 };
        self.swipe = 0.0;
        self.step_space(by, profile)
    }

    /// Routes a toolkit event; the browser feeds it every event of the window.
    pub fn event(&mut self, ev: &UiEvent, profile: &mut Profile) -> Vec<Effect> {
        let effects = self.route(ev, profile);
        self.leaving(effects)
    }

    fn route(&mut self, ev: &UiEvent, profile: &mut Profile) -> Vec<Effect> {
        if let Some(effects) = self.settings_event(ev) {
            return effects;
        }
        if let Some(effects) = self.home_event(ev, profile) {
            return effects;
        }
        match ev {
            UiEvent::Activate(key) if *key == address::k_address_field() => {
                vec![Effect::SubmitAddress]
            }
            UiEvent::FieldChanged(id) if *id == address::FIELD => vec![Effect::ReadAddress],
            UiEvent::Key(key, list_key, _) if *key == address::k_address_field() => {
                self.address_key(*list_key)
            }
            // Enter and Space never accept a sheet (threat model 5.1).
            UiEvent::Activate(key)
                if safety::SheetButton::from_key(*key).is_some_and(|b| b.accepts()) =>
            {
                Vec::new()
            }
            UiEvent::HoverChanged(key, over) if is_notice_key(*key) => {
                self.hold_notices(*over, Instant::now());
                Vec::new()
            }
            // A press in a dialog's name field only places the caret; Enter submits.
            UiEvent::Click(key) if *key == k_dialog_name() => Vec::new(),
            UiEvent::Click(key) | UiEvent::Activate(key) => self.click(*key, profile),
            UiEvent::Pointer(key, p) => match resize::grip_of(*key) {
                Some(grip) => self.resize_pointer(grip, *key, p),
                None => self.pointer(*key, p, profile),
            },
            UiEvent::Scroll(_, dx, dy) => self.scroll(*dx, *dy, profile),
            UiEvent::MiddleClick(key) => {
                if let Some(effects) = self.home_middle(*key, profile) {
                    return effects;
                }
                let tab = profile
                    .pinned
                    .iter()
                    .chain(profile.spaces.iter().flat_map(|s| &s.tabs))
                    .find(|t| k_close(t.id) == *key || k_tab(t.id) == *key)
                    .map(|t| t.id);
                tab.map_or_else(Vec::new, |t| self.close_tab(profile, t))
            }
            UiEvent::Escape => {
                if let Some(effects) = self.escape_package() {
                    return effects;
                }
                if let Some(effects) = self.escape_sheet() {
                    return effects;
                }
                self.escape();
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

pub fn k_new_space_row() -> Key {
    Key::named("space-new-row")
}

/// The keyboard shortcuts, by the id `WindowOptions::shortcuts` carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shortcut {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    Tab(usize),
    Space(usize),
    SpacePrev,
    SpaceNext,
    ToggleCompact,
    SleepSpace,
    NewSpace,
    FocusAddress,
    Vault,
    Print,
    Home,
}

const ID_TAB_DIGIT: u16 = 10;
const ID_SPACE_DIGIT: u16 = 20;

impl Shortcut {
    pub fn id(self) -> u16 {
        match self {
            Shortcut::NewTab => 1,
            Shortcut::CloseTab => 2,
            Shortcut::NextTab => 3,
            Shortcut::PrevTab => 4,
            Shortcut::Tab(n) => ID_TAB_DIGIT + n as u16,
            Shortcut::Space(n) => ID_SPACE_DIGIT + n as u16,
            Shortcut::SpacePrev => 30,
            Shortcut::SpaceNext => 31,
            Shortcut::ToggleCompact => 32,
            Shortcut::SleepSpace => 33,
            Shortcut::NewSpace => 34,
            Shortcut::FocusAddress => 35,
            Shortcut::Vault => 36,
            Shortcut::Print => 37,
            Shortcut::Home => 38,
        }
    }

    pub fn from_id(id: u16) -> Option<Shortcut> {
        Some(match id {
            1 => Shortcut::NewTab,
            2 => Shortcut::CloseTab,
            3 => Shortcut::NextTab,
            4 => Shortcut::PrevTab,
            11..=19 => Shortcut::Tab(usize::from(id - ID_TAB_DIGIT)),
            21..=29 => Shortcut::Space(usize::from(id - ID_SPACE_DIGIT)),
            30 => Shortcut::SpacePrev,
            31 => Shortcut::SpaceNext,
            32 => Shortcut::ToggleCompact,
            33 => Shortcut::SleepSpace,
            34 => Shortcut::NewSpace,
            35 => Shortcut::FocusAddress,
            36 => Shortcut::Vault,
            37 => Shortcut::Print,
            38 => Shortcut::Home,
            _ => return None,
        })
    }

    /// Every registered key combination.
    pub fn all() -> Vec<celestina_app::Shortcut> {
        const DIGIT_ZERO: u32 = 0x30;
        const KEY_TAB: u32 = 0xff09;
        const KEY_LEFT_TAB: u32 = 0xfe20;
        const KEY_LEFT: u32 = 0xff51;
        const KEY_RIGHT: u32 = 0xff53;
        const KEY_HOME: u32 = 0xff50;
        let combo = |s: Shortcut, keysym: u32, ctrl, shift, alt| celestina_app::Shortcut {
            id: s.id(),
            keysym,
            ctrl,
            shift,
            alt,
        };
        let mut out = vec![
            combo(Shortcut::NewTab, u32::from(b't'), true, false, false),
            combo(Shortcut::CloseTab, u32::from(b'w'), true, false, false),
            combo(Shortcut::NextTab, KEY_TAB, true, false, false),
            combo(Shortcut::PrevTab, KEY_LEFT_TAB, true, true, false),
            combo(Shortcut::SpacePrev, KEY_LEFT, true, false, true),
            combo(Shortcut::SpaceNext, KEY_RIGHT, true, false, true),
            combo(Shortcut::ToggleCompact, u32::from(b's'), true, false, true),
            combo(Shortcut::SleepSpace, u32::from(b'z'), true, false, true),
            combo(Shortcut::NewSpace, u32::from(b'n'), true, false, true),
            combo(Shortcut::FocusAddress, u32::from(b'l'), true, false, false),
            combo(Shortcut::Print, u32::from(b'p'), true, false, false),
            combo(Shortcut::Home, KEY_HOME, false, false, true),
            // Reserved: never sent to the page (7.5).
            combo(Shortcut::Vault, u32::from(b'L'), true, true, false),
            combo(Shortcut::Vault, u32::from(b'l'), true, true, false),
        ];
        for n in 1..=9usize {
            let digit = DIGIT_ZERO + n as u32;
            out.push(combo(Shortcut::Tab(n), digit, true, false, false));
            out.push(combo(Shortcut::Space(n), digit, true, false, true));
        }
        out
    }
}

/// A flex box whose children sit on its middle line.
pub fn centred(mut node: View) -> View {
    node.style.align_items = taffy::AlignItems::CENTER;
    node
}

/// The keys of a notice and of what it holds, whose hover holds its time.
fn is_notice_key(key: Key) -> bool {
    [
        k_notice(),
        k_notice_close(),
        k_undo(),
        home::k_notice(),
        home::k_notice_close(),
        home::k_undo(),
    ]
    .contains(&key)
}

/// A card over the window's own content on the suite's in-window glass:
/// the glass tint and the floating edge over the window blurred behind it
/// (not a compositor plate, which sees only what lies behind the window).
pub fn floating_card(node: View) -> View {
    node.fill(Role::GlassTint)
        .stroke(Role::HairlineFloating)
        .frosted()
}

/// A glyph in `role`'s ink.
pub fn glyph(key: Key, name: &'static str, size: f32, role: Role) -> View {
    view::icon(key, name, size).tint(role)
}

/// The profile's colour as a paint ink; the accent when it has none.
pub fn profile_ink(colour: &str) -> celestina_ui::Ink {
    match celestina_paint::Color::hex(colour) {
        Ok(c) => celestina_ui::Ink::literal(c),
        Err(_) => celestina_ui::Ink::of(Role::Accent),
    }
}

/// A round dot of the profile's colour.
pub fn dot(key: Key, colour: &str, size: f32) -> View {
    view::draw(
        key,
        vec![celestina_ui::DrawPart {
            shape: celestina_ui::DrawShape::Plate { radius: size / 2.0 },
            ink: profile_ink(colour),
        }],
    )
    .size(size, size)
}

/// What the address bar shows for a tab until the address field exists: the
/// host of its URL.
pub fn display_host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    rest.split(['/', '?', '#']).next().unwrap_or("").to_owned()
}

/// Whether a press landed on what opens or closes a popover itself, which
/// then handles its own click.
pub fn toggles_popover(under: &[Key]) -> bool {
    under
        .iter()
        .any(|k| *k == k_header() || *k == k_overflow() || *k == k_profile())
}
