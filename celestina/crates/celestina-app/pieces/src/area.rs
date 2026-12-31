//! A multi-line field (notes): a plain wrapping editor in a field's box.

use celestina_app::{
    controls::{field_states, EDITOR_LINE_HEIGHT},
    ViewCx,
};
use celestina_paint::Role;
use celestina_ui::{view, EditorId, EditorStyle, Key, View};

/// The editor `id` keyed `key`, `height` px tall.
/// `UiEvent::EditorChanged(id)` says when to read it.
pub fn text_area(key: Key, id: EditorId, height: f32, cx: &ViewCx<'_>) -> View {
    let style = EditorStyle {
        font_px: cx.theme.type_scale.body,
        line_height: EDITOR_LINE_HEIGHT,
        wrap: true,
        gutter: false,
    };
    let lit = cx.lit(key);
    let states = field_states(
        crate::part(key, "box"),
        (lit.hovered, lit.focused, false),
        cx.theme.metrics.radius.field,
        cx,
    );
    view::col(crate::part(key, "box"))
        .fill(Role::InputFill)
        .stroke(Role::HairlineControlStrong)
        .radius(cx.theme.metrics.radius.field)
        .clip()
        .height(height)
        .children(states)
        .child(view::editor(key, id, style).grow())
}
