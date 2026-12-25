//! The profile chip's picker and what each profile keeps of the interface while another is shown.

use std::collections::HashMap;

use berilo_core::{HistoryEntry, Profile, ProfileId, SidebarLayout, SpaceId, TabId};
use celestina_app::{
    controls::{icon_button, Label},
    Key, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_ui::{view, View};

use super::{
    centred, dot, glyph, k_new_profile, k_popover, k_profile_row, k_profile_window, line,
    profile_dialog::k_profile_edit, text_style, Effect, Ui, POPOVER_PAD, POPOVER_RADIUS,
    POPOVER_ROW,
};
use crate::copy;

/// A profile as the picker lists it.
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
                visited,
            },
        );
        self.leaving = Some(from.id.clone());
        self.home.forget_removed();
        self.slept = None;
        self.popover = None;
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
            self.favicons.clear();
        }
        self.current = profile.id.clone();
        let state = self.saved.remove(&profile.id).unwrap_or_default();
        self.set_layout(state.layout);
        self.remembered = state.remembered;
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

    pub(crate) fn profile_click(&mut self, key: Key, profile: &Profile) -> Option<Vec<Effect>> {
        if key == k_new_profile() {
            return Some(self.open_profile_create());
        }
        let entries = self.profiles.clone();
        for (i, entry) in entries.iter().enumerate() {
            if key == k_profile_edit(i) {
                return Some(self.open_profile_edit(i));
            }
            if key == k_profile_window(i) {
                self.popover = None;
                return Some(vec![Effect::NewWindow(entry.id.clone())]);
            }
            if key == k_profile_row(i) {
                if entry.id == self.current {
                    self.popover = None;
                    return Some(Vec::new());
                }
                return Some(self.switch_profile(profile, entry.id.clone()));
            }
        }
        None
    }
}

/// The picker: each profile with where it is open, "Nuevo perfil" and, for
/// the others, a button that opens them in a new window.
pub fn picker(ui: &Ui, cx: &ViewCx<'_>, at: (f32, f32)) -> View {
    let mut card = super::floating_card(view::col(k_popover()))
        .radius(POPOVER_RADIUS)
        .padding(POPOVER_PAD)
        .width(300.0)
        .fades_in()
        .absolute(at.0, at.1);
    for (i, entry) in ui.profiles.iter().enumerate() {
        let here = entry.id == ui.current;
        let sub = if here {
            copy::THIS_WINDOW
        } else if entry.elsewhere {
            copy::OTHER_WINDOW
        } else {
            ""
        };
        let mut text = view::col(Key::named("profile-text")).grow().child(line(
            Key::named("profile-name"),
            &entry.name,
            170.0,
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextHi,
        ));
        if !sub.is_empty() {
            text = text.child(line(
                Key::named("profile-sub"),
                sub,
                170.0,
                cx.theme.type_scale.caption,
                Weight::Regular,
                Role::TextFaint,
            ));
        }
        let mut row = centred(view::row(k_profile_row(i)))
            .height(POPOVER_ROW)
            .radius(10.0)
            .padding_xy(10.0, 0.0)
            .gap(10.0)
            .interactive()
            .focusable()
            .child(dot(Key::named("profile-dot"), &entry.colour, 12.0))
            .child(text);
        // Always in the tab order; drawn only under the pointer or the focus.
        let shown = cx.lit(k_profile_row(i)).hovered
            || cx.lit(k_profile_edit(i)).hovered
            || cx.lit(k_profile_edit(i)).focused;
        row = row.child(
            icon_button(
                k_profile_edit(i),
                "pencil",
                Label::new(copy::EDIT_PROFILE),
                true,
                cx,
            )
            .opacity(if shown { 1.0 } else { 0.0 }),
        );
        row = if here {
            row.child(glyph(
                Key::named("profile-check"),
                "check",
                16.0,
                Role::Accent,
            ))
        } else {
            row.child(icon_button(
                k_profile_window(i),
                "app-window",
                Label::new(copy::OPEN_IN_NEW_WINDOW),
                true,
                cx,
            ))
        };
        card = card.child(row);
    }
    card.child(
        centred(view::row(k_new_profile()))
            .height(POPOVER_ROW)
            .radius(10.0)
            .padding_xy(10.0, 0.0)
            .gap(10.0)
            .interactive()
            .focusable()
            .child(glyph(
                Key::named("new-profile-icon"),
                "plus",
                20.0,
                Role::TextHi,
            ))
            .child(view::text(
                Key::named("new-profile-text"),
                copy::NEW_PROFILE,
                text_style(
                    cx.theme.type_scale.row_secondary,
                    Weight::Regular,
                    Role::TextHi,
                ),
            )),
    )
}
