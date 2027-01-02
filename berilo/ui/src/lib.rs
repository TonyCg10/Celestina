//! Berilo's interface: sidebar, pins, spaces, menus, space dialog and compact mode, and the state they keep beside the profile.
#![forbid(unsafe_code)]

pub mod address;
pub mod compact;
pub mod favicons;
pub mod finder;
pub mod home;
pub mod import;
pub mod link_sheet;
pub mod list;
pub mod page_menu;
pub mod panels;
pub mod pins;
pub mod preview;
pub mod profile_dialog;
pub mod profile_menu;
pub mod rail;
pub mod reader;
pub mod resize;
pub mod safety;
pub mod settings;
pub mod sheets;
pub mod shield;
pub mod sidebar;
pub mod space_dialog;
pub mod spaces;
pub mod tabs;
pub mod translate;
pub mod window;

#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

// The paths these modules had inside the `berilo` package.
use berilo_copy as copy;
use berilo_dark as dark;
use berilo_downloads as downloads;
use berilo_guard as guard;
use berilo_prompts as prompts;
use berilo_settings as prefs;
use berilo_settings_ui as prefs_ui;
use berilo_web as web;

use berilo_core::{
    Profile, Session, SidebarLayout, SidebarMode, SpaceId, TabId, SIDEBAR_DEFAULT, SIDEBAR_MAX,
    SIDEBAR_MIN,
};
use berilo_page::zoom::Step;
use celestina_app::{Key, MenuItem, Notice, NoticeAction, NoticeKind};
use celestina_paint::{Role, Theme};
use celestina_ui::{view, Ink, PointerButton, PointerEvent, PointerPhase, UiEvent, View};

use crate::prefs::{AfterClose, Density, NewTab, Side};
pub use crate::prefs_ui::Shortcut;

pub use crate::web::frame::Frame;
pub use crate::web::kit::{centred, display_host, floating_card, glyph, line, spread, text_style};
pub use crate::web::{suggestions, vault_menu as vault};
use address::{Address, AddressPlace};
use profile_dialog::ProfileDialog;
use profile_menu::{ProfileEntry, ProfileState};
use space_dialog::SpaceDialog;

/// The smallest window Berilo opens.
pub const MIN_SIZE: (u32, u32) = (640, 420);

/// The key of the page area, which the window fills and the views measure.
pub fn page_key() -> Key {
    Key::named("page")
}

// Token candidates: the preview's measures, none named by the tokens yet.
/// The full sidebar's width range and default, in px (D1).
pub const MIN_WIDTH: f32 = SIDEBAR_MIN as f32;
pub const MAX_WIDTH: f32 = SIDEBAR_MAX as f32;
pub const DEFAULT_WIDTH: f32 = SIDEBAR_DEFAULT as f32;
/// The drag band's width.
pub const HANDLE_WIDTH: f32 = 8.0;
/// Padding between the sidebar's edge and its content.
pub const SIDE_PAD: f32 = 6.0;
pub const TOP_ROW: f32 = 48.0;
pub const ADDRESS_HEIGHT: f32 = 40.0;
pub const ADDRESS_RADIUS: f32 = 12.0;
pub const PIN_HEIGHT: f32 = 44.0;
pub const SPACE_HEADER: f32 = 32.0;
pub const TAB_ROW: f32 = 36.0;
/// The compact density's rows; token candidates.
pub const TAB_ROW_COMPACT: f32 = 30.0;
pub const PIN_HEIGHT_COMPACT: f32 = 36.0;
pub const TAB_RADIUS: f32 = 10.0;
pub const TAB_GAP: f32 = 2.0;
pub const BOTTOM_ROW: f32 = 40.0;
pub const SPACE_CHIP: f32 = 28.0;
pub const CHIP_GAP: f32 = 4.0;
pub const POPOVER_PAD: f32 = 8.0;
pub const POPOVER_ROW: f32 = 40.0;
/// The pointer this close to the page's left edge shows the compact sidebar.
pub const EDGE_REVEAL: f32 = 6.0;
/// Horizontal travel of a two-finger swipe that changes space.
pub const SWIPE_STEP: f32 = 60.0;
/// A press that moves this far is a drag.
pub const DRAG_SLOP: f32 = 6.0;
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
pub fn k_sidebar() -> Key {
    Key::named("sidebar")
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

/// What the interface asks of the window; the browser does these because they
/// touch the engine, the clock or the window.
#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// Pauses or resumes the image zoom until Berilo is closed.
    PauseZoom,
    /// A press on the gallery card that the window acts on.
    Gallery(crate::web::gallery::Click),
    /// A press on the capture's capsule or cards.
    Capture(crate::web::capture::Click),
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
    /// A right click's menu, at the pointer.
    Menu(Key, Vec<MenuItem>),
    /// A menu under the control keyed so.
    Dropdown(Key, Vec<MenuItem>),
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
    /// Open this address in a new tab, as the finder does.
    OpenTab(String),
    /// The person chose on the sheet in front.
    Sheet(crate::guard::SheetId, safety::SheetChoice),
    /// The shield's switch: the blocker is off (true) or on for the site.
    BlockingOff(bool),
    /// The shield's dark mode choice for the site; `None` follows the setting.
    Dark(Option<crate::dark::SiteDark>),
    /// The person answers this site's cookie notices from now on.
    CookiesByHand(String),
    /// Delete this site's cookies and storage.
    ClearSite(String),
    /// Reading mode's buttons, shortcut and card.
    Reader(reader::ReaderClick),
    /// "Deshacer" on the skipped sponsor's capsule.
    SponsorUndo,
    /// The link sheet's answer: open the waiting addresses in this profile.
    OpenLinks(berilo_core::ProfileId),
    DownloadAction(berilo_engine::DownloadId, crate::downloads::Action),
    /// Open the downloads folder.
    DownloadsFolder,
    /// Drop the finished rows of the list.
    DownloadsClear,
    /// A click in the vault menu or on its key.
    Vault(vault::VaultClick),
    /// The sharing indicator was clicked: the shown tab's share ends.
    StopShare,
    /// The address bar's button: the floating video comes back to its tab.
    BringFloat,
    /// The same button while a video plays: it goes to the floating window.
    FloatVideo,
    /// The address bar's button: opens or closes the translation card.
    TranslateCard,
    /// A language was picked, and what for.
    Language(crate::web::translate_card::Slot, berilo_translate::Lang),
    /// Print the shown page to PDF and open it in Calcita.
    Print,
    Zoom(Step),
    /// Count what Zen and Floorp hold and show the import card.
    ImportScan,
    /// "Importar": read these browsers and merge them into their profiles.
    ImportRun(Vec<berilo_core::import::Browser>),
    /// A setting changed: the window applies and keeps it.
    SettingsChanged(Box<crate::prefs::Settings>),
    /// What the settings page asks of the window.
    SettingsAsk(Box<crate::prefs_ui::Event>),
    /// "Hacer predeterminado": set Berilo as the default browser.
    DefaultBrowser,
    /// The vault page's "Conectar": the window reads the email field and calls `vault_connect`.
    ReadVaultEmail,
    VaultConnect(String),
    VaultLockNow,
    VaultDisconnect,
    /// The vault page came up: what own password is there.
    VaultAskOwn,
    VaultOwnSet,
    VaultOwnRemove,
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
    /// A row of the page's menu, on the page it opened on.
    Page(berilo_engine::ViewId, page_menu::PageAction),
}

/// What a menu item does, by its index in the opened menu.
#[derive(Clone, Debug, PartialEq)]
pub enum MenuAction {
    /// A row of the vault menu's drop-downs.
    Vault(vault::MenuClick),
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
    SwitchSpace(SpaceId),
    SwitchProfile(berilo_core::ProfileId),
    NewProfile,
    EditProfile(berilo_core::ProfileId),
    OpenProfileWindow(berilo_core::ProfileId),
    /// A language, and what it is picked for.
    Language(crate::web::translate_card::Slot, berilo_translate::Lang),
    /// An option of the menu of the settings row of this id.
    Setting(&'static str, usize),
    /// A row of the page's menu, for the page it opened on.
    Page(berilo_engine::ViewId, page_menu::PageAction),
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
    /// Where the dragged row is, px along its axis from the first slot.
    pub(crate) at: f32,
}

/// The notice's action ids: what "Deshacer" undoes.
pub const UNDO_SLEEP: u32 = 1;
pub const UNDO_HIDE: u32 = 2;

pub struct Ui {
    pub(crate) space: SpaceId,
    /// Whether the page in front can go back and forward.
    pub(crate) history: (bool, bool),
    /// The pages' icons, per tab.
    pub favicons: favicons::Favicons,
    pub(crate) mode: SidebarMode,
    /// The full sidebar's width: the live one while it is dragged, else the
    /// last one (the compact overlay and a return from the rail use it).
    pub(crate) width: f32,
    /// The mode `Compact` returns to; never `Compact`.
    pub(crate) back: SidebarMode,
    pub(crate) resize: Option<resize::Drag>,
    pub(crate) compact_open: bool,
    pub(crate) dialog: Option<SpaceDialog>,
    pub(crate) profile_dialog: Option<ProfileDialog>,
    /// The notice the window has yet to show.
    pub(crate) outbox: Option<(Notice, Option<NoticeAction>)>,
    pub(crate) import: Option<import::ImportCard>,
    pub settings: settings::State,
    /// The tabs "Dormir el espacio" put to sleep, for its undo.
    pub(crate) slept: Vec<TabId>,
    /// The profile `switch_profile` left, until the next `adopt_profile`.
    pub(crate) leaving: Option<berilo_core::ProfileId>,
    pub(crate) press: Option<Press>,
    pub(crate) press_origin: Option<(f32, f32)>,
    /// The row just dropped, while it glides into its slot.
    pub(crate) settle: Option<Held>,
    pub(crate) list: list::ListScroll,
    pub(crate) hover: Option<Key>,
    pub(crate) swipe: f32,
    pub(crate) active: Option<TabId>,
    /// The tabs shown, the latest last.
    pub(crate) recent: Vec<TabId>,
    /// New tabs that stay empty instead of showing home.
    pub(crate) plain: HashSet<TabId>,
    /// The page area's width at the last tick.
    pub page_width: f32,
    /// Addresses waiting for the person to pick a profile.
    pub(crate) link: Vec<String>,
    /// The tab each space last showed.
    pub(crate) remembered: HashMap<SpaceId, TabId>,
    pub(crate) profiles: Vec<ProfileEntry>,
    pub(crate) current: berilo_core::ProfileId,
    pub(crate) saved: HashMap<berilo_core::ProfileId, ProfileState>,
    pub(crate) menu: Option<Vec<Option<MenuAction>>>,
    pub(crate) address: Address,
    pub(crate) home: home::State,
    pub(crate) safety: safety::Safety,
    pub(crate) reader: reader::State,
    /// What the page in front asked of the window.
    pub web: crate::web::Web,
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
            dialog: None,
            profile_dialog: None,
            outbox: None,
            import: None,
            settings: settings::State::default(),
            slept: Vec::new(),
            leaving: None,
            press: None,
            press_origin: None,
            settle: None,
            list: list::ListScroll::default(),
            hover: None,
            swipe: 0.0,
            active: None,
            recent: Vec::new(),
            plain: HashSet::new(),
            page_width: 0.0,
            link: Vec::new(),
            remembered: HashMap::new(),
            profiles: vec![ProfileEntry::of(profile, false)],
            current: profile.id.clone(),
            saved: HashMap::new(),
            menu: None,
            address: Address::new(),
            home: home::State::default(),
            safety: safety::Safety::new(),
            reader: reader::State::default(),
            web: crate::web::Web::default(),
        }
    }

    /// Whether something of Berilo takes the page's place or sits over it.
    pub fn covers_page(&self, profile: &Profile) -> bool {
        self.safety.dim || self.covers_undimmed(profile)
    }

    /// The same, but for the dimming while the pinentry asks.
    pub fn covers_undimmed(&self, profile: &Profile) -> bool {
        self.settings.open || self.is_home(profile) || self.over_undimmed()
    }

    /// Whether something of Berilo sits over the page area's place.
    pub fn over_page(&self) -> bool {
        self.safety.dim || self.over_undimmed()
    }

    fn over_undimmed(&self) -> bool {
        self.settings.packages.install.is_some()
            || self.web.gallery.open.is_some()
            || self.web.capture.card.is_some()
            || self.sheet().is_some()
            || self.panel().is_some()
            || self.dialog.is_some()
            || self.profile_dialog.is_some()
            || self.import.is_some()
            || !self.link.is_empty()
            || self.address.editing
    }

    pub fn space(&self) -> SpaceId {
        self.space
    }

    /// Whether the sidebar is at the window's right.
    pub fn right(&self) -> bool {
        self.settings.values.sidebar_side == Side::Right
    }

    /// `node`, placed from the left edge, placed from the right one when the
    /// sidebar is there.
    pub(crate) fn mirrored(&self, mut node: View) -> View {
        if self.right() {
            node.style.inset.right = node.style.inset.left;
            node.style.inset.left = taffy::LengthPercentageAuto::auto();
        }
        node
    }

    /// [`Ui::mirrored`] for what hangs from a control: the icon column's top
    /// bar gives places in the window already, whichever side the column is on.
    pub(crate) fn hung(&self, node: View) -> View {
        if self.mode == SidebarMode::Rail {
            node
        } else {
            self.mirrored(node)
        }
    }

    /// The height of a tab row at the chosen density.
    pub fn tab_row_height(&self) -> f32 {
        if self.mode == SidebarMode::Rail {
            return self.frame().element;
        }
        match self.settings.values.density {
            Density::Normal => TAB_ROW,
            Density::Compact => TAB_ROW_COMPACT,
        }
    }

    /// The height of a pinned tab at the chosen density.
    pub fn pin_height(&self) -> f32 {
        if self.mode == SidebarMode::Rail {
            return self.frame().element;
        }
        match self.settings.values.density {
            Density::Normal => PIN_HEIGHT,
            Density::Compact => PIN_HEIGHT_COMPACT,
        }
    }

    /// The measures of the icon column's frame at the chosen thickness.
    pub fn frame(&self) -> Frame {
        Frame::of(self.settings.values.bar_thickness)
    }

    pub fn mode(&self) -> SidebarMode {
        self.mode
    }

    /// The full sidebar's width (the overlay's too).
    pub fn width(&self) -> f32 {
        self.width
    }

    /// The width the content of the full sidebar has.
    pub fn inner_width(&self, theme: &Theme) -> f32 {
        // The full sidebar is a plate: its margin comes out of the width.
        let margin = match self.mode {
            SidebarMode::Full => window::page_inset(self, theme),
            SidebarMode::Rail | SidebarMode::Compact => 0.0,
        };
        self.width - margin - 2.0 * SIDE_PAD
    }

    /// The width the window keeps for the sidebar: none in compact mode.
    pub fn sidebar_width(&self) -> f32 {
        match self.mode {
            SidebarMode::Full => self.width,
            SidebarMode::Rail => self.frame().thickness,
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

    /// The name the open dialog's field starts with (space or profile
    /// dialog; they share the field `space_dialog::FIELD`).
    pub fn dialog_initial(&self) -> Option<String> {
        if let Some(d) = &self.profile_dialog {
            return (!d.confirm).then(|| d.initial.clone());
        }
        let dialog = self.dialog.as_ref().filter(|d| d.confirm.is_none());
        dialog.map(|d| d.initial.clone())
    }

    /// The key to focus when `Effect::OpenDialog` opened the delete
    /// confirm: «Cancelar». Otherwise the name field takes the focus.
    pub fn dialog_focus(&self) -> Option<Key> {
        self.profile_dialog
            .as_ref()
            .filter(|d| d.confirm)
            .map(|_| k_dialog_cancel())
            .or_else(|| {
                let dialog = self.dialog.as_ref().filter(|d| d.confirm.is_some());
                dialog.map(|_| celestina_app_pieces::cancel_key(space_dialog::PREFIX))
            })
    }

    pub fn profile_dialog(&self) -> Option<&ProfileDialog> {
        self.profile_dialog.as_ref()
    }

    /// A plain notice (profile created, deleted…).
    pub fn profile_notice(&mut self, text: String) {
        self.post("check", text, None);
    }

    /// Leaves a notice for the window to show; `undo` adds "Deshacer".
    pub fn post(&mut self, icon: &'static str, text: String, undo: Option<u32>) {
        let notice = Notice {
            icon,
            text,
            kind: NoticeKind::Info,
        };
        let action = undo.map(|id| NoticeAction {
            label: crate::copy::UNDO.to_owned(),
            id,
        });
        self.outbox = Some((notice, action));
    }

    pub fn take_notice(&mut self) -> Option<(Notice, Option<NoticeAction>)> {
        self.outbox.take()
    }

    pub fn dialog(&self) -> Option<&SpaceDialog> {
        self.dialog.as_ref()
    }

    pub fn slept(&self) -> &[TabId] {
        &self.slept
    }

    pub fn compact_open(&self) -> bool {
        self.compact_open
    }

    /// The browser shows `tab`: remember it for its space.
    pub fn note_active(&mut self, profile: &Profile, tab: Option<TabId>) {
        self.active = tab;
        if let Some(tab) = tab {
            self.recent.retain(|t| *t != tab);
            self.recent.push(tab);
            if let Some(space) = profile.space_of(tab) {
                self.remembered.insert(space, tab);
                self.space = space;
            }
        }
    }

    pub fn set_slept(&mut self, tabs: Vec<TabId>) {
        if !tabs.is_empty() {
            let text = crate::copy::slept_notice(tabs.len());
            self.post("moon", text, Some(UNDO_SLEEP));
        }
        self.slept = tabs;
    }

    /// The spaces the bottom row shows and how many stay behind "+N".
    pub fn bottom_row(&self, profile: &Profile) -> (Vec<SpaceId>, usize) {
        let order: Vec<SpaceId> = profile.spaces.iter().map(|s| s.id).collect();
        // What the chips leave: the margins and the corner (31), a "+NN"
        // chip, downloads and settings (113).
        let room = (self.width - 144.0) / (SPACE_CHIP + CHIP_GAP);
        Session::bottom_row(&order, self.space, room.max(1.0) as usize)
    }

    /// The tabs of the active space in the order the sidebar shows them.
    pub fn shown_tabs(&self, profile: &Profile) -> Vec<TabId> {
        profile
            .space(self.space)
            .map(|s| s.tabs.iter().map(|t| t.id).collect())
            .unwrap_or_default()
    }

    /// The chips of the bottom row.
    pub fn shown_chips(&self, profile: &Profile) -> Vec<SpaceId> {
        self.bottom_row(profile).0
    }

    /// Switches to `mode`; a mode other than `Compact` is the one compact
    /// returns to.
    pub fn set_mode(&mut self, mode: SidebarMode) {
        self.mode = mode;
        if mode != SidebarMode::Compact {
            self.back = mode;
        }
        self.compact_open = false;
        self.resize = None;
    }

    /// The compact keys (D5): to compact from the full sidebar or the rail, and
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
        // The distance from the page's edge the sidebar is on.
        let x = if self.right() { self.page_width - x } else { x };
        if x < EDGE_REVEAL {
            self.compact_open = true;
        } else if x > self.width + 8.0 && self.resize.is_none() {
            self.compact_open = false;
        }
        was != self.compact_open
    }

    pub fn switch_space(&mut self, id: SpaceId, profile: &Profile) -> Vec<Effect> {
        let Some(space) = profile.space(id) else {
            return Vec::new();
        };
        self.space = id;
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
        if self.settings.values.after_close == AfterClose::LastUsed {
            let last = self
                .recent
                .iter()
                .rev()
                .find(|t| **t != id && list.contains(t));
            if let Some(last) = last {
                return Some(*last);
            }
        }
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

    /// A new tab, showing what the person set; the address field takes the
    /// focus unless the tab loads an address of theirs.
    pub fn new_tab(&mut self, profile: &mut Profile) -> Vec<Effect> {
        let (mut effects, loads) = self.add_new_tab(profile);
        if !effects.is_empty() && !loads {
            effects.push(self.begin_editing(String::new(), AddressPlace::Home));
        }
        effects
    }

    /// A window's blank tab of its own: as a new tab, the focus left alone.
    pub fn open_new_tab(&mut self, profile: &mut Profile) -> Vec<Effect> {
        self.add_new_tab(profile).0
    }

    /// A new tab may take the id of a closed one: nothing of that one holds.
    pub(crate) fn forget_tab_number(&mut self, id: TabId) {
        self.recent.retain(|t| *t != id);
        self.plain.remove(&id);
    }

    /// The tab and whether it loads an address.
    fn add_new_tab(&mut self, profile: &mut Profile) -> (Vec<Effect>, bool) {
        let id = profile.next_tab_id();
        let Some(space) = profile.spaces.iter_mut().find(|s| s.id == self.space) else {
            return (Vec::new(), false);
        };
        let values = &self.settings.values;
        let address = (values.new_tab == NewTab::Address && !values.new_tab_address.is_empty())
            .then(|| values.new_tab_address.clone());
        let blank = values.new_tab == NewTab::Blank;
        self.forget_tab_number(id);
        if blank {
            self.plain.insert(id);
        }
        let loads = address.is_some();
        let url = address.unwrap_or_else(|| "about:blank".to_owned());
        space.tabs.push(berilo_core::Tab::new(id, url));
        (vec![Effect::Show(Some(id))], loads)
    }

    /// The `n`th tab (1 to 9; 9 is the last) of the active space, by its number key.
    pub fn nth_tab(&self, n: usize, profile: &Profile) -> Vec<Effect> {
        let tabs = self.shown_tabs(profile);
        let pick = if n >= 9 {
            tabs.last()
        } else {
            tabs.get(n.wrapping_sub(1))
        };
        pick.map_or_else(Vec::new, |t| vec![Effect::Show(Some(*t))])
    }

    /// The next (or previous) tab of the active space.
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
        let tabs = std::mem::take(&mut self.slept);
        if tabs.is_empty() {
            Vec::new()
        } else {
            vec![Effect::Wake(tabs)]
        }
    }

    /// A press on the page area, which the toolkit does not report as a press
    /// outside: the in-window panel and the suggestions close. True when
    /// something did.
    pub fn page_pressed(&mut self) -> bool {
        let typing = self.address_cancel();
        let panel = self.safety.panel.take().is_some();
        typing || panel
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
            Shortcut::Finder => self.toggle_finder(profile),
            Shortcut::Vault => vec![Effect::Vault(vault::VaultClick::Toggle)],
            Shortcut::Print => vec![Effect::Print],
            Shortcut::Reader => vec![Effect::Reader(reader::ReaderClick::Toggle)],
            Shortcut::ZoomIn => vec![Effect::Zoom(Step::In)],
            Shortcut::ZoomOut => vec![Effect::Zoom(Step::Out)],
            Shortcut::ZoomReset => vec![Effect::Zoom(Step::Reset)],
            Shortcut::Home => self.home_button(profile),
            Shortcut::Back => self.history.0.then_some(Effect::Back).into_iter().collect(),
            Shortcut::Forward => {
                let walk = self.history.1.then_some(Effect::Forward);
                walk.into_iter().collect()
            }
            Shortcut::Reload => vec![Effect::Reload],
            Shortcut::ImageZoom => vec![Effect::PauseZoom],
            Shortcut::Reserved => Vec::new(),
        }
    }

    /// Escape: closes what is open over the window, one thing at a time.
    pub fn escape(&mut self) -> bool {
        if self.address_cancel() {
            return true;
        }
        // The dialogs in the order they are drawn, the front one first.
        if !std::mem::take(&mut self.link).is_empty() {
            return true;
        }
        if self.web.gallery.close() {
            return true;
        }
        if self.web.capture.card.take().is_some() {
            return true;
        }
        if self.import.take().is_some() {
            return true;
        }
        if self.escape_settings_dialog() {
            return true;
        }
        if self.safety.panel.take().is_some() {
            return true;
        }
        if self.profile_dialog.take().is_some() {
            return true;
        }
        if self.dialog.take().is_some() {
            return true;
        }
        self.close_settings()
    }

    /// A click or activation on a keyed control.
    pub fn click(&mut self, key: Key, profile: &mut Profile) -> Vec<Effect> {
        if let Some(effects) = self.link_click(key) {
            return effects;
        }
        let (took, click) = self.web.gallery.click(key);
        if took {
            return click.map(Effect::Gallery).into_iter().collect();
        }
        let (took, click) = self.web.capture.click(key);
        if took {
            return click.map(Effect::Capture).into_iter().collect();
        }
        if let Some(effects) = self.import_click(key) {
            return effects;
        }
        if let Some(effects) = self.settings_click(key, profile) {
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
        for (button, action) in [
            (k_back(), Shortcut::Back),
            (k_forward(), Shortcut::Forward),
            (k_reload(), Shortcut::Reload),
        ] {
            if key == button {
                return self.shortcut_effects(action, profile);
            }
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
        if key == k_settings() {
            return self.toggle_settings();
        }
        if key == k_header() || key == k_overflow() {
            let menu = spaces::list_menu(self, profile);
            return self.dropdown(key, menu);
        }
        if key == k_profile() {
            let menu = profile_menu::menu(self);
            return self.dropdown(key, menu);
        }
        if key == k_add_space() {
            return self.open_dialog(SpaceDialog::create(profile));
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
        Vec::new()
    }

    fn open_dialog(&mut self, dialog: Option<SpaceDialog>) -> Vec<Effect> {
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
        // The second press of a double click on the empty part of the list.
        if key == list::k_tab_wheel()
            && ev.phase == PointerPhase::Press
            && ev.button == Some(PointerButton::Left)
            && ev.clicks == 2
        {
            return self.toggle_finder(profile);
        }
        if key == k_header() {
            match (ev.phase, ev.button) {
                (PointerPhase::Press, Some(PointerButton::Right)) => {
                    let menu = spaces::space_menu(profile, self.space);
                    return self.dropdown(key, menu);
                }
                (PointerPhase::Release, Some(PointerButton::Left)) => {
                    return self.click(key, profile);
                }
                // The hover below; a press or a wheel does nothing here.
                (PointerPhase::Enter | PointerPhase::Move | PointerPhase::Leave, _) => {}
                _ => return Vec::new(),
            }
        }
        match ev.phase {
            PointerPhase::Enter | PointerPhase::Move => self.hover = Some(key),
            PointerPhase::Leave => {
                if self.hover == Some(key) {
                    self.hover = None;
                }
            }
            PointerPhase::Cancel => self.press = None,
            PointerPhase::Press => return self.press_on(key, ev, profile),
            PointerPhase::Drag => self.drag_to(ev, profile),
            PointerPhase::Wheel { dx, dy, notches } => {
                return if dx.abs() > dy.abs() {
                    self.scroll(dx, dy, profile)
                } else {
                    self.tab_wheel(notches, dy, profile)
                };
            }
            PointerPhase::Release => return self.release(ev, profile),
            _ => {}
        }
        Vec::new()
    }

    fn over_list(&self, key: Key, profile: &Profile) -> bool {
        key == k_new_tab()
            || self
                .shown_tabs(profile)
                .iter()
                .any(|t| k_tab(*t) == key || k_close(*t) == key)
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
                self.settle = None;
                self.press = Some(Press {
                    held,
                    from,
                    over: from,
                    active: false,
                    at: 0.0,
                });
                self.press_origin = Some(ev.pos);
                Vec::new()
            }
        }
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
            self.settle = Some(press.held);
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
            MenuAction::SwitchSpace(s) => self.switch_space(s, profile),
            MenuAction::SwitchProfile(id) if id != self.current => self.switch_profile(profile, id),
            MenuAction::SwitchProfile(_) => Vec::new(),
            MenuAction::NewProfile => self.open_profile_create(),
            MenuAction::EditProfile(id) => match self.profiles.iter().position(|p| p.id == id) {
                Some(i) => self.open_profile_edit(i),
                None => Vec::new(),
            },
            MenuAction::OpenProfileWindow(id) => vec![Effect::NewWindow(id)],
            MenuAction::Page(view, action) => vec![Effect::Page(view, action)],
            MenuAction::Setting(id, index) => self.settings_menu(id, index),
            MenuAction::Language(slot, lang) => vec![Effect::Language(slot, lang)],
            MenuAction::Vault(click) => vec![Effect::Vault(vault::VaultClick::Menu(click))],
        }
    }

    /// Asks before deleting; the last space cannot be deleted.
    pub(crate) fn delete_space(&mut self, id: SpaceId, profile: &Profile) -> Vec<Effect> {
        let tabs = profile.space(id).map(|s| s.tabs.len());
        let dialog = SpaceDialog::edit(profile, id).filter(|_| profile.spaces.len() > 1);
        match dialog {
            Some(mut dialog) => {
                dialog.confirm = tabs;
                self.open_dialog(Some(dialog))
            }
            None => Vec::new(),
        }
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
        if dx.abs() <= dy.abs() || !self.settings.values.swipe_spaces {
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
        // A click anywhere ends a recording; on the keys it starts again.
        if matches!(ev, UiEvent::Click(_) | UiEvent::Activate(_)) {
            self.stop_recording();
        }
        let effects = self.route(ev, profile);
        self.leaving(effects)
    }

    fn route(&mut self, ev: &UiEvent, profile: &mut Profile) -> Vec<Effect> {
        if let Some(effects) = self.settings_event(ev, profile) {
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
            UiEvent::NoticeAction(UNDO_SLEEP) => self.undo_sleep(),
            UiEvent::NoticeAction(UNDO_HIDE) => self.unhide(profile),
            // Enter in a field of the vault's form saves it.
            UiEvent::Activate(key) if self.web.vault.enter(*key).is_some() => self
                .web
                .vault
                .enter(*key)
                .map(|click| Effect::Vault(vault::VaultClick::Menu(click)))
                .into_iter()
                .collect(),
            // A press in a dialog's name field only places the caret; Enter submits.
            UiEvent::Click(key) if *key == k_dialog_name() => Vec::new(),
            UiEvent::Click(key) | UiEvent::Activate(key) => self.click(*key, profile),
            UiEvent::Pointer(key, p) => match resize::grip_of(*key) {
                Some(grip) => self.resize_pointer(grip, *key, p),
                None => self.pointer(*key, p, profile),
            },
            // The list's rows report the wheel as pointer events; what else
            // lies over the list (close, "new tab") reports a scroll.
            UiEvent::Scroll(key, _, dy)
                if self.web.gallery.wheel(*key, *dy) || self.shield_wheel(*key, *dy) =>
            {
                Vec::new()
            }
            UiEvent::Scroll(key, dx, dy)
                if dx.abs() <= dy.abs() && self.over_list(*key, profile) =>
            {
                let step = celestina_app_kit::scroll::WHEEL_STEP;
                self.tab_wheel(0.0, dy.clamp(-step, step), profile)
            }
            UiEvent::Scroll(key, dx, dy) if dx.abs() <= dy.abs() && self.settings.open => {
                self.settings_wheel(*key, *dy);
                Vec::new()
            }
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
                if self.vault_in_front() {
                    return vec![Effect::Vault(vault::VaultClick::Close)];
                }
                let open = self.panel();
                self.escape();
                // The keyboard was in the card: back to its button.
                let button = match open {
                    Some(safety::Panel::Shield) => Some(address::k_shield()),
                    Some(safety::Panel::Reader) => Some(reader::k_look()),
                    _ => None,
                };
                let closed = button.filter(|_| self.panel().is_none());
                Vec::from_iter(closed.map(Effect::FocusKey))
            }
            _ => Vec::new(),
        }
    }
}

/// The profile's colour as a paint ink; the accent when it has none.
pub fn profile_ink(colour: &str) -> Ink {
    let paint = celestina_paint::Color::hex(colour); // style: allow colour from data
    paint.map_or(Ink::of(Role::Accent), Ink::literal)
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
