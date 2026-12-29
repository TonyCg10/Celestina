//! The seam between a tree's owner and the suite's controls: a
//! [`ControlSurface`] sits beside a [`Tree`] (a window's layer, a shell
//! surface) and builds its views with a [`ViewCx`] over the tree's
//! highlight, keeps the values the controls glide with between frames, and
//! carries the input a control needs beyond the tree's own: the pointer and
//! keys of a slider (`ViewCx::slides`) and the arrows of a group
//! (`ViewCx::neighbours`).
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use celestina_paint::Theme;
use celestina_ui::{Interaction, Key, Tree, UiEvent, BTN_LEFT};
use celestina_wayland::InputEvent;

use crate::ViewCx;
use celestina_app_kit::motion::{LitKeys, Motions, Slide};

/// `XKB_KEY_Left` and `XKB_KEY_Right`: they walk a group of options.
pub const XKB_KEY_LEFT: u32 = 0xff51;
pub const XKB_KEY_RIGHT: u32 = 0xff53;
/// The other keys of a slider: `XKB_KEY_Up`, `XKB_KEY_Down`, `XKB_KEY_Home`,
/// `XKB_KEY_End`, `XKB_KEY_Page_Up` and `XKB_KEY_Page_Down`.
pub const XKB_KEY_UP: u32 = 0xff52;
pub const XKB_KEY_DOWN: u32 = 0xff54;
pub const XKB_KEY_HOME: u32 = 0xff50;
pub const XKB_KEY_END: u32 = 0xff57;
pub const XKB_KEY_PAGE_UP: u32 = 0xff55;
pub const XKB_KEY_PAGE_DOWN: u32 = 0xff56;
/// `XKB_KEY_Return`, `XKB_KEY_KP_Enter` and `XKB_KEY_space`: a slider takes
/// them and does nothing.
pub const XKB_KEY_RETURN: u32 = 0xff0d;
pub const XKB_KEY_KP_ENTER: u32 = 0xff8d;
pub const XKB_KEY_SPACE: u32 = 0x20;

/// What a surface's views are built with besides its own state.
#[derive(Clone, Copy, Debug)]
pub struct SurfaceLook<'a> {
    /// The theme at the current text scale.
    pub theme: &'a Theme,
    /// Logical size of the surface.
    pub size: (f32, f32),
    /// The text scale's factor, already applied to `theme.type_scale`.
    pub text_scale: f32,
    /// The person asked for reduced motion.
    pub reduced_motion: bool,
}

/// The gliding values, slider registrations and drags of one tree.
#[derive(Debug, Default)]
pub struct ControlSurface {
    /// What the controls of the view glide with, between frames, and the
    /// sliders and groups the last view named.
    motions: Motions,
    /// The slider the pointer drags and the level it last asked for.
    sliding: Cell<Option<(Key, u8)>>,
}

impl ControlSurface {
    pub fn new() -> ControlSurface {
        ControlSurface::default()
    }

    /// Builds a view with a `ViewCx` over `tree`'s highlight at `now`. The
    /// values the view does not ask for are forgotten, so a control shown
    /// again starts at rest. A surface outside a window is taken as holding
    /// the keyboard focus (`ViewCx::activated`).
    pub fn build<R>(
        &self,
        look: &SurfaceLook<'_>,
        tree: &Tree,
        now: Instant,
        f: impl FnOnce(&ViewCx<'_>) -> R,
    ) -> R {
        let lit = LitKeys::of(tree, tree.highlight());
        self.build_lit(look, true, 1.0, lit, now, None, f)
    }

    /// [`ControlSurface::build`] with the focus on `focused` rather than on
    /// the tree's focused node: for an owner that moves the keyboard focus
    /// itself, outside the tree (a prompt's password field). The pointer's
    /// hover and press still come from the tree.
    pub fn build_focused<R>(
        &self,
        look: &SurfaceLook<'_>,
        tree: &Tree,
        now: Instant,
        focused: Option<Key>,
        f: impl FnOnce(&ViewCx<'_>) -> R,
    ) -> R {
        let lit = LitKeys::of(tree, tree.highlight()).focused_on(focused);
        self.build_lit(look, true, 1.0, lit, now, None, f)
    }

    /// [`ControlSurface::build`] with the window's `activated`, the
    /// highlight's keys, the frame's `scale` and the second window it is
    /// for given.
    pub fn build_lit<R>(
        &self,
        look: &SurfaceLook<'_>,
        activated: bool,
        scale: f32,
        lit: LitKeys,
        now: Instant,
        window: Option<crate::WindowId>,
        f: impl FnOnce(&ViewCx<'_>) -> R,
    ) -> R {
        let cx = ViewCx {
            window,
            theme: look.theme,
            size: look.size,
            text_scale: look.text_scale,
            reduced_motion: look.reduced_motion,
            activated,
            scale,
            now,
            lit,
            motions: &self.motions,
        };
        self.motions.begin();
        let built = f(&cx);
        self.motions.end();
        built
    }

    /// A value is in flight, waiting to start, or a phase was read.
    pub fn is_animating(&self, now: Instant) -> bool {
        self.motions.is_animating(now)
    }

    /// [`ControlSurface::is_animating`] without the paced glides, for an
    /// owner that also arms [`ControlSurface::paced_wait`].
    pub fn wants_every_frame(&self, now: Instant) -> bool {
        self.motions.wants_every_frame(now)
    }

    /// How long until a paced glide (`Glide::paced`) wants its next frame.
    pub fn paced_wait(&self, now: Instant) -> Option<Duration> {
        self.motions.paced_wait(now)
    }

    /// The pointer on a slider (`ViewCx::slides`) of `tree` as last laid
    /// out: a left press on one starts a drag, which asks for the level
    /// under the pointer then and at every motion until the release,
    /// wherever the pointer goes. `events` are the tree's for the same
    /// input; the slider's own click is taken out of them and its level
    /// changes (`UiEvent::SliderChanged(key, level)`) are added.
    pub fn pointer(&self, ev: &InputEvent, tree: &Tree, mut events: Vec<UiEvent>) -> Vec<UiEvent> {
        let x = match *ev {
            InputEvent::PointerPress {
                x,
                button: BTN_LEFT,
                ..
            } => {
                let pressed = tree.highlight().pressed.map(|id| tree.key_of(id));
                self.sliding.set(
                    pressed.and_then(|key| self.motions.slide(key).map(|slide| (key, slide.level))),
                );
                x
            }
            InputEvent::PointerMotion { x, .. } => x,
            // The button that started the drag ends it.
            InputEvent::PointerRelease {
                button: BTN_LEFT, ..
            }
            | InputEvent::PointerLeave => {
                if let Some((key, _)) = self.sliding.take() {
                    events.retain(|event| *event != UiEvent::Click(key));
                }
                return events;
            }
            _ => return events,
        };
        let Some((key, last)) = self.sliding.get() else {
            return events;
        };
        let (Some(slide), Some(node)) = (self.motions.slide(key), tree.node_by_key(key)) else {
            self.sliding.set(None);
            return events;
        };
        let rect = tree.rect(node);
        let level = slide.level_at(x, rect.x, rect.w);
        if level != last {
            self.sliding.set(Some((key, level)));
            events.push(UiEvent::SliderChanged(key, level));
        }
        events
    }

    /// The keys of a group and of a slider on `tree`'s focused node, in
    /// that order: `Some` with the events to deliver (none when the key
    /// moved nothing) when the surface took the key, `None` when it did not.
    pub fn key(&self, ev: &InputEvent, tree: &mut Tree) -> Option<Vec<UiEvent>> {
        self.group_key(ev, tree)
            .or_else(|| self.slide_key(ev, tree))
    }

    /// Left and Right, with no modifier, on a focused node the last view put
    /// in a group (`ViewCx::neighbours`): the focus moves to the node beside
    /// it, which is reported activated; at an end of the group nothing
    /// moves.
    fn group_key(&self, ev: &InputEvent, tree: &mut Tree) -> Option<Vec<UiEvent>> {
        let InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        } = ev
        else {
            return None;
        };
        if modifiers.ctrl || modifiers.shift || modifiers.alt || modifiers.logo {
            return None;
        }
        let focused = tree.highlight().focused?;
        let (before, after) = self.motions.neighbours(tree.key_of(focused))?;
        let beside = match *keysym {
            XKB_KEY_LEFT => before,
            XKB_KEY_RIGHT => after,
            _ => return None,
        };
        // The tree holds the focus: a new `Interaction` starts from it.
        let moved = beside.filter(|&key| Interaction::new().focus_key(tree, key));
        Some(moved.map(UiEvent::Activate).into_iter().collect())
    }

    /// The keys of a focused slider (`ViewCx::slides`), with no modifier:
    /// the arrows step its level, Page Up and Page Down move it a tenth of
    /// its range, Home and End take it to its ends; Enter and Space are
    /// taken and do nothing.
    fn slide_key(&self, ev: &InputEvent, tree: &Tree) -> Option<Vec<UiEvent>> {
        let (InputEvent::Key {
            keysym,
            modifiers,
            pressed: true,
            ..
        }
        | InputEvent::KeyRepeat {
            keysym, modifiers, ..
        }) = ev
        else {
            return None;
        };
        if modifiers.ctrl || modifiers.shift || modifiers.alt || modifiers.logo {
            return None;
        }
        let key = tree.key_of(tree.highlight().focused?);
        let slide = self.motions.slide(key)?;
        let page = (slide.max / 10).max(1);
        let at = slide.level.min(slide.max);
        let level = match *keysym {
            XKB_KEY_LEFT | XKB_KEY_DOWN => at.saturating_sub(1),
            XKB_KEY_RIGHT | XKB_KEY_UP => at.saturating_add(1),
            XKB_KEY_PAGE_DOWN => at.saturating_sub(page),
            XKB_KEY_PAGE_UP => at.saturating_add(page),
            XKB_KEY_HOME => 0,
            XKB_KEY_END => slide.max,
            // A slider has nothing to activate: the keys end here.
            XKB_KEY_RETURN | XKB_KEY_KP_ENTER | XKB_KEY_SPACE => at,
            _ => return None,
        }
        .min(slide.max);
        if level == at {
            return Some(Vec::new());
        }
        // The next key may come before the next view: it steps from here.
        self.motions.set_slide(key, Slide { level, ..slide });
        Some(vec![UiEvent::SliderChanged(key, level)])
    }
}

#[cfg(test)]
mod tests;
