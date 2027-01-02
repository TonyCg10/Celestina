//! The subtitle row at the top of every sheet body (CEL-D-008) but the media
//! card's window (CEL-D-036): the open piece's icon and text, which show with
//! the body and leave with the window. The header row is the window's title and
//! takes no gestures (CEL-D-014): the piece stays in the bar and answers them
//! itself. The row takes the icon of the piece's [`Face`] and names the menu;
//! a value the piece shows is the body's to draw (CEL-D-047).

use celestina_paint::{Role, Theme, Weight};
use celestina_ui::{view, Key, Tile, View};

use crate::{
    island::view::{centred, text_style},
    pieces::Face,
};

/// The subtitle's height, logical px.
pub const SUBTITLE_H: f32 = 40.0;
/// The icon's size.
pub const ICON: f32 = 22.0;
/// The space between the icon and the text.
const GAP: f32 = 10.0;

/// The row.
#[must_use]
pub fn row_key() -> Key {
    Key::named("sheet-subtitle")
}

/// The icon.
#[must_use]
pub fn icon_key() -> Key {
    Key::named("sheet-subtitle-icon")
}

/// The text.
#[must_use]
pub fn text_key() -> Key {
    Key::named("sheet-subtitle-text")
}

/// The subtitle of `face`: its icon at 22 px, then the piece's `name` (never
/// a value: the body shows those) at `row_title` and the `trailing` view at
/// the right.
#[must_use]
pub fn subtitle(theme: &Theme, face: &Face, name: &str, trailing: Option<View>) -> View {
    let icon = view::icon(icon_key(), face.icon, ICON).tint(Role::TextHi);
    led_by(theme, icon, name, false, trailing)
}

/// The subtitle of `face` at the right end, over a column of bubbles.
#[must_use]
pub fn subtitle_at_end(theme: &Theme, face: &Face, name: &str) -> View {
    let mut row = subtitle(theme, face, name, None);
    row.children.reverse();
    row
}

/// A subtitle row led by `lead` (the piece's icon, or an open step's back
/// control, a bubble of its own): then `text` at `row_title`, bare on the
/// background (`tabular` figures for a piece's own text), and `trailing` at
/// the right.
#[must_use]
pub fn led_by(
    theme: &Theme,
    lead: View,
    text: &str,
    tabular: bool,
    trailing: Option<View>,
) -> View {
    let back = lead.interactive;
    let words = view::text(
        text_key(),
        text,
        text_style(
            theme.type_scale.row_title,
            Weight::Bare,
            tabular,
            Role::TextHi,
        ),
    );
    // A name too long for the row ends in an ellipsis.
    let words = words.elide();
    // Bare text on the background; only the controls beside it have glass.
    let mut bare = centred(view::row(Key::named("sheet-subtitle-bare")))
        .height(SUBTITLE_H)
        .gap(GAP)
        .tile(Tile::Bare);
    bare.style.min_size.width = taffy::LengthPercentageAuto::length(0.0);
    let mut row = centred(view::row(row_key())).height(SUBTITLE_H).gap(GAP);
    row.style.padding.left = taffy::LengthPercentage::length(theme.spacing.xs);
    if back {
        row = row.child(lead.tile(Tile::Bubble));
    } else {
        bare = bare.child(lead);
    }
    row.child(bare.child(words))
        .child(view::spacer(Key::named("sheet-subtitle-space")).grow())
        .children(trailing)
}

#[cfg(test)]
mod tests {
    use celestina_paint::{Rect, TextStyle};
    use celestina_ui::{Tree, ViewKind};

    use super::*;
    use crate::copy;

    fn fake_measure(s: &str, _: &TextStyle, _: Option<f32>) -> (f32, f32) {
        (s.chars().count() as f32 * 7.0, 16.0)
    }

    fn laid_out(v: View, w: f32) -> Tree {
        let mut tree = Tree::new(true, &Theme::dark());
        let root = view::col(Key::named("root")).size(w, SUBTITLE_H).child(v);
        tree.apply(root, std::time::Instant::now());
        tree.layout_measured((w, SUBTITLE_H), fake_measure);
        tree
    }

    fn rect_of(tree: &Tree, key: Key) -> Rect {
        tree.rect(tree.node_by_key(key).expect("node"))
    }

    fn find(v: &View, key: Key) -> Option<&View> {
        if v.key == key {
            return Some(v);
        }
        v.children.iter().find_map(|c| find(c, key))
    }

    #[test]
    fn the_subtitle_is_40_high_with_a_22_px_icon_and_bare_row_title_text() {
        let theme = Theme::dark();
        let face = Face {
            icon: "sun",
            text: Some(copy::osd_percent(20)),
        };
        let v = subtitle(&theme, &face, copy::PIECE_BRIGHTNESS, None);
        let text = find(&v, text_key()).expect("text");
        let ViewKind::Text {
            text: shown, style, ..
        } = &text.kind
        else {
            panic!("the text node is text");
        };
        assert_eq!(shown, copy::PIECE_BRIGHTNESS);
        assert_eq!(style.size, theme.type_scale.row_title);
        assert_eq!(style.size, 15.0);
        assert_eq!(style.weight, Weight::Bare);
        assert_eq!(style.role, Role::TextHi);
        let tree = laid_out(v, 320.0);
        let row = rect_of(&tree, row_key());
        assert_eq!((row.x, row.y, row.w, row.h), (0.0, 0.0, 320.0, SUBTITLE_H));
        let icon = rect_of(&tree, icon_key());
        assert_eq!((icon.w, icon.h), (22.0, 22.0));
        assert_eq!(icon.x, theme.spacing.xs, "padding x 4");
        assert_eq!(icon.y, (SUBTITLE_H - 22.0) / 2.0, "centred");
        let text = rect_of(&tree, text_key());
        assert_eq!(text.x, icon.x + icon.w + 10.0, "gap 10");
        let name = 7.0 * copy::PIECE_BRIGHTNESS.chars().count() as f32;
        assert_eq!(text.w, name, "as wide as its words");
        // Bare text on the background: the icon and the words, no more.
        let pieces = tree.pieces(std::time::Instant::now());
        assert_eq!(pieces.len(), 1);
        assert_eq!(pieces[0].tile, Some(Tile::Bare));
        assert_eq!(pieces[0].rect.x + pieces[0].rect.w, text.x + text.w);
    }

    /// The text and icon of the subtitle `v` holds.
    fn shown(v: &View) -> (String, &'static str) {
        let text = find(v, text_key()).expect("text");
        let ViewKind::Text { text, .. } = &text.kind else {
            panic!("the text node is text");
        };
        let icon = find(v, icon_key()).expect("icon");
        let ViewKind::Icon {
            key: celestina_paint::IconKey::Semantic(name),
            ..
        } = &icon.kind
        else {
            panic!("the icon node is a semantic icon");
        };
        (text.clone(), name)
    }

    #[test]
    fn the_subtitle_shows_the_menu_name_never_a_value() {
        let theme = Theme::dark();
        let session = crate::session_menu::view(&theme, crate::session_menu::Mode::List, 0.0);
        assert_eq!(shown(&session), (copy::PIECE_SESSION.to_owned(), "power"));
        let ws = crate::sheet::workspaces::workspaces_view(&theme, &[], &[], None);
        assert_eq!(
            shown(&ws),
            (copy::WORKSPACES_FALLBACK.to_owned(), "view-grid")
        );
        // A face with a value still shows the name.
        let face = Face {
            icon: "gauge",
            text: Some("CPU 23% · RAM 41%".to_owned()),
        };
        assert_eq!(
            shown(&subtitle(&theme, &face, "Sistema", None)),
            ("Sistema".to_owned(), "gauge")
        );
    }

    #[test]
    fn a_trailing_view_sits_at_the_right_edge() {
        let theme = Theme::dark();
        let face = Face {
            icon: "link",
            text: None,
        };
        let more = view::row(Key::named("probe")).size(40.0, 28.0);
        let tree = laid_out(subtitle(&theme, &face, "Red", Some(more)), 420.0);
        let probe = rect_of(&tree, Key::named("probe"));
        assert_eq!(probe.x + probe.w, 420.0);
        let text = rect_of(&tree, text_key());
        assert!(text.x + text.w <= probe.x);
    }
}
