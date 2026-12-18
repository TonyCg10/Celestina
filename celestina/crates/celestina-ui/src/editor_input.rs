//! The keys and IME events the focused editor takes, as editor edits.
#![forbid(unsafe_code)]

use celestina_wayland::{InputEvent, Modifiers};

use crate::{
    editor::{EditorId, EditorOp},
    input::{
        XKB_KEY_DOWN, XKB_KEY_END, XKB_KEY_HOME, XKB_KEY_KP_ENTER, XKB_KEY_LEFT, XKB_KEY_PAGE_DOWN,
        XKB_KEY_PAGE_UP, XKB_KEY_RETURN, XKB_KEY_RIGHT, XKB_KEY_TAB, XKB_KEY_UP,
    },
    tree::{NodeId, Tree},
    view::ViewKind,
};

const XKB_KEY_BACKSPACE: u32 = 0xff08;
const XKB_KEY_DELETE: u32 = 0xffff;
const XKB_KEY_LOWER_A: u32 = 0x61;
const XKB_KEY_UPPER_A: u32 = 0x41;

pub(crate) fn is_editor(tree: &Tree, id: NodeId) -> bool {
    tree.slot(id).is_some_and(|s| s.editor.is_some())
}

pub(crate) fn editor_id(tree: &Tree, id: NodeId) -> Option<EditorId> {
    match tree.slot(id)?.kind {
        ViewKind::Editor { id, .. } => Some(id),
        _ => None,
    }
}

/// The edit the focused node, when it is a shown editor, makes with `ev`.
pub(crate) fn editor_edit(
    tree: &Tree,
    focused: Option<NodeId>,
    ev: &InputEvent,
) -> Option<(NodeId, EditorOp)> {
    let id = focused.filter(|&f| tree.is_shown(f) && is_editor(tree, f))?;
    let op = match ev {
        InputEvent::Key {
            keysym,
            utf8,
            modifiers,
            pressed: true,
            ..
        }
        | InputEvent::KeyRepeat {
            keysym,
            utf8,
            modifiers,
            ..
        } => key_to_op(*keysym, utf8.as_deref(), *modifiers)?,
        InputEvent::Preedit { text, cursor } => EditorOp::Preedit {
            text: text.clone(),
            cursor: *cursor,
        },
        InputEvent::CommitText(text) => EditorOp::Commit(text.clone()),
        InputEvent::Paste(text) => EditorOp::Insert(text.clone()),
        _ => return None,
    };
    Some((id, op))
}

/// What an editor does with a key, if it takes it. Escape, Ctrl+Tab,
/// Shift+Tab and every other Ctrl, Alt or Super chord pass through.
fn key_to_op(keysym: u32, utf8: Option<&str>, m: Modifiers) -> Option<EditorOp> {
    if m.alt || m.logo {
        return None;
    }
    let select = m.shift;
    let word = m.ctrl;
    let op = match keysym {
        XKB_KEY_LEFT => EditorOp::Left { select, word },
        XKB_KEY_RIGHT => EditorOp::Right { select, word },
        XKB_KEY_UP if !m.ctrl => EditorOp::Up { select },
        XKB_KEY_DOWN if !m.ctrl => EditorOp::Down { select },
        XKB_KEY_PAGE_UP if !m.ctrl => EditorOp::PageUp { select },
        XKB_KEY_PAGE_DOWN if !m.ctrl => EditorOp::PageDown { select },
        XKB_KEY_HOME => EditorOp::Home {
            select,
            doc: m.ctrl,
        },
        XKB_KEY_END => EditorOp::End {
            select,
            doc: m.ctrl,
        },
        XKB_KEY_BACKSPACE if m.ctrl => EditorOp::DeleteWordBack,
        XKB_KEY_DELETE if m.ctrl => EditorOp::DeleteWordForward,
        XKB_KEY_BACKSPACE => EditorOp::Backspace,
        XKB_KEY_DELETE => EditorOp::Delete,
        XKB_KEY_RETURN | XKB_KEY_KP_ENTER if !m.ctrl => EditorOp::Insert("\n".into()),
        XKB_KEY_TAB if !m.ctrl && !m.shift => EditorOp::Insert("\t".into()),
        XKB_KEY_TAB => return None,
        XKB_KEY_LOWER_A | XKB_KEY_UPPER_A if m.ctrl => EditorOp::SelectAll,
        _ => {
            return utf8
                .filter(|s| !m.ctrl && !s.is_empty() && !s.chars().any(char::is_control))
                .map(|s| EditorOp::Insert(s.to_owned()));
        }
    };
    Some(op)
}
