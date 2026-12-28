//! The "Carpetas que ve" dialog: a program's or a bottle's folders, with the refusal of a folder the sandbox must not share.

use celestina_app::controls::RowState;
use std::path::{Path, PathBuf};

use celestina_app::{
    controls::{button, icon_button, row, section_label, select, ButtonKind, Label},
    modal::{sized, DialogSize},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Justify, Key, View};
use pirita_core::BottleEdit;
use pirita_core::{check_folder, Folder, FolderRefusal, ProgramId};

use super::ui;
use crate::copy;

/// Most folders a dialog edits; the sandbox command stays short.
pub const MAX_OWN: usize = 16;
/// Most inherited folders the dialog lists before the count of the rest.
const MAX_SHOWN_INHERITED: usize = 6;

/// What the dialog edits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Program(ProgramId),
    /// The bottle in this folder.
    Bottle(PathBuf),
    /// A loose program: it is alone in the bottle in this folder, so the
    /// dialog edits the bottle's folders under the program's name.
    Loose(PathBuf),
}

/// The dialog's working copy; nothing is saved until "Guardar".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub target: Target,
    /// The program's name, or the bottle's.
    pub name: String,
    /// The bottle's name, over the bottle's folders in a program's dialog.
    pub bottle: String,
    /// The bottle's folders a program also sees; empty on a bottle's dialog.
    pub inherited: Vec<Folder>,
    /// The folders this dialog edits and saves.
    pub own: Vec<Folder>,
    /// The folder the last add (`copy::FOLDERS_ADD`) refused, and why.
    pub refused: Option<(PathBuf, FolderRefusal)>,
    /// A Linux program's: it has no prefix or runner to speak of.
    pub native: bool,
    saved: Vec<Folder>,
}

impl Dialog {
    pub fn new(
        target: Target,
        name: &str,
        bottle: &str,
        inherited: Vec<Folder>,
        own: Vec<Folder>,
    ) -> Dialog {
        Dialog {
            target,
            name: name.to_owned(),
            bottle: bottle.to_owned(),
            inherited,
            saved: own.clone(),
            own,
            refused: None,
            native: false,
        }
    }

    /// Whether "Guardar" has something to write.
    pub fn changed(&self) -> bool {
        self.own != self.saved
    }

    /// Adds the folder `asked` read-write when its check (`check_folder`)
    /// allowed it, else names the refusal. A folder already listed (here or
    /// inherited) is not added twice.
    pub fn add(&mut self, asked: &Path, checked: Result<PathBuf, FolderRefusal>) {
        match checked {
            Ok(path) => {
                self.refused = None;
                let known = self
                    .own
                    .iter()
                    .chain(&self.inherited)
                    .any(|f| f.path == path);
                if !known && self.own.len() < MAX_OWN {
                    self.own.push(Folder {
                        path,
                        writable: true,
                    });
                }
            }
            Err(reason) => self.refused = Some((asked.to_owned(), reason)),
        }
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.own.len() {
            self.own.remove(index);
        }
    }

    pub fn set_mode(&mut self, index: usize, writable: bool) {
        if let Some(folder) = self.own.get_mut(index) {
            folder.writable = writable;
        }
    }

    /// Whether the dialog speaks of one program, not of a bottle's programs.
    fn for_program(&self) -> bool {
        !matches!(self.target, Target::Bottle(_))
    }

    fn inherits(&self) -> bool {
        matches!(self.target, Target::Program(_))
    }
}

pub fn cancel_key() -> Key {
    Key::named("pirita-folders-cancel")
}

pub fn save_key() -> Key {
    Key::named("pirita-folders-save")
}

pub fn add_key() -> Key {
    Key::named("pirita-folders-add")
}

pub fn mode_key(index: usize) -> Key {
    Key::indexed("pirita-folders-mode", index as u64)
}

pub fn remove_key(index: usize) -> Key {
    Key::indexed("pirita-folders-remove", index as u64)
}

/// The folder whose mode menu `key` opens.
pub fn mode_of(key: Key, count: usize) -> Option<usize> {
    (0..count).find(|i| mode_key(*i) == key)
}

/// The folder whose "Quitar carpeta" `key` is.
pub fn remove_of(key: Key, count: usize) -> Option<usize> {
    (0..count).find(|i| remove_key(*i) == key)
}

/// A folder's mode as the select shows it.
pub fn mode_label(writable: bool) -> &'static str {
    if writable {
        copy::FOLDERS_READ_WRITE
    } else {
        copy::FOLDERS_READ_ONLY
    }
}

fn folder_row(
    cx: &ViewCx<'_>,
    index: u64,
    folder: &Folder,
    detail: &str,
    editable: Option<usize>,
) -> View {
    let key = Key::indexed("pirita-folders-row", index);
    let mut children = vec![
        view::icon(
            Key::indexed("pirita-folders-glyph", index),
            "folder",
            icon::MD,
        )
        .tint(Role::TextLo),
        ui::title_over_detail(
            "pirita-folders-item",
            index,
            &folder.path.display().to_string(),
            detail,
            cx,
        ),
    ];
    match editable {
        Some(i) => {
            children.push(select(mode_key(i), mode_label(folder.writable), true, cx));
            children.push(icon_button(
                remove_key(i),
                "x",
                Label::owned(copy::folders_remove(&folder.path)),
                true,
                cx,
            ));
        }
        None => children.push(ui::text(
            Key::indexed("pirita-folders-mode-text", index),
            mode_label(folder.writable),
            cx.theme.type_scale.body,
            Weight::Regular,
            Role::TextLo,
        )),
    }
    ui::middle(
        view::row(key)
            .padding_xy(cx.theme.spacing.sm, 0.0)
            .gap(cx.theme.spacing.md)
            .children(children),
    )
    .height(cx.theme.metrics.window_row.max(0.0))
}

/// The dialog.
pub fn modal(cx: &ViewCx<'_>, dialog: &Dialog) -> View {
    let scale = &cx.theme.type_scale;
    let program = dialog.for_program();
    let title = if program {
        copy::folders_title_program(&dialog.name)
    } else {
        copy::folders_title_bottle(&dialog.name)
    };
    let mut body = view::col(Key::named("pirita-folders-body"))
        .gap(cx.theme.spacing.sm)
        .child(
            ui::text(
                Key::named("pirita-folders-title"),
                &title,
                scale.title,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        );
    let inherits = dialog.inherits();
    if inherits {
        body = body.child(section_label(
            Key::named("pirita-folders-bottle-label"),
            &copy::folders_from_bottle(&dialog.bottle),
            cx,
        ));
        for (i, folder) in dialog
            .inherited
            .iter()
            .take(MAX_SHOWN_INHERITED)
            .enumerate()
        {
            body = body.child(folder_row(cx, i as u64, folder, copy::LIKE_BOTTLE, None));
        }
        if dialog.inherited.len() > MAX_SHOWN_INHERITED {
            body = body.child(ui::text(
                Key::named("pirita-folders-more"),
                &copy::and_more(dialog.inherited.len() - MAX_SHOWN_INHERITED),
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            ));
        }
        body = body.child(section_label(
            Key::named("pirita-folders-own-label"),
            copy::FOLDERS_ONLY_PROGRAM,
            cx,
        ));
    } else if !program {
        body = body.child(section_label(
            Key::named("pirita-folders-own-label"),
            &copy::folders_from_bottle(&dialog.name),
            cx,
        ));
    }
    for (i, folder) in dialog.own.iter().enumerate() {
        let detail = if inherits { copy::OWN } else { "" };
        body = body.child(folder_row(cx, 100 + i as u64, folder, detail, Some(i)));
    }
    body = body.child(row(
        add_key(),
        vec![
            view::icon(
                Key::named("pirita-folders-add-glyph"),
                "folder-plus",
                icon::MD,
            )
            .tint(Role::TextLo),
            ui::text(
                Key::named("pirita-folders-add-text"),
                copy::FOLDERS_ADD,
                scale.body,
                Weight::Regular,
                Role::TextHi,
            ),
        ],
        if dialog.own.len() < MAX_OWN {
            RowState::Control
        } else {
            RowState::Disabled
        },
        cx,
    ));
    if let Some((path, reason)) = &dialog.refused {
        body = body.child(ui::text(
            Key::named("pirita-folders-refused"),
            &copy::folder_refused(path, reason),
            scale.row_secondary,
            Weight::Regular,
            Role::Warning,
        ));
    }
    body = body
        .child(ui::text(
            Key::named("pirita-folders-footer"),
            if dialog.native {
                copy::FOLDERS_FOOTER_NATIVE
            } else if program {
                copy::FOLDERS_FOOTER
            } else {
                copy::FOLDERS_FOOTER_BOTTLE
            },
            scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ))
        .child(
            view::row(Key::named("pirita-folders-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(save_key(), copy::SAVE, ButtonKind::Main, true, cx)),
        );
    sized(DialogSize::Base, body)
}

/// The window's side of the dialog: opening, its clicks, the chosen folder and saving.
impl super::Pirita {
    pub(super) fn open_folders_of_program(&mut self, id: &ProgramId) {
        let Some(found) = self.library.program(id) else {
            return;
        };
        let bottle = &found.entry.file.bottle;
        let native = found.program.native;
        let mut dialog = if found.entry.is_loose() {
            Dialog::new(
                Target::Loose(found.entry.dir.clone()),
                &found.program.name,
                &bottle.name,
                Vec::new(),
                bottle.base.folders.clone(),
            )
        } else {
            Dialog::new(
                Target::Program(id.clone()),
                &found.program.name,
                &bottle.name,
                bottle.base.folders.clone(),
                found.program.settings.folders.clone(),
            )
        };
        dialog.native = native;
        self.folders = Some(dialog);
    }

    pub(super) fn open_folders_of_bottle(&mut self, dir: &Path) {
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir) else {
            return;
        };
        self.folders = Some(Dialog::new(
            Target::Bottle(dir.to_owned()),
            entry.name(),
            entry.name(),
            Vec::new(),
            entry.file.bottle.base.folders.clone(),
        ));
    }

    /// A click while the dialog shows; whether `key` was one of its keys.
    pub(super) fn folders_pressed(&mut self, key: Key, cx: &mut celestina_app::AppCx<'_>) -> bool {
        let Some(dialog) = self.folders.as_mut() else {
            return false;
        };
        let count = dialog.own.len();
        if key == cancel_key() {
            self.folders = None;
        } else if key == save_key() {
            if let Some(dialog) = self.folders.take() {
                self.folders_save(dialog);
            }
        } else if key == add_key() {
            cx.choose_open(false, super::TAG_FOLDER);
        } else if let Some(i) = remove_of(key, count) {
            dialog.remove(i);
        } else if let Some(i) = mode_of(key, count) {
            let entries = vec![
                (
                    copy::FOLDERS_READ_WRITE.to_owned(),
                    super::Pick::FolderMode(i, true),
                ),
                (
                    copy::FOLDERS_READ_ONLY.to_owned(),
                    super::Pick::FolderMode(i, false),
                ),
            ];
            self.open_menu(mode_key(i), None, None, entries, cx);
        } else {
            return false;
        }
        true
    }

    pub(super) fn folder_mode_picked(&mut self, index: usize, writable: bool) {
        if let Some(dialog) = self.folders.as_mut() {
            dialog.set_mode(index, writable);
        }
    }

    /// The portal has no folder dialog here: a chosen file stands for its
    /// folder. The check reads the disk, so it runs on a worker.
    pub(super) fn folder_chosen(&mut self, path: PathBuf) {
        let (Some(home), Some(dirs), Some(dialog)) =
            (self.home.clone(), self.dirs.as_ref(), self.folders.as_ref())
        else {
            return;
        };
        let data = dirs.data();
        let target = dialog.target.clone();
        self.spawn("pirita-folder-check", move |post| {
            let folder = if path.is_dir() {
                path
            } else {
                path.parent().map_or(path.clone(), Path::to_path_buf)
            };
            let checked = check_folder(&folder, &home, &data);
            post(super::Message::FolderChecked(target, folder, checked));
        });
    }

    /// A checked folder arrives; dropped unless the dialog it was chosen in
    /// is still the one open.
    pub(super) fn folder_checked(
        &mut self,
        target: &Target,
        asked: &Path,
        checked: Result<PathBuf, FolderRefusal>,
    ) {
        if let Some(dialog) = self.folders.as_mut().filter(|d| d.target == *target) {
            dialog.add(asked, checked);
        }
    }

    fn folders_save(&mut self, dialog: Dialog) {
        if !dialog.changed() {
            return;
        }
        match dialog.target {
            Target::Program(id) => {
                self.edit_program(&id, super::Edit::Folders(dialog.own));
            }
            Target::Bottle(dir) | Target::Loose(dir) => {
                self.bottle_edit(&dir, BottleEdit::Folders(dialog.own));
            }
        }
    }
}
