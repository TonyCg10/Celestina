//! The window's keyboard shortcuts: their ids for `App::shortcut` and the key
//! combinations that fire them.

use celestina_app::Shortcut;

pub const NEW_TAB: u16 = 1;
pub const CLOSE_TAB: u16 = 2;
pub const SAVE: u16 = 3;
pub const UNDO: u16 = 4;
pub const REDO: u16 = 5;
pub const FIND: u16 = 6;
pub const NEXT_TAB: u16 = 7;
pub const PREVIOUS_TAB: u16 = 8;
pub const QUIT: u16 = 9;
pub const TEXT_LARGER: u16 = 10;
pub const TEXT_SMALLER: u16 = 11;
pub const WRAP: u16 = 12;
pub const FIND_NEXT: u16 = 13;
pub const FIND_PREVIOUS: u16 = 14;
/// Shift+Enter: steps back in the find card, a plain new line elsewhere.
pub const FIND_PREVIOUS_ENTER: u16 = 15;
pub const REPLACE: u16 = 16;
pub const GO_TO_LINE: u16 = 17;

const KEY_TAB: u32 = 0xff09;
const KEY_ISO_LEFT_TAB: u32 = 0xfe20;
const KEY_F10: u32 = 0xffc7;
const KEY_F3: u32 = 0xffc0;
const KEY_RETURN: u32 = 0xff0d;

fn ctrl(id: u16, keysym: u32, shift: bool) -> Shortcut {
    Shortcut {
        id,
        keysym,
        ctrl: true,
        shift,
        alt: false,
    }
}

fn plain(id: u16, keysym: u32, shift: bool) -> Shortcut {
    Shortcut {
        id,
        keysym,
        ctrl: false,
        shift,
        alt: false,
    }
}

/// Every shortcut of the window. A letter's keysym is the lower case one,
/// the upper case one with Shift.
pub fn shortcuts() -> Vec<Shortcut> {
    vec![
        ctrl(NEW_TAB, 't' as u32, false),
        ctrl(CLOSE_TAB, 'w' as u32, false),
        ctrl(SAVE, 's' as u32, false),
        ctrl(UNDO, 'z' as u32, false),
        ctrl(REDO, 'Z' as u32, true),
        ctrl(FIND, 'f' as u32, false),
        ctrl(REPLACE, 'h' as u32, false),
        ctrl(GO_TO_LINE, 'g' as u32, false),
        plain(FIND_NEXT, KEY_F3, false),
        plain(FIND_PREVIOUS, KEY_F3, true),
        plain(FIND_PREVIOUS_ENTER, KEY_RETURN, true),
        ctrl(NEXT_TAB, KEY_TAB, false),
        ctrl(PREVIOUS_TAB, KEY_ISO_LEFT_TAB, true),
        ctrl(QUIT, 'q' as u32, false),
        ctrl(TEXT_LARGER, '=' as u32, false),
        ctrl(TEXT_LARGER, '+' as u32, true),
        ctrl(TEXT_SMALLER, '-' as u32, false),
        Shortcut {
            id: WRAP,
            keysym: KEY_F10,
            ctrl: false,
            shift: false,
            alt: false,
        },
        Shortcut {
            id: WRAP,
            keysym: 'z' as u32,
            ctrl: false,
            shift: false,
            alt: true,
        },
    ]
}
