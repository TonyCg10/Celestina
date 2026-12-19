//! The drop target of the toolkit (unit MAG-RUST-1, the drop half of the
//! video and drag spike of 2026-12-05): drag-and-drop offers onto a surface.
//!
//! A surface takes drops only of the one type it declared
//! (`SurfaceCtl::set_drop_mime`); any other offer is refused at `enter` and
//! the surface hears nothing of it. While an accepted drag is over the
//! surface it gets `InputEvent::DropMotion` and, when it leaves,
//! `DropLeave`. On the drop the offer is read on the thread
//! `celestina-drop`, bounded to [`MAX_DROP_BYTES`] and [`DROP_DEADLINE`],
//! never on the loop; the bytes, untouched, arrive as `InputEvent::Dropped`.
//! A drop over the bound or late arrives as nothing (logged).
//!
//! Actions: a surface takes copies only, unless it took moves too
//! ([`DropTarget::accept_moves`]); then it accepts both and prefers a move
//! while Shift is held (`wl_data_offer.set_actions`, sent again on each
//! motion); a drag of our own process prefers a move, a copy while Ctrl is
//! held ([`internal_actions`]). The compositor's choice (`selected_action`) is the drop's
//! [`DropAction`]; a copy-only source is never moved.
#![forbid(unsafe_code)]

use std::{
    fs::File,
    os::fd::OwnedFd,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use calloop::channel::Sender as ChannelSender;
use smithay_client_toolkit::data_device_manager::data_offer::DragOffer;
use wayland_client::protocol::{wl_data_device_manager::DndAction, wl_surface::WlSurface};

use crate::{
    data_device::read_bounded,
    input::InputEvent,
    runtime::{Runtime, Shell, SurfaceId},
};

/// The most bytes read from one drop; a bigger drop is not delivered.
pub(crate) const MAX_DROP_BYTES: usize = 1024 * 1024;
/// How long the drag's source gets to write the drop.
pub(crate) const DROP_DEADLINE: Duration = Duration::from_secs(2);

pub use crate::input::DropAction;

impl DropAction {
    /// The protocol's chosen action; `ask` or none is no action.
    pub(crate) fn from_dnd(action: DndAction) -> Option<Self> {
        if action.contains(DndAction::Move) {
            Some(Self::Move)
        } else if action.contains(DndAction::Copy) {
            Some(Self::Copy)
        } else {
            None
        }
    }
}

/// A drop read: its bytes exactly as the source wrote them, the action
/// chosen for it, and where it landed, logical px of the surface.
#[derive(Clone, Debug, PartialEq)]
pub struct DropEvent {
    pub bytes: Vec<u8>,
    pub action: DropAction,
    pub pos: (f32, f32),
}

impl DropEvent {
    /// The event the surface gets.
    pub(crate) fn into_input(self) -> InputEvent {
        InputEvent::Dropped {
            x: self.pos.0,
            y: self.pos.1,
            bytes: self.bytes,
            action: self.action,
        }
    }
}

/// The actions a surface accepts and the one it prefers: copy only, or,
/// when it takes moves, both with a move preferred while Shift is held.
pub(crate) fn offer_actions(accepts_move: bool, shift: bool) -> (DndAction, DndAction) {
    match (accepts_move, shift) {
        (false, _) => (DndAction::Copy, DndAction::Copy),
        (true, false) => (DndAction::Copy | DndAction::Move, DndAction::Copy),
        (true, true) => (DndAction::Copy | DndAction::Move, DndAction::Move),
    }
}

/// [`offer_actions`] for a drag that started in this process on a surface
/// that takes moves: a move, unless Ctrl is held.
pub(crate) fn internal_actions(ctrl: bool) -> (DndAction, DndAction) {
    let preferred = if ctrl {
        DndAction::Copy
    } else {
        DndAction::Move
    };
    (DndAction::Copy | DndAction::Move, preferred)
}

/// The action the compositor settles on, as `wl_data_offer` describes it:
/// the preferred one when both sides allow it, else a copy, else a move.
pub(crate) fn resolve(
    source: DndAction,
    accepted: DndAction,
    preferred: DndAction,
) -> Option<DropAction> {
    let both = source & accepted;
    if !(both & preferred).is_empty() {
        return DropAction::from_dnd(both & preferred);
    }
    [DndAction::Copy, DndAction::Move]
        .into_iter()
        .find(|a| both.contains(*a))
        .and_then(DropAction::from_dnd)
}

/// The event of a drop read as `done`, with the action chosen for it (a
/// copy when none is known); nothing for a drop that was not read.
pub(crate) fn drop_event(
    done: DropDone,
    action: Option<DropAction>,
) -> Option<(SurfaceId, DropEvent)> {
    let bytes = done.bytes?;
    Some((
        done.surface,
        DropEvent {
            bytes,
            action: action.unwrap_or(DropAction::Copy),
            pos: done.at,
        },
    ))
}

/// What the drop reader hands back to the loop.
#[derive(Debug)]
pub(crate) struct DropDone {
    surface: SurfaceId,
    at: (f32, f32),
    bytes: Option<Vec<u8>>,
}

/// The reader of a drop: its stop flag and thread.
struct Reader {
    stop: Arc<AtomicBool>,
    handle: JoinHandle<()>,
}

/// The seat's drop target: the surface an accepted drag is over, the drop
/// being read, and the surfaces that take moves.
pub(crate) struct DropTarget {
    done: ChannelSender<DropDone>,
    over: Option<SurfaceId>,
    /// The offer of the drop being read; finished once the read is over.
    reading: Option<DragOffer>,
    reader: Option<Reader>,
    /// Surfaces that accept moves as well as copies.
    moves: Vec<SurfaceId>,
    /// The action of the drag over us (the compositor's choice once it
    /// made one).
    action: Option<DropAction>,
    /// The action of the drop being read.
    reading_action: Option<DropAction>,
}

/// The type to accept from an offer of `offered` types onto a surface that
/// declared `declared`: that type when the offer has it, else none.
pub(crate) fn accepted_mime<'a>(offered: &[String], declared: Option<&'a str>) -> Option<&'a str> {
    declared.filter(|mime| offered.iter().any(|m| m == mime))
}

/// The bytes of a read that ended with `result`: only a complete drop
/// within the bound.
fn complete(result: Result<(Vec<u8>, bool), crate::data_device::PasteError>) -> Option<Vec<u8>> {
    match result {
        Ok((bytes, false)) => Some(bytes),
        Ok((_, true)) => {
            tracing::info!(max = MAX_DROP_BYTES, "drop: over the bound, not delivered");
            None
        }
        Err(err) => {
            tracing::info!(%err, "drop: nothing read");
            None
        }
    }
}

/// Reads a drop from `file` on the thread `celestina-drop` and sends what
/// it read to `done`.
fn spawn_reader<R>(
    mut file: R,
    surface: SurfaceId,
    at: (f32, f32),
    done: ChannelSender<DropDone>,
) -> std::io::Result<Reader>
where
    R: std::io::Read + std::os::fd::AsFd + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let handle = thread::Builder::new()
        .name("celestina-drop".into())
        .spawn(move || {
            let deadline = Instant::now() + DROP_DEADLINE;
            let bytes = complete(read_bounded(&mut file, MAX_DROP_BYTES, deadline, &flag));
            if done.send(DropDone { surface, at, bytes }).is_err() {
                tracing::debug!("drop: the loop is gone, drop discarded");
            }
        })?;
    Ok(Reader { stop, handle })
}

impl DropTarget {
    pub(crate) fn new(done: ChannelSender<DropDone>) -> Self {
        Self {
            done,
            over: None,
            reading: None,
            reader: None,
            moves: Vec::new(),
            action: None,
            reading_action: None,
        }
    }

    /// Whether drops onto `surface` may be moves (Shift preferring them)
    /// from the next drag that enters it; off, the default, copies only.
    pub(crate) fn accept_moves(&mut self, surface: SurfaceId, on: bool) {
        self.moves.retain(|s| *s != surface);
        if on {
            self.moves.push(surface);
        }
    }

    /// The action of the drag over us; `None` while none is.
    pub(crate) fn action(&self) -> Option<DropAction> {
        self.action.filter(|_| self.over.is_some())
    }

    /// The surface `surface` is being destroyed: a drag over it no longer
    /// is. A drop it is reading still finishes; its bytes go nowhere.
    pub(crate) fn surface_gone(&mut self, surface: SurfaceId) {
        self.over.take_if(|over| *over == surface);
        self.moves.retain(|s| *s != surface);
    }

    /// Stops and joins a read in flight at exit.
    pub(crate) fn shutdown(&mut self) {
        if let Some(reader) = self.reader.take() {
            reader.stop.store(true, Ordering::Relaxed);
            if reader.handle.join().is_err() {
                tracing::warn!("drop: the reader panicked");
            }
        }
        if let Some(offer) = self.reading.take() {
            offer.destroy();
        }
    }
}

impl<S: Shell> Runtime<S> {
    /// The drag offer of the seat's data device.
    fn drag_offer(&self) -> Option<DragOffer> {
        self.core
            .clipboard
            .device
            .as_ref()
            .and_then(|d| d.data().drag_offer())
    }

    /// The offer's actions for surface `id`, from its moves and Shift: sent
    /// to the compositor, and the action expected noted until it chooses.
    fn offer_drop_actions(&mut self, offer: &DragOffer, id: SurfaceId) {
        let accepts_move = self.core.drop_target.moves.contains(&id);
        let (accepted, preferred) = if accepts_move && self.core.drag.in_flight() {
            internal_actions(self.core.modifiers.ctrl)
        } else {
            offer_actions(accepts_move, self.core.modifiers.shift)
        };
        offer.set_actions(accepted, preferred);
        self.core.drop_target.action = resolve(offer.source_actions, accepted, preferred);
    }

    /// `wl_data_offer.action`: the compositor's choice for the drag over us.
    pub(crate) fn drop_action_selected(&mut self, action: DndAction) {
        if self.core.drop_target.over.is_some() {
            self.core.drop_target.action = DropAction::from_dnd(action);
        }
    }

    /// `wl_data_device.enter`: the offer is accepted when it has the type
    /// `wl_surface` declared, and refused otherwise.
    pub(crate) fn drop_enter(&mut self, wl_surface: &WlSurface, x: f64, y: f64) {
        let Some(offer) = self.drag_offer() else {
            return;
        };
        let target = self.core.surface_index_by_wl(wl_surface).map(|idx| {
            (
                self.core.surfaces[idx].id,
                self.core.surfaces[idx].drop_mime(),
            )
        });
        let offered = offer.with_mime_types(<[String]>::to_vec);
        let accepted = target.and_then(|(_, declared)| accepted_mime(&offered, declared));
        offer.accept_mime_type(offer.serial, accepted.map(str::to_owned));
        let Some(((id, _), _)) = target.zip(accepted) else {
            tracing::debug!(?offered, "drop: offer refused");
            return;
        };
        self.core.drop_target.over = Some(id);
        self.offer_drop_actions(&offer, id);
        tracing::info!(surface = id.0, action = ?self.core.drop_target.action, "drop: drag entered");
        self.drop_motion(x, y);
    }

    /// `wl_data_device.motion` over the surface an accepted drag is over.
    pub(crate) fn drop_motion(&mut self, x: f64, y: f64) {
        if let Some(id) = self.core.drop_target.over {
            // Shift may have changed since the last motion.
            if self.core.drop_target.moves.contains(&id) {
                if let Some(offer) = self.drag_offer() {
                    self.offer_drop_actions(&offer, id);
                }
            }
            let action = self.core.drop_target.action();
            self.dispatch_input(
                id,
                InputEvent::DropMotion {
                    x: x as f32,
                    y: y as f32,
                    action,
                },
            );
        }
    }

    /// Shift changed: a drag over a surface that takes moves is offered its
    /// actions again, without waiting for a motion.
    pub(crate) fn drop_modifiers_changed(&mut self) {
        let over = self.core.drop_target.over;
        if let Some(id) = over.filter(|id| self.core.drop_target.moves.contains(id)) {
            if let Some(offer) = self.drag_offer() {
                self.offer_drop_actions(&offer, id);
            }
        }
    }

    /// `wl_data_device.leave`: the drag left, or was let go elsewhere.
    pub(crate) fn drop_leave(&mut self) {
        self.core.drop_target.action = None;
        if let Some(id) = self.core.drop_target.over.take() {
            self.dispatch_input(id, InputEvent::DropLeave);
        }
    }

    /// `wl_data_device.drop`: the surface leaves the hover and its read
    /// starts off the loop. A drop while another is still read is refused.
    pub(crate) fn drop_received(&mut self) {
        let Some(id) = self.core.drop_target.over.take() else {
            return;
        };
        self.dispatch_input(id, InputEvent::DropLeave);
        let Some(offer) = self.drag_offer() else {
            return;
        };
        let Some(mime) = self
            .core
            .surface_index(id)
            .and_then(|idx| self.core.surfaces[idx].drop_mime())
        else {
            offer.destroy();
            return;
        };
        if self.core.drop_target.reader.is_some() {
            tracing::info!("drop: a drop is still being read; this one is refused");
            offer.destroy();
            return;
        }
        let at = (offer.x as f32, offer.y as f32);
        let expected = self.core.drop_target.action.take();
        let action = DropAction::from_dnd(offer.selected_action).or(expected);
        let pipe = match offer.receive(mime.to_owned()) {
            Ok(pipe) => pipe,
            Err(err) => {
                tracing::warn!(%err, "drop: cannot receive");
                offer.destroy();
                return;
            }
        };
        // The source writes only once the compositor forwards the receive.
        if let Err(err) = self.core.conn.flush() {
            tracing::warn!(%err, "drop: cannot flush the receive request");
        }
        let file = File::from(OwnedFd::from(pipe));
        match spawn_reader(file, id, at, self.core.drop_target.done.clone()) {
            Ok(reader) => {
                self.core.drop_target.reader = Some(reader);
                self.core.drop_target.reading = Some(offer);
                self.core.drop_target.reading_action = action;
            }
            Err(err) => {
                tracing::warn!(%err, "drop: cannot start the reader");
                offer.destroy();
            }
        }
    }

    /// The drop was read: the source is told it is over, and the bytes go
    /// to the surface it was dropped on (if it is still there).
    pub(crate) fn drop_done(&mut self, done: DropDone) {
        let target = &mut self.core.drop_target;
        if let Some(reader) = target.reader.take() {
            if reader.handle.join().is_err() {
                tracing::warn!("drop: the reader panicked");
            }
        }
        if let Some(offer) = target.reading.take() {
            if done.bytes.is_some() {
                offer.finish();
            }
            offer.destroy();
        }
        let action = target.reading_action.take();
        match drop_event(done, action) {
            Some((surface, event)) => {
                tracing::info!(
                    surface = surface.0,
                    bytes = event.bytes.len(),
                    action = ?event.action,
                    "drop: read"
                );
                self.dispatch_input(surface, event.into_input());
            }
            None => self.flush(),
        }
    }
}

#[cfg(test)]
mod tests;
