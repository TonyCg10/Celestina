//! Where a navigation goes: back, forward, up, home, a folder, and the
//! location typed in the path field (`Ctrl+L`: `~`, `file://`, relative to
//! the folder on screen), plus the keys that ask for them and the file keys
//! the window registers with them (`app/keys.rs` answers those).

use std::path::{Path, PathBuf};

use celestina_app::Shortcut;

/// A navigation a tab asks for; [`crate::folder::Folder::plan`] turns it
/// into a held-back move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Go {
    Home,
    Back,
    Forward,
    Up,
    To(PathBuf),
}

/// `Ctrl+L`: the path pill turns into its field.
pub const EDIT_PATH: u16 = 1;
/// `Alt+←`.
pub const BACK: u16 = 2;
/// `Alt+→`.
pub const FORWARD: u16 = 3;
/// `Alt+↑`.
pub const UP: u16 = 4;

/// `Ctrl+C`, `Ctrl+X`, `Ctrl+V`, `Ctrl+Z` and `F2` (Qt `FolderShortcuts`);
/// `Supr` reaches the list as its own key, not as a shortcut.
pub const COPY: u16 = 5;
pub const CUT: u16 = 6;
pub const PASTE: u16 = 7;
pub const UNDO: u16 = 8;
pub const RENAME: u16 = 9;
/// `Alt+M`: the media dialog of the phone on screen. No plain `Space`
/// shortcut exists: the host would consume the space typed in a text field.
pub const PHONE_MEDIA: u16 = 11;
/// `Ctrl+H` and `Ctrl+F`: hidden entries and the search pill, in both windows.
pub const PICK_HIDDEN: u16 = 12;
pub const PICK_SEARCH: u16 = 13;
/// `F5`: the folder on screen is read again.
pub const REFRESH: u16 = 14;
/// `Ctrl+A`: every entry on screen is selected; a focused text field keeps
/// it for its own text (`claims_shortcut`).
pub const SELECT_ALL: u16 = 15;

const KEY_F2: u32 = 0xffbf;
const KEY_F5: u32 = 0xffc2;

fn ctrl(id: u16, letter: char) -> Shortcut {
    Shortcut {
        id,
        keysym: letter as u32,
        ctrl: true,
        shift: false,
        alt: false,
    }
}

const KEY_LEFT: u32 = 0xff51;
const KEY_UP: u32 = 0xff52;
const KEY_RIGHT: u32 = 0xff53;

fn alt(id: u16, keysym: u32) -> Shortcut {
    Shortcut {
        id,
        keysym,
        ctrl: false,
        shift: false,
        alt: true,
    }
}

/// The window's navigation shortcuts.
pub fn shortcuts() -> Vec<Shortcut> {
    vec![
        Shortcut {
            id: EDIT_PATH,
            keysym: 'l' as u32,
            ctrl: true,
            shift: false,
            alt: false,
        },
        alt(BACK, KEY_LEFT),
        alt(FORWARD, KEY_RIGHT),
        alt(UP, KEY_UP),
        ctrl(COPY, 'c'),
        ctrl(CUT, 'x'),
        ctrl(PASTE, 'v'),
        ctrl(UNDO, 'z'),
        Shortcut {
            id: RENAME,
            keysym: KEY_F2,
            ctrl: false,
            shift: false,
            alt: false,
        },
        alt(PHONE_MEDIA, 'm' as u32),
        ctrl(PICK_HIDDEN, 'h'),
        ctrl(PICK_SEARCH, 'f'),
        ctrl(SELECT_ALL, 'a'),
        Shortcut {
            id: REFRESH,
            keysym: KEY_F5,
            ctrl: false,
            shift: false,
            alt: false,
        },
    ]
}

/// What a shortcut id asks for, when it is a move.
pub fn shortcut_go(id: u16) -> Option<Go> {
    match id {
        BACK => Some(Go::Back),
        FORWARD => Some(Go::Forward),
        UP => Some(Go::Up),
        _ => None,
    }
}

/// `$HOME`, or `/` when it is unset.
pub fn home_location() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from("/"))
}

/// Where the first tab opens: the first path asked for, else home.
pub fn initial_location(requested: &[PathBuf], home: &Path) -> PathBuf {
    requested
        .first()
        .cloned()
        .unwrap_or_else(|| home.to_path_buf())
}

/// The folder a typed location names, or `None` for an empty one. A local
/// `file://` URI is its path; `~` is home; a relative path is taken from the
/// folder on screen (home when there is none).
pub fn resolve_location(input: &str, current: Option<&Path>, home: &Path) -> Option<PathBuf> {
    if input.is_empty() {
        return None;
    }
    // One naming another host is not a local folder and is not guessed at.
    if input.starts_with("file:") {
        if let Ok(path) = celestina_core::file_uri::to_path(input) {
            return Some(path);
        }
    }
    let path = if input == "~" {
        home.to_path_buf()
    } else if let Some(relative) = input.strip_prefix("~/") {
        home.join(relative)
    } else {
        PathBuf::from(input)
    };
    Some(if path.is_absolute() {
        path
    } else {
        current.unwrap_or(home).join(path)
    })
}
