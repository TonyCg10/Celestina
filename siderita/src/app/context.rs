//! Context menus in the app: building the menu for what was hit, holding it
//! until its pick, and routing the pick through `actions::dispatch`.

use std::path::PathBuf;
use std::time::Instant;

use celestina_app::{Key, NoticeKind, UiEvent};

use super::{Message, Siderita};
use crate::actions::{self, dispatch, ActionTarget, Launch, Nav, Request, ViewOp};
use crate::apps;
use crate::menus::{
    bookmark_menu, entry_menu, favorite_menu, folder_menu, path_menu, phone_menu, place_menu,
    volume_menu, EntryFact, EntryMenu, Flat, FolderMenu, Menu, Phone, VolumeMenu,
};
use crate::navigation::Go;
use crate::pathkey;
use crate::window::menu_target::ContextTarget;
use crate::window::side::Section;
use crate::window::tabs;
use crate::window::Location;

/// A menu on screen: what its rows do and what they act on.
#[derive(Debug)]
pub struct OpenMenu {
    flat: Flat,
    target: ActionTarget,
}

fn folder_of(location: &Location) -> Option<PathBuf> {
    match location {
        Location::Folder(path) => Some(path.clone()),
        _ => None,
    }
}

impl Siderita {
    /// A middle click: a folder of the listing or of the sidebar opens in a
    /// new tab behind the active one, and a tab closes. `false` for anything
    /// else.
    pub fn open_in_background(&mut self, key: Key, now: Instant) -> bool {
        if let Some(i) = (0..self.window.tab_count())
            .find(|i| tabs::tab_key(*i) == key || tabs::close_key(*i) == key)
        {
            // The last tab stays, as with its close button.
            self.handle(&UiEvent::Click(tabs::close_key(i)), now);
            return true;
        }
        let Some(go) = self.folder_at(key) else {
            return false;
        };
        let tab = self.window.add_tab();
        self.go(tab, go, now);
        self.effects.redraw = true;
        true
    }

    /// Where the folder keyed `key` leads, in the listing or the sidebar.
    fn folder_at(&self, key: Key) -> Option<Go> {
        if let Some(entry) = self
            .window
            .listed()
            .into_iter()
            .find(|e| e.is_folder() && crate::window::views::entry_key(&e.path) == key)
        {
            return Some(Go::To(entry.path.clone()));
        }
        match self.window.side_target(key)? {
            Location::Folder(path) => Some(Go::To(path)),
            Location::Home => Some(Go::Home),
            _ => None,
        }
    }

    /// Opens the menu of what the node keyed `key` is, as a right-click or
    /// the menu key on it does; `false` when no menu belongs to it.
    pub fn context(&mut self, key: Key) -> bool {
        let Some(hit) = self.window.context_target(key) else {
            return false;
        };
        let anchor = hit.anchor();
        let (menu, target) = match hit {
            ContextTarget::Entry(path) => self.entry_context(&path),
            ContextTarget::Background => self.background_context(),
            ContextTarget::Crumb(i) => {
                let folder = self.window.crumb_path(i);
                (
                    path_menu(),
                    ActionTarget {
                        folder,
                        ..ActionTarget::default()
                    },
                )
            }
            ContextTarget::Row(section, i) => match self.row_context(section, i) {
                Some(built) => built,
                None => return false,
            },
        };
        let flat = menu.flat();
        if flat.items.is_empty() {
            return false;
        }
        self.effects.menu = Some((anchor, flat.items.clone()));
        self.effects.menu_at_pointer = true;
        self.effects.redraw = true;
        self.open_menu = Some(OpenMenu { flat, target });
        true
    }

    fn entry_context(&mut self, path: &std::path::Path) -> (Menu, ActionTarget) {
        let acting = self.window.acting_on(path);
        let facts: Vec<EntryFact> = acting
            .iter()
            .map(|e| EntryFact {
                path: e.path.clone(),
                folder: e.is_folder(),
                // By its bytes, never its name; a few bytes of a file the
                // person right-clicked.
                archive: !e.is_folder() && crate::ops::archive::is_archive(&e.path),
            })
            .collect();
        let clicked = acting.iter().find(|e| e.path == path);
        let favorite = clicked.is_some_and(|e| self.window.favorite_paths().contains(&e.path));
        let accent = self
            .accents
            .get(&pathkey::encode(path))
            .map(|a| a.accent.as_str())
            .filter(|a| !a.is_empty());
        let phones = self.connected_phones();
        let menu = entry_menu(&EntryMenu {
            acting: &facts,
            trash: matches!(self.window.location, Location::Trash),
            favorite,
            installed: apps::installed(),
            phones: &phones,
            accent,
            app_icons: &[],
        });
        let target = ActionTarget {
            acting: facts.into_iter().map(|f| f.path).collect(),
            clicked: Some(path.to_path_buf()),
            folder: self.window.folder_on_screen(),
            ..ActionTarget::default()
        };
        (menu, target)
    }

    fn background_context(&self) -> (Menu, ActionTarget) {
        let menu = folder_menu(&FolderMenu {
            clipboard: Some(&self.clipboard),
            foreign: self.transfer.foreign,
            undo: self.undo_label(),
            pinned_view: false,
            hidden_shown: self.window.show_hidden,
        });
        let target = ActionTarget {
            folder: self.window.folder_on_screen(),
            ..ActionTarget::default()
        };
        (menu, target)
    }

    fn connected_phones(&self) -> Vec<Phone> {
        self.window
            .side
            .phones
            .iter()
            .filter(|p| p.connected)
            .map(|p| Phone {
                id: p.id.clone(),
                name: p.label.clone(),
            })
            .collect()
    }

    fn row_context(&self, section: Section, i: usize) -> Option<(Menu, ActionTarget)> {
        let side = &self.window.side;
        let rows = |rows: &[crate::window::side::SideRow]| rows.get(i).cloned();
        let target = |location: &Location| ActionTarget {
            folder: folder_of(location),
            index: Some(i),
            ..ActionTarget::default()
        };
        match section {
            Section::Places => {
                let row = rows(&side.places)?;
                let t = target(&row.target);
                Some((
                    place_menu(&row.label, t.folder.is_some(), side.hidden_places > 0),
                    t,
                ))
            }
            Section::Devices => {
                let volume = side.volumes.get(i)?;
                let mut t = target(&volume.row.target);
                t.device = Some(volume.device.clone());
                let menu = volume_menu(&VolumeMenu {
                    mounted: volume.mounted,
                    system: volume.system,
                    can_label: volume.can_label,
                    any_hidden: side.hidden_devices > 0,
                });
                Some((menu, t))
            }
            Section::Phone => {
                let phone = side.phones.get(i)?;
                Some((
                    phone_menu(phone.connected),
                    ActionTarget {
                        index: Some(i),
                        device: Some(phone.id.clone()),
                        ..ActionTarget::default()
                    },
                ))
            }
            Section::Favorites => {
                let row = rows(&side.favorites)?;
                let t = target(&row.target);
                let acting = t.folder.iter().cloned().collect();
                Some((favorite_menu(), ActionTarget { acting, ..t }))
            }
            Section::Bookmarks => {
                let row = rows(&side.bookmarks)?;
                let t = target(&row.target);
                Some((
                    bookmark_menu(i, side.bookmarks.len(), t.folder.is_some()),
                    t,
                ))
            }
        }
    }

    /// The pick `index` of the context menu on screen, if there is one.
    pub(super) fn pick_context(&mut self, index: usize, now: Instant) -> bool {
        let Some(open) = self.open_menu.take() else {
            return false;
        };
        if let Some(action) = open.flat.pick(index) {
            if self.paste_from_system(&action) {
                return true;
            }
            let request = dispatch(&action, &open.target, &mut self.clipboard);
            self.route(request, now);
        }
        true
    }

    /// Does what `request` asks that the window can do alone; the rest waits
    /// in [`Siderita::take_pending`] for the operations and the dialogs.
    pub(super) fn route(&mut self, request: Request, now: Instant) {
        let active = self.window.active_tab_id();
        match request {
            Request::None => {}
            Request::Navigate(Nav::Folder(path)) => self.go(active, Go::To(path), now),
            Request::Navigate(Nav::NewTab(path)) => {
                let tab = self.window.add_tab();
                self.go(tab, Go::To(path), now);
                self.effects.redraw = true;
            }
            Request::Navigate(Nav::Reveal(path)) => {
                if let Some(parent) = path.parent() {
                    self.go(active, Go::To(parent.to_path_buf()), now);
                }
            }
            Request::View(ViewOp::SelectAll) => {
                self.window.select_all();
                self.effects.redraw = true;
            }
            Request::View(ViewOp::Refresh) => {
                let request = self
                    .window
                    .tab_mut(active)
                    .and_then(|t| t.folder.refresh(now));
                self.submit(active, request, None);
            }
            Request::View(ViewOp::ToggleHidden) => {
                self.window.show_hidden = !self.window.show_hidden;
                self.effects.redraw = true;
            }
            Request::Launch(launch) => self.launch(launch),
            other => self.pending.push(other),
        }
    }

    pub(super) fn launch(&mut self, launch: Launch) {
        let delivery = self.posts.delivery();
        let failed = move |message: String| {
            if let Some(post) = delivery {
                post(Message::LaunchFailed(message));
            }
        };
        // The phone's sender (Magnetita) joins in a later chunk.
        actions::run(launch, failed, |_, _| {});
    }

    /// The requests no one has taken: file writes and dialogs (chunks 11
    /// and 12), marks and the forgetting of a folder's view.
    pub fn take_pending(&mut self) -> Vec<Request> {
        std::mem::take(&mut self.pending)
    }

    /// The file clipboard, for the shortcuts that share it.
    pub fn clipboard_mut(&mut self) -> &mut crate::actions::FileClipboard {
        &mut self.clipboard
    }

    /// A launch that failed: the notice the person reads.
    pub(super) fn launch_failed(&mut self, message: String) {
        self.notice(message, NoticeKind::Error, "circle-alert");
    }
}

#[cfg(test)]
mod tests;
