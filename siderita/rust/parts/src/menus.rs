//! The context menus of entries, the folder background, path crumbs, places,
//! volumes, bookmarks, favourites and phones, in the approved M2 grouping
//! (spec "Menus"; `qt-reference/siderita-qt-menus-dialogs.md` §1), each row
//! carrying the [`Action`] it does.

use celestina_app::{MenuIcon, MenuItem, MenuItemKind};
use celestina_paint::PixmapId;
use celestina_tokens::generated::DARK;

use crate::actions::{Action, FileClipboard};
use crate::apps::Target;
use crate::copy;
use crate::icons::ACCENT_KEYS;
use crate::suite;

/// One row: its item, what it does and, for a submenu, its rows.
#[derive(Clone, Debug)]
struct Row {
    item: MenuItem,
    action: Option<Action>,
    children: Vec<Row>,
}

/// A menu in its nested form. [`Menu::model`] is the toolkit's model with
/// submenus; [`Menu::flat`] is what is offered until the host draws submenu
/// popups (chunk 15).
#[derive(Clone, Debug, Default)]
pub struct Menu {
    rows: Vec<Row>,
}

/// A menu as the host shows it today: items and, by the same index, the
/// action a pick does.
#[derive(Clone, Debug, Default)]
pub struct Flat {
    pub items: Vec<MenuItem>,
    actions: Vec<Option<Action>>,
}

impl Flat {
    /// The action of the pick `index`; `None` for a caption, a separator or
    /// a disabled row.
    pub fn pick(&self, index: usize) -> Option<Action> {
        let item = self.items.get(index)?;
        if !item.selectable() {
            return None;
        }
        self.actions.get(index)?.clone()
    }
}

impl Menu {
    /// The model with its submenus nested (`MenuItem::submenu`).
    pub fn model(&self) -> Vec<MenuItem> {
        model_of(&self.rows)
    }

    /// The menu with each enabled submenu laid out under a caption of its
    /// own label; a disabled submenu stays one dimmed row.
    pub fn flat(&self) -> Flat {
        let mut flat = Flat::default();
        for row in &self.rows {
            if row.children.is_empty() || !row.item.enabled {
                let mut item = row.item.clone();
                item.submenu.clear();
                flat.items.push(item);
                flat.actions.push(row.action.clone());
                continue;
            }
            flat.items
                .push(MenuItem::section(&row.item.label.to_uppercase()));
            flat.actions.push(None);
            for child in &row.children {
                flat.items.push(child.item.clone());
                flat.actions.push(child.action.clone());
            }
        }
        flat
    }
}

fn model_of(rows: &[Row]) -> Vec<MenuItem> {
    rows.iter()
        .map(|row| {
            let mut item = row.item.clone();
            item.submenu = model_of(&row.children);
            item
        })
        .collect()
}

// Row builders.

fn row(label: &str, icon: Option<&'static str>, key: Option<&str>, action: Action) -> Row {
    Row {
        item: MenuItem {
            label: label.to_owned(),
            icon: icon.map(MenuIcon::Semantic),
            key: key.map(str::to_owned),
            ..MenuItem::default()
        },
        action: Some(action),
        children: Vec::new(),
    }
}

fn dim(mut row: Row) -> Row {
    row.item.enabled = false;
    row
}

fn danger(mut row: Row) -> Row {
    row.item.kind = MenuItemKind::Destructive;
    row
}

fn sep() -> Row {
    Row {
        item: MenuItem::separator(),
        action: None,
        children: Vec::new(),
    }
}

fn section(label: &str) -> Row {
    Row {
        item: MenuItem::section(&label.to_uppercase()),
        action: None,
        children: Vec::new(),
    }
}

fn menu(rows: Vec<Option<Row>>) -> Menu {
    Menu {
        rows: rows.into_iter().flatten().collect(),
    }
}

fn when(condition: bool, row: Row) -> Option<Row> {
    condition.then_some(row)
}

// The entry menu.

/// What the entry menu needs to know about one acting entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EntryFact {
    pub path: std::path::PathBuf,
    /// A folder, or a symlink to one.
    pub folder: bool,
    /// An archive by its bytes, one this machine can read.
    pub archive: bool,
}

/// A connected phone, as the «Abrir en» block offers it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phone {
    pub id: String,
    pub name: String,
}

/// Everything the entry menu depends on.
#[derive(Clone, Debug, Default)]
pub struct EntryMenu<'a> {
    /// The entries acted on: the selection when the clicked entry is in it.
    pub acting: &'a [EntryFact],
    /// The location is `Papelera`.
    pub trash: bool,
    /// The clicked entry is starred.
    pub favorite: bool,
    /// The suite's applications that have a desktop entry.
    pub installed: &'a [Target],
    /// The phones that are connected.
    pub phones: &'a [Phone],
    /// The clicked entry's accent key; `None` is automatic.
    pub accent: Option<&'a str>,
    /// Application icons the app uploaded, for the «Abrir en» rows.
    pub app_icons: &'a [(Target, PixmapId)],
}

fn app_row(menu: &EntryMenu<'_>, target: Target) -> Row {
    let label = match target {
        Target::Grafita => copy::APP_GRAFITA,
        Target::Fluorita => copy::APP_FLUORITA,
        Target::Calcita => copy::APP_CALCITA,
        Target::Hematita => copy::APP_HEMATITA,
        Target::Phone => copy::MENU_SEND_PHONE,
    };
    let mut row = row(label, Some("file"), None, Action::OpenIn(target));
    if let Some((_, pixmap)) = menu.app_icons.iter().find(|(app, _)| *app == target) {
        row.item.icon = Some(MenuIcon::Image(*pixmap));
    }
    row
}

/// The «Abrir en» block: a caption and one row per application that applies,
/// then the phones; empty when nothing applies.
fn open_in_block(menu: &EntryMenu<'_>) -> Vec<Row> {
    let paths: Vec<_> = menu.acting.iter().map(|e| e.path.clone()).collect();
    let folders: Vec<bool> = menu.acting.iter().map(|e| e.folder).collect();
    let mut rows: Vec<Row> = Vec::new();
    for target in suite::targets(&paths, &folders, menu.installed) {
        if target == Target::Phone {
            for phone in menu.phones {
                let label = if menu.phones.len() == 1 {
                    copy::MENU_SEND_PHONE.to_owned()
                } else {
                    copy::send_to_phone(&phone.name)
                };
                rows.push(row(
                    &label,
                    Some("phone"),
                    None,
                    Action::SendToPhone(phone.id.clone()),
                ));
            }
        } else {
            rows.push(app_row(menu, target));
        }
    }
    if rows.is_empty() {
        return rows;
    }
    rows.insert(0, section(copy::MENU_OPEN_IN));
    rows
}

/// The automatic row and the six accents, with the current one marked.
fn accent_rows(current: Option<&str>, enabled: bool) -> Vec<Row> {
    let swatches = [
        DARK.glyph_accent_blue,
        DARK.glyph_accent_cyan,
        DARK.glyph_accent_green,
        DARK.glyph_accent_violet,
        DARK.glyph_accent_coral,
        DARK.glyph_accent_amber,
    ];
    let mut rows = vec![choice(copy::ICON_AUTOMATIC, None, current.is_none(), None)];
    for ((key, name), swatch) in ACCENT_KEYS.iter().zip(copy::ACCENT_NAMES).zip(swatches) {
        rows.push(choice(
            name,
            Some(swatch),
            current == Some(*key),
            Some(*key),
        ));
    }
    if !enabled {
        for row in &mut rows {
            row.item.enabled = false;
        }
    }
    rows
}

fn choice(
    label: &str,
    swatch: Option<celestina_tokens::generated::Rgba>,
    current: bool,
    key: Option<&'static str>,
) -> Row {
    Row {
        item: MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Choice { current },
            swatch,
            ..MenuItem::default()
        },
        action: Some(Action::SetAccent(key)),
        children: Vec::new(),
    }
}

/// The menu of right-clicking an entry.
pub fn entry_menu(m: &EntryMenu<'_>) -> Menu {
    let multi = m.acting.len() > 1;
    let n = m.acting.len();
    let one = (!multi).then(|| m.acting.first()).flatten();
    let props = one.map(|_| {
        row(
            copy::MENU_PROPERTIES,
            Some("info"),
            None,
            Action::Properties,
        )
    });
    if m.trash {
        return menu(vec![
            Some(row(
                copy::MENU_RESTORE,
                Some("rotate-ccw"),
                None,
                Action::Restore,
            )),
            Some(danger(row(
                copy::MENU_PURGE,
                Some("eraser"),
                None,
                Action::Purge,
            ))),
            props,
        ]);
    }
    let dir = one.is_some_and(|e| e.folder);
    let file = one.is_some_and(|e| !e.folder);
    let open = one.map(|e| {
        if e.folder {
            row(
                copy::MENU_OPEN_FOLDER,
                Some("folder-open"),
                Some(copy::KEY_OPEN),
                Action::OpenFolder,
            )
        } else {
            row(
                copy::MENU_OPEN,
                Some("file"),
                Some(copy::KEY_OPEN),
                Action::Open,
            )
        }
    });
    let block = open_in_block(m);
    let extract = !m.acting.is_empty() && m.acting.iter().all(|e| e.archive);
    let star = if m.favorite {
        row(
            copy::MENU_REMOVE_FAVORITE,
            Some("star"),
            None,
            Action::ToggleFavorite,
        )
    } else {
        row(
            copy::MENU_ADD_FAVORITE,
            Some("star-outline"),
            None,
            Action::ToggleFavorite,
        )
    };
    let color = Row {
        item: MenuItem {
            label: copy::MENU_ICON_COLOR.to_owned(),
            icon: Some(MenuIcon::Semantic("paintbrush")),
            enabled: !multi,
            ..MenuItem::default()
        },
        action: None,
        children: accent_rows(m.accent, !multi),
    };
    let mut rows = vec![open];
    rows.extend(block.into_iter().map(Some));
    rows.push(when(
        file,
        row(
            copy::MENU_OPEN_WITH,
            Some("app-window"),
            None,
            Action::OpenWith,
        ),
    ));
    rows.push(when(
        dir,
        row(
            copy::MENU_OPEN_TAB,
            Some("plus"),
            Some(copy::KEY_MIDDLE_CLICK),
            Action::OpenInTab,
        ),
    ));
    rows.push(Some(sep()));
    rows.push(Some(row(
        &if multi {
            copy::copy_many(n)
        } else {
            copy::MENU_COPY.to_owned()
        },
        Some("copy"),
        Some(copy::KEY_COPY),
        Action::Copy,
    )));
    rows.push(Some(row(
        &if multi {
            copy::cut_many(n)
        } else {
            copy::MENU_CUT.to_owned()
        },
        Some("scissors"),
        Some(copy::KEY_CUT),
        Action::Cut,
    )));
    rows.push(Some(if multi {
        row(
            &copy::rename_many(n),
            Some("pencil"),
            None,
            Action::BatchRename,
        )
    } else {
        row(
            copy::MENU_RENAME,
            Some("pencil"),
            Some(copy::KEY_RENAME),
            Action::Rename,
        )
    }));
    rows.push(when(
        extract,
        row(
            &if multi {
                copy::extract_many(n)
            } else {
                copy::MENU_EXTRACT.to_owned()
            },
            Some("archive-extract"),
            None,
            Action::Extract,
        ),
    ));
    rows.push(Some(row(
        &if multi {
            copy::compress_many(n)
        } else {
            copy::MENU_COMPRESS.to_owned()
        },
        Some("archive-compress"),
        None,
        Action::Compress,
    )));
    rows.push(Some(sep()));
    rows.push(when(
        dir,
        row(
            copy::MENU_ADD_BOOKMARK,
            Some("bookmark-plus"),
            None,
            Action::AddBookmark,
        ),
    ));
    rows.push(when(!multi, star));
    rows.push(when(
        !multi,
        row(
            copy::MENU_CHANGE_ICON,
            Some("paintbrush"),
            None,
            Action::ChangeIcon,
        ),
    ));
    rows.push(Some(color));
    rows.push(Some(sep()));
    rows.push(Some(row(
        &if multi {
            copy::trash_many(n)
        } else {
            copy::MENU_TRASH.to_owned()
        },
        Some("user-trash"),
        Some(copy::KEY_TRASH),
        Action::Trash,
    )));
    if props.is_some() {
        rows.push(Some(sep()));
    }
    rows.push(props);
    menu(rows)
}

// The folder background.

/// Everything the folder menu depends on.
#[derive(Clone, Debug, Default)]
pub struct FolderMenu<'a> {
    pub clipboard: Option<&'a FileClipboard>,
    /// Another app's clipboard offers files.
    pub foreign: bool,
    /// The label of what `Ctrl+Z` would undo, when there is something.
    pub undo: Option<&'a str>,
    /// The folder keeps a view of its own.
    pub pinned_view: bool,
    pub hidden_shown: bool,
}

/// The menu of right-clicking the folder's empty space.
pub fn folder_menu(m: &FolderMenu<'_>) -> Menu {
    let can_paste = m.foreign || m.clipboard.is_some_and(FileClipboard::has_files);
    let paste = row(
        copy::MENU_PASTE,
        Some("clipboard-paste"),
        Some(copy::KEY_PASTE),
        Action::Paste,
    );
    let hidden = if m.hidden_shown {
        row(
            copy::TIP_HIDE_HIDDEN,
            Some("eye-off"),
            Some(copy::KEY_HIDDEN),
            Action::ToggleHidden,
        )
    } else {
        row(
            copy::TIP_SHOW_HIDDEN,
            Some("eye"),
            Some(copy::KEY_HIDDEN),
            Action::ToggleHidden,
        )
    };
    menu(vec![
        Some(row(
            copy::MENU_NEW_FOLDER,
            Some("folder-plus"),
            Some(copy::KEY_NEW_FOLDER),
            Action::NewFolder,
        )),
        Some(row(
            copy::MENU_NEW_FILE,
            Some("file-plus"),
            None,
            Action::NewFile,
        )),
        Some(if can_paste { paste } else { dim(paste) }),
        m.undo.map(|label| {
            row(
                label,
                Some("rotate-ccw"),
                Some(copy::KEY_UNDO),
                Action::Undo,
            )
        }),
        Some(sep()),
        Some(row(
            copy::MENU_SELECT_ALL,
            Some("check"),
            Some(copy::KEY_SELECT_ALL),
            Action::SelectAll,
        )),
        Some(row(
            copy::MENU_OPEN_TAB,
            Some("plus"),
            None,
            Action::OpenInTab,
        )),
        Some(row(
            copy::MENU_TERMINAL,
            Some("terminal"),
            None,
            Action::OpenTerminal,
        )),
        when(
            m.pinned_view,
            row(
                copy::MENU_FORGET_VIEW,
                Some("eraser"),
                None,
                Action::ForgetView,
            ),
        ),
        Some(row(
            copy::MENU_REFRESH,
            Some("view-refresh"),
            Some(copy::KEY_REFRESH),
            Action::Refresh,
        )),
        Some(hidden),
    ])
}

// The path crumbs and the side panel.

/// The menu of a path crumb: both rows act on the folder it names.
pub fn path_menu() -> Menu {
    menu(vec![
        Some(row(
            copy::MENU_ADD_BOOKMARK,
            Some("bookmark-plus"),
            None,
            Action::AddBookmark,
        )),
        Some(row(
            copy::MENU_OPEN_TAB,
            Some("plus"),
            None,
            Action::OpenInTab,
        )),
    ])
}

/// A place of the side panel; `name` is the label it shows.
pub fn place_menu(name: &str, has_path: bool, any_hidden: bool) -> Menu {
    menu(vec![
        when(
            has_path,
            row(copy::MENU_OPEN_TAB, Some("plus"), None, Action::OpenInTab),
        ),
        Some(row(
            &copy::hide_place(name),
            Some("list-x"),
            None,
            Action::HidePlace,
        )),
        when(
            has_path,
            row(
                copy::MENU_PROPERTIES,
                Some("info"),
                None,
                Action::Properties,
            ),
        ),
        when(
            any_hidden,
            row(
                copy::MENU_SHOW_HIDDEN_PLACES,
                None,
                None,
                Action::ShowHiddenPlaces,
            ),
        ),
    ])
}

/// What a volume's menu depends on. A volume whose data is unknown counts as
/// a system volume.
#[derive(Clone, Copy, Debug, Default)]
pub struct VolumeMenu {
    pub mounted: bool,
    pub system: bool,
    /// Its file system takes a label.
    pub can_label: bool,
    pub any_hidden: bool,
}

pub fn volume_menu(v: &VolumeMenu) -> Menu {
    let tab = row(copy::MENU_OPEN_TAB, Some("plus"), None, Action::OpenInTab);
    menu(vec![
        Some(if v.mounted { tab } else { dim(tab) }),
        when(
            !v.system && v.can_label,
            row(
                copy::MENU_RENAME_VOLUME,
                Some("pencil"),
                Some(copy::KEY_RENAME),
                Action::RenameVolume,
            ),
        ),
        when(
            !v.system,
            row(
                copy::MENU_FORMAT,
                Some("eraser"),
                None,
                Action::FormatVolume,
            ),
        ),
        Some(row(
            copy::MENU_HIDE_DEVICE,
            Some("list-x"),
            None,
            Action::HideVolume,
        )),
        when(
            v.mounted,
            row(
                copy::MENU_PROPERTIES,
                Some("info"),
                None,
                Action::Properties,
            ),
        ),
        when(
            v.any_hidden,
            row(
                copy::MENU_SHOW_HIDDEN_DEVICES,
                None,
                None,
                Action::ShowHiddenVolumes,
            ),
        ),
    ])
}

/// A bookmark at `index` of `count`.
pub fn bookmark_menu(index: usize, count: usize, has_path: bool) -> Menu {
    let up = row(copy::MENU_MOVE_UP, Some("go-up"), None, Action::MoveUp);
    let down = row(
        copy::MENU_MOVE_DOWN,
        Some("arrow-down"),
        None,
        Action::MoveDown,
    );
    menu(vec![
        Some(row(
            copy::MENU_RENAME,
            Some("pencil"),
            Some(copy::KEY_RENAME),
            Action::RenameMark,
        )),
        Some(if index == 0 { dim(up) } else { up }),
        Some(if index + 1 >= count { dim(down) } else { down }),
        when(
            has_path,
            row(
                copy::MENU_PROPERTIES,
                Some("info"),
                None,
                Action::Properties,
            ),
        ),
        Some(sep()),
        Some(row(
            copy::MENU_REMOVE_BOOKMARK,
            Some("list-x"),
            None,
            Action::RemoveBookmark,
        )),
    ])
}

/// A starred path of the side panel.
pub fn favorite_menu() -> Menu {
    menu(vec![
        Some(row(
            copy::MENU_OPEN_TAB,
            Some("plus"),
            None,
            Action::OpenInTab,
        )),
        Some(row(
            copy::MENU_SHOW_IN_FOLDER,
            Some("folder-open"),
            None,
            Action::ShowInFolder,
        )),
        Some(row(
            copy::MENU_PROPERTIES,
            Some("info"),
            None,
            Action::Properties,
        )),
        Some(row(
            copy::MENU_REMOVE_FAVORITE,
            Some("star"),
            None,
            Action::RemoveFavorite,
        )),
    ])
}

/// A phone of the side panel: one row, dimmed while it has no mount path.
pub fn phone_menu(mounted: bool) -> Menu {
    let tab = row(copy::MENU_OPEN_TAB, Some("plus"), None, Action::OpenInTab);
    menu(vec![Some(if mounted { tab } else { dim(tab) })])
}

#[cfg(test)]
mod tests;
