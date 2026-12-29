//! The state of the native sheets and panels (threat model 5.1): which sheet
//! the tab in front shows, the shield menu, the downloads panel, the marks on
//! tabs, and how a click on them becomes an effect.

use std::collections::{HashMap, HashSet};

use berilo_core::TabId;
use berilo_engine::DownloadId;
use celestina_app::{FieldId, Key, MenuItem, MenuItemKind, SecretInput};

use super::{
    address::k_shield,
    k_downloads,
    tabs::{item, Menu},
    Effect, MenuAction, Ui,
};
use crate::{
    copy,
    dark::SiteDark,
    downloads::{self, Row},
    guard::{Sheet, SheetId, ShieldInfo},
};

/// The prompt dialog's answer field and the authentication user field.
pub const FIELD_PROMPT: FieldId = FieldId(0xBE10);
pub const FIELD_USER: FieldId = FieldId(0xBE11);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Panel {
    Downloads,
    Vault,
}

/// The buttons a sheet can have. The ones that accept act only on a click:
/// Enter and Space never accept (threat model 5.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetButton {
    Allow = 0,
    AllowAlways = 1,
    Deny = 2,
    DenyAlways = 3,
    Submit = 4,
    Details = 5,
}

const BUTTONS: [SheetButton; 6] = [
    SheetButton::Allow,
    SheetButton::AllowAlways,
    SheetButton::Deny,
    SheetButton::DenyAlways,
    SheetButton::Submit,
    SheetButton::Details,
];

impl SheetButton {
    pub fn key(self) -> Key {
        Key::indexed("sheet-btn", self as u64)
    }

    pub fn from_key(key: Key) -> Option<Self> {
        BUTTONS.into_iter().find(|b| b.key() == key)
    }

    /// Whether the button lets something through.
    pub fn accepts(self) -> bool {
        matches!(self, Self::Allow | Self::AllowAlways | Self::Submit)
    }
}

/// What the person chose on a sheet; the window turns it into a `Choice`
/// (it reads the fields for `Submit`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SheetChoice {
    Allow,
    AllowAlways,
    Deny,
    DenyAlways,
    Submit,
}

pub fn k_sheet() -> Key {
    Key::named("sheet")
}
pub fn k_panel() -> Key {
    Key::named("panel")
}
pub fn k_dl_folder() -> Key {
    Key::named("downloads-folder")
}
pub fn k_dl_clear() -> Key {
    Key::named("downloads-clear")
}
pub fn k_password() -> Key {
    Key::named("sheet-password")
}

fn action_name(action: downloads::Action) -> &'static str {
    match action {
        downloads::Action::Open => "dl-open",
        downloads::Action::ShowInFolder => "dl-show",
        downloads::Action::Cancel => "dl-cancel",
    }
}

pub fn k_dl_action(id: DownloadId, action: downloads::Action) -> Key {
    Key::indexed(action_name(action), u64::from(id.0))
}

pub struct Safety {
    pub(crate) sheet: Option<Sheet>,
    pub(crate) details: HashSet<SheetId>,
    pub(crate) panel: Option<Panel>,
    pub(crate) rows: Vec<Row>,
    pub(crate) ring: Option<f32>,
    pub(crate) shield: Option<ShieldInfo>,
    pub(crate) waiting: HashSet<TabId>,
    pub(crate) cert_exception: bool,
    pub(crate) password: SecretInput,
    /// The page reported a login form: the key is lit.
    pub(crate) vault_lit: bool,
    /// A vault prompt is pending: the whole window is dimmed (7.3).
    pub(crate) dim: bool,
    /// Tabs sharing the screen, and whether the shown one does.
    pub(crate) sharing: HashSet<TabId>,
    pub(crate) share_active: bool,
    /// Tabs that record now; true with the camera.
    pub(crate) recording: HashMap<TabId, bool>,
}

impl Safety {
    pub fn new() -> Self {
        Self {
            sheet: None,
            details: HashSet::new(),
            panel: None,
            rows: Vec::new(),
            ring: None,
            shield: None,
            sharing: HashSet::new(),
            share_active: false,
            recording: HashMap::new(),
            waiting: HashSet::new(),
            cert_exception: false,
            password: SecretInput::new(k_password()),
            vault_lit: false,
            dim: false,
        }
    }
}

impl Default for Safety {
    fn default() -> Self {
        Self::new()
    }
}

impl Ui {
    /// The sheet of the tab in front changed. True when the view changed.
    pub fn set_sheet(&mut self, sheet: Option<Sheet>) -> bool {
        if self.safety.sheet == sheet {
            return false;
        }
        let same = self.safety.sheet.as_ref().map(|s| s.id) == sheet.as_ref().map(|s| s.id);
        if !same {
            self.safety.password.clear();
            self.safety.details.clear();
        }
        self.safety.sheet = sheet;
        true
    }

    pub fn sheet(&self) -> Option<&Sheet> {
        self.safety.sheet.as_ref()
    }

    pub fn panel(&self) -> Option<Panel> {
        self.safety.panel
    }

    pub fn details_open(&self, id: SheetId) -> bool {
        self.safety.details.contains(&id)
    }

    /// The downloads of the window and the ring's progress.
    pub fn set_downloads(&mut self, rows: Vec<Row>, ring: Option<f32>) {
        self.safety.rows = rows;
        self.safety.ring = ring;
    }

    pub fn download_ring(&self) -> Option<f32> {
        self.safety.ring
    }

    /// Whether the page in front can go back and forward; `true` when that
    /// changed.
    pub fn set_history(&mut self, back: bool, forward: bool) -> bool {
        let changed = self.history != (back, forward);
        self.history = (back, forward);
        changed
    }

    pub fn set_shield(&mut self, info: Option<ShieldInfo>) -> bool {
        let changed = self.safety.shield != info;
        self.safety.shield = info;
        changed
    }

    /// The tabs in the background with a sheet waiting.
    pub fn set_waiting(&mut self, tabs: HashSet<TabId>) -> bool {
        let changed = self.safety.waiting != tabs;
        self.safety.waiting = tabs;
        changed
    }

    pub fn is_waiting(&self, tab: TabId) -> bool {
        self.safety.waiting.contains(&tab)
    }

    /// The active tab is on a certificate exception: the bar stays red.
    pub fn set_cert_exception(&mut self, on: bool) -> bool {
        let changed = self.safety.cert_exception != on;
        self.safety.cert_exception = on;
        changed
    }

    /// The password field of the authentication sheet.
    pub fn secret_mut(&mut self, key: Key) -> Option<&mut SecretInput> {
        if key == k_password() {
            return Some(&mut self.safety.password);
        }
        self.web.vault.secret_mut(key)
    }

    /// The vault's key, menu and dimming as the window's model has them.
    pub fn set_vault(
        &mut self,
        lit: bool,
        shown: Option<super::vault::MenuShown>,
        dim: bool,
    ) -> bool {
        let menu = self.web.vault.set(shown);
        let changed = menu || self.safety.vault_lit != lit || self.safety.dim != dim;
        self.safety.vault_lit = lit;
        self.safety.dim = dim;
        changed
    }

    /// Puts the vault menu up, in place of any other panel.
    pub fn open_vault(&mut self) {
        self.safety.panel = Some(Panel::Vault);
    }

    /// The vault menu is what Escape closes now.
    pub(crate) fn vault_in_front(&self) -> bool {
        self.safety.panel == Some(Panel::Vault)
            && !self.address.editing
            && self.link.is_empty()
            && self.import.is_none()
    }

    /// The vault asks its question over the window.
    pub fn vault_asking(&self) -> bool {
        self.safety.panel == Some(Panel::Vault) && self.web.vault.asking()
    }

    /// The button the vault's question opens on.
    pub fn vault_question_focus(&self) -> Option<Key> {
        self.vault_asking().then(|| self.web.vault.modal_focus())?
    }

    /// A code on show counts its seconds down.
    pub fn vault_counts(&self) -> bool {
        matches!(
            self.web.vault.shown().map(|s| &s.page),
            Some(super::vault::Page::Detail(detail)) if detail.totp_left.is_some()
        )
    }

    /// The drop-down of the vault's filters and folders.
    fn vault_choices(&mut self, pick: super::vault::Pick) -> Vec<Effect> {
        let mut menu = Menu::new();
        for (label, chosen, click) in self.web.vault.choices(pick) {
            let row = MenuItem {
                label,
                kind: MenuItemKind::Choice { current: chosen },
                ..MenuItem::default()
            };
            menu.push(row, MenuAction::Vault(click));
        }
        self.dropdown(pick.anchor(), menu)
    }

    /// The tabs sharing the screen; `active`: the shown tab is one.
    pub fn set_sharing(&mut self, tabs: HashSet<TabId>, active: bool) -> bool {
        let changed = self.safety.sharing != tabs || self.safety.share_active != active;
        self.safety.sharing = tabs;
        self.safety.share_active = active;
        changed
    }

    pub fn set_recording(&mut self, tabs: HashMap<TabId, bool>) -> bool {
        let changed = self.safety.recording != tabs;
        self.safety.recording = tabs;
        changed
    }

    pub(crate) fn recording_icon(&self, tab: TabId) -> Option<&'static str> {
        let camera = self.safety.recording.get(&tab)?;
        Some(if *camera { "camera" } else { "mic" })
    }

    /// The mark of a tab that shares the screen or records.
    pub(crate) fn live_icon(&self, tab: TabId) -> Option<&'static str> {
        if self.safety.sharing.contains(&tab) {
            Some("monitor")
        } else {
            self.recording_icon(tab)
        }
    }

    pub fn close_panel(&mut self) {
        self.safety.panel = None;
    }

    pub(crate) fn toggle_panel(&mut self, which: Panel) -> Vec<Effect> {
        self.safety.panel = if self.safety.panel == Some(which) {
            None
        } else {
            Some(which)
        };
        Vec::new()
    }

    /// The shield's menu: the site, its blocking switch and how it is darkened. The blocked count is
    /// not shown: the engine does not report one.
    fn shield_menu(&mut self) -> Vec<Effect> {
        self.safety.panel = None;
        let info = self.safety.shield.as_ref();
        let site = info.map_or_else(String::new, |i| i.site.clone());
        let global = self.settings.values.blocker;
        let blocking = info.is_some_and(|i| !i.blocking_off);
        let mut menu = Menu::new();
        menu.inert(MenuItem::section(
            info.map_or(copy::SHIELD_NO_SITE, |i| i.site.as_str()),
        ));
        let choice = |label, icon, current| MenuItem {
            kind: MenuItemKind::Choice { current },
            enabled: info.is_some(),
            ..item(label, icon)
        };
        if global {
            menu.push(
                choice(copy::SHIELD_BLOCKING, "shield", blocking),
                MenuAction::Blocking {
                    site: site.clone(),
                    off: blocking,
                },
            );
        } else {
            menu.inert(MenuItem {
                enabled: false,
                ..item(copy::SHIELD_BLOCKING_OFF, "shield")
            });
        }
        menu.inert(MenuItem::section(copy::SHIELD_DARK_GROUP));
        for (label, icon, value) in [
            (copy::SHIELD_BY_SETTING, "settings", None),
            (copy::SHIELD_DARK, "moon", Some(SiteDark::Dark)),
            (copy::SHIELD_DIMMED, "circle", Some(SiteDark::Dimmed)),
            (copy::SHIELD_ORIGINAL, "sun", Some(SiteDark::Original)),
        ] {
            let mut row = choice(label, icon, info.is_some_and(|i| i.dark == value));
            // What following the setting would give; checked, the label needs the room.
            if value.is_none() {
                let other = info.filter(|i| i.dark.is_some());
                row.key = other.map(|i| copy::dark_choice(i.dark_setting).to_owned());
            }
            let site = site.clone();
            menu.push(
                row,
                MenuAction::Dark {
                    site,
                    choice: value,
                },
            );
        }
        if let Some(weeks) = self.settings.engine_weeks {
            menu.inert(MenuItem {
                enabled: false,
                ..item(&copy::engine_old(weeks), "circle-alert")
            });
        }
        self.dropdown(k_shield(), menu)
    }

    /// A shield choice: dropped when the site changed under the open menu.
    pub(crate) fn shield_picked(&mut self, site: &str, effect: Effect) -> Vec<Effect> {
        match &self.safety.shield {
            Some(info) if info.site == site => vec![effect],
            _ => Vec::new(),
        }
    }

    /// A click on a sheet button, a panel switch or a download's button.
    pub(crate) fn safety_click(&mut self, key: Key) -> Option<Vec<Effect>> {
        if let Some(button) = SheetButton::from_key(key) {
            let sheet = self.safety.sheet.as_ref()?;
            let id = sheet.id;
            let choice = match button {
                SheetButton::Details => {
                    if !self.safety.details.remove(&id) {
                        self.safety.details.insert(id);
                    }
                    return Some(Vec::new());
                }
                SheetButton::Allow => SheetChoice::Allow,
                SheetButton::AllowAlways => SheetChoice::AllowAlways,
                SheetButton::Deny => SheetChoice::Deny,
                SheetButton::DenyAlways => SheetChoice::DenyAlways,
                SheetButton::Submit => SheetChoice::Submit,
            };
            return Some(vec![Effect::Sheet(id, choice)]);
        }
        if key == k_shield() {
            return Some(self.shield_menu());
        }
        if key == super::address::k_share_stop() {
            return Some(vec![Effect::StopShare]);
        }
        match self.web.vault.click_of(key) {
            Some(super::vault::VaultClick::Choose(pick)) => return Some(self.vault_choices(pick)),
            Some(click) => return Some(vec![Effect::Vault(click)]),
            None => {}
        }
        if key == k_downloads() {
            return Some(self.toggle_panel(Panel::Downloads));
        }
        if key == k_dl_folder() {
            return Some(vec![Effect::DownloadsFolder]);
        }
        if key == k_dl_clear() {
            return Some(vec![Effect::DownloadsClear]);
        }
        for row in &self.safety.rows {
            for action in row.actions() {
                if key == k_dl_action(row.id, action) {
                    return Some(vec![Effect::DownloadAction(row.id, action)]);
                }
            }
        }
        None
    }

    /// Escape on a sheet refuses it, unless something else is open to close.
    pub(crate) fn escape_sheet(&mut self) -> Option<Vec<Effect>> {
        let busy = self.address.editing
            || self.dialog.is_some()
            || self.profile_dialog.is_some()
            || self.safety.panel.is_some();
        if busy {
            return None;
        }
        let sheet = self.safety.sheet.as_ref()?;
        Some(vec![Effect::Sheet(sheet.id, SheetChoice::Deny)])
    }
}

/// Whether a press landed on what opens or closes a panel itself.
pub fn toggles_panel(under: &[Key]) -> bool {
    under
        .iter()
        .any(|k| *k == k_downloads() || *k == super::vault::k_vault_key())
}
