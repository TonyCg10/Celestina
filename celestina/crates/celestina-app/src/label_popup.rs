//! The label of an icon-only control (the icon labels design,
//! `docs/superpowers/specs/2026-12-14-icon-labels-design.md`, §5.3 and
//! §5.4): the control's name in a small glass capsule under it, shown after
//! the pointer rests on the control or as soon as the keyboard reaches it.
//!
//! [`LabelClock`] decides, without a surface, which labelled control should
//! show its label and when: `LABEL_DELAY` of rest, at once within
//! `LABEL_GRACE` of the last label, at once on a keyboard focus move.
//! [`Labels`] holds the one label of a window: a popup opened without a
//! grab and with an empty input region, so the keys stay with the window
//! and the pointer reaches the control under it. A sweep from one control
//! to the next moves that popup (`xdg_popup.reposition`) instead of making a
//! new one; when the pointer leaves the labelled controls the popup draws
//! nothing and is closed once the grace is over. [`LabelCore`] is what the
//! popup draws: the menu's level 3 glass, the name in the text role and the
//! reason and the key muted, fading in over `motion.fast` with a 2 px
//! settle, whole under reduced motion.
#![forbid(unsafe_code)]

use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

use celestina_paint::{Rect, Role, TextStyle, Theme, Weight};
use celestina_tokens::{border, radius};
use celestina_ui::{fit_end, view, Key, Tree, View};
use celestina_wayland::{
    AnchorEdge, FrameCx, Gravity, InputEvent, Placement, PopupAction, PopupId, PopupShell,
    SurfaceCtl,
};

use crate::app::Effects;
use crate::controls::field::{centred, text_style};
use crate::controls::label::SEPARATOR;
use crate::menu::{glass_blur_region, glass_fill, SharedPainter};

#[cfg(test)]
mod tests;

/// How long the pointer rests on a control before its label shows. Token
/// candidate.
pub(crate) const LABEL_DELAY: Duration = Duration::from_millis(500);
/// How soon after a label went the next one shows at once (a sweep along a
/// toolbar). Token candidate.
pub(crate) const LABEL_GRACE: Duration = Duration::from_millis(300);
/// The space between the control and its label, logical px. Token
/// candidate.
pub(crate) const LABEL_GAP: f32 = 6.0;
/// The label's height at text scale 1, logical px. Token candidate.
pub(crate) const LABEL_HEIGHT: f32 = 26.0;
/// The widest label, logical px; a longer one is cut at its end. Token
/// candidate.
pub(crate) const LABEL_MAX_WIDTH: f32 = 320.0;
/// The label's padding on each side, logical px (the design's `0 10`).
/// Token candidate.
const LABEL_PADDING_X: f32 = 10.0;
/// How far the label settles downwards as it appears, logical px.
const LABEL_SETTLE: f32 = 2.0;

/// Which labelled control should show its label, and when.
#[derive(Debug, Default)]
pub(crate) struct LabelClock {
    /// The labelled control under the pointer.
    hovered: Option<Key>,
    /// The control whose label waits to show, and from when.
    wanted: Option<(Key, Instant)>,
    /// The control whose label shows.
    shown: Option<Key>,
    /// When the last label went.
    hidden_at: Option<Instant>,
}

impl LabelClock {
    /// Within the grace of the last label at `now`.
    fn in_grace(&self, now: Instant) -> bool {
        self.hidden_at
            .is_some_and(|at| now.saturating_duration_since(at) < LABEL_GRACE)
    }

    /// The shown label goes at `now`.
    fn drop_shown(&mut self, now: Instant) {
        if self.shown.take().is_some() {
            self.hidden_at = Some(now);
        }
    }

    /// The pointer is over the labelled control `key` (or none) at `now`.
    /// A new control waits `LABEL_DELAY`, or nothing within the grace of
    /// the last label; leaving one hides its label at once.
    pub(crate) fn hover(&mut self, key: Option<Key>, now: Instant) {
        if key == self.hovered {
            return;
        }
        self.hovered = key;
        // The control whose label already shows (keyboard focus) keeps it.
        if key.is_some() && key == self.shown {
            self.wanted = None;
            return;
        }
        let quick = self.shown.is_some() || self.in_grace(now);
        self.drop_shown(now);
        self.wanted = key.map(|key| (key, if quick { now } else { now + LABEL_DELAY }));
    }

    /// The keyboard moved the focus to the labelled control `key` at `now`:
    /// its label shows at once.
    pub(crate) fn focus(&mut self, key: Key, now: Instant) {
        self.drop_shown(now);
        self.wanted = Some((key, now));
    }

    /// Every label goes at `now`; the control under the pointer shows its
    /// label again only once the pointer reaches another.
    pub(crate) fn hide(&mut self, now: Instant) {
        self.drop_shown(now);
        self.wanted = None;
    }

    /// The control whose label shows from `now`, once: its time came.
    pub(crate) fn poll(&mut self, now: Instant) -> Option<Key> {
        let (key, due) = self.wanted?;
        if due > now {
            return None;
        }
        self.wanted = None;
        self.shown = Some(key);
        Some(key)
    }

    /// The control whose label shows.
    pub(crate) fn shown(&self) -> Option<Key> {
        self.shown
    }

    /// How long until a waiting label shows, or until the grace of the last
    /// one is over.
    pub(crate) fn wait(&self, now: Instant) -> Option<Duration> {
        let wanted = self.wanted.map(|(_, due)| due);
        let grace = self
            .hidden_at
            .map(|at| at + LABEL_GRACE)
            .filter(|end| *end > now);
        [wanted, grace]
            .into_iter()
            .flatten()
            .min()
            .map(|at| at.saturating_duration_since(now))
    }

    /// Whether the label surface may stay, drawing nothing, at `now`: a
    /// label went less than `LABEL_GRACE` ago and the next may follow.
    pub(crate) fn may_park(&self, now: Instant) -> bool {
        self.in_grace(now)
    }
}

/// What a label shows: the name, and the reason and the key after it, each
/// cut to fit.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LabelLook {
    pub(crate) name: String,
    /// The muted part, its leading dot included.
    pub(crate) rest: Option<String>,
    /// The label's logical size, which its popup takes.
    pub(crate) size: (f32, f32),
}

/// The name's style: `type.rowSecondary` in the text role.
fn name_style(theme: &Theme) -> TextStyle {
    text_style(
        theme.type_scale.row_secondary,
        Weight::Regular,
        Role::TextHi,
    )
}

/// The reason's and the key's style: `type.caption`, muted.
fn rest_style(theme: &Theme) -> TextStyle {
    text_style(theme.type_scale.caption, Weight::Regular, Role::TextLo)
}

impl LabelLook {
    /// The look of `text` (a control's label text: the name, then the
    /// reason and the key after ` · `) in `theme`, measured with `measure`.
    /// Wider than `LABEL_MAX_WIDTH`, the muted part is cut at its end
    /// first, then dropped, then the name is cut.
    pub(crate) fn fit(
        text: &str,
        theme: &Theme,
        mut measure: impl FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32),
    ) -> LabelLook {
        let (name, rest) = match text.split_once(SEPARATOR) {
            Some((name, rest)) => (name, Some(format!("· {rest}"))),
            None => (text, None),
        };
        let (name_style, rest_style) = (name_style(theme), rest_style(theme));
        let gap = theme.spacing.xs;
        let room = LABEL_MAX_WIDTH - 2.0 * LABEL_PADDING_X;
        let (name_w, name_h) = measure(name, &name_style, None);
        let mut width_of = |s: &str, style: &TextStyle| measure(s, style, None).0;
        let (name, rest) = if name_w > room {
            (fit_end(name, room, |s| width_of(s, &name_style)), None)
        } else {
            let left = room - name_w - gap;
            let rest = rest.and_then(|rest| {
                // Less than a dot and an ellipsis: nothing of it is shown.
                let least = width_of("· …", &rest_style);
                (left >= least).then(|| fit_end(&rest, left, |s| width_of(s, &rest_style)))
            });
            (name.to_owned(), rest)
        };
        let content = width_of(&name, &name_style)
            + rest
                .as_deref()
                .map_or(0.0, |rest| gap + width_of(rest, &rest_style));
        let height = LABEL_HEIGHT.max(name_h + 2.0 * theme.spacing.xs);
        LabelLook {
            name,
            rest,
            size: ((content + 2.0 * LABEL_PADDING_X).ceil(), height.ceil()),
        }
    }
}

/// The label's capsule.
fn label_key() -> Key {
    Key::named("app-label")
}

/// The capsule of `look`: the menu's glass (the opaque fallback without
/// blur) inside the floating hairline, the small radius, the name and the
/// muted rest centred across it.
fn label_view(look: &LabelLook, theme: &Theme, blur: bool) -> View {
    let name = view::text(Key::named("app-label/name"), &look.name, name_style(theme));
    let rest = look
        .rest
        .as_deref()
        .map(|rest| view::text(Key::named("app-label/rest"), rest, rest_style(theme)));
    centred(view::row(label_key()))
        .fill(glass_fill(blur))
        .stroke(Role::HairlineFloating)
        .stroke_width(border::HAIRLINE)
        .radius(radius::SM)
        .clip()
        .size(look.size.0, look.size.1)
        .padding_xy(LABEL_PADDING_X, 0.0)
        .gap(theme.spacing.xs)
        .child(name)
        .children(rest)
}

/// What the label's popup draws: the look of the control it names, or
/// nothing while it waits for the next one.
pub(crate) struct LabelCore {
    look: Option<LabelLook>,
    /// When the look last appeared: its fade runs from here.
    since: Instant,
    reduced_motion: bool,
    tree: Tree,
}

impl LabelCore {
    fn new(look: LabelLook, now: Instant, theme: &Theme, reduced_motion: bool) -> LabelCore {
        LabelCore {
            look: Some(look),
            since: now,
            reduced_motion,
            tree: Tree::new(reduced_motion, theme),
        }
    }

    /// Shows `look` from `now`, fading in again.
    fn show(&mut self, look: LabelLook, now: Instant) {
        self.look = Some(look);
        self.since = now;
    }

    /// Draws nothing until the next [`LabelCore::show`].
    fn park(&mut self) {
        self.look = None;
    }

    #[cfg(test)]
    pub(crate) fn look(&self) -> Option<&LabelLook> {
        self.look.as_ref()
    }

    /// How far the label has appeared at `now` in `theme`, 0 to 1: whole
    /// under reduced motion, else eased out over `motion.fast`.
    pub(crate) fn appeared(&self, now: Instant, theme: &Theme) -> f32 {
        if self.reduced_motion {
            return 1.0;
        }
        let span = Duration::from_millis(u64::from(theme.motion.fast));
        if span.is_zero() {
            return 1.0;
        }
        let t = (now.saturating_duration_since(self.since).as_secs_f32() / span.as_secs_f32())
            .clamp(0.0, 1.0);
        1.0 - (1.0 - t) * (1.0 - t)
    }

    /// The label's input region: none, so the pointer reaches what is under
    /// it.
    pub(crate) fn input_region(&self) -> Vec<Rect> {
        Vec::new()
    }
}

/// The label as a popup of the window, drawn with the window's painter.
struct LabelPopup {
    core: Rc<RefCell<LabelCore>>,
    painter: SharedPainter,
}

impl PopupShell for LabelPopup {
    fn frame(&mut self, cx: &mut FrameCx<'_>) {
        let (Ok(mut core), Ok(mut slot)) =
            (self.core.try_borrow_mut(), self.painter.try_borrow_mut())
        else {
            tracing::warn!("label: the painter or the label is in use; frame skipped");
            cx.ctl.request_redraw();
            return;
        };
        let Some(painter) = slot.as_mut() else {
            return;
        };
        let (now, dpr) = (cx.now, cx.scale as f32);
        cx.ctl.set_input_region(&core.input_region());
        let Some(look) = core.look.clone() else {
            // Waiting for the next control: nothing drawn, nothing blurred.
            cx.ctl.set_blur_region(&[]);
            painter.begin(cx.size, dpr, cx.blur_available);
            painter.end();
            return;
        };
        let theme = painter.theme().clone();
        let appeared = core.appeared(now, &theme);
        core.tree.set_theme(&theme);
        core.tree
            .apply(label_view(&look, &theme, cx.blur_available), now);
        core.tree.layout(cx.size, painter.text(), dpr);
        if let Some(fault) = core.tree.take_fault() {
            tracing::warn!(%fault, "label: layout fault");
        }
        painter.begin(cx.size, dpr, cx.blur_available);
        painter.push_state();
        painter.opacity(appeared);
        painter.translate(0.0, -LABEL_SETTLE * (1.0 - appeared));
        core.tree.paint(painter, now);
        painter.pop_state();
        painter.end();
        if cx.blur_available {
            cx.ctl
                .set_blur_region(&glass_blur_region(Rect::whole(cx.size), radius::SM));
        }
        if appeared < 1.0 {
            cx.ctl.request_redraw();
        }
    }

    fn input(&mut self, _ev: InputEvent, _ctl: &mut SurfaceCtl<'_>) -> PopupAction {
        // Its input region is empty: nothing reaches it.
        PopupAction::Keep
    }

    fn dismissed(&mut self) {
        tracing::debug!("label: dismissed by the compositor");
    }
}

/// The label popup open on the window.
struct OpenLabel {
    id: PopupId,
    core: Rc<RefCell<LabelCore>>,
    /// It shows nothing, waiting for the next control.
    parked: bool,
}

/// What a label is drawn with: the window's theme, its reduced motion and
/// its painter.
pub(crate) struct LabelLookCx<'a> {
    pub(crate) theme: &'a Theme,
    pub(crate) reduced_motion: bool,
    pub(crate) painter: &'a SharedPainter,
}

/// The one label of a window: its clock and its popup.
#[derive(Default)]
pub(crate) struct Labels {
    pub(crate) clock: LabelClock,
    open: Option<OpenLabel>,
}

/// The placement of a label under the control at `anchor` (logical px of
/// the window): centred under it, `LABEL_GAP` below; the compositor flips it
/// above at the output's edge and slides it along. The gap is in the anchor,
/// grown by it above and below, not in the offset: a flip keeps the offset
/// (smithay), so an offset gap would put the flipped label over the control.
pub(crate) fn placement(anchor: Rect) -> Placement {
    Placement {
        anchor: Rect {
            y: anchor.y - LABEL_GAP,
            h: anchor.h + 2.0 * LABEL_GAP,
            ..anchor
        },
        anchor_edge: AnchorEdge::Bottom,
        gravity: Gravity::Bottom,
        offset: (0, 0),
    }
}

impl Labels {
    /// Closes the label at once, its surface too: a press, a key, a scroll,
    /// the window losing the focus, a menu or a dialog.
    pub(crate) fn hide(&mut self, now: Instant, fx: &mut dyn Effects) {
        self.clock.hide(now);
        if let Some(open) = self.open.take() {
            fx.close_popup(open.id);
        }
    }

    /// The popup `id` is gone; whether it was the label's.
    pub(crate) fn closed(&mut self, id: PopupId) -> bool {
        let ours = self.open.as_ref().is_some_and(|open| open.id == id);
        if ours {
            self.open = None;
        }
        ours
    }

    /// The popup of the label, for the tests.
    #[cfg(test)]
    pub(crate) fn popup(&self) -> Option<(PopupId, Rc<RefCell<LabelCore>>)> {
        self.open
            .as_ref()
            .map(|open| (open.id, Rc::clone(&open.core)))
    }

    /// Brings the popup in line with the clock at `now`: a label whose time
    /// came opens (or the open popup moves to it); a label that went parks
    /// the popup while the next may follow and closes it after. `text` and
    /// `rect` give a control's label text and rect in the window, `measure`
    /// sizes a look.
    pub(crate) fn update(
        &mut self,
        now: Instant,
        cx: &LabelLookCx<'_>,
        fx: &mut dyn Effects,
        control: impl Fn(Key) -> Option<(String, Rect)>,
        measure: impl FnMut(&str, &TextStyle, Option<f32>) -> (f32, f32),
    ) {
        let ripe = self.clock.poll(now);
        if let Some(key) = ripe {
            match control(key) {
                Some((text, rect)) => {
                    let look = LabelLook::fit(&text, cx.theme, measure);
                    self.show(look, rect, now, cx, fx);
                    return;
                }
                None => self.clock.hide(now),
            }
        }
        // The shown control is no longer shown by the view.
        if let Some(shown) = self.clock.shown() {
            if control(shown).is_none() {
                self.clock.hide(now);
            }
        }
        if self.clock.shown().is_some() {
            return;
        }
        let may_park = self.clock.may_park(now);
        match &mut self.open {
            Some(open) if may_park => {
                if !open.parked {
                    open.parked = true;
                    if let Ok(mut core) = open.core.try_borrow_mut() {
                        core.park();
                    }
                    fx.redraw_popup(open.id);
                }
            }
            Some(_) => {
                if let Some(open) = self.open.take() {
                    fx.close_popup(open.id);
                }
            }
            None => {}
        }
    }

    /// Shows `look` under `rect`: in the open popup, moved there, or in a
    /// new one opened without a grab.
    fn show(
        &mut self,
        look: LabelLook,
        rect: Rect,
        now: Instant,
        cx: &LabelLookCx<'_>,
        fx: &mut dyn Effects,
    ) {
        let size = look.size;
        let placement = placement(rect);
        if let Some(open) = &mut self.open {
            if let Ok(mut core) = open.core.try_borrow_mut() {
                core.show(look, now);
            }
            open.parked = false;
            fx.move_popup(open.id, placement, size);
            fx.redraw_popup(open.id);
            return;
        }
        let core = Rc::new(RefCell::new(LabelCore::new(
            look,
            now,
            cx.theme,
            cx.reduced_motion,
        )));
        let shell = LabelPopup {
            core: Rc::clone(&core),
            painter: Rc::clone(cx.painter),
        };
        if let Some(id) = fx.open_passive_popup(placement, size, Box::new(shell)) {
            self.open = Some(OpenLabel {
                id,
                core,
                parked: false,
            });
        }
    }
}
