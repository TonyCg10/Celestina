//! Xbox mode: the DualSense's evdev events as an Xbox 360 pad reports them, by position.
//! Codes: Linux `drivers/hid/hid-playstation.c` (source) and
//! `drivers/input/joystick/xpad.c` (target).

// `linux/input-event-codes.h` numbers. `BTN_X` is `BTN_NORTH` and `BTN_Y` is `BTN_WEST`,
// while the DualSense reports Square as `BTN_WEST` and Triangle as `BTN_NORTH`.
pub const BTN_SOUTH: u16 = 0x130;
pub const BTN_EAST: u16 = 0x131;
pub const BTN_NORTH: u16 = 0x133;
pub const BTN_WEST: u16 = 0x134;
pub const BTN_TL: u16 = 0x136;
pub const BTN_TR: u16 = 0x137;
pub const BTN_SELECT: u16 = 0x13a;
pub const BTN_START: u16 = 0x13b;
pub const BTN_MODE: u16 = 0x13c;
pub const BTN_THUMBL: u16 = 0x13d;
pub const BTN_THUMBR: u16 = 0x13e;
pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const ABS_Z: u16 = 0x02;
pub const ABS_RX: u16 = 0x03;
pub const ABS_RY: u16 = 0x04;
pub const ABS_RZ: u16 = 0x05;
pub const ABS_HAT0X: u16 = 0x10;
pub const ABS_HAT0Y: u16 = 0x11;

/// Every button the Xbox 360 pad has.
pub const BUTTONS: [u16; 11] = [
    BTN_SOUTH, BTN_EAST, BTN_NORTH, BTN_WEST, BTN_TL, BTN_TR, BTN_SELECT, BTN_START, BTN_MODE,
    BTN_THUMBL, BTN_THUMBR,
];
pub const STICKS: [u16; 4] = [ABS_X, ABS_Y, ABS_RX, ABS_RY];
pub const TRIGGERS: [u16; 2] = [ABS_Z, ABS_RZ];
pub const HATS: [u16; 2] = [ABS_HAT0X, ABS_HAT0Y];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadKind {
    Key,
    Abs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PadEvent {
    pub kind: PadKind,
    pub code: u16,
    pub value: i32,
}

/// The Xbox 360 event for a DualSense one; `None` for what that pad lacks
/// (the digital L2 and R2 among them).
pub fn map(event: PadEvent) -> Option<PadEvent> {
    let PadEvent { kind, code, value } = event;
    let (code, value) = match kind {
        PadKind::Key => {
            let code = match code {
                BTN_WEST => BTN_NORTH,
                BTN_NORTH => BTN_WEST,
                c if BUTTONS.contains(&c) => c,
                _ => return None,
            };
            (code, value)
        }
        // 0..=255 onto -32768..=32767; both drivers report Y down-positive.
        PadKind::Abs if STICKS.contains(&code) => (code, value.clamp(0, 255) * 257 - 32768),
        PadKind::Abs if TRIGGERS.contains(&code) || HATS.contains(&code) => (code, value),
        PadKind::Abs => return None,
    };
    Some(PadEvent { kind, code, value })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(code: u16) -> Option<PadEvent> {
        map(PadEvent {
            kind: PadKind::Key,
            code,
            value: 1,
        })
    }

    fn stick(value: i32) -> Option<i32> {
        map(PadEvent {
            kind: PadKind::Abs,
            code: ABS_X,
            value,
        })
        .map(|e| e.value)
    }

    #[test]
    fn square_becomes_x() {
        assert_eq!(key(BTN_WEST).map(|e| e.code), Some(BTN_NORTH));
    }

    #[test]
    fn triangle_becomes_y() {
        assert_eq!(key(BTN_NORTH).map(|e| e.code), Some(BTN_WEST));
    }

    #[test]
    fn stick_ends_and_centre() {
        assert_eq!(stick(0), Some(-32768));
        assert_eq!(stick(255), Some(32767));
        assert_eq!(stick(128), Some(128));
    }

    #[test]
    fn digital_triggers_are_dropped() {
        assert_eq!(key(0x138), None);
        assert_eq!(key(0x139), None);
    }
}
