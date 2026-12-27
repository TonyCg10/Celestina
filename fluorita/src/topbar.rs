//! What the library's title band holds: the search field (the frame turns it
//! into a button in a narrow window) and the header's sentence after the
//! folder's name.

use celestina_app::{controls::text_field, topbar::status_line, ViewCx};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_ui::{view, Align, FieldId, Key, View};

use crate::{copy, library::Library, sidebar::PREFIX};

/// The gap between a summary and its warning, as the base bar's title gap.
const TITLE_GAP: f32 = 10.0;

/// The search field's id in the window's tree.
pub const SEARCH_FIELD: FieldId = FieldId(0xF1_0001);

pub fn search_field_key() -> Key {
    Key::named("fluorita-search")
}

pub fn search_button_key() -> Key {
    celestina_app_pieces::search_button_key(PREFIX)
}

/// The band's two parts.
pub struct Band {
    pub search: View,
    pub summary: View,
}

pub fn view(library: &Library, cx: &ViewCx<'_>) -> Band {
    let theme = cx.theme;
    let summary = library.summary();
    let (head, warning) = match summary.strip_suffix(copy::TRUNCATED) {
        Some(head) => (head.trim_end(), Some(copy::TRUNCATED)),
        None => (summary, None),
    };
    let mut line = view::row(Key::named("fluorita-summary"))
        .gap(TITLE_GAP)
        .align(Align::Center)
        .child(status_line(theme, PREFIX, head));
    if let Some(warning) = warning {
        let style = TextStyle {
            size: theme.type_scale.row_secondary,
            weight: Weight::Regular,
            tabular: false,
            role: Role::Warning,
        };
        line = line.child(view::text(
            Key::named("fluorita-summary-warning"),
            warning,
            style,
        ));
    }
    Band {
        search: text_field(
            search_field_key(),
            SEARCH_FIELD,
            copy::SEARCH,
            None,
            true,
            cx,
        ),
        summary: line,
    }
}
