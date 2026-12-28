//! Dialog sizes and the entrance and exit of an app's modal layer: width
//! and sheet maths, the layer's fade, the card's sharpening and blurring. `celestina-app`'s `modal`
//! draws with them.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_paint::MotionMs;
use celestina_paint::Theme;
use celestina_tokens::control;
use celestina_tokens::generated::motion;
use celestina_ui::{view, Key, Motion, View, SWAP_BLUR, SWAP_IN, SWAP_SHARPEN};
use taffy::{Dimension, Display, LengthPercentageAuto};

/// Width of [`DialogSize::Wide`], logical px. "token candidate".
pub const WIDE_WIDTH: f32 = 440.0;
/// Width of [`DialogSize::XWide`], logical px. "token candidate".
pub const XWIDE_WIDTH: f32 = 540.0;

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

/// Where the layer's entrance or exit is at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    /// The opacity of the whole layer: the blur, the scrim and the card.
    pub layer: f32,
    /// The card's blur, logical px.
    pub blur: f32,
}

impl Fade {
    /// The layer fully in.
    pub const IN: Fade = Fade {
        layer: 1.0,
        blur: 0.0,
    };
}

/// `elapsed` as a share of `total`, 0..=1.
fn share(elapsed: Duration, total: Duration) -> f32 {
    if total.is_zero() || elapsed >= total {
        1.0
    } else {
        elapsed.as_secs_f32() / total.as_secs_f32()
    }
}

/// The layer's entrance, from the instant it opened, on one clock (the
/// ladder's normal step): the blurred content, the scrim and the card
/// fade in over [`SWAP_IN`] and the card sharpens over [`SWAP_SHARPEN`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entrance {
    opened: Instant,
    time: Duration,
}

impl Entrance {
    pub fn new(opened: Instant, ladder: &MotionMs) -> Entrance {
        Entrance {
            opened,
            time: Motion::Normal.duration(ladder),
        }
    }

    /// The entrance at `now`; fully in under `reduced_motion`.
    pub fn at(&self, now: Instant, reduced_motion: bool) -> Fade {
        if reduced_motion {
            return Fade::IN;
        }
        let at = share(now.saturating_duration_since(self.opened), self.time);
        Fade {
            layer: SWAP_IN.eval(at),
            blur: SWAP_BLUR * (1.0 - SWAP_SHARPEN.eval(at)),
        }
    }

    /// Whether the entrance still moves at `now`.
    pub fn moving(&self, now: Instant, reduced_motion: bool) -> bool {
        self.at(now, reduced_motion) != Fade::IN
    }
}

/// The layer's exit: from where the entrance was as it closed, the layer
/// fades linearly over the swap-out step and the card
/// blurs towards [`SWAP_BLUR`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Exit {
    closed: Instant,
    time: Duration,
    from: Fade,
}

impl Exit {
    /// The exit of a layer at `from` as it closed at `closed`; `None` under
    /// `reduced_motion`: the layer goes at once.
    pub fn new(
        closed: Instant,
        from: Fade,
        reduced_motion: bool,
        ladder: &MotionMs,
    ) -> Option<Exit> {
        let time = ladder.ms(motion::SWAP_OUT_MS);
        (!reduced_motion).then_some(Exit { closed, time, from })
    }

    /// The exit at `now`; `None` once it is over.
    pub fn at(&self, now: Instant) -> Option<Fade> {
        let elapsed = now.saturating_duration_since(self.closed);
        (elapsed < self.time).then(|| {
            let at = share(elapsed, self.time);
            Fade {
                layer: self.from.layer * (1.0 - at),
                blur: self.from.blur + (SWAP_BLUR - self.from.blur) * at,
            }
        })
    }
}

/// The node a dialog opens on: `asked` when `view` shows it as focusable,
/// else the first focusable node in the order Tab walks (depth first, parents
/// before children), outside every subtree whose display is none.
pub fn opening_focus(view: &View, asked: Option<Key>) -> Option<Key> {
    asked
        .and_then(|key| first_focusable(view, Some(key)))
        .or_else(|| first_focusable(view, None))
}

fn first_focusable(view: &View, only: Option<Key>) -> Option<Key> {
    if view.style.display == Display::None {
        return None;
    }
    if view.focusable && only.is_none_or(|key| key == view.key) {
        return Some(view.key);
    }
    view.children
        .iter()
        .find_map(|child| first_focusable(child, only))
}

#[cfg(test)]
mod tests {
    use super::*;
    use celestina_tokens::spacing;

    fn ladder() -> MotionMs {
        celestina_paint::Theme::dark().motion
    }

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
        let now = Instant::now();
        let entrance = Entrance::new(now, &ladder());
        assert_eq!(entrance.at(now, true), Fade::IN);
        assert!(entrance.moving(now, false));
        assert!(!entrance.moving(now + Duration::from_secs(5), false));
    }

    #[test]
    fn the_entrance_runs_the_swap_ramps_on_the_normal_step() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        let entrance = Entrance::new(t0, &ladder());
        let start = entrance.at(t0, false);
        assert_eq!((start.layer, start.blur), (0.0, 8.0));
        // Nothing shows before 0.2 of the clock (24 ms).
        assert_eq!(entrance.at(ms(24), false).layer, 0.0);
        // Half in at 0.45 (54 ms); the card half sharp at 0.5 (60 ms).
        assert!((entrance.at(ms(54), false).layer - 0.5).abs() < 1e-3);
        assert!((entrance.at(ms(60), false).blur - 4.0).abs() < 1e-3);
        // In by 0.7 (84 ms), sharp by 0.8 (96 ms).
        assert_eq!(entrance.at(ms(84), false).layer, 1.0);
        assert_eq!(entrance.at(ms(96), false), Fade::IN);
        assert!(!entrance.moving(ms(120), false));
    }

    #[test]
    fn the_exit_fades_and_blurs_linearly_over_the_swap_out_step() {
        let t0 = Instant::now();
        let ms = |n| t0 + Duration::from_millis(n);
        assert_eq!(Exit::new(t0, Fade::IN, true, &ladder()), None);
        let exit = Exit::new(t0, Fade::IN, false, &ladder()).expect("an exit");
        assert_eq!(exit.at(t0), Some(Fade::IN));
        assert_eq!(
            exit.at(ms(20)),
            Some(Fade {
                layer: 0.5,
                blur: 4.0
            })
        );
        assert_eq!(exit.at(ms(40)), None);
        // Closed mid-entrance it leaves from where it was.
        let half = Fade {
            layer: 0.5,
            blur: 6.0,
        };
        let exit = Exit::new(t0, half, false, &ladder()).expect("an exit");
        assert_eq!(
            exit.at(ms(20)),
            Some(Fade {
                layer: 0.25,
                blur: 7.0
            })
        );
    }
}
