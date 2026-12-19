//! The text editor control: the UI tree's multi-line editor sized to grow,
//! and its context menu (cut, copy, paste, select all) acting on it.
#![forbid(unsafe_code)]

use celestina_ui::{view, EditorId, EditorStyle, Key, TextEditor, View};

use crate::{AppCx, MenuItem, MenuItemKind};

/// Row height as a multiple of the text size (token candidate: Grafita's
/// line height).
pub const EDITOR_LINE_HEIGHT: f32 = 1.54;

/// What an item of [`editor_menu`] does, in its order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorAction {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

/// The items of [`editor_menu`], in order.
pub const EDITOR_ACTIONS: [EditorAction; 4] = [
    EditorAction::Cut,
    EditorAction::Copy,
    EditorAction::Paste,
    EditorAction::SelectAll,
];

/// The editor `id` keyed `key`, set at `font_px` with the gutter, wrapping
/// when `wrap`; it grows to fill its parent.
pub fn text_editor(key: Key, id: EditorId, font_px: f32, wrap: bool) -> View {
    let style = EditorStyle {
        font_px,
        line_height: EDITOR_LINE_HEIGHT,
        wrap,
        gutter: true,
    };
    view::editor(key, id, style).grow()
}

/// The editor's context menu with the app's `labels` for
/// [`EDITOR_ACTIONS`]: cut and copy only with a selection.
pub fn editor_menu(editor: Option<&TextEditor>, labels: [&str; 4]) -> Vec<MenuItem> {
    let selected = editor.is_some_and(|e| e.selection().is_some());
    EDITOR_ACTIONS
        .iter()
        .zip(labels)
        .map(|(action, label)| MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Action,
            enabled: selected || matches!(action, EditorAction::Paste | EditorAction::SelectAll),
            ..MenuItem::default()
        })
        .collect()
}

/// Does item `index` of [`editor_menu`] to the editor `id`, copying with
/// `newline` between lines. Whether the editor changed (a cut, a select
/// all); a paste arrives later as typed text.
pub fn editor_menu_picked(id: EditorId, index: usize, newline: &str, cx: &mut AppCx<'_>) -> bool {
    let Some(&action) = EDITOR_ACTIONS.get(index) else {
        return false;
    };
    match action {
        EditorAction::Paste => {
            cx.paste();
            false
        }
        EditorAction::SelectAll => cx.editor_mut(id).is_some_and(|e| {
            let end = e.line_count().saturating_sub(1);
            let len = e.line(end).len();
            e.select((0, 0), (end, len));
            true
        }),
        EditorAction::Cut | EditorAction::Copy => {
            let Some(text) = cx.editor(id).and_then(|e| e.selected_text(newline)) else {
                return false;
            };
            if cx.copy(text) && action == EditorAction::Cut {
                cx.editor_mut(id).is_some_and(TextEditor::delete_selection)
            } else {
                false
            }
        }
    }
}

#[cfg(test)]
mod tests;
