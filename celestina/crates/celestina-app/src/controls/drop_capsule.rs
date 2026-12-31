//! The capsule that says where a drag over the window would drop.

use celestina_paint::{Role, TextStyle, Theme, Weight};
use celestina_ui::{view, Key, View};

use crate::Rect;

const SIZE: (f32, f32) = (360.0, 34.0);

/// `text` in a glass capsule, lower middle of `card`; narrower where the card
/// is, the words elided. Its keys start with `prefix`.
pub fn drop_capsule(prefix: &str, text: &str, card: Rect, theme: &Theme) -> View {
    let style = TextStyle {
        size: theme.type_scale.body,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    let width = SIZE.0.min(card.w);
    let mut capsule = view::row(Key::named(&format!("{prefix}-drop-capsule")))
        .size(width, SIZE.1)
        .floating_glass(SIZE.1 / 2.0)
        .padding_xy(16.0, 0.0) // style: allow fixed capsule geometry
        .fades_in()
        .absolute(
            card.x + (card.w - width) / 2.0,
            card.y + card.h - SIZE.1 - 24.0,
        )
        .child(
            view::text(Key::named(&format!("{prefix}-drop-text")), text, style)
                .elide()
                .min_width(0.0),
        );
    capsule.style.align_items = taffy::AlignItems::CENTER;
    capsule
}
