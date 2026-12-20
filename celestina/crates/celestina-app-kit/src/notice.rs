//! The notice of an app window (app base, unit A3; the notice of the
//! Cuprita preview's screens): a floating-material capsule with an icon,
//! centred over the window's lower edge, that goes by itself.
//!
//! The capsule is the preview's `.notice.fl`: the liquid with its rim (the
//! opaque fallback inside the `HairlineFloating` edge without blur), an icon (`circle-alert` in the danger tone for an
//! error, `info` for the rest, so an error is told by its glyph and not by its
//! colour alone) and the text on one line, cut with an ellipsis when the
//! window is narrower than it.
//!
//! A notice has a tree of its own, as the dialog has, and the host never
//! feeds it input: nothing of it is interactive or focusable, and the
//! pointer passes through to what lies under it. It is the last thing the
//! window paints, over the dialog's layer when there is one. A menu is a
//! popup, a surface above the window, so it covers a notice where they
//! meet.
//!
//! It stays for the `noticeDuration` token from the frame it first appears,
//! and its motion is the suite's swap (fade and blur, nothing moves): it
//! fades in sharpening where it stands as app content swaps in (240 ms,
//! `celestina_ui::SWAP_IN` and `SWAP_SHARPEN`) and fades out blurring over
//! `exit` once its time is up. Under
//! reduced motion it appears at once and goes at once.
#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use celestina_paint::{Painter, Rect, Role, TextStyle, Theme, Weight};
use celestina_tokens::{control, icon, motion::NOTICE_DURATION_MS, size, spacing};
use celestina_ui::{blur_reach, fit_end, view, Key, Tree, View, SWAP, SWAP_IN, SWAP_SHARPEN};
use taffy::{AlignItems, JustifyContent, LengthPercentage};

/// The blur the notice sharpens from as it comes and reaches as it goes,
/// logical px: the shell's menu travel's. No token names it.
pub const BLUR: f32 = 8.0;
/// Under this blur the capsule is painted plainly, without a layer.
const MIN_BLUR: f32 = 0.05;

/// What a notice tells, which picks its icon's tone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKind {
    Info,
    Error,
}

/// A short message over the window's lower edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The name of the icon in the suite's icon theme, shown before the
    /// text; `circle-alert` and `info` are the preview's.
    pub icon: &'static str,
    pub text: String,
    pub kind: NoticeKind,
}

/// The layer's root, the size of the window: what the capsule is placed in.
pub fn layer_key() -> Key {
    Key::named("app-notice")
}

/// The capsule.
pub fn capsule_key() -> Key {
    Key::named("app-notice-capsule")
}

/// The capsule's icon.
pub fn icon_key() -> Key {
    Key::named("app-notice-icon")
}

/// The capsule's text.
pub fn text_key() -> Key {
    Key::named("app-notice-text")
}

/// The layer over a window of logical `size`: the capsule centred across and
/// `WINDOW_MARGIN` above the lower edge, as the preview's
/// `.notice{left:50%;bottom:var(--z-windowMargin);translate:-50% 0;
/// max-width:calc(100% - 32px)}`. Its height is the control height and its
/// padding the medium spacing before the icon and the large after the text,
/// as `.notice{height:38px;padding:0 var(--s-lg) 0 var(--s-md)}`.
///
/// With an `area` (where the app places its notices, logical px of the
/// window) the capsule sits at that area's lower right corner instead, at
/// most as wide as it: the notices of a window whose lower edge holds its own
/// controls, as Siderita's card holds its capsule.
pub fn notice_root(
    notice: &Notice,
    size: (f32, f32),
    theme: &Theme,
    per_glyph: Option<f32>,
    area: Option<Rect>,
) -> View {
    let tone = match notice.kind {
        NoticeKind::Error => Role::Danger,
        NoticeKind::Info => Role::AccentLink,
    };
    let height = size::CONTROL_HEIGHT;
    let room = match area {
        Some(area) => area.w,
        None => size.0 - 2.0 * size::WINDOW_MARGIN,
    };
    let text_room = (room - spacing::MD - spacing::LG - icon::SM - spacing::SM).max(0.0);
    let body = theme.type_scale.body;
    // Until a layout has measured the text there is no cut; then each glyph
    // is as wide as the whole text measured on average.
    let shown = match per_glyph {
        Some(width) => fit_end(&notice.text, text_room, |text| {
            text.chars().count() as f32 * width
        }),
        None => notice.text.clone(),
    };
    let mut capsule = view::row(capsule_key())
        .haze(height / 2.0)
        .height(height)
        .gap(spacing::SM)
        .child(view::icon(icon_key(), notice.icon, icon::SM).tint(tone))
        .child(view::text(
            text_key(),
            &shown,
            TextStyle {
                size: body,
                weight: Weight::Regular,
                tabular: false,
                role: Role::TextHi,
            },
        ));
    capsule.style.align_items = AlignItems::CENTER;
    capsule.style.padding.left = LengthPercentage::length(spacing::MD);
    capsule.style.padding.right = LengthPercentage::length(spacing::LG);
    let mut layer = view::col(layer_key()).size(size.0, size.1).child(capsule);
    layer.style.justify_content = JustifyContent::END;
    match area {
        Some(area) => {
            layer.style.align_items = AlignItems::END;
            let right = (size.0 - area.x - area.w).max(0.0);
            let bottom = (size.1 - area.y - area.h).max(0.0);
            layer.style.padding.right = LengthPercentage::length(right);
            layer.style.padding.bottom = LengthPercentage::length(bottom);
        }
        None => {
            layer.style.align_items = AlignItems::CENTER;
            layer.style.padding.bottom = LengthPercentage::length(size::WINDOW_MARGIN);
        }
    }
    layer
}

/// Where the notice is in its life at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Phase {
    /// Fading in; `share` of the way, 0..1.
    Entering { share: f32 },
    /// In place, `left` before it starts to go.
    Resting { left: Duration },
    /// Fading out; `share` of the way, 0..1.
    Leaving { share: f32 },
    /// Gone.
    Gone,
}

/// What the notice's paint is at one instant.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The capsule's opacity.
    pub opacity: f32,
    /// Its blur, logical px.
    pub blur: f32,
}

impl Look {
    /// In place and fully shown.
    pub const REST: Look = Look {
        opacity: 1.0,
        blur: 0.0,
    };
}

/// The notice showing, its tree and the frame it first appeared in.
pub struct NoticeLayer {
    notice: Notice,
    appeared: Instant,
    /// The width of one glyph of the text, measured by the first layout.
    per_glyph: Option<f32>,
    pub tree: Tree,
}

impl NoticeLayer {
    /// A notice that appears at `now`.
    pub fn new(notice: Notice, now: Instant, reduced_motion: bool, theme: &Theme) -> NoticeLayer {
        NoticeLayer {
            notice,
            appeared: now,
            per_glyph: None,
            tree: Tree::new(reduced_motion, theme),
        }
    }

    pub fn notice(&self) -> &Notice {
        &self.notice
    }

    /// The width of one glyph of the text, once a layout measured it.
    pub fn per_glyph(&self) -> Option<f32> {
        self.per_glyph
    }

    /// Applies the layer for a window of logical `size`, in `area` when the
    /// app places its notices ([`notice_root`]).
    pub fn apply(&mut self, size: (f32, f32), theme: &Theme, area: Option<Rect>, now: Instant) {
        let root = notice_root(&self.notice, size, theme, self.per_glyph, area);
        self.tree.apply(root, now);
    }

    /// Reads the text's laid-out width once, as the average width of its
    /// glyphs. `true` when it did, so the layer has to be applied and laid out
    /// again with the cut that width allows.
    pub fn calibrate(&mut self) -> bool {
        if self.per_glyph.is_some() {
            return false;
        }
        let glyphs = self.notice.text.chars().count();
        let Some(node) = self.tree.node_by_key(text_key()) else {
            return false;
        };
        let width = self.tree.rect(node).w;
        if glyphs == 0 || width <= 0.0 {
            return false;
        }
        self.per_glyph = Some(width / glyphs as f32);
        true
    }

    /// The capsule's rect and corner radius once laid out.
    fn capsule(&self) -> Option<(Rect, f32)> {
        let rect = self.tree.rect(self.tree.node_by_key(capsule_key())?);
        (rect.w > 0.0 && rect.h > 0.0).then_some((rect, rect.h / 2.0))
    }

    /// The notice's life at `now`.
    pub fn phase(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> Phase {
        let elapsed = now.saturating_duration_since(self.appeared);
        let stay = Duration::from_millis(u64::from(NOTICE_DURATION_MS));
        let resting = |elapsed: Duration| Phase::Resting {
            left: stay.saturating_sub(elapsed),
        };
        if reduced_motion {
            return if elapsed < stay {
                resting(elapsed)
            } else {
                Phase::Gone
            };
        }
        let rise = SWAP;
        let fade = Duration::from_millis(u64::from(theme.motion.exit));
        let share = |elapsed: Duration, total: Duration| {
            if total.is_zero() {
                1.0
            } else {
                (elapsed.as_secs_f32() / total.as_secs_f32()).clamp(0.0, 1.0)
            }
        };
        if elapsed < rise {
            Phase::Entering {
                share: share(elapsed, rise),
            }
        } else if elapsed < stay {
            resting(elapsed)
        } else if elapsed < stay + fade {
            Phase::Leaving {
                share: share(elapsed - stay, fade),
            }
        } else {
            Phase::Gone
        }
    }

    /// The paint at `now`; `None` once it is gone.
    pub fn look(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> Option<Look> {
        match self.phase(now, theme, reduced_motion) {
            Phase::Entering { share } => Some(Look {
                opacity: SWAP_IN.eval(share),
                blur: BLUR * (1.0 - SWAP_SHARPEN.eval(share)),
            }),
            Phase::Resting { .. } => Some(Look::REST),
            // `notice-out` is linear.
            Phase::Leaving { share } => Some(Look {
                opacity: 1.0 - share,
                blur: BLUR * share,
            }),
            Phase::Gone => None,
        }
    }

    /// Whether it is gone at `now`.
    pub fn gone(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> bool {
        self.phase(now, theme, reduced_motion) == Phase::Gone
    }

    /// Whether it fades in or out at `now`.
    pub fn moving(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> bool {
        matches!(
            self.phase(now, theme, reduced_motion),
            Phase::Entering { .. } | Phase::Leaving { .. }
        )
    }

    /// How long until the notice next changes with nothing moving: the time
    /// it has left in place. `None` while it moves or once it is gone.
    pub fn wait(&self, now: Instant, theme: &Theme, reduced_motion: bool) -> Option<Duration> {
        match self.phase(now, theme, reduced_motion) {
            Phase::Resting { left } => Some(left),
            _ => None,
        }
    }

    /// Paints the capsule as it looks at `now`. With `under` (the compositor
    /// blurs the window, so nothing blurs its content behind the capsule),
    /// the capsule's rounded area first erases the sharp content already
    /// painted and shows what `under` paints, which is the window's content,
    /// through a blur of the `modalBlurSigma` token, at the notice's opacity
    /// and outside its fade layer (a blur cannot nest in one); then the
    /// capsule's own liquid goes over it.
    pub fn paint(
        &mut self,
        painter: &mut Painter,
        now: Instant,
        theme: &Theme,
        reduced_motion: bool,
        under: Option<&mut dyn FnMut(&mut Painter)>,
    ) {
        let Some(look) = self.look(now, theme, reduced_motion) else {
            return;
        };
        painter.push_state();
        painter.opacity(look.opacity);
        let capsule = self.capsule();
        if let (Some((rect, radius)), Some(under)) = (capsule, under) {
            painter.push_clip(rect, radius);
            painter.erase_rounded(rect, radius);
            let wide = blur_reach(rect, control::MODAL_BLUR_SIGMA);
            painter.blurred(wide, control::MODAL_BLUR_SIGMA, under);
            painter.pop_clip();
        }
        let reach = capsule
            .filter(|_| look.blur >= MIN_BLUR)
            .map(|(rect, _)| blur_reach(rect, look.blur));
        let tree = &mut self.tree;
        let mut draw = |p: &mut Painter| tree.paint(p, now);
        match reach {
            Some(rect) => painter.layer(rect, look.blur, &mut draw),
            None => draw(painter),
        }
        painter.pop_state();
    }
}
