//! Keys, mouse buttons and horizontal scroll through a `uinput` virtual
//! device ("Turmalina"), opened on first use; tests record instead.

use std::sync::Mutex;

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode};

use crate::lock::LockOk;
use crate::log::log;

/// What actions press. Codes are evdev key and button codes.
pub(crate) trait Keys: Send + Sync {
    fn key(&self, code: u16, pressed: bool);
    /// Horizontal scroll in hi-res units (120 = one notch).
    fn hscroll(&self, hi_res: i32);
}

/// Key codes the device declares: the keyboard range (it holds every
/// `KeyName` and media key) and the three extra mouse buttons.
const KEY_LAST: u16 = 248;
const BUTTONS: [KeyCode; 3] = [KeyCode::BTN_MIDDLE, KeyCode::BTN_SIDE, KeyCode::BTN_EXTRA];
/// Hi-res units per notch (the kernel's `REL_HWHEEL_HI_RES` scale).
pub(crate) const NOTCH: i32 = 120;

fn open() -> std::io::Result<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for code in 1..=KEY_LAST {
        keys.insert(KeyCode::new(code));
    }
    for button in BUTTONS {
        keys.insert(button);
    }
    let mut axes = AttributeSet::<RelativeAxisCode>::new();
    // Pointer axes are declared, never sent: without them libinput does not
    // take the device as a pointer and drops its buttons and wheel.
    for axis in [
        RelativeAxisCode::REL_X,
        RelativeAxisCode::REL_Y,
        RelativeAxisCode::REL_HWHEEL,
        RelativeAxisCode::REL_HWHEEL_HI_RES,
    ] {
        axes.insert(axis);
    }
    VirtualDevice::builder()?
        .name("Turmalina")
        .with_keys(&keys)?
        .with_relative_axes(&axes)?
        .build()
}

/// The production sink. The device is made at start, so the compositor has
/// opened it before the first event; one that cannot be made is retried on
/// the next event (the udev rule may come later), logged once.
#[derive(Default)]
pub(crate) struct Uinput {
    device: Mutex<Option<VirtualDevice>>,
    logged: Mutex<bool>,
}

impl Uinput {
    pub(crate) fn new() -> Uinput {
        let uinput = Uinput::default();
        drop(uinput.ready());
        uinput
    }

    fn ready(&self) -> std::sync::MutexGuard<'_, Option<VirtualDevice>> {
        let mut slot = self.device.lock_ok();
        if slot.is_none() {
            match open() {
                Ok(device) => *slot = Some(device),
                Err(e) => {
                    let mut logged = self.logged.lock_ok();
                    if !*logged {
                        log("input", &format!("/dev/uinput unavailable: {e}"));
                        *logged = true;
                    }
                }
            }
        }
        slot
    }

    fn emit(&self, events: &[InputEvent]) {
        let mut slot = self.ready();
        if let Some(device) = slot.as_mut() {
            // `emit` ends the batch with its own SYN_REPORT.
            if let Err(e) = device.emit(events) {
                log("input", &format!("event dropped: {e}"));
            }
        }
    }
}

impl Keys for Uinput {
    fn key(&self, code: u16, pressed: bool) {
        self.emit(&[InputEvent::new(EventType::KEY.0, code, i32::from(pressed))]);
    }

    fn hscroll(&self, hi_res: i32) {
        let notches = hi_res / NOTCH;
        let mut events = vec![InputEvent::new(
            EventType::RELATIVE.0,
            RelativeAxisCode::REL_HWHEEL_HI_RES.0,
            hi_res,
        )];
        if notches != 0 {
            events.push(InputEvent::new(
                EventType::RELATIVE.0,
                RelativeAxisCode::REL_HWHEEL.0,
                notches,
            ));
        }
        self.emit(&events);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Arc;

    /// Records `(code, 1 | 0)` for keys and `(0, value)` for scroll.
    #[derive(Clone, Default)]
    pub(crate) struct Recorded(pub(crate) Arc<Mutex<Vec<(u16, i32)>>>);

    impl Keys for Recorded {
        fn key(&self, code: u16, pressed: bool) {
            self.0.lock_ok().push((code, i32::from(pressed)));
        }
        fn hscroll(&self, hi_res: i32) {
            self.0.lock_ok().push((0, hi_res));
        }
    }
}
