//! What a menu row does: the [`Action`] a row carries, the [`dispatch`] that
//! turns it into a [`Request`] for the window, the file operations (chunk 12)
//! and the dialogs (chunk 11), and the app-local file clipboard.

use std::path::PathBuf;

use crate::apps::Target;
use crate::{apps, shell, suite};

/// What a menu row does, before it knows which entries it acts on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    // Entries.
    /// A file, to its default handler.
    Open,
    /// A folder, entered in this tab.
    OpenFolder,
    OpenIn(Target),
    /// Send the acting files to the connected phone with this id.
    SendToPhone(String),
    OpenWith,
    OpenInTab,
    AddBookmark,
    ToggleFavorite,
    Rename,
    BatchRename,
    Copy,
    Cut,
    Trash,
    Extract,
    Compress,
    ChangeIcon,
    /// An accent key of `icons::ACCENT_KEYS`; `None` is automatic.
    SetAccent(Option<&'static str>),
    Properties,
    Restore,
    Purge,
    // Folder background.
    NewFolder,
    NewFile,
    Paste,
    Undo,
    SelectAll,
    OpenTerminal,
    ForgetView,
    Refresh,
    ToggleHidden,
    // Side panel.
    HidePlace,
    ShowHiddenPlaces,
    RenameMark,
    MoveUp,
    MoveDown,
    RemoveBookmark,
    ShowInFolder,
    RemoveFavorite,
    RenameVolume,
    FormatVolume,
    HideVolume,
    ShowHiddenVolumes,
}

/// What a menu was opened on: byte paths and the row's place in its list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ActionTarget {
    /// The entries acted on: the selection when the clicked entry is in it.
    pub acting: Vec<PathBuf>,
    /// The entry right-clicked.
    pub clicked: Option<PathBuf>,
    /// The folder on screen, or the path of a crumb, a place or a volume.
    pub folder: Option<PathBuf>,
    /// The row's index among its side-panel list.
    pub index: Option<usize>,
    /// A volume's or phone's id.
    pub device: Option<String>,
}

impl ActionTarget {
    /// The one path a single-target action names: the lone acting entry,
    /// else the folder.
    fn path(&self) -> Option<PathBuf> {
        match self.acting.as_slice() {
            [one] => Some(one.clone()),
            [] => self.folder.clone(),
            _ => None,
        }
    }
}

/// The files the person copied or cut inside Siderita; the window offers
/// them to the system clipboard too, and paste lights from this.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileClipboard {
    paths: Vec<PathBuf>,
    cut: bool,
}

impl FileClipboard {
    pub fn set(&mut self, paths: Vec<PathBuf>, cut: bool) {
        self.paths = paths;
        self.cut = cut;
    }

    pub fn clear(&mut self) {
        self.paths.clear();
        self.cut = false;
    }

    /// Whether `Pegar` is lit.
    pub fn has_files(&self) -> bool {
        !self.paths.is_empty()
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.paths
    }

    pub fn is_cut(&self) -> bool {
        self.cut
    }
}

/// What the window does for an action. Writing files and asking questions
/// are chunks 12 and 11's: they fill [`WriteOp`] and [`DialogOp`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// Nothing to do (an action without a target, a paste of nothing).
    None,
    Navigate(Nav),
    View(ViewOp),
    Marks(MarkOp),
    Write(WriteOp),
    Dialog(DialogOp),
    Launch(Launch),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Nav {
    /// Enter the folder in this tab.
    Folder(PathBuf),
    NewTab(PathBuf),
    /// Go to the folder holding this path and select it.
    Reveal(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViewOp {
    SelectAll,
    Refresh,
    ToggleHidden,
    ForgetView(PathBuf),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MarkOp {
    AddBookmark(PathBuf),
    ToggleFavorite(PathBuf),
    RemoveFavorite(PathBuf),
    SetAccent(PathBuf, Option<&'static str>),
    HidePlace(usize),
    ShowHiddenPlaces,
    /// Edit the bookmark's name in the row.
    RenameBookmark(usize),
    MoveBookmark {
        from: usize,
        up: bool,
    },
    RemoveBookmark(usize),
    HideVolume(String),
    ShowHiddenVolumes,
}

/// File-writing work, for `ops` (chunk 12).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WriteOp {
    Paste {
        dest: PathBuf,
        paths: Vec<PathBuf>,
        cut: bool,
    },
    Trash(Vec<PathBuf>),
    Restore(Vec<PathBuf>),
    Purge(Vec<PathBuf>),
    NewFolder(PathBuf),
    NewFile(PathBuf),
    Undo,
    Extract {
        sources: Vec<PathBuf>,
        into: PathBuf,
    },
}

/// Questions to put, for the dialogs (chunk 11).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DialogOp {
    /// In-place rename of one entry.
    Rename(PathBuf),
    BatchRename(Vec<PathBuf>),
    Compress(Vec<PathBuf>),
    OpenWith(PathBuf),
    ChangeIcon(PathBuf),
    Properties(Vec<PathBuf>),
    RenameVolume(String),
    Format(String),
}

/// What leaves Siderita: [`run`] performs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Launch {
    File(PathBuf),
    In(Target, Vec<PathBuf>),
    Terminal(PathBuf),
    Phone { device: String, paths: Vec<PathBuf> },
}

/// Turns the row's `action` on `target` into what the window does. `Copy` and
/// `Cut` fill `clipboard`; nothing else is written here.
pub fn dispatch(action: &Action, target: &ActionTarget, clipboard: &mut FileClipboard) -> Request {
    let acting = || target.acting.clone();
    let folder = || target.folder.clone();
    let single = target.path();
    let entry_or_folder = || -> Vec<PathBuf> {
        if target.acting.is_empty() {
            target.folder.iter().cloned().collect()
        } else {
            target.acting.clone()
        }
    };
    let index = target.index;
    match action {
        Action::Open => match &target.acting[..] {
            [one] => Request::Launch(Launch::File(one.clone())),
            _ => Request::None,
        },
        Action::OpenFolder => {
            single.map_or(Request::None, |path| Request::Navigate(Nav::Folder(path)))
        }
        Action::OpenIn(app) => Request::Launch(Launch::In(*app, acting())),
        Action::SendToPhone(device) => Request::Launch(Launch::Phone {
            device: device.clone(),
            paths: acting(),
        }),
        Action::OpenWith => single.map_or(Request::None, |path| {
            Request::Dialog(DialogOp::OpenWith(path))
        }),
        Action::OpenInTab => {
            single.map_or(Request::None, |path| Request::Navigate(Nav::NewTab(path)))
        }
        Action::AddBookmark => single.map_or(Request::None, |path| {
            Request::Marks(MarkOp::AddBookmark(path))
        }),
        Action::ToggleFavorite => single.map_or(Request::None, |path| {
            Request::Marks(MarkOp::ToggleFavorite(path))
        }),
        Action::Rename => single.map_or(Request::None, |path| {
            Request::Dialog(DialogOp::Rename(path))
        }),
        Action::BatchRename => Request::Dialog(DialogOp::BatchRename(acting())),
        Action::Copy => {
            clipboard.set(acting(), false);
            Request::None
        }
        Action::Cut => {
            clipboard.set(acting(), true);
            Request::None
        }
        Action::Trash => Request::Write(WriteOp::Trash(acting())),
        Action::Extract => {
            folder()
                .or_else(|| parent_of(&target.acting))
                .map_or(Request::None, |into| {
                    Request::Write(WriteOp::Extract {
                        sources: acting(),
                        into,
                    })
                })
        }
        Action::Compress => Request::Dialog(DialogOp::Compress(acting())),
        Action::ChangeIcon => single.map_or(Request::None, |path| {
            Request::Dialog(DialogOp::ChangeIcon(path))
        }),
        Action::SetAccent(accent) => single.map_or(Request::None, |path| {
            Request::Marks(MarkOp::SetAccent(path, *accent))
        }),
        Action::Properties => {
            let paths = entry_or_folder();
            if paths.is_empty() {
                Request::None
            } else {
                Request::Dialog(DialogOp::Properties(paths))
            }
        }
        // The whole selection when the clicked entry is in it, else the
        // clicked one: `acting` is already that.
        Action::Restore => Request::Write(WriteOp::Restore(acting())),
        Action::Purge => Request::Write(WriteOp::Purge(acting())),
        Action::NewFolder => {
            folder().map_or(Request::None, |dir| Request::Write(WriteOp::NewFolder(dir)))
        }
        Action::NewFile => {
            folder().map_or(Request::None, |dir| Request::Write(WriteOp::NewFile(dir)))
        }
        Action::Paste => match (folder(), clipboard.has_files()) {
            (Some(dest), true) => Request::Write(WriteOp::Paste {
                dest,
                paths: clipboard.paths().to_vec(),
                cut: clipboard.is_cut(),
            }),
            _ => Request::None,
        },
        Action::Undo => Request::Write(WriteOp::Undo),
        Action::SelectAll => Request::View(ViewOp::SelectAll),
        Action::OpenTerminal => {
            folder().map_or(Request::None, |dir| Request::Launch(Launch::Terminal(dir)))
        }
        Action::ForgetView => {
            folder().map_or(Request::None, |dir| Request::View(ViewOp::ForgetView(dir)))
        }
        Action::Refresh => Request::View(ViewOp::Refresh),
        Action::ToggleHidden => Request::View(ViewOp::ToggleHidden),
        Action::HidePlace => index.map_or(Request::None, |i| Request::Marks(MarkOp::HidePlace(i))),
        Action::ShowHiddenPlaces => Request::Marks(MarkOp::ShowHiddenPlaces),
        Action::RenameMark => {
            index.map_or(Request::None, |i| Request::Marks(MarkOp::RenameBookmark(i)))
        }
        Action::MoveUp => index.map_or(Request::None, |from| {
            Request::Marks(MarkOp::MoveBookmark { from, up: true })
        }),
        Action::MoveDown => index.map_or(Request::None, |from| {
            Request::Marks(MarkOp::MoveBookmark { from, up: false })
        }),
        Action::RemoveBookmark => {
            index.map_or(Request::None, |i| Request::Marks(MarkOp::RemoveBookmark(i)))
        }
        Action::ShowInFolder => {
            single.map_or(Request::None, |path| Request::Navigate(Nav::Reveal(path)))
        }
        Action::RemoveFavorite => single.map_or(Request::None, |path| {
            Request::Marks(MarkOp::RemoveFavorite(path))
        }),
        Action::RenameVolume => target.device.clone().map_or(Request::None, |d| {
            Request::Dialog(DialogOp::RenameVolume(d))
        }),
        Action::FormatVolume => target
            .device
            .clone()
            .map_or(Request::None, |d| Request::Dialog(DialogOp::Format(d))),
        Action::HideVolume => target
            .device
            .clone()
            .map_or(Request::None, |d| Request::Marks(MarkOp::HideVolume(d))),
        Action::ShowHiddenVolumes => Request::Marks(MarkOp::ShowHiddenVolumes),
    }
}

/// The folder holding the acting entries, when they share one: where an
/// extraction lands when no folder is given.
fn parent_of(acting: &[PathBuf]) -> Option<PathBuf> {
    let first = acting.first()?.parent()?;
    acting
        .iter()
        .all(|path| path.parent() == Some(first))
        .then(|| first.to_path_buf())
}

/// Performs a [`Launch`]; `failed` hears a start that could not happen,
/// worded for the person. `send` carries one file to a phone (Magnetita).
pub fn run(
    launch: Launch,
    failed: impl FnOnce(String) + Send + 'static,
    send: impl Fn(&str, PathBuf),
) {
    match launch {
        // Finding its handler runs a process: not on the window loop.
        Launch::File(path) if apps::is_appimage(&path) => {
            let worker = std::thread::Builder::new()
                .name("siderita-open-appimage".to_owned())
                .spawn(move || report(apps::open_appimage(&path), failed));
            if let Err(error) = worker {
                eprintln!("siderita: cannot start the AppImage opener: {error}");
            }
        }
        Launch::File(path) => report(shell::open_with_default(&path), failed),
        Launch::In(app, paths) => suite::open(app, paths, failed),
        Launch::Terminal(dir) => report(shell::open_terminal_in(&dir), failed),
        Launch::Phone { device, paths } => suite::send(send, &device, paths),
    }
}

fn report(result: Result<(), String>, failed: impl FnOnce(String)) {
    if let Err(message) = result {
        failed(message);
    }
}
