//! The file keys (Qt `FolderShortcuts`): Ctrl+C/X/V, Ctrl+Z, F2, Supr and
//! Shift+Supr, and the in-place name fields F2 and `Renombrar` open.

use std::ffi::OsString;

use std::path::Path;

use celestina_app::{AppCx, FieldId, Key, UiEvent};
use celestina_ui::ListKey;
use celestina_ui::DOUBLE_CLICK;

use super::Siderita;
use crate::{
    actions::{Request, WriteOp},
    navigation,
    ops::OpEvent,
    window::{
        bar,
        side::{self, Section},
        views, Location, Renaming,
    },
};
use siderita_parts::message::Message;

/// The id of the in-place name field keyed `key`, if it is one.
pub(super) fn rename_field(key: Key) -> Option<FieldId> {
    if key == views::rename_key() {
        Some(views::RENAME_FIELD)
    } else if key == side::rename_key() {
        Some(side::BOOKMARK_FIELD)
    } else {
        None
    }
}

/// The text field keyed `key`, if it is one of the window's.
pub(super) fn text_field(key: Key) -> Option<FieldId> {
    if key == bar::path_field_key() {
        Some(bar::PATH_FIELD)
    } else if key == bar::search_field_key() {
        Some(bar::SEARCH_FIELD)
    } else {
        rename_field(key)
    }
}

/// A file shortcut pressed while a text field has the focus: the host
/// gives the shortcut table the key before the field, so Ctrl+V pastes
/// into the field and Ctrl+C copies the field's whole text (the selection
/// is not reachable from here); Ctrl+X, Ctrl+Z and F2 do nothing there.
/// `false` when no field has the focus or the key is not a file key.
pub(super) fn field_clipboard(id: u16, cx: &mut AppCx<'_>) -> bool {
    let file_key = matches!(
        id,
        navigation::COPY
            | navigation::CUT
            | navigation::PASTE
            | navigation::UNDO
            | navigation::RENAME
    );
    let Some(field) = cx.focused().and_then(text_field).filter(|_| file_key) else {
        return false;
    };
    match id {
        navigation::PASTE => cx.paste(),
        navigation::COPY => {
            let text = cx.field_text(field).unwrap_or_default().to_owned();
            if !text.is_empty() {
                cx.copy(text);
            }
        }
        _ => {}
    }
    true
}

impl Siderita {
    /// A file shortcut on the folder on screen; `false` for any other id.
    pub(super) fn file_key(&mut self, id: u16) -> bool {
        match id {
            navigation::COPY | navigation::CUT => {
                let paths = self.selected_paths();
                if !paths.is_empty() {
                    self.clipboard.set(paths, id == navigation::CUT);
                }
            }
            navigation::PASTE => {
                if let Some(dest) = self.window.folder_on_screen() {
                    if self.clipboard.has_files() {
                        self.pending.push(Request::Write(WriteOp::Paste {
                            dest,
                            paths: self.clipboard.paths().to_vec(),
                            cut: self.clipboard.is_cut(),
                        }));
                    }
                }
            }
            // Qt: no undo while a write runs.
            navigation::UNDO if self.ops.jobs.rows().is_empty() => {
                self.pending.push(Request::Write(WriteOp::Undo));
            }
            navigation::UNDO => {}
            navigation::RENAME => {
                if let ([path], false) = (
                    &self.selected_paths()[..],
                    self.window.location == Location::Trash,
                ) {
                    self.start_rename(Renaming::Entry(path.clone()));
                }
            }
            _ => return false,
        }
        self.perform();
        self.effects.redraw = true;
        true
    }

    /// F2 on a focused bookmark row edits its name; `false` otherwise.
    pub(super) fn rename_focused(&mut self, focused: Option<Key>) -> bool {
        let Some(index) = focused.and_then(|key| {
            (0..self.window.side.bookmarks.len())
                .find(|i| side::row_key(Section::Bookmarks, *i) == key)
        }) else {
            return false;
        };
        self.start_rename(Renaming::Bookmark(index));
        true
    }

    /// Supr on the list sends the selection to the Trash (not inside it);
    /// Shift+Supr in the Trash asks before purging it. `false` for any
    /// other event.
    pub(super) fn delete_key(&mut self, ev: &UiEvent) -> bool {
        let UiEvent::Key(key, ListKey::Delete, mods) = ev else {
            return false;
        };
        if *key != views::list_key() {
            return false;
        }
        let paths = self.selected_paths();
        if paths.is_empty() {
            return true;
        }
        let in_trash = self.window.location == Location::Trash;
        match (in_trash, mods.shift) {
            (false, false) => self.pending.push(Request::Write(WriteOp::Trash(paths))),
            (true, true) => {
                self.pending.push(Request::Write(WriteOp::Purge(paths)));
                self.open_dialogs();
            }
            _ => return true,
        }
        self.perform();
        true
    }

    /// The selected entries on screen, in their order.
    pub(super) fn selected_paths(&self) -> Vec<std::path::PathBuf> {
        self.window
            .listed()
            .into_iter()
            .filter(|e| self.window.selected.contains(&e.path))
            .map(|e| e.path.clone())
            .collect()
    }

    /// A click on the only selected entry: unless an event follows within
    /// the double-click time, its name opens for editing.
    pub(super) fn ask_slow_rename(&mut self, path: &Path) {
        if self.window.listed().iter().all(|e| e.path != path) {
            return;
        }
        let Some(delivery) = self.posts.delivery() else {
            return;
        };
        let serial = self.rename_serial;
        let wait = DOUBLE_CLICK + std::time::Duration::from_millis(60);
        let started = celestina_app::worker::run_worker(
            "siderita-slow-click",
            move || std::thread::sleep(wait),
            move |()| Message::RenameDue(serial),
            move |message| {
                delivery(message);
            },
        );
        if let Err(error) = started {
            eprintln!("siderita: no rename timer: {error}");
        }
    }

    /// The timer of [`Siderita::ask_slow_rename`] fired: the name opens with
    /// its text written and the part before the extension selected.
    pub(super) fn slow_rename(&mut self, serial: u64, cx: &mut AppCx<'_>) {
        let path = match &self.selected_paths()[..] {
            [path] => path.clone(),
            _ => return,
        };
        let idle = self.window.renaming.is_none()
            && !self.window.editing_path
            && !self.window.search.expanded
            && self.dialog.is_none()
            && self.quick.is_none()
            && self.window.location != Location::Trash;
        if serial != self.rename_serial || !idle {
            return;
        }
        let Some(entry) = self.window.listed().into_iter().find(|e| e.path == path) else {
            return;
        };
        let (name, folder) = (entry.name(), entry.is_folder());
        self.start_rename(Renaming::Entry(path));
        let end = siderita_model::display::stem_end(&name, folder);
        cx.set_field_selected(views::RENAME_FIELD, &name, 0, end);
        self.flush(cx);
    }

    /// The key of the name field open now, if one: a press outside it ends
    /// the rename.
    pub(super) fn rename_key(&self) -> Option<Key> {
        Some(match self.window.renaming.as_ref()? {
            Renaming::Entry(_) => views::rename_key(),
            Renaming::Bookmark(_) | Renaming::Volume(_) => side::rename_key(),
        })
    }

    pub(super) fn start_rename(&mut self, renaming: Renaming) {
        self.effects.focus = Some(match renaming {
            Renaming::Entry(_) => views::rename_key(),
            Renaming::Bookmark(_) | Renaming::Volume(_) => side::rename_key(),
        });
        self.window.renaming = Some(renaming);
        self.effects.redraw = true;
    }

    /// Enter in an in-place name field: an empty or unchanged name only
    /// closes it (Qt); an entry is renamed by `siderita-ops`, a bookmark in
    /// Siderita's config.
    pub fn rename_typed(&mut self, text: &str) {
        let Some(renaming) = self.window.renaming.take() else {
            return;
        };
        self.effects.redraw = true;
        match renaming {
            Renaming::Entry(path) => {
                self.effects.focus = Some(views::list_key());
                // The field was seeded with the lossy spelling: a name that is
                // not UTF-8 is unchanged when the text is still that spelling.
                let unchanged = path
                    .file_name()
                    .is_some_and(|n| n == text || n.to_string_lossy() == text);
                if !text.is_empty() && !unchanged {
                    self.rename_entry(path, OsString::from(text));
                }
            }
            Renaming::Volume(index) => self.volume_renamed(index, text),
            Renaming::Bookmark(index) => {
                let Some(row) = self.window.side.bookmarks.get_mut(index) else {
                    return;
                };
                if text.is_empty() || row.label == text {
                    return;
                }
                row.label = text.to_owned();
                self.bookmark_renamed(index, text.to_owned());
            }
        }
    }

    /// Saves bookmark `index` as `name` (when a config folder is set) and
    /// reads the marks back.
    fn bookmark_renamed(&mut self, index: usize, name: String) {
        let Some(dir) = self.config.clone() else {
            return;
        };
        let home = self.home.clone();
        self.run_marks(move |emit| {
            let file = crate::bookmarks::file_in(&dir);
            let mut list = crate::bookmarks::load_from(&file);
            if let Some(mark) = list.get_mut(index) {
                mark.name = name;
                if let Err(error) = crate::bookmarks::save_to(&file, &list) {
                    eprintln!("siderita: the bookmark was not renamed: {error}");
                }
            }
            emit(OpEvent::Marks(Box::new(crate::marks::load_in(&home, &dir))));
        });
    }
}

#[cfg(test)]
mod tests;
