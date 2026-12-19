//! The drag source of the toolkit (unit SEL-RUST-1, ported from the video and
//! drag spike of 2026-12-05): a surface drags one payload of one type, as a
//! copy (or, when it asked with `SurfaceCtl::start_drag_with`, as a copy or a move),
//! from the serial of the pointer press that began it.
//!
//! The source is a `wl_data_source` on the clipboard's data device. Each
//! `send` the target asks for is written by its own worker thread with the
//! clipboard's deadline, so the loop never writes to a pipe. The drag's icon
//! is a `wl_shm` buffer of the picture the shell handed over, at the opacity
//! it asked for, on a surface of its own; without `wl_shm` the drag has no
//! icon. When the drag is over the origin surface gets
//! `InputEvent::DragEnded`: a target that took the drop and then cancelled
//! (kitty never sends `finish`) still ended it normally, with the drop. The
//! action the compositor chose last (`wl_data_source.action`) is the drop's
//! ([`DragEnd`]).
//!
//! Offers dragged onto our surfaces go to `drop_target.rs`.
#![forbid(unsafe_code)]

use std::{
    fs::File,
    os::fd::OwnedFd,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    thread,
    time::Instant,
};

use smithay_client_toolkit::{
    data_device_manager::{data_source::DragSource, WritePipe},
    dispatch2::Dispatch2,
    error::GlobalError,
    globals::ProvidesBoundGlobal,
    shm::slot::SlotPool,
};
use wayland_client::{
    globals::GlobalList,
    protocol::{
        wl_data_device_manager::DndAction, wl_data_source::WlDataSource, wl_shm,
        wl_surface::WlSurface,
    },
    Connection, Dispatch, QueueHandle,
};

use crate::{
    data_device::{write_bounded, CopyWorker, PASTE_DEADLINE},
    drop_target::DropAction,
    input::InputEvent,
    runtime::{Core, Runtime, Shell, SurfaceId},
};

/// The most bytes a drag offers: the clipboard's bound.
const MAX_PAYLOAD_BYTES: usize = crate::data_device::MAX_PASTE_BYTES;
/// The widest and tallest icon, buffer px; a bigger picture drags without one.
const MAX_ICON_SIDE: u32 = 512;
/// The most `send`s written at once; another is refused.
const MAX_WRITERS: usize = 4;

/// The picture a drag shows under the pointer: straight (not premultiplied)
/// RGBA8 of `size` pixels, drawn at `opacity` (0..=1), one buffer pixel per
/// logical pixel, its top-left corner at the pointer.
#[derive(Clone, PartialEq)]
pub struct DragIcon {
    pub rgba: Vec<u8>,
    pub size: (u32, u32),
    pub opacity: f32,
}

impl std::fmt::Debug for DragIcon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DragIcon")
            .field("size", &self.size)
            .field("opacity", &self.opacity)
            .finish_non_exhaustive()
    }
}

impl DragIcon {
    /// The icon as a premultiplied `ARGB8888` buffer (little-endian: B, G,
    /// R, A per pixel); `None` when its bytes do not match its size or a side
    /// is 0 or over [`MAX_ICON_SIDE`].
    pub(crate) fn argb_premultiplied(&self) -> Option<Vec<u8>> {
        let (w, h) = self.size;
        if w == 0 || h == 0 || w > MAX_ICON_SIDE || h > MAX_ICON_SIDE {
            return None;
        }
        if self.rgba.len() != (w as usize) * (h as usize) * 4 {
            return None;
        }
        let opacity = if self.opacity.is_finite() {
            self.opacity.clamp(0.0, 1.0)
        } else {
            1.0
        };
        let mut out = Vec::with_capacity(self.rgba.len());
        for px in self.rgba.chunks_exact(4) {
            let alpha = f32::from(px[3]) / 255.0 * opacity;
            let scale = |c: u8| (f32::from(c) * alpha).round().clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[
                scale(px[2]),
                scale(px[1]),
                scale(px[0]),
                (alpha * 255.0).round().clamp(0.0, 255.0) as u8,
            ]);
        }
        Some(out)
    }
}

/// What a drag source lets the target do with the payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragActions {
    pub copy: bool,
    pub moves: bool,
}

impl DragActions {
    pub const COPY: DragActions = DragActions {
        copy: true,
        moves: false,
    };

    /// The protocol's actions; none named is a copy.
    pub(crate) fn dnd(self) -> DndAction {
        let mut actions = DndAction::empty();
        if self.copy {
            actions |= DndAction::Copy;
        }
        if self.moves {
            actions |= DndAction::Move;
        }
        if actions.is_empty() {
            DndAction::Copy
        } else {
            actions
        }
    }
}

impl Default for DragActions {
    fn default() -> Self {
        Self::COPY
    }
}

/// How a drag ended, for its origin: whether a target took the drop and,
/// for a drop, the action the compositor chose last (`None` when it named
/// none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DragEnd {
    pub dropped: bool,
    pub action: Option<DropAction>,
}

impl DragEnd {
    /// The event the origin gets today.
    pub(crate) fn into_input(self) -> InputEvent {
        InputEvent::DragEnded {
            dropped: self.dropped,
            action: self.action,
        }
    }
}

/// A drag a shell asked for: what `SurfaceCtl::start_drag` recorded.
#[derive(Clone, PartialEq)]
pub(crate) struct DragRequest {
    pub serial: u32,
    pub mime: String,
    pub payload: Vec<u8>,
    pub icon: Option<DragIcon>,
    pub actions: DragActions,
}

/// Its `Debug` shows the payload's length only.
impl std::fmt::Debug for DragRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("DragRequest")
            .field("serial", &self.serial)
            .field("mime", &self.mime)
            .field("bytes", &self.payload.len())
            .field("icon", &self.icon)
            .field("actions", &self.actions)
            .finish()
    }
}

/// Whether `payload` is within the clipboard's bound.
fn payload_fits(payload: &[u8]) -> bool {
    payload.len() <= MAX_PAYLOAD_BYTES
}

/// The drag in flight, without its protocol objects: its origin and whether
/// a target took the drop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Flight {
    pub origin: SurfaceId,
    pub dropped: bool,
}

impl Flight {
    /// The drag is over (`finished` or `cancelled`): the event its origin
    /// gets. A drop the target cancelled afterwards stays a drop.
    pub(crate) fn end(self) -> (SurfaceId, InputEvent) {
        (
            self.origin,
            InputEvent::DragEnded {
                dropped: self.dropped,
                action: None,
            },
        )
    }

    /// How the drag ended, `action` being the compositor's last choice; a
    /// drag without a drop, or one `cancelled` after it, has no action.
    pub(crate) fn outcome(self, action: Option<DropAction>, finished: bool) -> DragEnd {
        DragEnd {
            dropped: self.dropped,
            action: action.filter(|_| self.dropped && finished),
        }
    }
}

/// The drag in flight: its source, the payload it offers as its one type,
/// and its icon (kept alive while the drag lasts).
struct Outgoing {
    source: DragSource,
    flight: Flight,
    mime: String,
    payload: Arc<Vec<u8>>,
    icon: Option<(WlSurface, SlotPool)>,
    /// The compositor's last `action` for this source.
    action: Option<DropAction>,
}

/// Dropping the drag destroys its source (`DragSource` does that itself)
/// and its icon's surface.
impl Drop for Outgoing {
    fn drop(&mut self) {
        if let Some((surface, _pool)) = self.icon.take() {
            surface.destroy();
        }
    }
}

/// The bound `wl_shm`, for the icon's pool.
pub(crate) struct ShmGlobal(wl_shm::WlShm);

impl ProvidesBoundGlobal<wl_shm::WlShm, 1> for ShmGlobal {
    fn bound_global(&self) -> Result<wl_shm::WlShm, GlobalError> {
        Ok(self.0.clone())
    }
}

/// User data of the bound `wl_shm`: its `format` events are not needed
/// (`ARGB8888` is always supported).
pub(crate) struct ShmFormats;

impl<D> Dispatch2<wl_shm::WlShm, D> for ShmFormats {
    fn event(
        &self,
        _: &mut D,
        _: &wl_shm::WlShm,
        _: wl_shm::Event,
        _: &Connection,
        _: &QueueHandle<D>,
    ) {
    }
}

impl Drag {
    /// Whether a drag of this process is under way.
    pub(crate) fn in_flight(&self) -> bool {
        self.outgoing.is_some()
    }
}

/// The seat's drag source: `wl_shm` for icons, the drag in flight, the
/// writers of its `send`s.
pub(crate) struct Drag {
    shm: Option<ShmGlobal>,
    outgoing: Option<Outgoing>,
    writers: Vec<CopyWorker>,
}

impl Drag {
    /// Binds `wl_shm`; without it drags have no icon.
    pub(crate) fn bind<D>(globals: &GlobalList, qh: &QueueHandle<D>) -> Drag
    where
        D: Dispatch<wl_shm::WlShm, ShmFormats> + 'static,
    {
        let shm = globals
            .bind::<wl_shm::WlShm, _, _>(qh, 1..=1, ShmFormats)
            .inspect_err(|err| tracing::info!(%err, "no wl_shm: drags have no icon"))
            .ok()
            .map(ShmGlobal);
        Drag {
            shm,
            outgoing: None,
            writers: Vec::new(),
        }
    }

    /// The compositor chose `action` for the drag of `source`.
    pub(crate) fn action_chosen(&mut self, source: &WlDataSource, action: DndAction) {
        if let Some(out) = self
            .outgoing
            .as_mut()
            .filter(|out| out.source.inner() == source)
        {
            out.action = DropAction::from_dnd(action);
        }
    }

    /// The drag in flight, when `source` is its source.
    fn of(&self, source: &WlDataSource) -> Option<&Outgoing> {
        self.outgoing
            .as_ref()
            .filter(|out| out.source.inner() == source)
    }

    /// Whether `source` is the drag's.
    pub(crate) fn owns(&self, source: &WlDataSource) -> bool {
        self.of(source).is_some()
    }

    /// A target took the drop of `source`.
    pub(crate) fn dropped(&mut self, source: &WlDataSource) {
        if let Some(out) = self
            .outgoing
            .as_mut()
            .filter(|out| out.source.inner() == source)
        {
            out.flight.dropped = true;
        }
    }

    /// A target asked for the payload as `mime`: a worker writes it to
    /// `pipe` with the clipboard's deadline. Another type, or too many sends
    /// at once, gets the pipe closed at once.
    pub(crate) fn send(&mut self, source: &WlDataSource, mime: &str, pipe: WritePipe) {
        self.reap_writers();
        let Some(out) = self.of(source).filter(|out| out.mime == mime) else {
            tracing::debug!(mime, "drag: send for a type we did not offer");
            return;
        };
        let payload = Arc::clone(&out.payload);
        if self.writers.len() >= MAX_WRITERS {
            tracing::info!("drag: too many sends at once, this one is refused");
            return;
        }
        let file = File::from(OwnedFd::from(pipe));
        match spawn_writer(file, payload) {
            Ok(worker) => self.writers.push(worker),
            Err(err) => tracing::warn!(%err, "drag: cannot start the writer"),
        }
    }

    /// Joins the writers that have finished.
    fn reap_writers(&mut self) {
        let (done, running) = std::mem::take(&mut self.writers)
            .into_iter()
            .partition(|w| w.handle.is_finished());
        self.writers = running;
        for writer in done {
            writer.join();
        }
    }

    /// The surface `origin` is being destroyed: a drag it started is
    /// dropped with it (its source destroyed, so the compositor cancels the
    /// drag) and no `DragEnded` follows; the product that destroys its drag's
    /// origin ends the drag itself, without a drop, even when a target took
    /// the drop before the origin went.
    pub(crate) fn origin_gone(&mut self, origin: SurfaceId) {
        if self
            .outgoing
            .take_if(|out| out.flight.origin == origin)
            .is_some()
        {
            tracing::info!(surface = origin.0, "drag: its origin is gone; dropped");
        }
    }

    /// Stops and joins every writer and drops the drag at exit.
    pub(crate) fn shutdown(&mut self) {
        let writers = std::mem::take(&mut self.writers);
        for writer in &writers {
            writer.stop.store(true, Ordering::Relaxed);
        }
        for writer in writers {
            writer.join();
        }
        self.outgoing = None;
    }
}

/// Writes `payload` to `file` on a thread of its own, with the clipboard's
/// deadline.
fn spawn_writer<W>(mut file: W, payload: Arc<Vec<u8>>) -> std::io::Result<CopyWorker>
where
    W: std::io::Write + std::os::fd::AsFd + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let handle = thread::Builder::new()
        .name("celestina-drag".into())
        .spawn(move || {
            let deadline = Instant::now() + PASTE_DEADLINE;
            match write_bounded(&mut file, &payload, deadline, &flag) {
                Ok(()) => tracing::info!(bytes = payload.len(), "drag: payload sent"),
                Err(err) => tracing::info!(%err, "drag: payload not sent"),
            }
        })?;
    Ok(CopyWorker { stop, handle })
}

impl<S: Shell> Core<S> {
    /// Starts the drag `request` from surface `origin`, replacing a drag in
    /// flight (which ends without a drop). Nothing starts without a data
    /// device or for a payload over the bound: the origin then gets
    /// `DragEnded` without a drop at once. For an origin that is gone
    /// nothing starts and nothing is delivered.
    pub(crate) fn start_drag(&mut self, origin: SurfaceId, request: DragRequest) {
        let actions = request.actions;
        if let Some(old) = self.drag.outgoing.take() {
            self.pending_events.push(old.flight.end());
        }
        let refused = Flight {
            origin,
            dropped: false,
        };
        let Some(origin_wl) = self.surface_mut(origin).map(|s| s.wl_surface().clone()) else {
            return;
        };
        let (Some(manager), Some(device)) = (&self.clipboard.manager, &self.clipboard.device)
        else {
            tracing::info!("drag: no data device, not started");
            self.pending_events.push(refused.end());
            return;
        };
        if !payload_fits(&request.payload) {
            tracing::info!(
                bytes = request.payload.len(),
                "drag: payload over the bound, not started"
            );
            self.pending_events.push(refused.end());
            return;
        }
        let source =
            manager.create_drag_and_drop_source(&self.qh, [request.mime.as_str()], actions.dnd());
        let icon = match (&request.icon, &self.drag.shm) {
            (Some(icon), Some(shm)) => {
                IconDraft::new(icon, shm, || self.compositor.create_surface(&self.qh))
            }
            _ => None,
        };
        source.start_drag(
            device,
            &origin_wl,
            icon.as_ref().map(|draft| &draft.surface),
            request.serial,
        );
        // The icon has its role from `start_drag` on; its buffer follows.
        let icon = icon.and_then(IconDraft::commit);
        tracing::info!(
            surface = origin.0,
            bytes = request.payload.len(),
            icon = icon.is_some(),
            "drag: started"
        );
        self.drag.outgoing = Some(Outgoing {
            source,
            flight: Flight {
                origin,
                dropped: false,
            },
            mime: request.mime,
            payload: Arc::new(request.payload),
            icon,
            action: None,
        });
    }
}

/// A drag icon before its buffer: its surface, its pool and its pixels.
struct IconDraft {
    surface: WlSurface,
    pool: SlotPool,
    argb: Vec<u8>,
    size: (u32, u32),
}

impl IconDraft {
    /// The draft for `icon`, on a surface `make_surface` creates; `None`
    /// when the picture cannot be an icon or no pool can be made.
    fn new(
        icon: &DragIcon,
        shm: &ShmGlobal,
        make_surface: impl FnOnce() -> WlSurface,
    ) -> Option<Self> {
        let argb = icon.argb_premultiplied()?;
        let pool = SlotPool::new(argb.len(), shm)
            .inspect_err(|err| tracing::warn!(%err, "drag: no icon pool"))
            .ok()?;
        Some(Self {
            surface: make_surface(),
            pool,
            argb,
            size: icon.size,
        })
    }

    /// Attaches the pixels to the surface (once it has the drag icon's
    /// role) and commits; `None`, and no icon, when that fails.
    fn commit(mut self) -> Option<(WlSurface, SlotPool)> {
        if self.paint().is_none() {
            self.surface.destroy();
            return None;
        }
        Some((self.surface, self.pool))
    }

    /// Attaches the pixels to the surface and commits; `None` when no
    /// buffer can be made or attached.
    fn paint(&mut self) -> Option<()> {
        let (w, h) = (
            i32::try_from(self.size.0).ok()?,
            i32::try_from(self.size.1).ok()?,
        );
        let (buffer, canvas) = self
            .pool
            .create_buffer(w, h, w * 4, wl_shm::Format::Argb8888)
            .inspect_err(|err| tracing::warn!(%err, "drag: no icon buffer"))
            .ok()?;
        canvas
            .get_mut(..self.argb.len())?
            .copy_from_slice(&self.argb);
        buffer
            .attach_to(&self.surface)
            .inspect_err(|err| tracing::warn!(%err, "drag: cannot attach the icon"))
            .ok()?;
        self.surface.damage_buffer(0, 0, w, h);
        self.surface.commit();
        Some(())
    }
}

impl<S: Shell> Runtime<S> {
    /// The drag of `source` is over: its origin gets `DragEnded`, and the
    /// source and the icon are destroyed. Only `dnd_finished` (`finished`)
    /// carries the action; `cancelled` means the transfer failed, so no action.
    pub(crate) fn drag_ended(&mut self, source: &WlDataSource, finished: bool) {
        let Some(out) = self
            .core
            .drag
            .outgoing
            .take_if(|out| out.source.inner() == source)
        else {
            return;
        };
        let end = out.flight.outcome(out.action, finished);
        tracing::info!(
            surface = out.flight.origin.0,
            dropped = end.dropped,
            action = ?end.action,
            "drag: ended"
        );
        self.core
            .pending_events
            .push((out.flight.origin, end.into_input()));
        self.flush();
    }
}

#[cfg(test)]
mod tests;
