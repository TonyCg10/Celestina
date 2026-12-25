//! The browser's windows and loaded profiles: the window being handled lives in `Browser`'s own
//! fields, the others wait parked here and are swapped in by `enter`.

use std::{path::PathBuf, sync::mpsc};

use berilo_core::{HistoryEntry, Profile, ProfileId, TabId};
use berilo_engine::ViewId;
use celestina_app::WindowId;

use super::{Browser, Host};
use crate::{
    guard::{Guard, SheetId},
    page_input::PagePointer,
    tabs::Lifecycle,
    ui::Ui,
};

/// A window's own state while another window is handled.
pub(super) struct Parked {
    pub window: Option<WindowId>,
    pub profile: ProfileId,
    pub ui: Ui,
    pub tabs: Lifecycle,
    pub active: Option<TabId>,
    pub hovered: Option<ViewId>,
    pub pointer: PagePointer,
    pub page_starved: bool,
    pub pending_name: Option<String>,
    pub fill: Option<SheetId>,
    pub saved: Option<(Profile, berilo_core::Window)>,
}

/// A loaded profile's state while the handled window shows another one.
pub(super) struct Shelved {
    pub profile: Profile,
    pub guard: Guard,
    pub library: Option<PathBuf>,
    pub visits: Option<mpsc::Sender<HistoryEntry>>,
}

impl<E: Host> Browser<E> {
    /// The window being handled.
    pub(super) fn live_window(&self) -> Option<WindowId> {
        self.window
    }

    /// Makes `window` the one being handled; `false` when Berilo has no such
    /// window. Its profile comes in with it.
    pub(super) fn enter(&mut self, window: Option<WindowId>) -> bool {
        if self.window == window {
            return true;
        }
        let Some(at) = self.parked.iter().position(|p| p.window == window) else {
            return false;
        };
        let mut pane = self.parked.swap_remove(at);
        let wanted = pane.profile.clone();
        self.swap_pane(&mut pane);
        self.parked.push(pane);
        self.bring_profile(&wanted);
        true
    }

    /// Swaps the handled window's fields with `pane`'s; `pane` then holds the
    /// window that was handled.
    fn swap_pane(&mut self, pane: &mut Parked) {
        use std::mem::swap;
        swap(&mut self.window, &mut pane.window);
        pane.profile = self.profile.id.clone();
        swap(&mut self.ui, &mut pane.ui);
        swap(&mut self.tabs, &mut pane.tabs);
        swap(&mut self.active, &mut pane.active);
        swap(&mut self.hovered, &mut pane.hovered);
        swap(&mut self.pointer, &mut pane.pointer);
        swap(&mut self.page_starved, &mut pane.page_starved);
        swap(&mut self.pending_name, &mut pane.pending_name);
        swap(&mut self.fill, &mut pane.fill);
        swap(&mut self.saved, &mut pane.saved);
    }

    /// Puts the loaded profile `id` in the handled fields, shelving the one
    /// there; nothing happens when `id` is not loaded.
    pub(super) fn bring_profile(&mut self, id: &ProfileId) {
        if self.profile.id == *id {
            return;
        }
        let Some(at) = self.shelved.iter().position(|s| s.profile.id == *id) else {
            return;
        };
        let mut shelf = self.shelved.swap_remove(at);
        self.swap_profile(&mut shelf);
        self.shelved.push(shelf);
    }

    pub(super) fn swap_profile(&mut self, shelf: &mut Shelved) {
        use std::mem::swap;
        swap(&mut self.profile, &mut shelf.profile);
        swap(&mut self.guard, &mut shelf.guard);
        swap(&mut self.library, &mut shelf.library);
        swap(&mut self.visits, &mut shelf.visits);
    }

    /// The window that owns `view`, the handled one first.
    pub(super) fn owner_of(&self, view: ViewId) -> Option<Option<WindowId>> {
        if self.tabs.owns(view) {
            return Some(self.window);
        }
        self.parked
            .iter()
            .find(|p| p.tabs.owns(view))
            .map(|p| p.window)
    }

    /// Every window Berilo has, the handled one first.
    pub(super) fn windows(&self) -> Vec<Option<WindowId>> {
        std::iter::once(self.window)
            .chain(self.parked.iter().map(|p| p.window))
            .collect()
    }

    /// The parked windows that show `profile`.
    pub(super) fn parked_with<'a>(
        &'a self,
        profile: &'a ProfileId,
    ) -> impl Iterator<Item = &'a Parked> + 'a {
        self.parked.iter().filter(move |p| p.profile == *profile)
    }

    /// The views on screen in every window of the handled profile: the
    /// guard's visible set is the profile's, whichever window shows it.
    pub(super) fn profile_visible_views(&self) -> Vec<ViewId> {
        let id = &self.profile.id;
        let mut views = self.tabs.visible_views();
        for pane in self.parked_with(id) {
            views.extend(pane.tabs.visible_views());
        }
        views
    }
}
