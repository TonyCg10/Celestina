//! The scroll area of an application's window: a clipped column that shows
//! its content at a gliding offset, with a bar beside it when the content
//! is taller than the viewport.
//!
//! The offset glides to its destination ([`celestina_ui::Glide`]): a wheel
//! notch eases there over the wheel step and notches during the glide add up; a
//! touchpad's fingers move it directly and, when they lift while moving, it
//! coasts on and slows down. A reveal (the focus, a search jump) cancels a
//! coast. The bar is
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
    time::{Duration, Instant},
};

use celestina_paint::{Role, TextStyle, Weight};
use celestina_tokens::{spacing, type_scale};
use celestina_ui::{
    scrolling::{reveal_clear, WheelPace},
    view, Glide, Key, Scroll, Velocity, View, GLIDE_MS,
};
use celestina_wayland::InputEvent;
use taffy::LengthPercentageAuto;

use celestina_paint::Rect;

/// How far one wheel notch scrolls an application: three rows (the toolkit's
/// [`celestina_ui::scrolling::WHEEL_STEP`], shared with the shell's lists).
pub use celestina_ui::scrolling::WHEEL_STEP;

/// `ev` with a wheel's notches as whole steps ([`WHEEL_STEP`] each, times
/// the pace of a burst) in place of the compositor's pixels (15 a notch under libinput, which made
/// every application's wheel feel braked); a touchpad's pixels and every
/// other event as they are. The window's and the layers' input go through
/// it before anything reads a scroll, so every [`celestina_ui::UiEvent::Scroll`]
/// of an application carries steps for a wheel.
pub fn in_steps(ev: InputEvent, now: Instant, input: &mut ScrollInput) -> InputEvent {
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
            vertical: notches * WHEEL_STEP * input.wheel.factor(now, notches),
            notches,
        },
        ev => ev,
    }
}

/// What the window saw of the pointer's scrolls, for the areas' ticks:
/// whether the last scroll came from a touchpad, and its lifts.
#[derive(Clone, Debug, Default)]
pub struct ScrollInput {
    gesture: ScrollGesture,
    velocity: Velocity,
    wheel: WheelPace,
}

/// What [`ScrollState::follow`] reads of a tick: the application's
/// `TickCx` implements it (it lives in `celestina-app`, above this crate).
pub trait Follow {
    /// The time of the frame being built.
    fn now(&self) -> Instant;
    /// The person asked for reduced motion.
    fn reduced_motion(&self) -> bool;
    /// How long a wheel notch glides at the person's animation speed.
    fn wheel_glide(&self) -> Duration {
        Duration::from_secs_f32(GLIDE_MS / 1000.0)
    }
    /// How far the person's scroll edge reaches into the area.
    fn edge_reach(&self) -> f32 {
        0.0
    }
    /// The rectangle the last layout gave the node keyed `key`.
    fn rect_of(&self, key: Key) -> Option<Rect>;
    /// The focused node and its rectangle, when it is inside `key`.
    fn focused_within(&self, key: Key) -> Option<(Key, Rect)>;
    /// The window's last scroll gesture.
    fn scroll_gesture(&self) -> ScrollGesture;
    /// Asks for another frame after this one.
    fn redraw(&mut self);
}

/// A snapshot of [`ScrollInput`] a tick reads.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollGesture {
    /// The last scroll came from a touchpad (no wheel notches): its stop is
    /// a lift.
    pub touch: bool,
    /// How many touchpad deltas (no wheel notches) the window saw: a
    /// scroll fed while it moves came from the fingers, any other from a
    /// wheel or the app.
    pub touches: u64,
    /// How many times the fingers lifted after a touchpad scroll.
    pub lifts: u64,
    /// The lift count when the last touchpad delta arrived: a later lift
    /// ends that scroll.
    pub lifts_at_touch: u64,
    /// The speed of the last lift, in px per ms.
    pub lift_velocity: f32,
}

impl ScrollInput {
    /// Notes a pointer event at `now`; true when a lift needs a frame to
    /// start its coast.
    pub fn record(&mut self, ev: &InputEvent, now: Instant) -> bool {
        match *ev {
            InputEvent::Axis {
                vertical, notches, ..
            } => {
                self.gesture.touch = notches == 0.0;
                if self.gesture.touch {
                    self.velocity.push(now, vertical);
                    self.gesture.touches += 1;
                    self.gesture.lifts_at_touch = self.gesture.lifts;
                } else {
                    self.velocity.clear();
                }
                false
            }
            InputEvent::AxisStop { .. } if self.gesture.touch => {
                self.gesture.lift_velocity = self.velocity.take(now);
                self.gesture.lifts += 1;
                true
            }
            _ => false,
        }
    }

    pub fn gesture(&self) -> ScrollGesture {
        self.gesture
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

/// How far an area is scrolled, and the glide that moves it there.
///
/// Feed it the wheel ([`ScrollState::wheel`]), call [`ScrollState::follow`]
/// from the app's `tick` and build the area with [`scroll_area`].
#[derive(Clone, Debug, Default)]
pub struct ScrollState {
    /// The destination: the wheel and the focus move it.
    target: Scroll,
    /// The offset shown, following `target`.
    shown: f32,
    /// The content and viewport heights of the last layout.
    content: f32,
    viewport: f32,
    /// [`Follow::edge_reach`] as the last follow gave it.
    reach: f32,
    /// How `shown` moves to `target`.
    glide: Glide,
    /// The wheel moved `target` since the last tick.
    moved: bool,
    /// The last scroll of this area came from a touchpad: a lift coasts it.
    touched: bool,
    /// The window's lift count this area has seen.
    lifts: u64,
    /// The window's touchpad delta count this area has seen.
    touches: u64,
    /// The time of the last tick: a notch during a glide restarts the ease
    /// from there, so a wheel turning every frame still moves.
    last_tick: Option<Instant>,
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
        let moved = self.target.wheel(dy);
        self.moved |= moved;
        moved
    }

    /// Advances the glide to `now`; true while it is still moving, so
    /// another frame is due. A wheel fed since the last tick starts an ease
    /// from the offset shown. With `reduced_motion` the offset jumps to its
    /// destination. The first tick of an ease from rest starts its clock and
    /// does not move yet; a notch during a glide eases on from the last tick.
    pub fn tick(&mut self, now: Instant, reduced_motion: bool) -> bool {
        if std::mem::take(&mut self.moved) {
            let since = self.last_tick.filter(|_| self.glide.is_moving());
            self.glide = Glide::ease_since(self.shown, since);
        }
        let (shown, again) = self.glide.step(&mut self.target, now, reduced_motion);
        self.shown = shown;
        self.last_tick = Some(now);
        again
    }

    /// Reads the window's scroll `gesture` before a tick: a touchpad's
    /// scroll shows at once, and a lift after it coasts.
    fn take_gesture(&mut self, gesture: ScrollGesture) {
        // Fingers moved this area only if the last scroll was the touchpad's
        // and it came since this area's last look; a wheel, or the app,
        // eases even after the touchpad scrolled another area.
        let touch = gesture.touch && gesture.touches != self.touches;
        self.touches = gesture.touches;
        if self.moved && touch {
            self.moved = false;
            self.glide = Glide::Rest;
            self.shown = self.target.offset();
            self.touched = true;
            self.lifts = gesture.lifts_at_touch;
        } else if self.moved {
            self.touched = false;
        }
        if self.touched && gesture.lifts != self.lifts {
            self.touched = false;
            self.lifts = gesture.lifts;
            self.glide = Glide::coast(gesture.lift_velocity);
        }
    }

    /// The offset shown, in logical px down the content.
    pub fn offset(&self) -> f32 {
        self.shown
    }

    /// Moves the destination the least that brings the span from `top` to
    /// `bottom` (content coordinates) into the viewport; a span taller than
    /// the viewport shows its top. It eases like a wheel notch, and stops a
    /// coast first, so the two never pull against each other.
    pub fn scroll_to_show(&mut self, top: f32, bottom: f32) {
        if !(top.is_finite() && bottom.is_finite()) {
            return;
        }
        let current = self.target.offset();
        let wanted = reveal_clear(current, top, bottom - top, self.viewport, self.reach);
        if wanted != current {
            self.reveal(wanted - current);
        }
    }

    #[cfg(test)]
    fn set_reach(&mut self, reach: f32) {
        self.reach = reach;
    }

    /// Moves the destination to the end of the content as the last layout
    /// measured it. It eases like [`Self::scroll_to_show`].
    pub fn scroll_to_end(&mut self) {
        let current = self.target.offset();
        let end = self.max();
        if end != current {
            self.reveal(end - current);
        }
    }

    fn reveal(&mut self, dy: f32) {
        self.target.wheel(dy);
        self.touched = false;
        self.glide = Glide::ease(self.shown);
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

    /// Called from the app's `tick` for the area keyed `key` (the key
    /// given to [`scroll_area`]): takes the content and viewport heights
    /// from the last layout, brings the focused descendant into view when the
    /// focus moved to another node since the last call, advances the
    /// follower, and asks for another frame while it moves.
    ///
    /// The content's rectangle is the one of the column [`scroll_area`]
    /// wraps it in, whose key is derived from `key` (the state records
    /// nothing); rectangles are relative, so the translation cancels out.
    pub fn follow(&mut self, key: Key, cx: &mut impl Follow) {
        let content = cx.rect_of(derived(key, CONTENT_PART));
        if let (Some(area), Some(content)) = (cx.rect_of(key), content) {
            if (content.h, area.h) != (self.content, self.viewport) {
                self.set_extent(content.h, area.h);
                // The bar is built from the extent: show it with it.
                cx.redraw();
            }
        }
        self.reach = cx.edge_reach();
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
        self.target.set_glide(cx.wheel_glide());
        self.take_gesture(cx.scroll_gesture());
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
pub fn derived(key: Key, part: &'static str) -> Key {
    let mut hasher = DefaultHasher::new();
    key.hash(&mut hasher);
    Key::indexed(part, hasher.finish())
}

/// A clipped column that shows `content` at the state's offset, with the
/// scroll bar when the content is taller than the viewport. The area is
/// `viewport_height` tall and as wide as its parent gives it, and lights up
/// nothing under the pointer. A scroll over it reaches the app's `event`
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
        .carries()
        .scroll_edges(state.offset(), state.max() - state.offset())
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
    // As wide as its parent, whatever the parent's centring: its content is
    // absolute, so a shrink-to-fit width would be 0 (PIR-3).
    area.style.size.width = taffy::Dimension::percent(1.0);
    area.style.align_self = Some(taffy::AlignItems::STRETCH);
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

/// The key of the wheel catcher of the area keyed `key`: a
/// `UiEvent::Scroll` an app sees with it belongs to that area.
pub fn wheel_key(key: Key) -> Key {
    derived(key, WHEEL_PART)
}

// The bar's fixed geometry: no density moves it.
// style: allow the track's width, the active step
const TRACK_W: f32 = spacing::SM;
// style: allow the handle's resting width
const HANDLE_W: f32 = spacing::XS;
// style: allow the shortest handle
const HANDLE_MIN: f32 = spacing::XXL;

/// The bar at the area's right edge: a track as wide as the active step
/// with the handle centred in it, at its thin resting width.
fn bar(key: Key, state: &ScrollState, track: f32) -> View {
    let handle_length = (state.viewport / state.content * track)
        .min(track)
        .max(HANDLE_MIN);
    let travel = (track - handle_length).max(0.0);
    let at = (state.offset() / state.max()).clamp(0.0, 1.0);
    let handle = view::col(derived(key, HANDLE_PART))
        .size(HANDLE_W, handle_length)
        .radius(HANDLE_W / 2.0)
        .fill(Role::HairlineControl)
        .still()
        .absolute((TRACK_W - HANDLE_W) / 2.0, at * travel);
    let mut bar = view::col(derived(key, BAR_PART))
        .size(TRACK_W, track)
        .absolute(0.0, 0.0)
        .child(handle);
    bar.style.inset.left = LengthPercentageAuto::auto();
    bar.style.inset.right = LengthPercentageAuto::length(0.0);
    bar
}

#[cfg(test)]
mod tests;
