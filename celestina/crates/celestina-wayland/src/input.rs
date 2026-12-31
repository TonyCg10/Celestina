//! Input events the runtime delivers to a shell, in logical pixels of the
//! surface that received them.
#![forbid(unsafe_code)]

use std::{fmt, time::Instant};

use smithay_client_toolkit::{
    reexports::client::protocol::wl_pointer,
    seat::{
        keyboard::{KeyEvent, Modifiers as SctkModifiers},
        pointer::{AxisScroll, PointerEventKind},
    },
};

use crate::ids::{CloseReason, PopupId, WindowState};
#[cfg(feature = "gl")]
use crate::{geometry::Rect, ids::SurfaceId};

/// The modifier keys held while a key event happened, from xkb's effective
/// state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub logo: bool,
    /// Caps Lock is latched (xkb's `Lock` modifier), so a person typing a
    /// password can be told before the attempt fails.
    pub caps_lock: bool,
}

impl From<&SctkModifiers> for Modifiers {
    fn from(modifiers: &SctkModifiers) -> Self {
        Self {
            ctrl: modifiers.ctrl,
            alt: modifiers.alt,
            shift: modifiers.shift,
            logo: modifiers.logo,
            caps_lock: modifiers.caps_lock,
        }
    }
}

/// The cursor a shell asks for while the pointer is over its surface, sent
/// through `wp_cursor_shape_v1` when the compositor offers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Default,
    Pointer,
    Text,
    Grab,
    Grabbing,
    Crosshair,
    Move,
    EwResize,
    NsResize,
    NotAllowed,
}

/// What a drop does with what it carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropAction {
    Copy,
    Move,
}

/// One input event on one surface.
///
/// `Debug` is written by hand: a key press, the input method's text and the
/// clipboard's text can be a password (in the session lock a key event is
/// always what a person types), and the runtime logs an event it cannot
/// deliver, so the variants that can carry typed text print `<redacted>` in
/// their place, however the event is formatted (`?ev`, `{ev:?}`, `{ev:#?}`).
/// See the `Debug` impl below.
#[derive(Clone, PartialEq)]
pub enum InputEvent {
    PointerMotion {
        x: f32,
        y: f32,
    },
    PointerPress {
        x: f32,
        y: f32,
        button: u32,
        /// The serial of the press: the grab serial of a popup it opens.
        serial: u32,
    },
    PointerRelease {
        x: f32,
        y: f32,
        button: u32,
        serial: u32,
    },
    PointerLeave,
    /// A scroll, in logical pixels per event, at the pointer position.
    Axis {
        x: f32,
        y: f32,
        horizontal: f32,
        vertical: f32,
        /// The wheel notches of the vertical scroll, signed as `vertical`
        /// (a high-resolution wheel reports fractions); 0 for a touchpad or
        /// any other continuous source, whose pixels are the whole story. A
        /// notch's pixels are the compositor's (15 under libinput), not a
        /// step of the suite's.
        notches: f32,
    },
    /// The fingers left the touchpad after a scroll (`wl_pointer.axis_stop`):
    /// a list may coast on from here.
    AxisStop {
        x: f32,
        y: f32,
    },
    Key {
        keysym: u32,
        /// The evdev keycode (`wl_keyboard.key` value; sctk's `raw_code` is
        /// already without the +8 xkb offset). Never shown by `Debug`.
        code: u32,
        utf8: Option<String>,
        modifiers: Modifiers,
        pressed: bool,
        serial: u32,
    },
    /// A held key repeating: the toolkit repeats it at the compositor's delay
    /// and rate while it stays down, with the serial of its press. Only code
    /// that wants repeats (a text field, a slider, a list's cursor) matches
    /// it, so a key that acts on its press acts once.
    KeyRepeat {
        keysym: u32,
        /// The evdev keycode, as on [`InputEvent::Key`].
        code: u32,
        utf8: Option<String>,
        modifiers: Modifiers,
        serial: u32,
    },
    /// The modifier state changed with no key event behind it (the
    /// compositor reports it when the keyboard enters a surface, and when a
    /// lock key latches). Delivered to the surface holding the keyboard focus
    /// by the lock profile only.
    Modifiers(Modifiers),
    /// The keyboard entered this surface, with the serial of the
    /// `wl_keyboard.enter` and the moment the runtime handled it (a
    /// monotonic clock). A key whose press carries an older serial began
    /// before the enter.
    FocusEnter {
        serial: u32,
        at: Instant,
    },
    /// The keyboard left this surface (not for a move into its own popup).
    FocusLost,
    /// Popup `id` of this surface is gone; `reason` says why (a
    /// compositor dismissal is a click outside the client).
    PopupClosed {
        id: PopupId,
        reason: CloseReason,
    },
    /// The input method's composition in progress, to show at the cursor in
    /// place of the previous one, with the caret at byte `cursor` of `text`
    /// (a character boundary); empty text ends the composition. Only while
    /// the surface asked for text input (`SurfaceCtl::set_text_input_enabled`).
    Preedit {
        text: String,
        cursor: usize,
    },
    /// The input method's final text, replacing the composition (if any).
    CommitText(String),
    /// The clipboard's text, read for `SurfaceCtl::request_paste`.
    Paste(String),
    /// The compositor asked the window to close. Nothing closes by itself.
    CloseRequested,
    /// The window's states changed.
    WindowState(WindowState),
    /// The drag this surface started (`SurfaceCtl::start_drag`) is over.
    /// `dropped`: a target took the drop. A target that cancels after the
    /// drop (kitty sends no `finish`) still counts as a drop and a normal
    /// end; a drag let go over nothing, or stopped with Escape, is not.
    /// `action`: what the drop did, as the compositor chose it last (`None`
    /// when it named none or nothing was dropped); a `Move` makes the origin
    /// delete what it offered.
    DragEnded {
        dropped: bool,
        action: Option<DropAction>,
    },
    /// A drag offering the type this surface takes
    /// (`SurfaceCtl::set_drop_mime`) entered it or moved over it, at
    /// (`x`, `y`) logical px of the surface; `action`, what a drop now
    /// would do (`None` until known).
    DropMotion {
        x: f32,
        y: f32,
        action: Option<DropAction>,
    },
    /// That drag left the surface, or was let go on it (the drop then
    /// follows as `Dropped` once it is read).
    DropLeave,
    /// The bytes dropped at (`x`, `y`), exactly as the source wrote them,
    /// within the drop's bound and deadline; a copy unless the surface
    /// takes moves (`SurfaceCtl::set_drop_accepts_moves`).
    Dropped {
        x: f32,
        y: f32,
        bytes: Vec<u8>,
        action: DropAction,
    },
    /// The clipboard's bytes of `mime`, read for
    /// `SurfaceCtl::request_paste_typed`.
    PasteTyped {
        mime: String,
        bytes: Vec<u8>,
    },
    /// The compositor closed this layer surface (its output went away, or it
    /// chose to); the surface is destroyed right after this event. Layer
    /// surfaces only.
    LayerClosed,
    /// The `xdg_activation` token asked for with
    /// `SurfaceCtl::request_launch_token`, under the id it returned; `None`
    /// when the compositor has no `xdg_activation_v1`. Never arrives on a
    /// surface destroyed before the compositor answered.
    LaunchToken {
        id: u64,
        token: Option<String>,
    },
}

/// A stand-in that prints as `<redacted>` wherever typed text would be.
struct Redacted;

impl fmt::Debug for Redacted {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

impl InputEvent {
    /// The event with its point moved by `by`: a panel's event in the
    /// coordinates of the surface it is a panel of. One without a point is
    /// unchanged.
    #[must_use]
    pub fn moved(mut self, by: (f32, f32)) -> InputEvent {
        if let InputEvent::PointerMotion { x, y }
        | InputEvent::PointerPress { x, y, .. }
        | InputEvent::PointerRelease { x, y, .. }
        | InputEvent::Axis { x, y, .. }
        | InputEvent::AxisStop { x, y }
        | InputEvent::DropMotion { x, y, .. }
        | InputEvent::Dropped { x, y, .. } = &mut self
        {
            *x += by.0;
            *y += by.1;
        }
        self
    }
}

/// Whether a key press can name a typed character: its text has one that is
/// not a control character, or its keysym is outside the function, cursor,
/// modifier and function-key ranges (keypad digits and operators included in
/// "can name"). The keysym of a letter is the letter, so it is redacted with
/// the text; Return, Escape, Backspace, the arrows and the like stay
/// readable in a log.
fn names_a_character(keysym: u32, utf8: Option<&str>) -> bool {
    let text = utf8.is_some_and(|s| s.chars().any(|c| !c.is_control()));
    let function_key = (0xff00..=0xffff).contains(&keysym) && !(0xffaa..=0xffbd).contains(&keysym);
    text || !function_key
}

impl fmt::Debug for InputEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            InputEvent::PointerMotion { x, y } => f
                .debug_struct("PointerMotion")
                .field("x", x)
                .field("y", y)
                .finish(),
            InputEvent::PointerPress {
                x,
                y,
                button,
                serial,
            } => f
                .debug_struct("PointerPress")
                .field("x", x)
                .field("y", y)
                .field("button", button)
                .field("serial", serial)
                .finish(),
            InputEvent::PointerRelease {
                x,
                y,
                button,
                serial,
            } => f
                .debug_struct("PointerRelease")
                .field("x", x)
                .field("y", y)
                .field("button", button)
                .field("serial", serial)
                .finish(),
            InputEvent::PointerLeave => f.write_str("PointerLeave"),
            InputEvent::AxisStop { x, y } => f
                .debug_struct("AxisStop")
                .field("x", x)
                .field("y", y)
                .finish(),
            InputEvent::Axis {
                x,
                y,
                horizontal,
                vertical,
                notches,
            } => f
                .debug_struct("Axis")
                .field("x", x)
                .field("y", y)
                .field("horizontal", horizontal)
                .field("vertical", vertical)
                .field("notches", notches)
                .finish(),
            InputEvent::Key {
                keysym,
                code: _,
                utf8,
                modifiers,
                pressed,
                serial,
            } => debug_key(f, "Key", *keysym, utf8, modifiers, Some(pressed), serial),
            InputEvent::KeyRepeat {
                keysym,
                code: _,
                utf8,
                modifiers,
                serial,
            } => debug_key(f, "KeyRepeat", *keysym, utf8, modifiers, None, serial),
            InputEvent::Modifiers(modifiers) => {
                f.debug_tuple("Modifiers").field(modifiers).finish()
            }
            InputEvent::FocusEnter { serial, at } => f
                .debug_struct("FocusEnter")
                .field("serial", serial)
                .field("at", at)
                .finish(),
            InputEvent::FocusLost => f.write_str("FocusLost"),
            InputEvent::PopupClosed { id, reason } => f
                .debug_struct("PopupClosed")
                .field("id", id)
                .field("reason", reason)
                .finish(),
            // The cursor is a byte offset into the text: its length.
            InputEvent::Preedit { .. } => f
                .debug_struct("Preedit")
                .field("text", &Redacted)
                .field("cursor", &Redacted)
                .finish(),
            InputEvent::CommitText(_) => f.debug_tuple("CommitText").field(&Redacted).finish(),
            InputEvent::Paste(_) => f.debug_tuple("Paste").field(&Redacted).finish(),
            InputEvent::CloseRequested => f.write_str("CloseRequested"),
            InputEvent::WindowState(state) => f.debug_tuple("WindowState").field(state).finish(),
            InputEvent::LayerClosed => f.write_str("LayerClosed"),
            // A token lets whoever holds it take the focus: kept out of logs.
            InputEvent::LaunchToken { id, token } => f
                .debug_struct("LaunchToken")
                .field("id", id)
                .field("token", &token.as_ref().map(|_| Redacted))
                .finish(),
            InputEvent::DragEnded { dropped, action } => f
                .debug_struct("DragEnded")
                .field("dropped", dropped)
                .field("action", action)
                .finish(),
            InputEvent::DropMotion { x, y, action } => f
                .debug_struct("DropMotion")
                .field("x", x)
                .field("y", y)
                .field("action", action)
                .finish(),
            InputEvent::DropLeave => f.write_str("DropLeave"),
            // Dropped paths name the user's files: their length only.
            InputEvent::Dropped {
                x,
                y,
                bytes,
                action,
            } => f
                .debug_struct("Dropped")
                .field("x", x)
                .field("y", y)
                .field("bytes", &bytes.len())
                .field("action", action)
                .finish(),
            InputEvent::PasteTyped { mime, bytes } => f
                .debug_struct("PasteTyped")
                .field("mime", mime)
                .field("bytes", &bytes.len())
                .finish(),
        }
    }
}

/// The key event of a keyboard handler, in the toolkit's own type.
pub(crate) fn key_input(
    event: KeyEvent,
    modifiers: Modifiers,
    pressed: bool,
    serial: u32,
) -> InputEvent {
    InputEvent::Key {
        keysym: event.keysym.raw(),
        code: event.raw_code,
        utf8: event.utf8,
        modifiers,
        pressed,
        serial,
    }
}

/// A key event's `Debug`: the keysym only when it names no character, and
/// never the text, not even whether the key produced any.
fn debug_key(
    f: &mut fmt::Formatter<'_>,
    name: &str,
    keysym: u32,
    utf8: &Option<String>,
    modifiers: &Modifiers,
    pressed: Option<&bool>,
    serial: &u32,
) -> fmt::Result {
    let mut key = f.debug_struct(name);
    if names_a_character(keysym, utf8.as_deref()) {
        key.field("keysym", &Redacted);
    } else {
        key.field("keysym", &keysym);
    }
    key.field("utf8", &Redacted).field("modifiers", modifiers);
    if let Some(pressed) = pressed {
        key.field("pressed", pressed);
    }
    key.field("serial", serial).finish()
}

/// The repeat event of a held key, in the toolkit's own type; `serial` is the
/// one of the key's press.
pub(crate) fn key_repeat_input(event: KeyEvent, modifiers: Modifiers, serial: u32) -> InputEvent {
    InputEvent::KeyRepeat {
        keysym: event.keysym.raw(),
        code: event.raw_code,
        utf8: event.utf8,
        modifiers,
        serial,
    }
}

/// The input event of a pointer event at `position` (logical px of its
/// surface); a vertical stop with no movement is an [`InputEvent::AxisStop`];
/// `None` for any other axis event that carries no movement (source and
/// discrete-only events).
pub(crate) fn pointer_input(kind: &PointerEventKind, position: (f64, f64)) -> Option<InputEvent> {
    let (x, y) = (position.0 as f32, position.1 as f32);
    Some(match *kind {
        PointerEventKind::Enter { .. } | PointerEventKind::Motion { .. } => {
            InputEvent::PointerMotion { x, y }
        }
        PointerEventKind::Press { button, serial, .. } => InputEvent::PointerPress {
            x,
            y,
            button,
            serial,
        },
        PointerEventKind::Release { button, serial, .. } => InputEvent::PointerRelease {
            x,
            y,
            button,
            serial,
        },
        PointerEventKind::Leave { .. } => InputEvent::PointerLeave,
        PointerEventKind::Axis {
            horizontal,
            vertical,
            source,
            ..
        } => {
            let notches = wheel_notches(&vertical, source);
            if horizontal.absolute == 0.0 && vertical.absolute == 0.0 && notches == 0.0 {
                return vertical.stop.then_some(InputEvent::AxisStop { x, y });
            }
            InputEvent::Axis {
                x,
                y,
                horizontal: horizontal.absolute as f32,
                vertical: vertical.absolute as f32,
                notches,
            }
        }
    })
}

/// The wheel notches of `vertical`: `value120` in notches, or the older
/// `discrete` count from a compositor without it; 0 unless the source is a
/// wheel (a touchpad, a trackpoint or a knob scrolls in pixels only). A frame
/// that names no source counts its notches when it has any: the source is
/// optional in the protocol, and only a wheel sends `value120` or `discrete`.
fn wheel_notches(vertical: &AxisScroll, source: Option<wl_pointer::AxisSource>) -> f32 {
    use wl_pointer::AxisSource;
    if matches!(
        source,
        Some(AxisSource::Finger | AxisSource::Continuous | AxisSource::WheelTilt)
    ) {
        return 0.0;
    }
    if vertical.value120 != 0 {
        vertical.value120 as f32 / 120.0
    } else {
        vertical.discrete as f32
    }
}

#[cfg(feature = "gl")]
/// The surface a keyboard enter or leave names, as the runtime resolved it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FocusTarget {
    /// A layer surface or a window: its shell is told.
    Layer(SurfaceId),
    /// An `xdg_popup`: the focus moves, the shell is not told.
    Popup(SurfaceId),
}

#[cfg(feature = "gl")]
impl FocusTarget {
    fn surface(self) -> SurfaceId {
        match self {
            FocusTarget::Layer(id) | FocusTarget::Popup(id) => id,
        }
    }
}

#[cfg(feature = "gl")]
/// Which surface holds the keyboard, and the events its enters and leaves
/// deliver. Pure: the handlers resolve the `wl_surface`, this decides.
#[derive(Debug, Default)]
pub(crate) struct KeyboardFocus {
    surface: Option<SurfaceId>,
}

#[cfg(feature = "gl")]
impl KeyboardFocus {
    /// The surface that holds the keyboard now.
    pub(crate) fn surface(&self) -> Option<SurfaceId> {
        self.surface
    }

    /// `wl_keyboard.enter`: the focus moves to `target` (to nothing for a
    /// surface that is not ours). A layer surface or a window is told, with
    /// the enter's serial and the moment.
    pub(crate) fn enter(
        &mut self,
        target: Option<FocusTarget>,
        serial: u32,
        at: Instant,
    ) -> Option<InputEvent> {
        self.surface = target.map(FocusTarget::surface);
        match target {
            Some(FocusTarget::Layer(_)) => Some(InputEvent::FocusEnter { serial, at }),
            Some(FocusTarget::Popup(_)) | None => None,
        }
    }

    /// `wl_keyboard.leave`: a surface that did not hold the keyboard
    /// changes nothing and tells nobody. `popup_grab` says a popup of this
    /// layer surface is open, so the keyboard moved into it: the focus is
    /// gone but the page was not left.
    pub(crate) fn leave(&mut self, target: FocusTarget, popup_grab: bool) -> Option<InputEvent> {
        if self.surface != Some(target.surface()) {
            return None;
        }
        self.surface = None;
        match target {
            FocusTarget::Layer(_) if !popup_grab => Some(InputEvent::FocusLost),
            FocusTarget::Layer(_) | FocusTarget::Popup(_) => None,
        }
    }

    /// A surface was destroyed: it no longer holds the keyboard.
    pub(crate) fn forget(&mut self, surface: SurfaceId) {
        if self.surface == Some(surface) {
            self.surface = None;
        }
    }
}

/// What a shell asked of the seat through a `SurfaceCtl`, applied by the
/// runtime right after the shell call returns.
#[cfg(feature = "gl")]
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum SeatRequest {
    /// IME text input on (or off) while the surface has the text-input focus.
    TextInput(bool),
    /// The caret's rectangle, in logical px of the surface.
    CursorRect(Rect),
    /// Read the clipboard's text and deliver it as `InputEvent::Paste`.
    Paste,
    /// Ask the compositor to focus the window, through `xdg-activation`.
    Activate,
    /// Offer the text as the clipboard's content.
    Clipboard(OfferedText),
    /// Start a drag of the payload.
    StartDrag(crate::dnd::DragRequest),
    /// Offer the typed data as the clipboard's content.
    ClipboardTyped(crate::data_device::OfferedData),
    /// Read the clipboard as the first of these types it offers.
    PasteTyped(Vec<String>),
    /// Drops onto the surface may be moves.
    AcceptMoves(bool),
    /// Ask for an activation token for the app `app_id`, answered as
    /// `InputEvent::LaunchToken` with `id`.
    LaunchToken { id: u64, app_id: String },
}

/// Text offered to the clipboard; its `Debug` shows the length only, so a
/// copied password never reaches a log.
#[cfg(feature = "gl")]
#[derive(Clone, PartialEq)]
pub(crate) struct OfferedText(pub(crate) String);

#[cfg(feature = "gl")]
impl fmt::Debug for OfferedText {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "OfferedText({} bytes)", self.0.len())
    }
}

/// The seat requests recorded during shell calls, in order.
#[cfg(feature = "gl")]
#[derive(Debug, Default)]
pub(crate) struct SeatRequests {
    requests: Vec<(SurfaceId, SeatRequest)>,
    /// The compositor has `wl_data_device_manager`, so the clipboard can be
    /// offered text.
    clipboard: bool,
    /// The types the clipboard's selection offers, as of its last change.
    pub(crate) offered: Vec<String>,
    /// The id of the last launch token asked for.
    last_launch: u64,
}

#[cfg(feature = "gl")]
impl SeatRequests {
    /// An empty queue; `clipboard` says whether the compositor has
    /// `wl_data_device_manager`.
    pub(crate) fn new(clipboard: bool) -> Self {
        Self {
            requests: Vec::new(),
            clipboard,
            offered: Vec::new(),
            last_launch: 0,
        }
    }

    /// Records a launch-token request of `surface` for `app_id`; the id its
    /// `InputEvent::LaunchToken` will carry, unique for the process's life.
    pub(crate) fn request_launch_token(&mut self, surface: SurfaceId, app_id: &str) -> u64 {
        self.last_launch += 1;
        let id = self.last_launch;
        self.push(
            surface,
            SeatRequest::LaunchToken {
                id,
                app_id: app_id.to_owned(),
            },
        );
        id
    }

    /// Records `request` of `surface`.
    pub(crate) fn push(&mut self, surface: SurfaceId, request: SeatRequest) {
        self.requests.push((surface, request));
    }

    /// Records an activation request of `surface`: only a window asks for
    /// one; for another role nothing is recorded.
    pub(crate) fn request_activation(&mut self, surface: SurfaceId, is_window: bool) {
        if is_window {
            self.push(surface, SeatRequest::Activate);
        } else {
            tracing::debug!(
                surface = surface.0,
                "request_activation on a surface that is not a window; nothing sent"
            );
        }
    }

    /// Records a clipboard offer of `text` from `surface`, and says whether
    /// it was: refused (nothing recorded) when the text is over the paste
    /// bound or the compositor has no `wl_data_device_manager`.
    pub(crate) fn offer_clipboard(&mut self, surface: SurfaceId, text: String) -> bool {
        if !crate::data_device::may_offer(&text, self.clipboard) {
            tracing::debug!(
                surface = surface.0,
                bytes = text.len(),
                "clipboard: offer refused"
            );
            return false;
        }
        self.push(surface, SeatRequest::Clipboard(OfferedText(text)));
        true
    }

    /// [`SeatRequests::offer_clipboard`] for typed data (bytes per MIME
    /// type), refused as `OfferedData::typed` refuses it.
    pub(crate) fn offer_typed(
        &mut self,
        surface: SurfaceId,
        entries: Vec<(String, Vec<u8>)>,
    ) -> bool {
        let Some(data) = crate::data_device::OfferedData::typed(entries).filter(|_| self.clipboard)
        else {
            tracing::debug!(surface = surface.0, "clipboard: typed offer refused");
            return false;
        };
        self.push(surface, SeatRequest::ClipboardTyped(data));
        true
    }

    /// The requests recorded so far, in order; the queue is left empty.
    pub(crate) fn take(&mut self) -> Vec<(SurfaceId, SeatRequest)> {
        std::mem::take(&mut self.requests)
    }
}

#[cfg(test)]
mod tests {
    #[cfg(feature = "gl")]
    use std::time::Duration;

    use super::*;

    /// What the runtime's log site (`tracing::debug!(?ev, ..)`) formats.
    fn logged(ev: &InputEvent) -> String {
        format!("{:?}", tracing::field::debug(ev))
    }

    fn key(keysym: u32, utf8: Option<&str>) -> InputEvent {
        InputEvent::Key {
            keysym,
            code: 0,
            utf8: utf8.map(str::to_owned),
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 4242,
        }
    }

    fn key_repeat(keysym: u32, utf8: Option<&str>) -> InputEvent {
        InputEvent::KeyRepeat {
            keysym,
            code: 0,
            utf8: utf8.map(str::to_owned),
            modifiers: Modifiers::default(),
            serial: 4242,
        }
    }

    fn axis(vertical: AxisScroll, source: Option<wl_pointer::AxisSource>) -> Option<InputEvent> {
        let kind = PointerEventKind::Axis {
            time: 0,
            horizontal: AxisScroll::default(),
            vertical,
            source,
        };
        pointer_input(&kind, (10.0, 20.0))
    }

    fn notches(ev: Option<InputEvent>) -> Option<(f32, f32)> {
        match ev? {
            InputEvent::Axis {
                vertical, notches, ..
            } => Some((vertical, notches)),
            _ => None,
        }
    }

    /// A wheel notch keeps the compositor's pixels and says it was a notch
    /// (`value120`, or the older `discrete`), so an application can move a
    /// whole step of its own; a touchpad's pixels are no notch at all.
    #[test]
    fn a_panels_event_moves_to_its_parents_coordinates() {
        let press = |x, y| InputEvent::PointerPress {
            x,
            y,
            button: 0x110,
            serial: 4,
        };
        assert_eq!(press(5.0, 6.5).moved((700.0, 40.0)), press(705.0, 46.5));
        let stop = |x, y| InputEvent::AxisStop { x, y };
        assert_eq!(stop(1.0, 2.0).moved((700.0, 40.0)), stop(701.0, 42.0));
        let leave = InputEvent::PointerLeave;
        assert_eq!(leave.clone().moved((700.0, 40.0)), leave);
    }

    #[test]
    fn a_wheel_notch_is_counted_and_a_touchpad_is_not() {
        let wheel = Some(wl_pointer::AxisSource::Wheel);
        let notch = AxisScroll {
            absolute: 15.0,
            value120: 120,
            ..AxisScroll::default()
        };
        assert_eq!(notches(axis(notch, wheel)), Some((15.0, 1.0)));
        let half_up = AxisScroll {
            absolute: -7.5,
            value120: -60,
            ..AxisScroll::default()
        };
        assert_eq!(notches(axis(half_up, wheel)), Some((-7.5, -0.5)));
        let older = AxisScroll {
            absolute: 15.0,
            discrete: 2,
            ..AxisScroll::default()
        };
        assert_eq!(notches(axis(older, wheel)), Some((15.0, 2.0)));
        // A notch with no pixels at all still scrolls.
        let bare = AxisScroll {
            value120: 120,
            ..AxisScroll::default()
        };
        assert_eq!(notches(axis(bare, wheel)), Some((0.0, 1.0)));
        let finger = AxisScroll {
            absolute: 4.25,
            ..AxisScroll::default()
        };
        assert_eq!(
            notches(axis(finger, Some(wl_pointer::AxisSource::Finger))),
            Some((4.25, 0.0))
        );
        assert_eq!(notches(axis(AxisScroll::default(), wheel)), None);
    }

    /// The fingers' lift is its own event, so a list can coast from it.
    #[test]
    fn a_touchpad_stop_is_an_axis_stop() {
        let stop = AxisScroll {
            stop: true,
            ..AxisScroll::default()
        };
        assert_eq!(
            axis(stop, Some(wl_pointer::AxisSource::Finger)),
            Some(InputEvent::AxisStop { x: 10.0, y: 20.0 })
        );
        assert_eq!(axis(AxisScroll::default(), None), None);
    }

    #[test]
    fn input_event_debug_redacts_typed_text() {
        // Every variant that can carry typed text, with text that must not
        // appear and the keysym of a typed letter ('h' = 0x68 = 104).
        let secret = "hunter2\u{e9}";
        let typed = [
            key(0x68, Some("h")),
            key(0x68, Some(secret)),
            // A key with no text still names a letter by its keysym.
            key(0x68, None),
            // Keypad digits are typed text too (KP_5).
            key(0xffb5, Some("5")),
            // A repeat of a typed key is as secret as the press.
            key_repeat(0x68, Some("h")),
            key_repeat(0x68, Some(secret)),
            key_repeat(0x68, None),
            InputEvent::Preedit {
                text: secret.to_owned(),
                cursor: 7,
            },
            InputEvent::CommitText(secret.to_owned()),
            InputEvent::Paste(secret.to_owned()),
        ];
        for ev in &typed {
            for text in [format!("{ev:?}"), format!("{ev:#?}"), logged(ev)] {
                assert!(text.contains("<redacted>"), "{text}");
                for leaked in ["hunter2", "\u{e9}", "\"h\"", "104", "0x68", "68", "1000"] {
                    assert!(!text.contains(leaked), "{leaked:?} leaked in {text}");
                }
            }
        }
        // The preedit's cursor is the text's length: redacted too.
        let preedit = InputEvent::Preedit {
            text: "abcdef".to_owned(),
            cursor: 6,
        };
        assert!(!format!("{preedit:?}").contains('6'));
        // The key's other fields stay readable for debugging.
        let text = format!("{:?}", key(0x68, Some("h")));
        assert!(
            text.contains("4242") && text.contains("pressed: true"),
            "{text}"
        );
    }

    #[test]
    fn input_event_debug_keeps_the_events_that_carry_no_text_readable() {
        // Return, Escape and the arrows say what the person did, not what
        // they typed, and they are what a log reader needs.
        let text = format!("{:?}", key(0xff0d, Some("\r")));
        assert!(text.contains(&0xff0d.to_string()), "{text}");
        let text = format!("{:?}", key(0xff1b, None));
        assert!(text.contains(&0xff1b.to_string()), "{text}");
        let text = format!("{:?}", key_repeat(0xff08, None));
        assert!(
            text.contains("KeyRepeat") && text.contains(&0xff08.to_string()),
            "{text}"
        );
        assert_eq!(format!("{:?}", InputEvent::FocusLost), "FocusLost");
        assert_eq!(format!("{:?}", InputEvent::PointerLeave), "PointerLeave");
        let motion = format!("{:?}", InputEvent::PointerMotion { x: 1.5, y: 2.5 });
        assert!(motion.contains("1.5") && motion.contains("2.5"), "{motion}");
    }

    #[cfg(feature = "gl")]
    fn layer(n: u32) -> FocusTarget {
        FocusTarget::Layer(SurfaceId(n))
    }

    #[cfg(feature = "gl")]
    #[test]
    fn enter_then_leave_is_delivered_in_order() {
        let mut focus = KeyboardFocus::default();
        let t0 = Instant::now();
        let t1 = t0 + Duration::from_millis(30);
        assert_eq!(focus.surface(), None);

        // The enter carries its serial and moment.
        assert_eq!(
            focus.enter(Some(layer(1)), 77, t0),
            Some(InputEvent::FocusEnter { serial: 77, at: t0 })
        );
        assert_eq!(focus.surface(), Some(SurfaceId(1)));
        assert_eq!(focus.leave(layer(1), false), Some(InputEvent::FocusLost));
        assert_eq!(focus.surface(), None);

        // The keyboard moves from surface 1 to surface 2: leave, then enter.
        assert!(focus.enter(Some(layer(1)), 78, t0).is_some());
        assert_eq!(focus.leave(layer(1), false), Some(InputEvent::FocusLost));
        assert_eq!(
            focus.enter(Some(layer(2)), 79, t1),
            Some(InputEvent::FocusEnter { serial: 79, at: t1 })
        );
        assert_eq!(focus.surface(), Some(SurfaceId(2)));

        // Into a popup of surface 2 and out again: the page is not left.
        assert_eq!(focus.leave(layer(2), true), None);
        assert_eq!(focus.surface(), None);
        assert_eq!(
            focus.enter(Some(FocusTarget::Popup(SurfaceId(9))), 80, t1),
            None
        );
        assert_eq!(focus.surface(), Some(SurfaceId(9)));
        assert_eq!(focus.leave(FocusTarget::Popup(SurfaceId(9)), false), None);
        assert_eq!(
            focus.enter(Some(layer(2)), 81, t1),
            Some(InputEvent::FocusEnter { serial: 81, at: t1 })
        );
    }

    #[cfg(feature = "gl")]
    #[test]
    fn leave_of_an_unfocused_surface_is_ignored() {
        let mut focus = KeyboardFocus::default();
        let now = Instant::now();
        // Nothing focused: a stray leave tells nobody.
        assert_eq!(focus.leave(layer(1), false), None);
        // Surface 2 holds the keyboard; surface 1's late leave changes nothing.
        assert!(focus.enter(Some(layer(2)), 5, now).is_some());
        assert_eq!(focus.leave(layer(1), false), None);
        assert_eq!(focus.surface(), Some(SurfaceId(2)));
        // A surface that is not ours takes the keyboard: nobody is told.
        assert_eq!(focus.enter(None, 6, now), None);
        assert_eq!(focus.surface(), None);
        assert_eq!(focus.leave(layer(2), false), None);
        // A destroyed surface no longer holds it either, and a different
        // destroyed surface changes nothing.
        assert!(focus.enter(Some(layer(3)), 7, now).is_some());
        focus.forget(SurfaceId(4));
        assert_eq!(focus.surface(), Some(SurfaceId(3)));
        focus.forget(SurfaceId(3));
        assert_eq!(focus.surface(), None);
        assert_eq!(focus.leave(layer(3), false), None);
    }
}

#[cfg(test)]
mod lock_profile_tests {
    use super::*;

    fn key(keysym: u32, utf8: Option<&str>) -> InputEvent {
        InputEvent::Key {
            keysym,
            code: 0,
            utf8: utf8.map(str::to_owned),
            modifiers: Modifiers::default(),
            pressed: true,
            serial: 7,
        }
    }

    #[test]
    fn t_w3_key_debug_shows_no_keysym_or_text() {
        // Distinctive typed values, so a hit cannot be a coincidence with a
        // field name or a number of the event.
        let keysym: u32 = 0x1234_abcd;
        let typed = "Zq9!Xw";
        let ev = key(keysym, Some(typed));
        for shown in [
            format!("{ev:?}"),
            format!("{ev:#?}"),
            // The way the runtimes log it: a `tracing` field with `?`.
            format!("input for a surface that is gone: {ev:?}"),
        ] {
            assert!(shown.contains("Key"), "still names the event: {shown}");
            for secret in [
                typed,
                "Zq9",
                "Xw",
                &keysym.to_string(),
                &format!("{keysym:x}"),
                &format!("{keysym:X}"),
                &format!("{keysym:#x}"),
            ] {
                assert!(
                    !shown.contains(secret),
                    "{secret:?} must not appear in {shown}"
                );
            }
        }
    }

    #[test]
    fn key_debug_does_not_even_show_whether_the_key_produced_text() {
        let with_text = format!("{:?}", key(1, Some("a")));
        let without = format!("{:?}", key(2, None));
        assert_eq!(with_text, without);
        assert!(with_text.contains("serial: 7") && with_text.contains("pressed: true"));
    }

    #[test]
    fn the_other_events_keep_a_readable_debug_format() {
        assert_eq!(
            format!("{:?}", InputEvent::PointerMotion { x: 1.0, y: 2.5 }),
            "PointerMotion { x: 1.0, y: 2.5 }"
        );
        assert_eq!(format!("{:?}", InputEvent::PointerLeave), "PointerLeave");
        // Typed text is redacted in the input method's and the clipboard's
        // events too (it can be a password).
        assert_eq!(
            format!("{:?}", InputEvent::Paste("x".to_owned())),
            "Paste(<redacted>)"
        );
        assert_eq!(
            format!(
                "{:?}",
                InputEvent::PopupClosed {
                    id: PopupId(3),
                    reason: CloseReason::Dismissed
                }
            ),
            "PopupClosed { id: PopupId(3), reason: Dismissed }"
        );
    }

    #[cfg(feature = "gl")]
    #[test]
    fn launch_tokens_get_their_own_ids() {
        let mut queue = SeatRequests::new(false);
        let first = queue.request_launch_token(SurfaceId(1), "zen");
        let second = queue.request_launch_token(SurfaceId(2), "vim");
        assert_ne!(first, second);
        let asked: Vec<_> = queue.take().into_iter().map(|(s, r)| (s.0, r)).collect();
        assert_eq!(
            asked,
            vec![
                (
                    1,
                    SeatRequest::LaunchToken {
                        id: first,
                        app_id: "zen".to_owned()
                    }
                ),
                (
                    2,
                    SeatRequest::LaunchToken {
                        id: second,
                        app_id: "vim".to_owned()
                    }
                ),
            ]
        );
    }

    #[cfg(feature = "gl")]
    #[test]
    fn typed_offers_are_queued_only_when_valid_and_never_logged() {
        let entries = || vec![("text/uri-list".to_owned(), b"file:///secret".to_vec())];
        assert!(!SeatRequests::new(false).offer_typed(SurfaceId(1), entries()));
        let mut queue = SeatRequests::new(true);
        assert!(!queue.offer_typed(SurfaceId(1), Vec::new()));
        assert!(queue.offer_typed(SurfaceId(1), entries()));
        let logged = format!("{:?}", queue.take());
        assert!(logged.contains("14 bytes") && !logged.contains("secret"));
        let paste = InputEvent::PasteTyped {
            mime: "text/uri-list".to_owned(),
            bytes: b"file:///secret".to_vec(),
        };
        assert!(!format!("{paste:?}").contains("secret"));
    }

    #[test]
    fn caps_lock_is_reported_from_the_xkb_modifier_state() {
        // sctk fills `caps_lock` from xkb's effective `Lock` modifier; the
        // toolkit carries it over with the others.
        let locked = SctkModifiers {
            caps_lock: true,
            ..SctkModifiers::default()
        };
        let mapped = Modifiers::from(&locked);
        assert!(mapped.caps_lock);
        assert!(!mapped.shift && !mapped.ctrl && !mapped.alt && !mapped.logo);
        assert!(!Modifiers::from(&SctkModifiers::default()).caps_lock);
        let all = SctkModifiers {
            ctrl: true,
            alt: true,
            shift: true,
            caps_lock: true,
            logo: true,
            num_lock: true,
        };
        assert_eq!(
            Modifiers::from(&all),
            Modifiers {
                ctrl: true,
                alt: true,
                shift: true,
                logo: true,
                caps_lock: true
            }
        );
    }

    #[cfg(feature = "gl")]
    #[test]
    fn an_activation_request_is_recorded_for_a_window_only() {
        let mut queue = SeatRequests::default();
        // A layer surface or a popup asks: nothing is recorded.
        queue.request_activation(SurfaceId(1), false);
        queue.request_activation(SurfaceId(2), true);
        queue.push(SurfaceId(1), SeatRequest::Paste);
        assert_eq!(
            queue.take(),
            vec![
                (SurfaceId(2), SeatRequest::Activate),
                (SurfaceId(1), SeatRequest::Paste),
            ]
        );
        assert!(queue.take().is_empty(), "taking empties the queue");
    }
}
