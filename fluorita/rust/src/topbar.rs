//! The top bar: the app's name over the side list, then the folder's name,
//! the header's sentence and, at the end, the search field (an icon button
//! that opens it under 720 px).

use celestina_app::{
    controls::{icon_button, Label},
    nav::{self, NavMode},
    ViewCx,
};
use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::generated::{icon, size, spacing};
use celestina_ui::{view, FieldId, Key, View};
use taffy::{AlignItems, LengthPercentage};

use crate::{copy, library::Library};

/// The search pill: 220 by 32. Token candidates.
const PILL_WIDTH: f32 = 220.0;
const PILL_HEIGHT: f32 = 32.0;
/// The brand's inset from the window margin, as the base bar's.
const BRAND_INSET: f32 = 12.0;
/// The gap between the title and the sentence, as the base bar's.
const TITLE_GAP: f32 = 10.0;

/// The search field's id in the window's tree.
pub const SEARCH_FIELD: FieldId = FieldId(0xF1_0001);

pub fn search_field_key() -> Key {
    Key::named("fluorita-search")
}

pub fn search_button_key() -> Key {
    Key::named("fluorita-search-button")
}

/// Whether the field shows: always in a wide window, once the button opened
/// it in a narrow one.
pub fn field_shown(window_width: f32, opened: bool) -> bool {
    nav::mode(window_width) == NavMode::List || opened
}

fn pill(cx: &ViewCx<'_>) -> View {
    let style = TextStyle {
        size: cx.theme.type_scale.body,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let mut pill = view::row(Key::named("fluorita-search-pill"))
        .size(PILL_WIDTH, PILL_HEIGHT)
        .radius(PILL_HEIGHT / 2.0)
        .fill(Role::ControlFill)
        .padding_xy(spacing::MD, 0.0)
        .gap(spacing::SM)
        .child(
            view::icon(Key::named("fluorita-search-glyph"), "search", icon::SM).tint(Role::TextLo),
        )
        .child(view::field(search_field_key(), SEARCH_FIELD, copy::SEARCH, style).grow());
    pill.style.align_items = AlignItems::CENTER;
    pill
}

/// The bar of a window `cx.size` wide; `opened` is the narrow window's search
/// button having been pressed.
pub fn view(library: &Library, opened: bool, cx: &ViewCx<'_>) -> View {
    let mode = nav::mode(cx.size.0);
    let theme = cx.theme;
    let mut name = view::row(Key::named("fluorita-brand")).width(nav::width(mode));
    name.style.align_items = AlignItems::CENTER;
    if mode == NavMode::List {
        name.style.padding.left = LengthPercentage::length(size::WINDOW_MARGIN + BRAND_INSET);
        let style = TextStyle {
            size: theme.type_scale.body,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextLo,
        };
        name = name.child(view::text(
            Key::named("fluorita-brand-name"),
            copy::APP_NAME,
            style,
        ));
    }
    let title = TextStyle {
        size: theme.type_scale.title,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    let line = TextStyle {
        size: theme.type_scale.row_secondary,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextLo,
    };
    let mut heading = view::row(Key::named("fluorita-heading"))
        .gap(TITLE_GAP)
        .child(view::text(
            Key::named("fluorita-heading-title"),
            library.selected_name().unwrap_or(copy::ALL),
            title,
        ));
    heading.style.align_items = AlignItems::CENTER;
    let field = field_shown(cx.size.0, opened);
    if !(mode == NavMode::Rail && field) {
        let summary = library.summary();
        let (head, warning) = match summary.strip_suffix(copy::TRUNCATED) {
            Some(head) => (head.trim_end(), Some(copy::TRUNCATED)),
            None => (summary, None),
        };
        heading = heading.child(view::text(Key::named("fluorita-summary"), head, line));
        if let Some(warning) = warning {
            let style = TextStyle {
                role: Role::Warning,
                ..line
            };
            heading = heading.child(view::text(
                Key::named("fluorita-summary-warning"),
                warning,
                style,
            ));
        }
    }
    let mut spacer = view::row(Key::named("fluorita-bar-space")).grow();
    spacer.style.align_items = AlignItems::CENTER;
    let mut bar = view::row(Key::named("fluorita-topbar"))
        .height(spacing::TOP_BAR_HEIGHT)
        .child(name)
        .child(heading)
        .child(spacer);
    bar = bar.child(if field {
        pill(cx)
    } else {
        icon_button(
            search_button_key(),
            "search",
            Label::new(copy::SEARCH),
            true,
            cx,
        )
    });
    bar.style.align_items = AlignItems::CENTER;
    bar.style.padding.right = LengthPercentage::length(size::WINDOW_MARGIN);
    bar
}
