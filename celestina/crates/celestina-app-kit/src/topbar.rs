//! The fixed bar over an application's window: the application's name above
//! the side list and, after it, the section's title with what follows the
//! title (a status line, a control) (the approved preview's top bar).

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, LengthPercentage};

use crate::nav::{self, NavMode};
use crate::page::inset;
use crate::size::corner_inset;

/// The inset of the application's name (or, with no list, its title) from the
/// window margin: the preview's 12 px. Token candidate: none names it.
const BRAND_INSET: f32 = 12.0;
/// The gap between the title and what follows it: the bar's `sm`. Token
/// candidate: none names it.
const TITLE_GAP: f32 = 8.0;

/// The bar of the application keyed `prefix` for a window `window_width`
/// wide: `brand` over the list (its name, shown while the list has its titles),
/// then `title` and, when there is one, `trailing`. What an app adds after
/// them ends `corner_inset` from the window's edge.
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
        name.style.padding.left =
            LengthPercentage::length(theme.metrics.window_margin + BRAND_INSET);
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
    let heading = title_at(theme, prefix, title, trailing, inset(theme));
    let mut bar = view::row(Key::named(&format!("{prefix}-topbar")))
        .height(theme.metrics.title_band)
        .child(name)
        .child(heading);
    bar.style.align_items = AlignItems::CENTER;
    bar.style.padding.right = corner_end(theme);
    bar
}

/// The bar of an application with no side list, keyed `prefix`: `title`
/// and, when there is one, `trailing`, on the content line.
pub fn title_bar(theme: &Theme, prefix: &str, title: &str, trailing: Option<View>) -> View {
    let heading = title_at(theme, prefix, title, trailing, inset(theme));
    let mut bar = view::row(Key::named(&format!("{prefix}-topbar")))
        .height(theme.metrics.title_band)
        .child(heading);
    bar.style.align_items = AlignItems::CENTER;
    bar.style.padding.right = corner_end(theme);
    bar
}

/// A bar's right padding: its end clears the window's rounded corner.
fn corner_end(theme: &Theme) -> LengthPercentage {
    LengthPercentage::length(corner_inset(theme.metrics.radius.window))
}

/// The heading alone, [`inset`] after the side list: `title` at the
/// window ladder's title size and then `trailing`. For an application whose
/// bar also carries tools (tabs, a search field, actions) and so builds its
/// own row, which pads its right end by [`corner_inset`]; [`top_bar`] and
/// [`title_bar`] build theirs with it.
pub fn title(theme: &Theme, prefix: &str, title: &str, trailing: Option<View>) -> View {
    title_at(theme, prefix, title, trailing, inset(theme))
}

/// `title` and what follows it, `left` in from the bar's start.
fn title_at(theme: &Theme, prefix: &str, title: &str, trailing: Option<View>, left: f32) -> View {
    let title_style = TextStyle {
        size: theme.type_scale.title,
        weight: Weight::Semibold,
        tabular: false,
        role: Role::TextHi,
    };
    let mut heading = view::row(Key::named(&format!("{prefix}-heading")))
        .gap(TITLE_GAP)
        .child(
            view::text(
                // Keyed by its words: a new title fades in while the old one
                // fades out, as the section's page does.
                Key::named(&format!("{prefix}-heading-title-{title}")),
                title,
                title_style,
            )
            .elide()
            .min_width(0.0),
        )
        .min_width(0.0);
    heading.style.align_items = AlignItems::CENTER;
    heading.style.padding.left = LengthPercentage::length(left);
    if let Some(trailing) = trailing {
        heading = heading.child(trailing);
    }
    heading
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
    .elide()
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_ui::{Tree, ViewKind};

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
        top_bar(&theme, "demo", "Demo", "Title", trailing, width)
    }

    #[test]
    fn the_bar_shows_the_name_the_title_and_the_status_in_order() {
        assert_eq!(
            texts_of(&bar(880.0, Some("Listo"))),
            ["Demo", "Title", "Listo"]
        );
        assert_eq!(texts_of(&bar(880.0, None)), ["Demo", "Title"]);
    }

    #[test]
    fn the_status_line_ends_in_an_ellipsis_when_it_is_cut() {
        let status = status_line(&Theme::dark(), "demo", "Listo");
        assert!(matches!(
            status.kind,
            ViewKind::Text {
                fit: celestina_ui::TextFit::End,
                ..
            }
        ));
    }

    #[test]
    fn the_rail_hides_the_name_and_keeps_the_title() {
        assert_eq!(texts_of(&bar(622.0, None)), ["Title"]);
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

    #[test]
    fn bar_title_is_left_after_the_list() {
        use celestina_ui::Tree;
        use std::time::Instant;
        let theme = Theme::dark();
        let mut tree = Tree::new(false, &theme);
        tree.apply(
            view::col(Key::named("root")).child(bar(1000.0, None)),
            Instant::now(),
        );
        tree.layout_measured((1000.0, 100.0), |s, _, _| {
            (8.0 * s.chars().count() as f32, 17.0)
        });
        let id = tree
            .node_by_key(Key::named("demo-heading-title-Title"))
            .expect("the title is in the bar");
        assert_eq!(tree.rect(id).x, nav::width(NavMode::List) + inset(&theme));
        assert_eq!(nav::width(NavMode::List), 232.0);
        match &title(&theme, "demo", "Title", None).children[0].kind {
            ViewKind::Text { text, style, .. } => {
                assert_eq!(text, "Title");
                assert_eq!(style.size, theme.type_scale.title);
                assert_eq!(style.weight, Weight::Semibold);
            }
            other => panic!("the title is text, not {other:?}"),
        }
    }

    #[test]
    fn the_title_bar_has_no_name_and_the_same_keys() {
        let theme = Theme::dark();
        let status = status_line(&theme, "demo", "Listo");
        let bar = title_bar(&theme, "demo", "Title", Some(status));
        assert_eq!(texts_of(&bar), ["Title", "Listo"]);
        assert_eq!(bar.key, Key::named("demo-topbar"));
        assert_eq!(bar.children.len(), 1);
        assert_eq!(bar.children[0].key, Key::named("demo-heading"));
    }

    /// The bar the apps build: the kit's bar, a spacer and a 32 px circle at
    /// its right end, in a window `radius` rounded.
    fn bar_with_end(radius: f32, width: f32) -> View {
        let mut theme = Theme::dark();
        theme.metrics.radius.window = radius;
        let end = view::col(Key::named("end")).size(32.0, 32.0).radius(16.0);
        title_bar(&theme, "demo", "Title", None)
            .child(view::row(Key::named("space")).grow())
            .child(end)
            .width(width)
    }

    fn laid(radius: f32, width: f32, tree: &mut Tree, now: std::time::Instant) {
        tree.apply(bar_with_end(radius, width), now);
        tree.layout_measured((width, 80.0), |s, _, _| {
            (8.0 * s.chars().count() as f32, 17.0)
        });
    }

    #[test]
    fn bar_ends_clear_the_corner_arc() {
        let mut tree = Tree::new(false, &Theme::dark());
        laid(48.0, 1280.0, &mut tree, std::time::Instant::now());
        let end = tree.rect(tree.node_by_key(Key::named("end")).expect("the end"));
        assert!(
            crate::fit::inside_rounded(
                end,
                16.0,
                (1280.0, celestina_tokens::generated::spacing::TOP_BAR_HEIGHT),
                48.0
            ),
            "{end:?}"
        );
        assert_eq!(1280.0 - (end.x + end.w), crate::size::corner_inset(48.0));
    }

    #[test]
    fn radius_change_moves_bar_ends_without_sliding() {
        let mut tree = Tree::new(false, &Theme::dark());
        let now = std::time::Instant::now();
        laid(0.0, 1280.0, &mut tree, now);
        let end = tree.node_by_key(Key::named("end")).expect("the end");
        let before = tree.rect(end).x;
        laid(48.0, 1280.0, &mut tree, now);
        assert_eq!(tree.rect(end).x, before - 6.0);
        assert_eq!(tree.offset(end, now), (0.0, 0.0));
    }
}
