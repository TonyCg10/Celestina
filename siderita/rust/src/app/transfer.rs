//! Files between Siderita and other apps: the system clipboard, drags out
//! of the list, drops in (onto folders, the list, the side panel) and the
//! end of a drag out.

use std::{path::PathBuf, time::Instant};

use celestina_app::{AppCx, DropAction, Key, UiEvent};

use super::Siderita;
use crate::copy;
use crate::{
    actions::{FileClipboard, MarkOp, Request, WriteOp},
    navigation::Go,
    ops::{
        clipboard::{self, Intake},
        drag::{self, Spring},
    },
    window::{
        card::{self, DropOver},
        side, views, Location,
    },
};

/// The paths of the drag out under way.
#[derive(Debug)]
struct Dragging {
    paths: Vec<PathBuf>,
}

/// What the window keeps between events to talk to other apps.
#[derive(Debug, Default)]
pub(super) struct Transfer {
    /// The clipboard as last offered to the system.
    sent: FileClipboard,
    /// A foreign cut already pasted.
    intake: Intake,
    dragging: Option<Dragging>,
    spring: Spring,
    /// Another app's clipboard offers files (as of the last event).
    pub(super) foreign: bool,
    /// A menu's `Pegar` asked for the system clipboard's files.
    paste_asked: bool,
}

impl Transfer {
    /// Whether a folder waits to spring open (the frames keep coming).
    pub(super) fn waiting(&self) -> bool {
        self.spring.waiting()
    }
}

impl Siderita {
    /// The system offers for the file clipboard when it changed since the
    /// last ones; nothing for a clipboard that was emptied.
    pub(super) fn system_offers(&mut self) -> Option<Vec<(String, Vec<u8>)>> {
        if self.clipboard == self.transfer.sent {
            return None;
        }
        self.transfer.sent = self.clipboard.clone();
        self.clipboard
            .has_files()
            .then(|| clipboard::offers(self.clipboard.paths(), self.clipboard.is_cut()))
    }

    /// The clipboard's `bytes` of `mime` arrived for a paste: pasted into
    /// the folder on screen, as a move when another app cut them.
    pub(super) fn pasted(&mut self, mime: &str, bytes: &[u8]) {
        let Some((paths, cut)) = self.transfer.intake.take(mime, bytes) else {
            return;
        };
        let Some(dest) = self.window.folder_on_screen() else {
            return;
        };
        self.pending
            .push(Request::Write(WriteOp::Paste { dest, paths, cut }));
        self.perform();
        self.effects.redraw = true;
    }

    /// The path a row node of the list is keyed for.
    fn row_path(&self, key: Key) -> Option<PathBuf> {
        self.window
            .listed()
            .into_iter()
            .find(|e| views::entry_key(&e.path) == key || views::slot_key(&e.path) == key)
            .map(|e| e.path.clone())
    }

    /// What a drop on the node keyed `key` goes to, if it takes drops.
    pub(super) fn drop_over(&self, key: Key) -> Option<DropOver> {
        let into_folder = self.window.folder_on_screen().is_some();
        if key == side::panel_key() {
            return Some(DropOver::Side);
        }
        if key == card::card_key() || key == views::background_key() || key == views::list_key() {
            return into_folder.then_some(DropOver::Card);
        }
        let folder = self.window.listed().into_iter().find(|e| {
            e.is_folder() && (views::entry_key(&e.path) == key || views::slot_key(&e.path) == key)
        })?;
        (self.window.location != Location::Trash).then(|| DropOver::Folder(folder.path.clone()))
    }

    /// A press on the row keyed `key` moved far enough: the bytes to drag
    /// (the selection when the row is part of it) and the paths they name.
    pub(super) fn drag_payload(&mut self, key: Key) -> Option<Vec<u8>> {
        let path = self.row_path(key)?;
        let mut paths = self.selected_paths();
        if !paths.contains(&path) {
            paths = vec![path];
        }
        let bytes = clipboard::uri_list(&paths);
        self.transfer.dragging = Some(Dragging { paths });
        Some(bytes)
    }

    /// A drag is over the node keyed `key` (`None`: over none).
    pub(super) fn drop_hover(&mut self, key: Option<Key>, now: Instant) {
        let over = key.and_then(|key| self.drop_over(key));
        let folder = match &over {
            Some(DropOver::Folder(path)) => Some(path.clone()),
            _ => None,
        };
        self.transfer.spring.hover(folder, now);
        self.window.drop_note = over.as_ref().map(|over| self.drop_note(over));
        self.window.drop_over = over;
        self.effects.redraw = true;
    }

    /// The capsule's words for a drag over `over`.
    fn drop_note(&self, over: &DropOver) -> String {
        let named = |path: &std::path::Path| {
            path.file_name()
                .unwrap_or(path.as_os_str())
                .to_string_lossy()
                .into_owned()
        };
        let own = self.transfer.dragging.as_ref().map(|d| d.paths.as_slice());
        match (over, own) {
            (DropOver::Side, Some([one])) => copy::drop_bookmark(Some(&named(one))),
            (DropOver::Side, _) => copy::drop_bookmark(None),
            (DropOver::Folder(path), own) => copy::drop_here(&named(path), own.map(<[_]>::len)),
            (DropOver::Card, own) => {
                let name = self.window.folder_on_screen().map(|p| named(&p));
                copy::drop_here(&name.unwrap_or_default(), own.map(<[_]>::len))
            }
        }
    }

    /// Refreshes whether another app's clipboard offers files, and asks for
    /// them when a menu's `Pegar` was picked.
    pub(super) fn sync_clipboard(&mut self, cx: &mut AppCx<'_>) {
        self.transfer.foreign = cx
            .clipboard_types()
            .iter()
            .any(|mime| clipboard::is_file_type(mime));
        if std::mem::take(&mut self.transfer.paste_asked) {
            cx.paste_typed(&clipboard::PREFER);
        }
    }

    /// The menu pick `Pegar` with nothing held here but files on the system
    /// clipboard: read them instead. `true` when it did.
    pub(super) fn paste_from_system(&mut self, action: &crate::actions::Action) -> bool {
        let wanted = *action == crate::actions::Action::Paste
            && self.transfer.foreign
            && !self.clipboard.has_files();
        self.transfer.paste_asked |= wanted;
        wanted
    }

    /// The folder held over for 800 ms opens in the tab on screen.
    pub(super) fn spring_open(&mut self, now: Instant) {
        if let Some(folder) = self.transfer.spring.due(now) {
            self.window.drop_over = None;
            let tab = self.window.active_tab_id();
            self.go(tab, Go::To(folder), now);
            self.effects.redraw = true;
        }
    }

    /// `bytes` were dropped on the node keyed `key` with `action` chosen:
    /// into a folder or the folder on screen (a move only when the
    /// compositor chose one), or as bookmarks on the side panel.
    pub(super) fn dropped(&mut self, key: Key, bytes: &[u8], action: Option<DropAction>) {
        self.window.drop_over = None;
        self.window.drop_note = None;
        self.transfer.spring.hover(None, Instant::now());
        let paths = clipboard::from_uri_list(bytes);
        let Some(over) = self.drop_over(key) else {
            return;
        };
        match over {
            DropOver::Folder(dest) => self.drop_paths(paths, dest, drag::moves(action)),
            DropOver::Card => {
                if let Some(dest) = self.window.folder_on_screen() {
                    self.drop_paths(paths, dest, drag::moves(action));
                }
            }
            DropOver::Side => {
                for path in paths.into_iter().filter(|p| p.is_dir()) {
                    self.pending.push(Request::Marks(MarkOp::AddBookmark(path)));
                }
            }
        }
        self.perform();
        self.effects.redraw = true;
    }

    /// The drag out ended. A file drop's target does the move itself (as
    /// file managers do with `text/uri-list`), so nothing here deletes or
    /// trashes: the drag's state goes and the folders are read again.
    pub(super) fn drag_finished(&mut self, action: Option<DropAction>) {
        if self.transfer.dragging.take().is_none() {
            return;
        }
        self.window.drop_over = None;
        self.window.drop_note = None;
        self.transfer.spring.hover(None, Instant::now());
        if drag::moves(action) {
            self.refresh_tabs(Instant::now());
        }
    }

    /// The drag and drop events of the window; `false` for any other.
    pub(super) fn transfer_event(&mut self, ev: &UiEvent, cx: &mut AppCx<'_>) -> bool {
        match ev {
            UiEvent::DragStart(key) => {
                if let Some(bytes) = self.drag_payload(*key) {
                    if !cx.start_drag_as(*key, clipboard::URI_LIST, bytes, drag::OFFERED) {
                        self.transfer.dragging = None;
                    }
                }
            }
            UiEvent::DropHover { key } => self.drop_hover(*key, Instant::now()),
            UiEvent::Dropped { key, bytes } => {
                let action = cx.drop_point().and_then(|(_, action)| action);
                self.dropped(*key, bytes, action);
            }
            UiEvent::DragEnded { .. } => {}
            _ => return false,
        }
        true
    }
}

#[cfg(test)]
mod tests;
