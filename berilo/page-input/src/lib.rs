//! Seat input on a page area (`celestina_app::AreaInput`) turned into the
//! engine's input events: click counting, button codes, keycodes, cursors.

use std::time::{Duration, Instant};

use berilo_engine::{Button, Cursor, InputEvent, Mods};
use celestina_app::{AreaInput, CursorShape, Modifiers, PointerPhase};
use celestina_ui::scrolling::{wheel_px, WheelPace};

/// Two presses closer than this in time and space make a double click.
const MULTI_CLICK: Duration = Duration::from_millis(400);
const MULTI_CLICK_SLOP: f32 = 4.0;
/// Touchpad px that make one zoom step.
const ZOOM_STEP_PX: f32 = 40.0;
/// evdev keycodes are XKB keycodes minus this.
const XKB_OFFSET: u32 = 8;

/// What the page's input remembers: the last press, for click counting, and
/// the wheel's pace.
#[derive(Debug, Default)]
pub struct PagePointer {
    last: Option<(Instant, Button, f32, f32, u8)>,
    wheel: WheelPace,
    /// What a zoom turn has gathered towards its next step, in steps.
    zoom: f32,
}

impl PagePointer {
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

    /// A wheel turn that zooms: `Some(true)` for a step in, `Some(false)` for
    /// one out, `None` while less than a step has gathered. A high-resolution
    /// wheel and a touchpad send parts of a step.
    pub fn zoom_turn(&mut self, dy: f32, notches: f32) -> Option<bool> {
        let turned = if notches != 0.0 {
            notches
        } else {
            dy / ZOOM_STEP_PX
        };
        if turned * self.zoom < 0.0 {
            self.zoom = 0.0;
        }
        self.zoom += turned;
        if self.zoom.abs() < 1.0 {
            return None;
        }
        let up = self.zoom < 0.0;
        self.zoom = 0.0;
        Some(up)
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
    pointer: &mut PagePointer,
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
                pointer.press(now, button, x, y)
            } else {
                pointer.release(button)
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
        // A notch moves a page as far as the suite's lists: three rows,
        // faster in a quick spin, but not while Ctrl zooms the page.
        AreaInput::Wheel {
            dx,
            dy,
            notches,
            x,
            y,
        } => InputEvent::Wheel {
            x,
            y,
            dx,
            dy: wheel_px(dy, notches)
                * if m.ctrl {
                    1.0
                } else {
                    pointer.wheel.factor(now, notches)
                },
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

    fn press(pointer: &mut PagePointer, at: Instant, x: f32) -> Result<u8, String> {
        match to_engine(
            AreaInput::Button {
                button: LEFT,
                pressed: true,
                x,
                y: 10.0,
            },
            Modifiers::default(),
            at,
            pointer,
        ) {
            Some(InputEvent::PointerButton { clicks, .. }) => Ok(clicks),
            other => Err(format!("{other:?}")),
        }
    }

    fn wheel(pointer: &mut PagePointer, at: Instant, dy: f32, notches: f32) -> Result<f32, String> {
        let ev = AreaInput::Wheel {
            dx: 0.0,
            dy,
            notches,
            x: 10.0,
            y: 10.0,
        };
        match to_engine(ev, Modifiers::default(), at, pointer) {
            Some(InputEvent::Wheel { dy, .. }) => Ok(dy),
            other => Err(format!("{other:?}")),
        }
    }

    #[test]
    fn a_wheel_notch_scrolls_the_suites_step() -> Result<(), Box<dyn std::error::Error>> {
        use celestina_ui::scrolling::WHEEL_STEP;
        let mut pointer = PagePointer::default();
        let t = Instant::now();
        assert_eq!(wheel(&mut pointer, t, 15.0, 1.0)?, WHEEL_STEP);
        assert_eq!(
            wheel(&mut pointer, t + Duration::from_secs(1), -15.0, -1.0)?,
            -WHEEL_STEP
        );
        // A touchpad's px go as they are.
        assert_eq!(
            wheel(&mut pointer, t + Duration::from_secs(2), 7.5, 0.0)?,
            7.5
        );
        // A quick spin moves further each notch.
        let spin = t + Duration::from_secs(3);
        let steps: Vec<f32> = (0..5)
            .map(|i| {
                wheel(
                    &mut pointer,
                    spin + Duration::from_millis(50 * i),
                    15.0,
                    1.0,
                )
            })
            .collect::<Result<_, _>>()?;
        assert!(steps[4] > steps[0], "{steps:?}");
        Ok(())
    }

    #[test]
    fn a_zoom_turn_gathers_parts_into_steps() {
        let mut pointer = PagePointer::default();
        assert_eq!(pointer.zoom_turn(-15.0, -1.0), Some(true));
        assert_eq!(pointer.zoom_turn(15.0, 1.0), Some(false));
        assert_eq!(pointer.zoom_turn(-7.5, -0.5), None);
        assert_eq!(pointer.zoom_turn(-7.5, -0.5), Some(true));
        assert_eq!(pointer.zoom_turn(-30.0, 0.0), None);
        assert_eq!(pointer.zoom_turn(30.0, 0.0), None, "the other way");
        assert_eq!(pointer.zoom_turn(30.0, 0.0), Some(false));
    }

    #[test]
    fn presses_close_in_time_and_space_count_up() -> Result<(), Box<dyn std::error::Error>> {
        let mut clicks = PagePointer::default();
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
        let mut clicks = PagePointer::default();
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
        let mut clicks = PagePointer::default();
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
