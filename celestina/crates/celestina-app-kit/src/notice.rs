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
//! A notice has a tree of its own, as the dialog has. Without an action the
//! host never feeds it input: nothing of it is interactive or focusable, and
//! the pointer passes through to what lies under it. With a [`NoticeAction`]
//! (the preview's "Acciones": an undo after a change) the capsule ends in a
//! text button: the host feeds the notice's tree the pointer over that button
//! and, once Tab reached it, the keys; hovering or focusing it holds the
//! notice's time, and it goes when the action fires. It is the last thing the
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
use celestina_tokens::{border, control, icon, motion::NOTICE_DURATION_MS, size, spacing};
use celestina_ui::{
    blur_reach, fit_end, view, DrawPart, DrawShape, Ink, Interaction, Key, Tree, UiEvent, View,
    SWAP, SWAP_IN, SWAP_SHARPEN,
};
use celestina_wayland::InputEvent;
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

/// The text button at the end of a notice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoticeAction {
    /// What it says, already in the product's language.
    pub label: String,
    /// What the app is told when it fires (`UiEvent::NoticeAction`).
    pub id: u32,
}

/// The action button's height: the preview's `.notice .bt{height:26px}`.
/// Token candidate: none names it.
const ACTION_HEIGHT: f32 = 26.0;
/// Its horizontal padding, the preview's `padding:0 12px`.
const ACTION_PADDING: f32 = 12.0;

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

/// The capsule's action button.
pub fn action_key() -> Key {
    Key::named("app-notice-action")
}

/// How the action button looks at one instant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct ActionLook {
    hovered: bool,
    pressed: bool,
}

/// The capsule button of the preview's `.bt`: a plate and a hairline that
/// follow the pointer, the label in semibold ink, a focus ring outside.
fn action_view(action: &NoticeAction, look: ActionLook, theme: &Theme) -> View {
    let round = ACTION_HEIGHT / 2.0;
    let hover = f32::from(u8::from(look.hovered));
    let plate = if look.pressed {
        Role::ControlPressed
    } else if look.hovered {
        Role::ControlHover
    } else {
        Role::ControlFill
    };
    let parts = vec![
        DrawPart {
            shape: DrawShape::Plate { radius: round },
            ink: Ink::of(plate),
        },
        DrawPart {
            shape: DrawShape::Rim {
                radius: round,
                width: border::HAIRLINE,
            },
            ink: Ink::mixed(Role::HairlineControl, Role::HairlineControlHover, hover)
                .alpha(if look.pressed { 0.0 } else { 1.0 }),
        },
    ];
    let mut node = view::draw(action_key(), parts)
        .padding_xy(ACTION_PADDING, 0.0)
        .radius(round)
        .height(ACTION_HEIGHT)
        .ring_outside(border::FOCUS)
        .child(view::text(
            Key::named("app-notice-action-label"),
            &action.label,
            TextStyle {
                size: theme.type_scale.row_secondary,
                weight: Weight::Semibold,
                tabular: false,
                role: Role::TextHi,
            },
        ))
        .interactive()
        .focusable();
    node.style.align_items = AlignItems::CENTER;
    node.style.justify_content = JustifyContent::CENTER;
    node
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
    notice_root_with(
        notice,
        None,
        ActionLook::default(),
        size,
        theme,
        per_glyph,
        area,
    )
}

/// [`notice_root`] with the action button after the text when `action` is
/// given: the capsule's right padding shrinks to the small spacing, as the
/// preview's `.notice:has(.bt)`.
fn notice_root_with(
    notice: &Notice,
    action: Option<&NoticeAction>,
    look: ActionLook,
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
    let body = theme.type_scale.body;
    // The button is as wide as its label's glyphs, taken as wide as the type
    // is tall (more than any is), and its padding and gap.
    let action_room = action.map_or(0.0, |action| {
        action.label.chars().count() as f32 * theme.type_scale.row_secondary
            + 2.0 * ACTION_PADDING
            + spacing::SM
    });
    let end_pad = if action.is_some() {
        spacing::SM
    } else {
        spacing::LG
    };
    let text_room = (room - spacing::MD - end_pad - icon::SM - spacing::SM - action_room).max(0.0);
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
    if let Some(action) = action {
        capsule = capsule.child(action_view(action, look, theme));
    }
    capsule.style.align_items = AlignItems::CENTER;
    capsule.style.padding.left = LengthPercentage::length(spacing::MD);
    capsule.style.padding.right = LengthPercentage::length(end_pad);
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

/// What a pointer event meant to the action button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NoticePointer {
    /// The event is the button's: the window's content does not see it.
    pub over: bool,
    /// The button was clicked: its action's id.
    pub fired: Option<u32>,
    /// The button's look changed.
    pub changed: bool,
}

/// What a pointer event beside the action button meant to the capsule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeClick {
    /// Not the capsule's.
    Not,
    /// The capsule spent the event.
    Held,
    /// A left click ended on the capsule.
    Closes,
}

/// What a key meant to the action button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoticeKey {
    /// The button does not have the focus: the key is not the notice's.
    Passed,
    /// The button spent the key.
    Taken,
    /// The key takes the focus off the button.
    Left,
    /// The key fired the button: its action's id.
    Fired(u32),
}

const KEY_TAB: u32 = 0xff09;
const KEY_ISO_LEFT_TAB: u32 = 0xfe20;
const KEY_ESCAPE: u32 = 0xff1b;
const KEY_RETURN: u32 = 0xff0d;
const KEY_KP_ENTER: u32 = 0xff8d;
const KEY_SPACE: u32 = 0x20;

/// A Tab press, which makes the focus ring show.
fn tab_press() -> InputEvent {
    InputEvent::Key {
        keysym: KEY_TAB,
        code: 0,
        utf8: None,
        modifiers: celestina_wayland::Modifiers::default(),
        pressed: true,
        serial: 0,
    }
}

/// The notice showing, its tree and the frame it first appeared in.
pub struct NoticeLayer {
    notice: Notice,
    action: Option<NoticeAction>,
    appeared: Instant,
    /// When the pointer or the focus came to the action, while one holds the
    /// notice's time.
    held_since: Option<Instant>,
    /// The pointer and keyboard state of the action button.
    interaction: Interaction,
    /// A left press on the capsule, beside its action, not yet released.
    capsule_pressed: bool,
    /// The node of the window's content that had the focus when Tab came to
    /// the action, which gets it back.
    return_to: Option<Key>,
    /// Tab already took the focus to the action once: the next Tab goes on
    /// through the window's content.
    entered: bool,
    /// The width of one glyph of the text, measured by the first layout.
    per_glyph: Option<f32>,
    pub tree: Tree,
}

impl NoticeLayer {
    /// A notice that appears at `now`.
    pub fn new(notice: Notice, now: Instant, reduced_motion: bool, theme: &Theme) -> NoticeLayer {
        NoticeLayer {
            notice,
            action: None,
            appeared: now,
            held_since: None,
            interaction: Interaction::new(),
            capsule_pressed: false,
            return_to: None,
            entered: false,
            per_glyph: None,
            tree: Tree::new(reduced_motion, theme),
        }
    }

    /// The same notice ending in `action`, when there is one.
    pub fn with_action(mut self, action: Option<NoticeAction>) -> NoticeLayer {
        self.action = action;
        self
    }

    pub fn notice(&self) -> &Notice {
        &self.notice
    }

    /// The action button, if the notice has one.
    pub fn action(&self) -> Option<&NoticeAction> {
        self.action.as_ref()
    }

    fn action_node(&self) -> Option<celestina_ui::NodeId> {
        self.tree.node_by_key(action_key())
    }

    fn action_look(&self) -> ActionLook {
        let node = self.action_node();
        let highlight = self.tree.highlight();
        ActionLook {
            hovered: node.is_some() && highlight.hovered == node,
            pressed: node.is_some() && highlight.pressed == node,
        }
    }

    /// Whether the keyboard focus is on the action button.
    pub fn focused(&self) -> bool {
        self.action_node()
            .is_some_and(|node| self.tree.highlight().focused == Some(node))
    }

    /// Holds the notice's time while the pointer is over its action or the
    /// focus is on it, and gives back the time held when both leave.
    fn sync_hold(&mut self, now: Instant) {
        let held = self.action_look().hovered || self.focused();
        match (held, self.held_since) {
            (true, None) => self.held_since = Some(now),
            (false, Some(since)) => {
                if self.hold_counts(since) {
                    self.appeared += now.saturating_duration_since(since);
                }
                self.held_since = None;
            }
            _ => {}
        }
    }

    /// Whether a hold that began at `since` stopped the notice's time: one
    /// that came after the notice had started to go does not freeze its fade.
    fn hold_counts(&self, since: Instant) -> bool {
        since.saturating_duration_since(self.appeared)
            < Duration::from_millis(u64::from(NOTICE_DURATION_MS))
    }

    /// Feeds the action button a pointer event. `over` says the event is the
    /// button's (a press or a release on it, or the release of a press that
    /// began there), so the window's content must not see it.
    pub fn pointer(&mut self, ev: &InputEvent, now: Instant) -> NoticePointer {
        if self.action.is_none() {
            return NoticePointer::default();
        }
        let before = self.tree.highlight();
        let events = self.interaction.pointer(&mut self.tree, ev, now);
        self.sync_hold(now);
        let at = match *ev {
            InputEvent::PointerPress { x, y, .. } | InputEvent::PointerRelease { x, y, .. } => {
                Some((x, y))
            }
            _ => None,
        };
        let on_button = at.is_some_and(|(x, y)| {
            self.action_node()
                .is_some_and(|node| self.tree.rect(node).contains(x, y))
        });
        let fired = events
            .iter()
            .any(|event| *event == UiEvent::Click(action_key()))
            .then(|| self.action.as_ref().map(|action| action.id))
            .flatten();
        NoticePointer {
            // A release is the button's only when its press was.
            over: match *ev {
                InputEvent::PointerRelease { .. } => before.pressed.is_some(),
                _ => on_button,
            },
            fired,
            changed: fired.is_some() || self.tree.highlight() != before,
        }
    }

    fn on(&self, key: Key, x: f32, y: f32) -> bool {
        self.tree
            .node_by_key(key)
            .is_some_and(|node| self.tree.rect(node).contains(x, y))
    }

    /// Whether the pointer at (`x`, `y`) is the notice's: on its action, or
    /// anywhere on the capsule when a click `closes` it.
    pub fn over(&self, x: f32, y: f32, closes: bool) -> bool {
        (self.action.is_some() && self.on(action_key(), x, y))
            || (closes && self.on(capsule_key(), x, y))
    }

    /// Follows a left click on the capsule, for the app that closes its
    /// notices so; [`NoticeLayer::pointer`] sees the event first.
    pub fn clicked(&mut self, ev: &InputEvent) -> NoticeClick {
        const LEFT: u32 = 0x110;
        match *ev {
            InputEvent::PointerPress { x, y, button, .. }
                if button == LEFT && self.on(capsule_key(), x, y) =>
            {
                self.capsule_pressed = true;
                NoticeClick::Held
            }
            InputEvent::PointerRelease { x, y, button, .. }
                if button == LEFT && self.capsule_pressed =>
            {
                self.capsule_pressed = false;
                if self.on(capsule_key(), x, y) {
                    NoticeClick::Closes
                } else {
                    NoticeClick::Held
                }
            }
            _ => NoticeClick::Not,
        }
    }

    /// Moves the keyboard focus onto the action button, remembering
    /// `return_to`, the node of the window's content that had it. `false`
    /// when the notice has no action or its tree does not show one yet.
    pub fn focus(&mut self, return_to: Option<Key>, now: Instant) -> bool {
        if self.action.is_none() || self.entered {
            return false;
        }
        self.interaction.note_key(&mut self.tree, &tab_press());
        if !self.interaction.focus_key(&mut self.tree, action_key()) {
            return false;
        }
        self.return_to = return_to;
        self.entered = true;
        self.sync_hold(now);
        true
    }

    /// Takes the keyboard focus off the action button; the node of the
    /// window's content that had it before, to give it back.
    pub fn blur(&mut self, now: Instant) -> Option<Key> {
        self.interaction.key(&mut self.tree, &InputEvent::FocusLost);
        self.sync_hold(now);
        self.return_to.take()
    }

    /// A key while the action button has the focus. Tab, Shift+Tab and
    /// Escape leave it, Enter and Space fire it, and every other key is
    /// spent here. `Passed` when the button does not have the focus.
    pub fn key(&mut self, ev: &InputEvent) -> NoticeKey {
        if !self.focused() {
            return NoticeKey::Passed;
        }
        match *ev {
            InputEvent::Key {
                keysym,
                pressed: true,
                ..
            } => match keysym {
                KEY_TAB | KEY_ISO_LEFT_TAB | KEY_ESCAPE => NoticeKey::Left,
                KEY_RETURN | KEY_KP_ENTER | KEY_SPACE => self
                    .action
                    .as_ref()
                    .map_or(NoticeKey::Taken, |action| NoticeKey::Fired(action.id)),
                _ => NoticeKey::Taken,
            },
            InputEvent::Key { .. }
            | InputEvent::KeyRepeat { .. }
            | InputEvent::CommitText(_)
            | InputEvent::Preedit { .. }
            | InputEvent::Paste(_) => NoticeKey::Taken,
            _ => NoticeKey::Passed,
        }
    }

    /// The width of one glyph of the text, once a layout measured it.
    pub fn per_glyph(&self) -> Option<f32> {
        self.per_glyph
    }

    /// Applies the layer for a window of logical `size`, in `area` when the
    /// app places its notices ([`notice_root`]).
    pub fn apply(&mut self, size: (f32, f32), theme: &Theme, area: Option<Rect>, now: Instant) {
        let root = notice_root_with(
            &self.notice,
            self.action.as_ref(),
            self.action_look(),
            size,
            theme,
            self.per_glyph,
            area,
        );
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
        // Time stands still while the action holds it.
        let now = self
            .held_since
            .filter(|&since| self.hold_counts(since))
            .map_or(now, |since| since.min(now));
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
        if self.held_since.is_some_and(|since| self.hold_counts(since)) {
            return None;
        }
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
