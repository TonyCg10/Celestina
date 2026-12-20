//! The modal layer of an app window (app base, unit A3; the dialog board of
//! the Cuprita preview, its decision 5): while [`crate::App::modal`] returns
//! a view, the window's content is drawn blurred under the `scrim` token and
//! the view sits centred in a floating card over it.
//!
//! The host draws the layer; this module holds what it is built from: the
//! card around the app's view ([`modal_root`]), the card's size
//! ([`sized`]; the maths is `celestina_app_kit::dialog`), the first node the
//! dialog focuses ([`first_focusable`]), the entrance ([`Entrance`]) and
//! the exit ([`Exit`]): the app swap's fade and blur.
//!
//! The dialog has a tree of its own, as a menu has: the focus cannot leave
//! it, because the window's tree is not the one the keys reach, and the
//! pointer finds nothing outside the card, because the dialog's tree holds
//! nothing interactive there.
#![forbid(unsafe_code)]

use celestina_paint::{Role, Theme};
use celestina_tokens::{border, radius};
use celestina_ui::{view, Key, View};
use taffy::{AlignItems, Display, JustifyContent};

pub use celestina_app_kit::dialog::DialogSize;
pub(crate) use celestina_app_kit::dialog::{Entrance, Exit, Fade};

#[cfg(test)]
mod tests;

/// The whole layer, the size of the window: what the card centres in.
pub(crate) fn layer_key() -> Key {
    Key::named("app-modal")
}

/// The dialog's card.
pub(crate) fn card_key() -> Key {
    Key::named("app-modal-card")
}

/// The layer over a window of logical `size`: nothing but the card, centred,
/// with `content` inside. The card is the floating material inside the
/// floating hairline, at the large radius and with the large padding. Its
/// fill is `GlassTint` whether the compositor blurs or not: what lies under
/// it is the window's own content, blurred by the host.
pub(crate) fn modal_root(content: View, size: (f32, f32), theme: &Theme) -> View {
    let (dialog, content) = DialogSize::unwrap(content);
    let mut card = view::col(card_key())
        .fill(Role::GlassTint)
        .stroke(Role::HairlineFloating)
        .stroke_width(border::HAIRLINE)
        .radius(radius::LG)
        .padding(theme.spacing.lg)
        .width(dialog.width(size.0, theme))
        .child(content);
    if let Some(height) = dialog.height(size.1) {
        card = card.height(height);
    }
    let mut layer = view::col(layer_key()).size(size.0, size.1).child(card);
    layer.style.align_items = AlignItems::CENTER;
    layer.style.justify_content = JustifyContent::CENTER;
    layer
}

/// `body` in a card of `size`; the dialogs of today are [`DialogSize::Base`].
pub fn sized(size: DialogSize, body: View) -> View {
    size.wrap(body)
}

/// The key of the first focusable node of `view` in the order Tab walks
/// (depth first, parents before children), outside every subtree whose
/// display is none.
pub(crate) fn first_focusable(view: &View) -> Option<Key> {
    if view.style.display == Display::None {
        return None;
    }
    if view.focusable {
        return Some(view.key);
    }
    view.children.iter().find_map(first_focusable)
}
