//! The profile chip's menu and what each profile keeps of the interface while another is shown.

use std::collections::{HashMap, HashSet};

use berilo_core::{HistoryEntry, Profile, ProfileId, SidebarLayout, SpaceId, TabId};
use celestina_app::{MenuItem, MenuItemKind};
use celestina_paint::Color;
use celestina_tokens::generated::Rgba;

use super::{
    tabs::{item, Menu},
    Effect, MenuAction, Ui,
};
use crate::copy;

/// A profile as the menu lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct ProfileEntry {
    pub id: ProfileId,
    pub name: String,
    pub colour: String,
    /// Another window shows it.
    pub elsewhere: bool,
}

impl ProfileEntry {
    pub fn of(profile: &Profile, elsewhere: bool) -> Self {
        Self {
            id: profile.id.clone(),
            name: profile.name.clone(),
            colour: profile.colour.clone(),
            elsewhere,
        }
    }
}

/// What a profile keeps while another one is on screen.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ProfileState {
    pub space: Option<SpaceId>,
    pub tab: Option<TabId>,
    pub layout: SidebarLayout,
    pub remembered: HashMap<SpaceId, TabId>,
    /// Its tabs shown, the latest last, and the new ones left empty.
    pub recent: Vec<TabId>,
    pub plain: HashSet<TabId>,
    /// The pages visited this run, which home and the address rank.
    pub visited: Vec<HistoryEntry>,
}

impl Ui {
    pub fn set_profiles(&mut self, profiles: Vec<ProfileEntry>) {
        self.profiles = profiles;
    }

    pub fn current_profile(&self) -> &ProfileId {
        &self.current
    }

    /// Leaves `from` for `to`: `from`'s space, tab, compact mode and
    /// per-space tabs are kept for when it comes back.
    pub fn switch_profile(&mut self, from: &Profile, to: ProfileId) -> Vec<Effect> {
        let visited = self.take_visits();
        self.saved.insert(
            from.id.clone(),
            ProfileState {
                space: Some(self.space),
                tab: self.active,
                layout: self.layout(),
                remembered: std::mem::take(&mut self.remembered),
                recent: std::mem::take(&mut self.recent),
                plain: std::mem::take(&mut self.plain),
                visited,
            },
        );
        self.leaving = Some(from.id.clone());
        self.home.forget_removed();
        self.slept.clear();
        self.dialog = None;
        self.profile_dialog = None;
        self.press = None;
        self.current = to.clone();
        vec![Effect::SwitchProfile(to)]
    }

    /// `profile` is on screen: it takes up the state it left, or starts fresh.
    pub fn adopt_profile(&mut self, profile: &Profile) -> Vec<Effect> {
        // The icons of the profile left go: its tabs' ids repeat in this one.
        if self.leaving.take().is_some_and(|left| left != profile.id) {
            self.favicons.clear(&profile.id);
        }
        self.current = profile.id.clone();
        let state = self.saved.remove(&profile.id).unwrap_or_default();
        self.set_layout(state.layout);
        self.remembered = state.remembered;
        self.recent = state.recent;
        self.plain = state.plain;
        self.restore_visits(state.visited);
        self.space = state
            .space
            .filter(|s| profile.space(*s).is_some())
            .or_else(|| profile.spaces.first().map(|s| s.id))
            .unwrap_or(SpaceId(0));
        let tab = state.tab.filter(|t| profile.tab(*t).is_some()).or_else(|| {
            profile
                .space(self.space)
                .and_then(|s| s.tabs.first().map(|t| t.id))
        });
        vec![Effect::Show(tab)]
    }
}

fn swatch(colour: &str) -> Option<Rgba> {
    let Color(r, g, b, a) = Color::hex(colour).ok()?; // style: allow colour from data
    Some(Rgba { r, g, b, a }) // style: allow colour from data
}

fn row(entry: &ProfileEntry) -> MenuItem {
    MenuItem {
        label: entry.name.clone(),
        swatch: swatch(&entry.colour),
        ..MenuItem::default()
    }
}

/// Each profile to switch to, "Nuevo perfil", any profile's dialog and, for
/// the others, a new window.
pub fn menu(ui: &Ui) -> Menu {
    let mut menu = Menu::new();
    for entry in &ui.profiles {
        let mut choice = row(entry);
        choice.kind = MenuItemKind::Choice {
            current: entry.id == ui.current,
        };
        menu.push(choice, MenuAction::SwitchProfile(entry.id.clone()));
    }
    menu.inert(MenuItem::separator());
    menu.push(item(copy::NEW_PROFILE, "plus"), MenuAction::NewProfile);
    menu.submenu(
        item(copy::EDIT_PROFILE, "pencil"),
        ui.profiles
            .iter()
            .map(|e| (row(e), MenuAction::EditProfile(e.id.clone())))
            .collect(),
    );
    menu.submenu(
        item(copy::OPEN_IN_NEW_WINDOW, "app-window"),
        ui.profiles
            .iter()
            .filter(|e| e.id != ui.current)
            .map(|e| (row(e), MenuAction::OpenProfileWindow(e.id.clone())))
            .collect(),
    );
    menu
}
