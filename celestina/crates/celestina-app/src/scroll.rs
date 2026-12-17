//! The scroll area of an application's window: a clipped column that shows
//! its content at a followed offset, with a bar beside it when the content
//! is taller than the viewport.
//!
//! The offset follows its destination as `CelestinaWheelScroll.qml` does:
//! every wheel event moves the destination, and each frame covers
//! `1 - exp(-frame / WHEEL_FOLLOW_MS)` of what remains, so a burst of
//! events adds up and the motion has no tail. The bar is
//! `CelestinaScrollBar.qml`'s: a rounded handle in the viewport's share of
//! the track, never shorter than the 2xl step, at the content's share of the
//! handle's travel, in the control hairline's tone (the QML bar's
//! `inputBorder`, the same white at 12 %).
//!
//! The area is built from [`celestina_ui`]'s keyed views: a clipping column
//! holding the wheel catcher, a translated column with the content, and the
//! bar. The column is not interactive: the toolkit lifts an interactive box
//! without a fill to the control hover and pressed tones, which would light
//! the whole viewport. The wheel is taken instead by the catcher, an empty
//! text under the content and as large as the viewport, which the paint walk
//! draws nothing for, hovered or pressed. Nothing is added to the toolkit.
#![forbid(unsafe_code)]

use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
    time::Instant,
};

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::{motion::WHEEL_FOLLOW_MS, spacing, type_scale};
use celestina_ui::{scrolling::reveal, view, Key, Scroll, View};
use celestina_wayland::InputEvent;
use taffy::LengthPercentageAuto;

use crate::app::TickCx;

/// How close to its destination the follower lands on it, in logical px:
/// the settle distance of `CelestinaWheelScroll.qml`'s glide, which is part
/// of its algorithm and not a design token.
const SETTLE_PX: f32 = 0.5;

/// How far one wheel notch scrolls an application: two rows (the toolkit's
/// [`celestina_ui::scrolling::WHEEL_STEP`], shared with the shell's lists).
pub use celestina_ui::scrolling::WHEEL_STEP;

/// `ev` with a wheel's notches as whole steps ([`WHEEL_STEP`] each) in
/// place of the compositor's pixels (15 a notch under libinput, which made
/// every application's wheel feel braked); a touchpad's pixels and every
/// other event as they are. The window's and the layers' input go through
/// it before anything reads a scroll, so every [`celestina_ui::UiEvent::Scroll`]
/// of an application carries steps for a wheel.
pub(crate) fn in_steps(ev: InputEvent) -> InputEvent {
    match ev {
        InputEvent::Axis {
            x,
            y,
            horizontal,
            notches,
            ..
        } if notches != 0.0 => InputEvent::Axis {
            x,
            y,
            horizontal,
            vertical: notches * WHEEL_STEP,
            notches,
        },
        ev => ev,
    }
}

/// The viewport's share of the content from which the bar stays hidden: the
/// margin `CelestinaScrollBar.qml` keeps so content as tall as its viewport
/// never shows a handle that cannot move.
const HIDDEN_FROM: f32 = 0.999;

/// What the keys of the area's parts are derived with.
const CONTENT_PART: &str = "celestina-app-scroll-content";
const BAR_PART: &str = "celestina-app-scroll-bar";
const HANDLE_PART: &str = "celestina-app-scroll-handle";
const WHEEL_PART: &str = "celestina-app-scroll-wheel";

/// How far an area is scrolled, and the follower that moves it there.
///
/// Feed it the wheel ([`ScrollState::wheel`]), call [`ScrollState::follow`]
/// from [`crate::App::tick`] and build the area with [`scroll_area`].
#[derive(Clone, Debug, Default)]
pub struct ScrollState {
    /// The destination: the wheel and the focus move it.
    target: Scroll,
    /// The offset shown, following `target`.
    shown: f32,
    /// The content and viewport heights of the last layout.
    content: f32,
    viewport: f32,
    /// When the follower last moved; `None` while it rests.
    clock: Option<Instant>,
    /// The descendant that held the focus at the last `follow`.
    focused: Option<Key>,
}

impl ScrollState {
    /// A state at the top of an area whose extent is not known yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds a vertical scroll of `dy` logical px (positive goes down the
    /// content), from a [`celestina_ui::UiEvent::Scroll`] over the area.
    /// True when the destination moved, so the offset will. A wheel's
    /// notch arrives as a whole [`WHEEL_STEP`] (the host converts it), a
    /// touchpad's movement in its pixels; both glide, unless reduced motion
    /// is on.
    pub fn wheel(&mut self, dy: f32) -> bool {
        self.target.wheel(dy)
    }

    /// Advances the follower to `now`; true while it is still moving, so
    /// another frame is due. With `reduced_motion` the offset jumps to its
    /// destination. The first tick of a glide starts its clock and does not
    /// move yet.
    pub fn tick(&mut self, now: Instant, reduced_motion: bool) -> bool {
        let target = self.target.offset();
        let remaining = target - self.shown;
        if reduced_motion || remaining.abs() < SETTLE_PX {
            self.shown = target;
            self.clock = None;
            return false;
        }
        let Some(last) = self.clock.replace(now) else {
            return true;
        };
        let frame_ms = now.saturating_duration_since(last).as_secs_f32() * 1000.0;
        self.shown += remaining * (1.0 - (-frame_ms / WHEEL_FOLLOW_MS as f32).exp());
        true
    }

    /// The offset shown, in logical px down the content.
    pub fn offset(&self) -> f32 {
        self.shown
    }

    /// Moves the destination the least that brings the span from `top` to
    /// `bottom` (content coordinates) into the viewport; a span taller than
    /// the viewport shows its top. It glides like the wheel.
    pub fn scroll_to_show(&mut self, top: f32, bottom: f32) {
        if !(top.is_finite() && bottom.is_finite()) {
            return;
        }
        let current = self.target.offset();
        let wanted = reveal(current, top, bottom - top, self.viewport);
        if wanted != current {
            self.target.wheel(wanted - current);
        }
    }

    /// Moves the destination to the end of the content as the last layout
    /// measured it. It glides like the wheel.
    pub fn scroll_to_end(&mut self) {
        let current = self.target.offset();
        let end = self.max();
        if end != current {
            self.target.wheel(end - current);
        }
    }

    /// Sets the content and viewport heights; the destination and the offset
    /// shown are pulled back inside the new extent. [`Self::follow`] calls it
    /// from the last layout.
    pub fn set_extent(&mut self, content: f32, viewport: f32) {
        self.target.set_extent(content, viewport);
        self.content = content;
        self.viewport = viewport;
        self.shown = self.shown.clamp(0.0, self.max());
    }

    /// Called from [`crate::App::tick`] for the area keyed `key` (the key
    /// given to [`scroll_area`]): takes the content and viewport heights
    /// from the last layout, brings the focused descendant into view when the
    /// focus moved to another node since the last call, advances the
    /// follower, and asks for another frame while it moves.
    ///
    /// The content's rectangle is the one of the column [`scroll_area`]
    /// wraps it in, whose key is derived from `key` (the state records
    /// nothing); rectangles are relative, so the translation cancels out.
    pub fn follow(&mut self, key: Key, cx: &mut TickCx<'_>) {
        let content = cx.rect_of(derived(key, CONTENT_PART));
        if let (Some(area), Some(content)) = (cx.rect_of(key), content) {
            if (content.h, area.h) != (self.content, self.viewport) {
                self.set_extent(content.h, area.h);
                // The bar is built from the extent: show it with it.
                cx.redraw();
            }
        }
        match cx.focused_within(key) {
            Some((focused, rect)) => {
                if self.focused != Some(focused) {
                    self.focused = Some(focused);
                    if let Some(content) = content {
                        let top = rect.y - content.y;
                        self.scroll_to_show(top, top + rect.h);
                    }
                }
            }
            None => self.focused = None,
        }
        if self.tick(cx.now(), cx.reduced_motion()) {
            cx.redraw();
        }
    }

    /// The most the content scrolls.
    fn max(&self) -> f32 {
        let max = self.content - self.viewport;
        if max.is_finite() {
            max.max(0.0)
        } else {
            0.0
        }
    }

    /// Whether the bar is drawn: the viewport shows less than the whole.
    fn shows_bar(&self) -> bool {
        self.target.can_scroll() && self.viewport / self.content < HIDDEN_FROM
    }
}

/// A key derived from `key` for one part of the area.
pub(crate) fn derived(key: Key, part: &'static str) -> Key {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    Key::indexed(part, hasher.finish())
}

/// A clipped column that shows `content` at the state's offset, with the
/// scroll bar when the content is taller than the viewport. The area is
/// `viewport_height` tall and as wide as its parent gives it, and lights up
/// nothing under the pointer. A scroll over it reaches [`crate::App::event`]
/// as a [`celestina_ui::UiEvent::Scroll`] keyed by the area's wheel catcher,
/// a part whose key is derived from `key` (over an interactive child of the
/// content, keyed by that child), which the app feeds to
/// [`ScrollState::wheel`].
pub fn scroll_area(key: Key, state: &ScrollState, viewport_height: f32, content: View) -> View {
    let mut catcher = wheel_catcher(key, viewport_height);
    // Left and right edges both set: as wide as the area.
    catcher.style.inset.right = LengthPercentageAuto::length(0.0);
    let mut translated = view::col(derived(key, CONTENT_PART))
        .absolute(0.0, -state.offset())
        .still()
        .child(content);
    // Left and right edges both set: the column is as wide as the area.
    translated.style.inset.right = LengthPercentageAuto::length(0.0);
    // A shorter viewport clips with the rows that slide up, not ahead of them.
    let mut area = view::col(key)
        .height(viewport_height)
        .clip()
        .eases_height()
        .child(catcher)
        .child(translated);
    // The containing block of its absolute children: without it taffy
    // resolves their insets against the window, and the content, the
    // wheel catcher and the bar come out as wide as the window.
    area.style.position = taffy::Position::Relative;
    if state.shows_bar() {
        area = area.child(bar(key, state, viewport_height));
    }
    area
}

/// The node that takes the wheel over the whole viewport: an empty text,
/// which paints no glyph and has no box to lift, under the content.
fn wheel_catcher(key: Key, viewport_height: f32) -> View {
    let style = TextStyle {
        size: type_scale::BODY,
        weight: Weight::Regular,
        tabular: false,
        role: Role::TextHi,
    };
    view::text(wheel_key(key), "", style)
        .height(viewport_height)
        .absolute(0.0, 0.0)
        .interactive()
}

/// The key of the wheel catcher of the area keyed `key`.
pub(crate) fn wheel_key(key: Key) -> Key {
    derived(key, WHEEL_PART)
}

/// The bar at the area's right edge: a track as wide as the active step
/// with the handle centred in it, at its thin resting width.
fn bar(key: Key, state: &ScrollState, track: f32) -> View {
    let handle_length = (state.viewport / state.content * track)
        .min(track)
        .max(spacing::XXL);
    let travel = (track - handle_length).max(0.0);
    let at = (state.offset() / state.max()).clamp(0.0, 1.0);
    let handle = view::col(derived(key, HANDLE_PART))
        .size(spacing::XS, handle_length)
        .radius(spacing::XS / 2.0)
        .fill(Role::HairlineControl)
        .still()
        .absolute((spacing::SM - spacing::XS) / 2.0, at * travel);
    let mut bar = view::col(derived(key, BAR_PART))
        .size(spacing::SM, track)
        .absolute(0.0, 0.0)
        .child(handle);
    bar.style.inset.left = LengthPercentageAuto::auto();
    bar.style.inset.right = LengthPercentageAuto::length(0.0);
    bar
}

#[cfg(test)]
mod tests;
