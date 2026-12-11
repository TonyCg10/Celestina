//! The modal layer of an app window (app base, unit A3; the dialog board of
//! the Cuprita preview, its decision 5): while [`crate::App::modal`] returns
//! a view, the window's content is drawn blurred under the `scrim` token and
//! the view sits centred in a floating card over it.
//!
//! The host draws the layer; this module holds what it is built from: the
//! card around the app's view ([`modal_root`]), the card's width
//! ([`dialog_width`]), the first node the dialog focuses
//! ([`first_focusable`]) and the entrance ([`Entrance`]), as the preview's
//! `.modal` and `.dlg` rules draw them.
//!
//! The dialog has a tree of its own, as a menu has: the focus cannot leave
//! it, because the window's tree is not the one the keys reach, and the
//! pointer finds nothing outside the card, because the dialog's tree holds
//! nothing interactive there.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_paint::{Role, Theme};
use celestina_tokens::{border, control, radius};
use celestina_ui::{view, Key, View, ONE_UI};
use taffy::{AlignItems, Display, JustifyContent};

#[cfg(test)]
mod tests;

/// The scale the card grows from as it appears: the preview's
/// `@keyframes dlg-in{from{opacity:0;transform:scale(.96)}}`. No token names
/// it (`motion.pressScale` is the same number for another motion).
const CARD_ENTRY_SCALE: f32 = 0.96;

/// The whole layer, the size of the window: what the card centres in.
pub(crate) fn layer_key() -> Key {
    Key::named("app-modal")
}

/// The dialog's card.
pub(crate) fn card_key() -> Key {
    Key::named("app-modal-card")
}

/// The card's width in a window `window_width` logical px wide: the dialog
/// width token, and never wider than the window less the large spacing on
/// each side, as the preview's `width:min(360px,calc(100% - 32px))`.
pub(crate) fn dialog_width(window_width: f32, theme: &Theme) -> f32 {
    let room = (window_width - 2.0 * theme.spacing.lg).max(0.0);
    control::DIALOG_WIDTH.min(room)
}

/// The layer over a window of logical `size`: nothing but the card, centred,
/// with `content` inside. The card is the floating material inside the
/// floating hairline, at the large radius and with the large padding. Its
/// fill is `GlassTint` whether the compositor blurs or not: what lies under
/// it is the window's own content, blurred by the host.
pub(crate) fn modal_root(content: View, size: (f32, f32), theme: &Theme) -> View {
    let card = view::col(card_key())
        .fill(Role::GlassTint)
        .stroke(Role::HairlineFloating)
        .stroke_width(border::HAIRLINE)
        .radius(radius::LG)
        .padding(theme.spacing.lg)
        .width(dialog_width(size.0, theme))
        .child(content);
    let mut layer = view::col(layer_key()).size(size.0, size.1).child(card);
    layer.style.align_items = AlignItems::CENTER;
    layer.style.justify_content = JustifyContent::CENTER;
    layer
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

/// Where the layer's entrance is at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Fade {
    /// The opacity of the whole layer: the blur, the scrim and the card.
    pub layer: f32,
    /// The card's own opacity, on top of the layer's.
    pub card: f32,
    /// The card's scale about its centre.
    pub scale: f32,
}

impl Fade {
    /// The layer fully in.
    pub(crate) const IN: Fade = Fade {
        layer: 1.0,
        card: 1.0,
        scale: 1.0,
    };
}

/// The layer's entrance, from the instant it opened: the preview's
/// `.modal{animation:fade var(--m-fast) linear}` for the layer and
/// `.dlg{animation:dlg-in var(--m-normal) var(--m-curveStandard)}` for the
/// card. It leaves at once: the preview's exit is not built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Entrance {
    opened: Instant,
}

impl Entrance {
    pub(crate) fn new(opened: Instant) -> Entrance {
        Entrance { opened }
    }

    /// The entrance at `now`; fully in under `reduced_motion`.
    pub(crate) fn at(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> Fade {
        if reduced_motion {
            return Fade::IN;
        }
        let elapsed = now.saturating_duration_since(self.opened);
        let share = |ms: u32| {
            let total = Duration::from_millis(u64::from(ms));
            if total.is_zero() || elapsed >= total {
                1.0
            } else {
                elapsed.as_secs_f32() / total.as_secs_f32()
            }
        };
        let card = ONE_UI.eval(share(theme.motion.normal));
        Fade {
            layer: share(theme.motion.fast),
            card,
            scale: CARD_ENTRY_SCALE + (1.0 - CARD_ENTRY_SCALE) * card,
        }
    }

    /// Whether the entrance still moves at `now`.
    pub(crate) fn moving(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> bool {
        self.at(now, theme, reduced_motion) != Fade::IN
    }
}
