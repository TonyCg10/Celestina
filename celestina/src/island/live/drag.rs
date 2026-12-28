//! A press that may become a drag (CEL-D-050): what was pressed, and when the
//! pointer has moved far enough. What a drag does is the caller's.

use celestina_wayland::InputEvent;

/// `BTN_LEFT` of `linux/input-event-codes.h`.
const BTN_LEFT: u32 = 0x110;

/// What can be dragged out of the Island to another surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dragged {
    /// A file of the tray, by its id.
    File(u64),
    /// All of them, by the card's head.
    Files,
}

/// The left press held now.
#[derive(Debug)]
pub struct Press<T>(Option<Held<T>>);

impl<T> Default for Press<T> {
    fn default() -> Self {
        Self(None)
    }
}

#[derive(Clone, Copy, Debug)]
struct Held<T> {
    what: T,
    serial: u32,
    from: (f32, f32),
}

impl<T> Press<T> {
    /// Follows `ev`; `at` says what is under a point. Once the pointer has
    /// moved `start_px` with the press held: what is dragged and the press's
    /// serial, once.
    pub fn pointer(
        &mut self,
        ev: &InputEvent,
        start_px: f32,
        at: impl FnOnce(f32, f32) -> Option<T>,
    ) -> Option<(T, u32)> {
        match *ev {
            InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                serial,
            } => {
                self.0 = at(x, y).map(|what| Held {
                    what,
                    serial,
                    from: (x, y),
                });
                None
            }
            InputEvent::PointerMotion { x, y } => self
                .0
                .take_if(|held| (x - held.from.0).hypot(y - held.from.1) >= start_px)
                .map(|held| (held.what, held.serial)),
            InputEvent::PointerRelease {
                button: BTN_LEFT, ..
            }
            | InputEvent::PointerLeave => {
                self.0 = None;
                None
            }
            _ => None,
        }
    }
}
