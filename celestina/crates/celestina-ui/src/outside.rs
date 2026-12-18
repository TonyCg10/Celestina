//! A click that begins and ends outside a rect (the scrim around a dialog's card).

use celestina_paint::Rect;
use celestina_wayland::InputEvent;

use crate::BTN_LEFT;

/// Tracks a left press and its release against the rect `inside`.
#[derive(Clone, Copy, Debug, Default)]
pub struct OutsideClick {
    pressed: bool,
}

impl OutsideClick {
    /// Feeds `ev`; true when it is the release of a left click whose press
    /// and release both fell outside `inside`. `None` means nothing is open:
    /// no click is outside it.
    pub fn event(&mut self, ev: &InputEvent, inside: Option<Rect>) -> bool {
        let outside = |x: f32, y: f32| {
            inside.is_some_and(|r| x < r.x || y < r.y || x >= r.x + r.w || y >= r.y + r.h)
        };
        match *ev {
            InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                ..
            } => {
                self.pressed = outside(x, y);
                false
            }
            InputEvent::PointerRelease {
                x,
                y,
                button: BTN_LEFT,
                ..
            } => std::mem::take(&mut self.pressed) && outside(x, y),
            InputEvent::PointerLeave => {
                self.pressed = false;
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: Rect = Rect {
        x: 10.0,
        y: 10.0,
        w: 20.0,
        h: 20.0,
    };

    fn at(x: f32, y: f32, press: bool) -> InputEvent {
        if press {
            InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                serial: 1,
            }
        } else {
            InputEvent::PointerRelease {
                x,
                y,
                button: BTN_LEFT,
                serial: 2,
            }
        }
    }

    #[test]
    fn only_a_click_that_starts_and_ends_outside_counts() {
        let mut click = OutsideClick::default();
        let card = Some(CARD);
        assert!(!click.event(&at(15.0, 15.0, true), card));
        assert!(!click.event(&at(0.0, 0.0, false), card));
        assert!(!click.event(&at(0.0, 0.0, true), card));
        assert!(!click.event(&at(15.0, 15.0, false), card));
        assert!(!click.event(&at(0.0, 0.0, true), card));
        assert!(click.event(&at(1.0, 1.0, false), card));
        assert!(!click.event(&at(0.0, 0.0, true), None));
        assert!(!click.event(&at(0.0, 0.0, false), None));
    }
}
