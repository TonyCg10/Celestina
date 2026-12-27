//! What Hematita's lists share: the selected row's wash and leading bar, the
//! height of a two-line row and the right-click area of a row's context menu.

use celestina_app::{Key, View};
use celestina_app_kit::selection;
use celestina_paint::{Role, Theme};
use celestina_ui::{view, ButtonMask, PointerButton, PointerPhase, PointerSpec, UiEvent};
use taffy::{LengthPercentageAuto, Position};

/// The line a text takes, in ems of its size.
const LINE_EM: f32 = 1.25;

/// A row holding a title over a second line: a window row, taller when the two
/// lines (at the person's text size) need it.
pub fn two_line_row(theme: &Theme) -> f32 {
    let lines = (theme.type_scale.row_title + theme.type_scale.row_secondary) * LINE_EM;
    theme
        .metrics
        .window_row
        .max(lines.ceil() + theme.spacing.xs)
}

/// The key of the selection mark laid over the row keyed `row`.
pub fn mark_key(row: Key) -> Key {
    Key::named(&format!("{row:?}/selected"))
}

/// `row` as the selected one: the accent wash and the leading bar under its
/// content. Apply it only while it is selected.
pub fn selected(mut row: View, theme: &Theme) -> View {
    let mut mark = selection::mark(mark_key(row.key), theme.radius_md)
        .fill(Role::SelectedWash)
        .absolute(0.0, 0.0);
    mark.style.inset.right = LengthPercentageAuto::length(0.0);
    mark.style.inset.bottom = LengthPercentageAuto::length(0.0);
    // Else the mark spans the window, not the row.
    row.style.position = Position::Relative;
    row.children.insert(0, mark);
    row
}

/// The key of the right-click area over the row keyed `row`.
pub fn menu_key(row: Key) -> Key {
    Key::named(&format!("{row:?}/menu"))
}

/// `content` inside an area keyed `key` that takes the right button: a right
/// press over any node of it arrives as the area's ([`right_press`]).
pub fn menu_area(key: Key, content: View) -> View {
    let spec = PointerSpec {
        buttons: ButtonMask::RIGHT,
        ..PointerSpec::default()
    };
    view::pointer_area(key, spec).child(content.grow())
}

/// The area a right press landed on.
pub fn right_press(ev: &UiEvent) -> Option<Key> {
    match ev {
        UiEvent::Pointer(key, press)
            if press.phase == PointerPhase::Press && press.button == Some(PointerButton::Right) =>
        {
            Some(*key)
        }
        _ => None,
    }
}
