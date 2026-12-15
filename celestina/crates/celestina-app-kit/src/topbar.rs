//! The fixed bar over an application's window: the application's name above
//! the side list and, after it, the section's title with what follows the
//! title (a status line, a control) (the approved preview's top bar).

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_tokens::generated::{size, spacing};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentage};

use crate::nav::{self, NavMode};

/// The inset of the application's name from the window margin: the preview's
/// 12 px. Token candidate: none names it.
const BRAND_INSET: f32 = 12.0;
/// The gap between the title and what follows it: the preview's 10 px. Token
/// candidate: none names it.
const TITLE_GAP: f32 = 10.0;

/// The bar of the application keyed `prefix` for a window `window_width`
/// wide: `brand` over the list (its name, shown while the list has its titles),
/// then `title` and, when there is one, `trailing`.
pub fn top_bar(
    theme: &Theme,
    prefix: &str,
    brand: &str,
    title: &str,
    trailing: Option<View>,
    window_width: f32,
) -> View {
    let mode = nav::mode(window_width);
    let mut name = view::row(Key::named(&format!("{prefix}-brand"))).width(nav::width(mode));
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
            Key::named(&format!("{prefix}-brand-name")),
            brand,
            style,
        ));
    }
    let title_style = TextStyle {
        size: theme.type_scale.title,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    let mut heading = view::row(Key::named(&format!("{prefix}-heading")))
        .gap(TITLE_GAP)
        .child(view::text(
            Key::named(&format!("{prefix}-heading-title")),
            title,
            title_style,
        ));
    heading.style.align_items = AlignItems::CENTER;
    heading.style.padding.left = LengthPercentage::length(spacing::LG);
    if let Some(trailing) = trailing {
        heading = heading.child(trailing);
    }
    let mut bar = view::row(Key::named(&format!("{prefix}-topbar")))
        .height(spacing::TOP_BAR_HEIGHT)
        .child(name)
        .child(heading);
    bar.style.align_items = AlignItems::CENTER;
    bar
}

/// The status line a section shows after its title (what it is doing, or an
/// error), in the bar's secondary type: the usual `trailing` of [`top_bar`].
pub fn status_line(theme: &Theme, prefix: &str, status: &str) -> View {
    let style = TextStyle {
        size: theme.type_scale.row_secondary,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextLo,
    };
    view::text(
        Key::named(&format!("{prefix}-heading-status")),
        status,
        style,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_ui::ViewKind;

    fn texts(view: &View, out: &mut Vec<String>) {
        if let ViewKind::Text { text, .. } = &view.kind {
            out.push(text.clone());
        }
        for child in &view.children {
            texts(child, out);
        }
    }

    fn texts_of(view: &View) -> Vec<String> {
        let mut out = Vec::new();
        texts(view, &mut out);
        out
    }

    fn bar(width: f32, status: Option<&str>) -> View {
        let theme = Theme::dark();
        let trailing = status.map(|text| status_line(&theme, "demo", text));
        top_bar(&theme, "demo", "Demo", "Titulo", trailing, width)
    }

    #[test]
    fn the_bar_shows_the_name_the_title_and_the_status_in_order() {
        assert_eq!(
            texts_of(&bar(880.0, Some("Listo"))),
            ["Demo", "Titulo", "Listo"]
        );
        assert_eq!(texts_of(&bar(880.0, None)), ["Demo", "Titulo"]);
    }

    #[test]
    fn the_rail_hides_the_name_and_keeps_the_title() {
        assert_eq!(texts_of(&bar(622.0, None)), ["Titulo"]);
    }

    #[test]
    fn the_bar_keys_carry_the_prefix() {
        let bar = bar(880.0, None);
        assert_eq!(bar.key, Key::named("demo-topbar"));
        assert!(bar
            .children
            .iter()
            .any(|c| c.key == Key::named("demo-heading")));
        assert!(bar
            .children
            .iter()
            .all(|c| c.key != Key::named("other-heading")));
    }
}
