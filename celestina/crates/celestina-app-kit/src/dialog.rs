//! Dialog sizes and the entrance of an app's modal layer: width and sheet
//! maths, the layer's fade, the card's scale-in. `celestina-app`'s `modal`
//! draws with them.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_paint::Theme;
use celestina_tokens::control;
use celestina_ui::{view, Key, View, ONE_UI};
use taffy::{Dimension, LengthPercentageAuto};

/// Width of [`DialogSize::Wide`], logical px. "token candidate".
pub const WIDE_WIDTH: f32 = 440.0;
/// Width of [`DialogSize::XWide`], logical px. "token candidate".
pub const XWIDE_WIDTH: f32 = 540.0;

/// The scale the card grows from as it appears: the preview's
/// `@keyframes dlg-in{from{opacity:0;transform:scale(.96)}}`. No token names
/// it (`motion.pressScale` is the same number for another motion).
const CARD_ENTRY_SCALE: f32 = 0.96;

/// How big a dialog's card is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DialogSize {
    /// `control.dialogWidth`.
    Base,
    Wide,
    XWide,
    /// Up to `max`, and always `inset` smaller than the window.
    Sheet {
        max: (f32, f32),
        inset: (f32, f32),
    },
}

impl DialogSize {
    /// The card's width in a window `window_width` wide. A fixed width never
    /// exceeds the window less the large spacing on each side, as the
    /// preview's `width:min(360px,calc(100% - 32px))`.
    pub fn width(self, window_width: f32, theme: &Theme) -> f32 {
        let room = (window_width - 2.0 * theme.spacing.lg).max(0.0);
        match self {
            DialogSize::Base => control::DIALOG_WIDTH.min(room),
            DialogSize::Wide => WIDE_WIDTH.min(room),
            DialogSize::XWide => XWIDE_WIDTH.min(room),
            DialogSize::Sheet { max, inset } => max.0.min((window_width - inset.0).max(0.0)),
        }
    }

    /// The card's height in a window `window_height` tall: only a sheet has
    /// one; the others take their content's.
    pub fn height(self, window_height: f32) -> Option<f32> {
        match self {
            DialogSize::Sheet { max, inset } => Some(max.1.min((window_height - inset.1).max(0.0))),
            _ => None,
        }
    }

    /// Wraps `body` so that the modal layer sizes its card by `self`.
    pub fn wrap(self, body: View) -> View {
        let mut marker = view::col(marker_key()).child(body);
        match self {
            DialogSize::Base => marker.style.size.width = Dimension::length(control::DIALOG_WIDTH),
            DialogSize::Wide => marker.style.size.width = Dimension::length(WIDE_WIDTH),
            DialogSize::XWide => marker.style.size.width = Dimension::length(XWIDE_WIDTH),
            DialogSize::Sheet { max, inset } => {
                marker.style.size.width = Dimension::length(max.0);
                marker.style.size.height = Dimension::length(max.1);
                marker.style.margin.left = LengthPercentageAuto::length(inset.0);
                marker.style.margin.top = LengthPercentageAuto::length(inset.1);
            }
        }
        marker
    }

    /// The size a [`DialogSize::wrap`] asked for and the body inside it; a
    /// view that is not wrapped is a [`DialogSize::Base`] body.
    pub fn unwrap(mut content: View) -> (DialogSize, View) {
        if content.key != marker_key() || content.children.len() != 1 {
            return (DialogSize::Base, content);
        }
        let style = &content.style;
        let size = if !style.size.height.into_raw().is_auto() {
            DialogSize::Sheet {
                max: (
                    style.size.width.into_raw().value(),
                    style.size.height.into_raw().value(),
                ),
                inset: (
                    style.margin.left.into_raw().value(),
                    style.margin.top.into_raw().value(),
                ),
            }
        } else {
            match style.size.width.into_raw().value() {
                w if w == WIDE_WIDTH => DialogSize::Wide,
                w if w == XWIDE_WIDTH => DialogSize::XWide,
                _ => DialogSize::Base,
            }
        };
        (size, content.children.remove(0))
    }
}

fn marker_key() -> Key {
    Key::named("app-modal-sized")
}

/// Where the layer's entrance is at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    /// The opacity of the whole layer: the blur, the scrim and the card.
    pub layer: f32,
    /// The card's own opacity, on top of the layer's.
    pub card: f32,
    /// The card's scale about its centre.
    pub scale: f32,
}

impl Fade {
    /// The layer fully in.
    pub const IN: Fade = Fade {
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
pub struct Entrance {
    opened: Instant,
}

impl Entrance {
    pub fn new(opened: Instant) -> Entrance {
        Entrance { opened }
    }

    /// The entrance at `now`; fully in under `reduced_motion`.
    pub fn at(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> Fade {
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
    pub fn moving(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> bool {
        self.at(now, theme, reduced_motion) != Fade::IN
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_tokens::spacing;

    const SHEET: DialogSize = DialogSize::Sheet {
        max: (900.0, 640.0),
        inset: (64.0, 48.0),
    };

    #[test]
    fn base_stays_360() {
        let theme = Theme::dark();
        assert_eq!(DialogSize::Base.width(800.0, &theme), 360.0);
        assert_eq!(
            DialogSize::Base.width(300.0, &theme),
            300.0 - 2.0 * spacing::LG
        );
        assert_eq!(DialogSize::Base.width(10.0, &theme), 0.0);
        assert_eq!(DialogSize::Base.height(600.0), None);
        let (size, _) = DialogSize::unwrap(view::col(Key::named("plain")));
        assert_eq!(size, DialogSize::Base, "an unwrapped body is Base");
    }

    #[test]
    fn wide_and_xwide_clamp_to_the_window() {
        let theme = Theme::dark();
        assert_eq!(DialogSize::Wide.width(800.0, &theme), 440.0);
        assert_eq!(DialogSize::XWide.width(800.0, &theme), 540.0);
        assert_eq!(
            DialogSize::Wide.width(400.0, &theme),
            400.0 - 2.0 * spacing::LG
        );
        assert_eq!(
            DialogSize::XWide.width(500.0, &theme),
            500.0 - 2.0 * spacing::LG
        );
        for size in [DialogSize::Base, DialogSize::Wide, DialogSize::XWide, SHEET] {
            let body = view::col(Key::named("body"));
            let (back, inner) = DialogSize::unwrap(size.wrap(body));
            assert_eq!(back, size);
            assert_eq!(inner.key, Key::named("body"));
        }
    }

    #[test]
    fn a_sheet_follows_the_window() {
        let theme = Theme::dark();
        assert_eq!(SHEET.width(1600.0, &theme), 900.0);
        assert_eq!(SHEET.height(1000.0), Some(640.0));
        assert_eq!(SHEET.width(700.0, &theme), 636.0);
        assert_eq!(SHEET.height(500.0), Some(452.0));
        assert_eq!(SHEET.width(20.0, &theme), 0.0);
        assert_eq!(SHEET.height(20.0), Some(0.0));
    }

    #[test]
    fn the_entrance_is_in_under_reduced_motion() {
        let theme = Theme::dark();
        let now = Instant::now();
        let entrance = Entrance::new(now);
        assert_eq!(entrance.at(now, &theme, true), Fade::IN);
        assert!(entrance.moving(now, &theme, false));
        assert!(!entrance.moving(now + Duration::from_secs(5), &theme, false));
    }
}
