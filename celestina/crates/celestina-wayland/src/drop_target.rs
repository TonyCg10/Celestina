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

/// The seat's drop target: the surface an accepted drag is over, and the
/// drop being read.
pub(crate) struct DropTarget {
    done: ChannelSender<DropDone>,
    over: Option<SurfaceId>,
    /// The offer of the drop being read; finished once the read is over.
    reading: Option<DragOffer>,
    reader: Option<Reader>,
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
        }
    }

    /// The surface `surface` is being destroyed: a drag over it no longer
    /// is. A drop it is reading still finishes; its bytes go nowhere.
    pub(crate) fn surface_gone(&mut self, surface: SurfaceId) {
        self.over.take_if(|over| *over == surface);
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

    /// `wl_data_device.enter`: the offer is accepted as a copy when it has
    /// the type `wl_surface` declared, and refused otherwise.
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
        offer.set_actions(DndAction::Copy, DndAction::Copy);
        tracing::info!(surface = id.0, "drop: drag entered");
        self.core.drop_target.over = Some(id);
        self.dispatch_input(
            id,
            InputEvent::DropMotion {
                x: x as f32,
                y: y as f32,
            },
        );
    }

    /// `wl_data_device.motion` over the surface an accepted drag is over.
    pub(crate) fn drop_motion(&mut self, x: f64, y: f64) {
        if let Some(id) = self.core.drop_target.over {
            self.dispatch_input(
                id,
                InputEvent::DropMotion {
                    x: x as f32,
                    y: y as f32,
                },
            );
        }
    }

    /// `wl_data_device.leave`: the drag left, or was let go elsewhere.
    pub(crate) fn drop_leave(&mut self) {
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
        match done.bytes {
            Some(bytes) => {
                tracing::info!(surface = done.surface.0, bytes = bytes.len(), "drop: read");
                self.dispatch_input(
                    done.surface,
                    InputEvent::Dropped {
                        x: done.at.0,
                        y: done.at.1,
                        bytes,
                    },
                );
            }
            None => self.flush(),
        }
    }
}

#[cfg(test)]
mod tests;
