//! Seat input on a page area (`celestina_app::AreaInput`) turned into the
//! engine's input events: click counting, button codes, keycodes, cursors.

use std::time::{Duration, Instant};

use berilo_engine::{Button, Cursor, InputEvent, Mods};
use celestina_app::{AreaInput, CursorShape, Modifiers, PointerPhase};

/// Two presses closer than this in time and space make a double click.
const MULTI_CLICK: Duration = Duration::from_millis(400);
const MULTI_CLICK_SLOP: f32 = 4.0;
/// evdev keycodes are XKB keycodes minus this.
const XKB_OFFSET: u32 = 8;

/// The last press, for click counting.
#[derive(Debug, Default)]
pub struct Clicks {
    last: Option<(Instant, Button, f32, f32, u8)>,
}

impl Clicks {
    /// The click count of a press of `button` at `(x, y)` at `now`.
    fn press(&mut self, now: Instant, button: Button, x: f32, y: f32) -> u8 {
        let count = match self.last {
            Some((at, b, px, py, n))
                if b == button
                    && now.saturating_duration_since(at) <= MULTI_CLICK
                    && (x - px).abs() <= MULTI_CLICK_SLOP
                    && (y - py).abs() <= MULTI_CLICK_SLOP =>
            {
                n % 3 + 1
            }
            _ => 1,
        };
        self.last = Some((now, button, x, y, count));
        count
    }

    /// The count the release of `button` carries (the press's).
    fn release(&self, button: Button) -> u8 {
        match self.last {
            Some((_, b, _, _, n)) if b == button => n,
            _ => 1,
        }
    }
}

pub fn mods(m: Modifiers) -> Mods {
    Mods {
        shift: m.shift,
        ctrl: m.ctrl,
        alt: m.alt,
        logo: m.logo,
        caps_lock: m.caps_lock,
        num_lock: false,
    }
}

/// The engine event for `ev`; `None` for what a page never gets (an unknown
/// button, input-method text until the engine takes it).
pub fn to_engine(
    ev: AreaInput,
    held: Modifiers,
    now: Instant,
    clicks: &mut Clicks,
) -> Option<InputEvent> {
    let m = mods(held);
    Some(match ev {
        AreaInput::Pointer {
            x,
            y,
            phase: PointerPhase::Motion,
        } => InputEvent::PointerMove { x, y, mods: m },
        AreaInput::Pointer {
            phase: PointerPhase::Leave,
            ..
        } => InputEvent::PointerLeave { mods: m },
        AreaInput::Button {
            button,
            pressed,
            x,
            y,
        } => {
            let button = Button::from_linux(button)?;
            let count = if pressed {
                clicks.press(now, button, x, y)
            } else {
                clicks.release(button)
            };
            InputEvent::PointerButton {
                x,
                y,
                button,
                pressed,
                clicks: count,
                mods: m,
            }
        }
        AreaInput::Wheel { dx, dy, x, y } => InputEvent::Wheel {
            x,
            y,
            dx,
            dy,
            mods: m,
        },
        AreaInput::Key {
            keysym,
            code,
            text,
            mods: key_mods,
            pressed,
            repeat,
        } => InputEvent::Key {
            keysym,
            native: if code == 0 { 0 } else { code + XKB_OFFSET },
            text,
            mods: mods(key_mods),
            pressed,
            repeat,
        },
        AreaInput::Focus(on) => InputEvent::Focus(on),
        AreaInput::Text(_) => return None,
    })
}

/// The window's cursor for a page cursor; shapes the toolkit lacks fall
/// back to the nearest it has.
pub fn cursor_shape(cursor: Cursor) -> CursorShape {
    match cursor {
        Cursor::Pointer => CursorShape::Pointer,
        Cursor::Text => CursorShape::Text,
        Cursor::Crosshair => CursorShape::Crosshair,
        Cursor::Move => CursorShape::Move,
        Cursor::Grab => CursorShape::Grab,
        Cursor::Grabbing => CursorShape::Grabbing,
        Cursor::NotAllowed => CursorShape::NotAllowed,
        Cursor::ResizeEw | Cursor::ResizeCol => CursorShape::EwResize,
        Cursor::ResizeNs | Cursor::ResizeRow => CursorShape::NsResize,
        _ => CursorShape::Default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEFT: u32 = 0x110;

    fn press(clicks: &mut Clicks, at: Instant, x: f32) -> Result<u8, String> {
        match to_engine(
            AreaInput::Button {
                button: LEFT,
                pressed: true,
                x,
                y: 10.0,
            },
            Modifiers::default(),
            at,
            clicks,
        ) {
            Some(InputEvent::PointerButton { clicks, .. }) => Ok(clicks),
            other => Err(format!("{other:?}")),
        }
    }

    #[test]
    fn presses_close_in_time_and_space_count_up() -> Result<(), Box<dyn std::error::Error>> {
        let mut clicks = Clicks::default();
        let t = Instant::now();
        assert_eq!(press(&mut clicks, t, 10.0)?, 1);
        assert_eq!(press(&mut clicks, t + Duration::from_millis(200), 11.0)?, 2);
        assert_eq!(press(&mut clicks, t + Duration::from_millis(350), 11.0)?, 3);
        assert_eq!(
            press(&mut clicks, t + Duration::from_millis(2000), 11.0)?,
            1
        );
        assert_eq!(
            press(&mut clicks, t + Duration::from_millis(2100), 40.0)?,
            1
        );
        Ok(())
    }

    #[test]
    fn keycode_becomes_xkb_and_text_waits() {
        let mut clicks = Clicks::default();
        let key = AreaInput::Key {
            keysym: 0x61,
            code: 30,
            text: Some("a".to_owned()),
            mods: Modifiers::default(),
            pressed: true,
            repeat: false,
        };
        assert!(matches!(
            to_engine(key, Modifiers::default(), Instant::now(), &mut clicks),
            Some(InputEvent::Key { native: 38, .. })
        ));
        assert_eq!(
            to_engine(
                AreaInput::Text("x".to_owned()),
                Modifiers::default(),
                Instant::now(),
                &mut clicks
            ),
            None
        );
    }

    #[test]
    fn unknown_button_never_reaches_the_page() {
        let mut clicks = Clicks::default();
        let ev = AreaInput::Button {
            button: 0x120,
            pressed: true,
            x: 0.0,
            y: 0.0,
        };
        assert_eq!(
            to_engine(ev, Modifiers::default(), Instant::now(), &mut clicks),
            None
        );
    }
}
