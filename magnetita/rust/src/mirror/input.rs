//! The mirror window's input as the phone's: touches in the picture's pixels,
//! Back/Home/Recents from the side buttons and F1–F3, other keys as Android
//! key codes (the Qt build's `MirrorWindow.qml` mapping).

use celestina_app::{PointerPhase, RawInput};
use magnetita_client::{mirror_input::Outbound, projection::android_keycode};

/// Linux button codes (`linux/input-event-codes.h`).
const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;
const BTN_MIDDLE: u32 = 0x112;
const BTN_SIDE: u32 = 0x113;
const BTN_EXTRA: u32 = 0x114;

/// xkb keysyms of the keys that are the phone's buttons.
const KEYSYM_F1: u32 = 0xffbe;
const KEYSYM_F2: u32 = 0xffbf;
const KEYSYM_F3: u32 = 0xffc0;

/// The wire's touch phases.
const DOWN: u8 = 0;
const MOVE: u8 = 1;
const UP: u8 = 2;

/// A wheel tick is a swipe of a fifth of the picture, in this many moves.
const SWIPE_STEPS: i64 = 6;
/// The scroll, logical px, that makes one swipe: libinput's wheel notch, so
/// a touchpad swipes once per notch's worth of travel, not once per event.
const NOTCH_PX: f32 = 15.0;

/// The phone's navigation actions, as `Mirror1.LinkGlobal` names them.
const BACK: &str = "Back";
const HOME: &str = "Home";
const RECENTS: &str = "Recents";

/// What the window knows to turn input into the phone's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mapping {
    /// The window's logical size.
    pub window: (f32, f32),
    /// The streamed picture's size, px; input waits for it.
    pub picture: (i32, i32),
    /// The left button is down: motion is a drag.
    pub touching: bool,
    /// Scroll not yet turned into a swipe, logical px.
    pub wheel: f32,
}

impl Mapping {
    /// The window point `(x, y)` in the picture's pixels, clamped to it.
    fn point(&self, x: f32, y: f32) -> Option<(u16, u16)> {
        let (width, height) = self.picture;
        if width <= 0 || height <= 0 {
            return None;
        }
        // The picture keeps its shape, centred in the window (mpv's
        // `keepaspect`), so a point is measured from its letterboxed rect.
        let fit = (self.window.0 / width as f32).min(self.window.1 / height as f32);
        if fit <= 0.0 {
            return None;
        }
        let left = (self.window.0 - width as f32 * fit) / 2.0;
        let top = (self.window.1 - height as f32 * fit) / 2.0;
        let scale = |at: f32, offset: f32, picture: i32| {
            let at = ((at - offset) / fit).round() as i32;
            at.clamp(0, picture - 1) as u16
        };
        Some((scale(x, left, width), scale(y, top, height)))
    }

    fn touch(&self, action: u8, x: f32, y: f32) -> Vec<Outbound> {
        self.point(x, y)
            .map(|(x, y)| Outbound::Touch { action, x, y })
            .into_iter()
            .collect()
    }

    /// The operations `input` sends to the phone, in order.
    pub fn ops(&mut self, input: RawInput) -> Vec<Outbound> {
        match input {
            RawInput::Button {
                button: BTN_LEFT,
                pressed,
                x,
                y,
            } => {
                if !pressed && !self.touching {
                    return Vec::new();
                }
                self.touching = pressed;
                self.touch(if pressed { DOWN } else { UP }, x, y)
            }
            RawInput::Button {
                button,
                pressed: true,
                ..
            } => match button {
                BTN_RIGHT | BTN_SIDE => vec![global(BACK)],
                BTN_MIDDLE => vec![global(HOME)],
                BTN_EXTRA => vec![global(RECENTS)],
                _ => Vec::new(),
            },
            RawInput::Button { .. } => Vec::new(),
            RawInput::Pointer {
                x,
                y,
                phase: PointerPhase::Motion,
            } if self.touching => self.touch(MOVE, x, y),
            RawInput::Pointer { .. } => Vec::new(),
            RawInput::Wheel { dy, x, y, .. } => {
                self.wheel += dy;
                if self.wheel.abs() < NOTCH_PX {
                    return Vec::new();
                }
                let down = self.wheel > 0.0;
                self.wheel = 0.0;
                self.swipe(down, x, y)
            }
            RawInput::Key { keysym, pressed } => match keysym {
                KEYSYM_F1 if pressed => vec![global(BACK)],
                KEYSYM_F2 if pressed => vec![global(HOME)],
                KEYSYM_F3 if pressed => vec![global(RECENTS)],
                KEYSYM_F1 | KEYSYM_F2 | KEYSYM_F3 => Vec::new(),
                _ => qt_key(keysym)
                    .and_then(android_keycode)
                    .map(|keycode| Outbound::Key { keycode, pressed })
                    .into_iter()
                    .collect(),
            },
        }
    }

    /// A wheel tick down (`down`) moves the finger up a fifth of the
    /// picture, as a hand scrolls a phone.
    fn swipe(&self, down: bool, x: f32, y: f32) -> Vec<Outbound> {
        let Some((px, py)) = self.point(x, y) else {
            return Vec::new();
        };
        let height = i64::from(self.picture.1);
        let travel = height / 5;
        let dir = if down { 1 } else { -1 };
        let at =
            |i: i64| (i64::from(py) - dir * travel * i / SWIPE_STEPS).clamp(0, height - 1) as u16;
        let mut ops = vec![Outbound::Touch {
            action: DOWN,
            x: px,
            y: at(0),
        }];
        ops.extend((1..=SWIPE_STEPS).map(|i| Outbound::Touch {
            action: MOVE,
            x: px,
            y: at(i),
        }));
        ops.push(Outbound::Touch {
            action: UP,
            x: px,
            y: at(SWIPE_STEPS),
        });
        ops
    }
}

fn global(action: &str) -> Outbound {
    Outbound::Global(action.to_owned())
}

/// The Qt key code of the xkb keysym `keysym`, for
/// [`android_keycode`]: the keys a person reaches for in a text field.
pub fn qt_key(keysym: u32) -> Option<i32> {
    const QT_SPECIAL: i32 = 0x0100_0000;
    Some(match keysym {
        // Latin-1 keysyms are their characters; Qt names letters upper case.
        0x61..=0x7a => (keysym - 0x20) as i32,
        0x20..=0x7e => keysym as i32,
        0xff1b => QT_SPECIAL,             // Escape
        0xff09 => QT_SPECIAL + 0x01,      // Tab
        0xff08 => QT_SPECIAL + 0x03,      // BackSpace
        0xff0d => QT_SPECIAL + 0x04,      // Return
        0xff8d => QT_SPECIAL + 0x05,      // KP_Enter
        0xffff => QT_SPECIAL + 0x07,      // Delete
        0xff50 => QT_SPECIAL + 0x10,      // Home
        0xff57 => QT_SPECIAL + 0x11,      // End
        0xff51 => QT_SPECIAL + 0x12,      // Left
        0xff52 => QT_SPECIAL + 0x13,      // Up
        0xff53 => QT_SPECIAL + 0x14,      // Right
        0xff54 => QT_SPECIAL + 0x15,      // Down
        0xff55 => QT_SPECIAL + 0x16,      // Page_Up
        0xff56 => QT_SPECIAL + 0x17,      // Page_Down
        0x1008_ff11 => QT_SPECIAL + 0x70, // XF86AudioLowerVolume
        0x1008_ff12 => QT_SPECIAL + 0x71, // XF86AudioMute
        0x1008_ff13 => QT_SPECIAL + 0x72, // XF86AudioRaiseVolume
        0x1008_ff14 => QT_SPECIAL + 0x80, // XF86AudioPlay
        0x1008_ff15 => QT_SPECIAL + 0x81, // XF86AudioStop
        0x1008_ff16 => QT_SPECIAL + 0x82, // XF86AudioPrev
        0x1008_ff17 => QT_SPECIAL + 0x83, // XF86AudioNext
        _ => return None,
    })
}
