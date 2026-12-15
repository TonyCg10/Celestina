//! Drags out of an app (unit SEL-RUST-1): which left press may become a
//! drag, when it does, and which node a drag that ends belongs to.
//!
//! A left press on a node is held until its release or the pointer's leave.
//! Moving it past [`DRAG_THRESHOLD`] sends the app `UiEvent::DragStart`
//! once; while the press is held the app may answer with
//! `AppCx::start_drag`, and the host then starts the drag on the pressed
//! surface with the press's serial. The compositor takes the pointer away
//! when a drag starts (`PointerLeave`), so the press recoils and clicks
//! nothing. The end of the drag reaches the app as `UiEvent::DragEnded`.

use celestina_ui::{Key, UiEvent};
use celestina_wayland::{DragIcon, InputEvent, SurfaceId};

/// How far a held press moves before it is a drag, logical px. Token
/// candidate.
pub const DRAG_THRESHOLD: f32 = 6.0;
/// The opacity of a drag's icon. Token candidate.
pub const DRAG_ICON_OPACITY: f32 = 0.5;
/// The left button (`BTN_LEFT` of `linux/input-event-codes.h`).
const BTN_LEFT: u32 = 0x110;

/// A drag the app asked for (`celestina_app::AppCx::start_drag`).
#[derive(Clone, Debug, PartialEq)]
pub struct DragAsk {
    pub key: Key,
    pub mime: &'static str,
    pub bytes: Vec<u8>,
    pub icon: Option<DragIcon>,
}

/// A left press held on a node.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Press {
    surface: SurfaceId,
    key: Key,
    serial: u32,
    from: (f32, f32),
    /// `DragStart` was sent for it.
    moved: bool,
}

/// The press that may become a drag and the drag in flight, across the
/// app's surfaces.
#[derive(Debug, Default)]
pub struct DragWatch {
    press: Option<Press>,
    flight: Option<(SurfaceId, Key)>,
}

impl DragWatch {
    /// Follows pointer event `ev` of `surface`, once the surface's
    /// interaction handled it; `pressed` is the key of the node it holds
    /// pressed after that. `DragStart` when the press just moved past the
    /// threshold.
    pub fn pointer(
        &mut self,
        surface: SurfaceId,
        ev: &InputEvent,
        pressed: Option<Key>,
    ) -> Option<UiEvent> {
        match *ev {
            InputEvent::PointerPress {
                x,
                y,
                button: BTN_LEFT,
                serial,
            } => {
                self.press = pressed.map(|key| Press {
                    surface,
                    key,
                    serial,
                    from: (x, y),
                    moved: false,
                });
                None
            }
            InputEvent::PointerMotion { x, y } => {
                let press = self
                    .press
                    .as_mut()
                    .filter(|press| press.surface == surface && !press.moved)?;
                let (dx, dy) = (x - press.from.0, y - press.from.1);
                if dx.hypot(dy) < DRAG_THRESHOLD {
                    return None;
                }
                press.moved = true;
                Some(UiEvent::DragStart(press.key))
            }
            InputEvent::PointerRelease {
                button: BTN_LEFT, ..
            }
            | InputEvent::PointerLeave => {
                self.press.take_if(|press| press.surface == surface);
                None
            }
            _ => None,
        }
    }

    /// The key of the node a left press holds, on any surface.
    pub fn held(&self) -> Option<Key> {
        self.press.map(|press| press.key)
    }

    /// Takes `ask` if the press it names is held on `surface`: the serial
    /// to start the drag with. The drag is then in flight.
    pub fn start(&mut self, surface: SurfaceId, ask: &DragAsk) -> Option<u32> {
        let press = self
            .press
            .filter(|press| press.surface == surface && press.key == ask.key)?;
        self.flight = Some((surface, ask.key));
        Some(press.serial)
    }

    /// The drag of `surface` ended: the event for the app, `None` for a
    /// drag this watch did not start.
    pub fn ended(&mut self, surface: SurfaceId, dropped: bool) -> Option<UiEvent> {
        let (_, key) = self.flight.take_if(|(from, _)| *from == surface)?;
        Some(UiEvent::DragEnded { key, dropped })
    }

    /// `surface` is gone: its press and its drag go with it. A drag in
    /// flight from it ends without a drop: the event for the app.
    pub fn forget(&mut self, surface: SurfaceId) -> Option<UiEvent> {
        self.press.take_if(|press| press.surface == surface);
        let (_, key) = self.flight.take_if(|(from, _)| *from == surface)?;
        Some(UiEvent::DragEnded {
            key,
            dropped: false,
        })
    }
}

#[cfg(test)]
mod tests;
