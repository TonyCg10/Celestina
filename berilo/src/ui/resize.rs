//! The sidebar's drag handle: its view, and the drag machine that turns a drag into a width or a mode change (D2–D6).

use berilo_core::SidebarMode;
use celestina_app::{Key, ViewCx};
use celestina_paint::Role;
use celestina_ui::{
    view, CursorShape, PointerButton, PointerEvent, PointerPhase, PointerSpec, View,
};

use crate::prefs::Side;

use super::{Effect, Ui, DEFAULT_WIDTH, HANDLE_WIDTH, MAX_WIDTH, MIN_WIDTH};

/// Dragging the full sidebar this far below its minimum, then releasing,
/// makes it the rail (token candidate).
pub const TO_RAIL: f32 = 60.0;
/// Dragging the rail out this far, then releasing, makes it the full sidebar.
pub const RAIL_OUT: f32 = 40.0;
/// Dragging the rail in this far, then releasing, hides it.
pub const RAIL_IN: f32 = 24.0;
/// Dragging the compact overlay out this far, then releasing, pins it.
pub const PIN_OUT: f32 = 40.0;
/// The sidebar's opacity while a release would make it the rail.
pub const PENDING_OPACITY: f32 = 0.35;
const PILL: (f32, f32) = (2.0, 40.0);
/// The pill's opacity at hover and while dragging.
const PILL_HOVER: f32 = 0.55;
const PILL_DRAG: f32 = 0.85;

/// Which sidebar the handle belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grip {
    Full,
    Rail,
    Overlay,
}

impl Grip {
    pub fn of_mode(mode: SidebarMode) -> Grip {
        match mode {
            SidebarMode::Rail => Grip::Rail,
            _ => Grip::Full,
        }
    }

    pub fn key(self) -> Key {
        match self {
            Grip::Full => Key::named("sidebar-handle"),
            Grip::Rail => Key::named("rail-handle"),
            Grip::Overlay => Key::named("overlay-handle"),
        }
    }
}

pub fn grip_of(key: Key) -> Option<Grip> {
    [Grip::Full, Grip::Rail, Grip::Overlay]
        .into_iter()
        .find(|g| g.key() == key)
}

/// A press on a handle and how far it has moved.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    grip: Grip,
    /// The press, in the handle's own px.
    from: f32,
    /// The full width when the press began.
    start: f32,
    dx: f32,
}

impl Drag {
    /// Where the full sidebar would be without the minimum.
    fn raw_width(&self) -> f32 {
        self.start + self.dx
    }
}

/// The handle's width: in the column, no wider than what its tiles leave.
fn handle_width(ui: &Ui) -> f32 {
    if ui.mode() == SidebarMode::Rail {
        HANDLE_WIDTH.min(ui.frame().inset())
    } else {
        HANDLE_WIDTH
    }
}

/// Where the handle sits: the sidebar's right edge. While the full
/// sidebar is dragged it stays where the press began, so the pointer's
/// position in it does not move under the drag.
pub fn handle_x(ui: &Ui) -> f32 {
    match ui.resize {
        Some(d) if d.grip == Grip::Full => d.start,
        // Inside the column: the page and the top bar start at its edge.
        _ if ui.mode() == SidebarMode::Rail => ui.sidebar_width() - handle_width(ui),
        _ => ui.sidebar_width(),
    }
}

/// The handle: an 8 px band, with the pill drawn at the live edge.
pub fn handle(ui: &Ui, grip: Grip, x: f32, cx: &ViewCx<'_>) -> View {
    let key = grip.key();
    let dragging = ui.resize.is_some_and(|d| d.grip == grip);
    let lit = dragging || ui.hover == Some(key);
    let height = match grip {
        Grip::Overlay => (cx.size.1 - 2.0 * super::compact::OVERLAY_INSET).max(0.0),
        _ => cx.size.1,
    };
    let top = if grip == Grip::Overlay {
        super::compact::OVERLAY_INSET
    } else {
        0.0
    };
    let spec = PointerSpec {
        cursor: CursorShape::EwResize,
        drag_cursor: Some(CursorShape::EwResize),
        ..PointerSpec::default()
    };
    let mut band = view::pointer_area(key, spec)
        .size(handle_width(ui), height)
        .absolute(x, top);
    band.style.align_items = taffy::AlignItems::CENTER;
    band.style.justify_content = taffy::JustifyContent::CENTER;
    if lit {
        let o = if dragging { PILL_DRAG } else { PILL_HOVER };
        let live = if grip == Grip::Full && dragging {
            ui.width() - x
        } else {
            0.0
        };
        band = band.child(
            view::row(Key::named("handle-pill"))
                .size(PILL.0, PILL.1)
                .radius(PILL.0 / 2.0)
                .fill(Role::TextHi)
                .opacity_now(o)
                .absolute(
                    (handle_width(ui) - PILL.0) / 2.0 + live,
                    (height - PILL.1) / 2.0,
                ),
        );
    }
    band
}

impl Ui {
    /// A release now would make the full sidebar the rail.
    pub fn rail_pending(&self) -> bool {
        self.resize
            .is_some_and(|d| d.grip == Grip::Full && d.raw_width() < MIN_WIDTH - TO_RAIL)
    }

    pub(crate) fn resize_pointer(
        &mut self,
        grip: Grip,
        key: Key,
        ev: &PointerEvent,
    ) -> Vec<Effect> {
        match ev.phase {
            PointerPhase::Enter | PointerPhase::Move => self.hover = Some(key),
            PointerPhase::Leave => {
                if self.hover == Some(key) {
                    self.hover = None;
                }
            }
            PointerPhase::Press if ev.button == Some(PointerButton::Left) => {
                if grip == Grip::Full && ev.clicks >= 2 {
                    self.width = DEFAULT_WIDTH;
                    return Vec::new();
                }
                self.resize = Some(Drag {
                    grip,
                    from: ev.pos.0,
                    start: self.width,
                    dx: 0.0,
                });
            }
            PointerPhase::Drag => self.drag_handle(ev.pos.0),
            PointerPhase::Release => self.release_handle(),
            PointerPhase::Cancel => {
                if let Some(d) = self.resize.take() {
                    self.width = d.start;
                }
            }
            _ => {}
        }
        Vec::new()
    }

    fn drag_handle(&mut self, x: f32) {
        let Some(d) = self.resize.as_mut() else {
            return;
        };
        d.dx = if self.settings.values.sidebar_side == Side::Right {
            d.from - x
        } else {
            x - d.from
        };
        if d.grip == Grip::Full {
            self.width = d.raw_width().clamp(MIN_WIDTH, MAX_WIDTH);
        }
    }

    fn release_handle(&mut self) {
        let Some(d) = self.resize.take() else {
            return;
        };
        match d.grip {
            Grip::Full if d.raw_width() < MIN_WIDTH - TO_RAIL => {
                // The width before the drag is the one the rail opens back to.
                self.width = d.start;
                self.set_mode(SidebarMode::Rail);
            }
            Grip::Rail if d.dx > RAIL_OUT => self.set_mode(SidebarMode::Full),
            Grip::Rail if d.dx < -RAIL_IN => {
                self.set_mode(SidebarMode::Compact);
                self.back = SidebarMode::Rail;
            }
            Grip::Overlay if d.dx > PIN_OUT => self.set_mode(SidebarMode::Full),
            _ => {}
        }
    }
}
