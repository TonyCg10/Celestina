//! The fixed bar over the window: the application's name above the list and,
//! after it, the section's title with its status line (the approved
//! preview's top bar).

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{size, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentage};

use crate::{
    copy,
    nav::{self, NavMode},
};

/// The inset of the application's name from the window margin: the preview's
/// 12 px. Token candidate: none names it.
const BRAND_INSET: f32 = 12.0;
/// The gap between the title and the status line: the preview's 10 px. Token
/// candidate: none names it.
const TITLE_GAP: f32 = 10.0;

/// The bar for a window in `mode`, showing `title` and, when there is one,
/// `status`.
pub fn view(theme: &Theme, mode: NavMode, title: &str, status: Option<&str>) -> View {
    let mut brand = view::row(Key::named("hematita-brand")).width(nav::width(mode));
    brand.style.align_items = AlignItems::CENTER;
    if mode == NavMode::List {
        brand.style.padding.left = LengthPercentage::length(size::WINDOW_MARGIN + BRAND_INSET);
        let style = TextStyle {
            size: theme.type_scale.body,
            weight: Weight::Semibold,
            tabular: false,
            role: Role::TextLo,
        };
        brand = brand.child(view::text(
            Key::named("hematita-brand-name"),
            copy::APP_NAME,
            style,
        ));
    }
    let title_style = TextStyle {
        size: theme.type_scale.title,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    let mut heading = view::row(Key::named("hematita-heading"))
        .gap(TITLE_GAP)
        .child(view::text(
            Key::named("hematita-heading-title"),
            title,
            title_style,
        ));
    heading.style.align_items = AlignItems::CENTER;
    heading.style.padding.left = LengthPercentage::length(spacing::LG);
    if let Some(status) = status {
        let status_style = TextStyle {
            size: theme.type_scale.row_secondary,
            weight: Weight::Regular,
            tabular: false,
            role: Role::TextLo,
        };
        heading = heading.child(view::text(
            Key::named("hematita-heading-status"),
            status,
            status_style,
        ));
    }
    let mut bar = view::row(Key::named("hematita-topbar"))
        .height(spacing::TOP_BAR_HEIGHT)
        .child(brand)
        .child(heading);
    bar.style.align_items = AlignItems::CENTER;
    bar
}
