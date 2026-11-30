//! The window-shot worker's compositor side: one Wayland connection per
//! opening of the mini mission control, and one `ext-image-copy-capture-v1`
//! frame per window, found through `ext-foreign-toplevel-list-v1`.
//!
//! - **Opening.** [`WaylandShooter::open`] binds `wl_shm`, the toplevel list,
//!   the toplevel source manager and the copy capture manager, then waits two
//!   syncs: the globals, then the toplevels the list announces. A toplevel's
//!   `identifier` is the niri window id in decimal; any other is ignored. At
//!   most [`MAX_TOPLEVELS`] handles are kept; a `closed` one is destroyed and
//!   dropped.
//! - **One window.** Find its handle (one more sync if it is not listed yet),
//!   make a source, a session without the cursor, destroy the source, wait
//!   for the session's constraints (`buffer_size`, `shm_format` Argb8888,
//!   `done`), size the storage with [`super::check_window_buffer`], attach,
//!   damage the whole buffer and capture, then wait for `ready`, `failed` or
//!   `stopped`. A `failed(buffer_constraints)` (the window resized meanwhile)
//!   frees the frame and its storage, syncs and tries once more with the
//!   latest constraints. A frame `ready` with a transform other than normal
//!   is refused. One frame per session, so the compositor never has to wait
//!   for the window's next commit.
//! - **Idle.** Between shots the worker pumps the connection without
//!   waiting ([`Shooter::idle`]), so the toplevels' events are read as they
//!   come; a pump that fails drops the link.
//! - **Hostile input.** The constraints are checked before a byte is
//!   allocated; the frame is read back with positioned reads, never mapped;
//!   at most [`MAX_EVENTS`] events are kept per dispatch.
//! - **Every exit frees what it made.** A window's frame, session and storage
//!   go when its shot ends, whatever ended it; the link's drop destroys the
//!   handles, the list and the managers and flushes. Events carry the shot's
//!   serial, so those of an earlier shot are ignored.
//! - **Pixels stay in memory.** Nothing here logs; the worker logs a failed
//!   window by its id and the error only.

use std::os::unix::fs::FileExt;
use std::time::{Duration, Instant};

use celestina_shell::thumbnail::{cover_side, crop_scale, Frame, Rect, Thumb};
use wayland_client::protocol::{wl_buffer, wl_output, wl_registry, wl_shm, wl_shm_pool};
use wayland_client::{delegate_noop, event_created_child, Connection, Dispatch, Proxy};
use wayland_client::{QueueHandle, WEnum};
use wayland_protocols::ext::foreign_toplevel_list::v1::client::{
    ext_foreign_toplevel_handle_v1 as handle_proto, ext_foreign_toplevel_list_v1 as list_proto,
};
use wayland_protocols::ext::image_capture_source::v1::client::{
    ext_foreign_toplevel_image_capture_source_manager_v1 as sources_proto,
    ext_image_capture_source_v1 as source_proto,
};
use wayland_protocols::ext::image_copy_capture::v1::client::{
    ext_image_copy_capture_frame_v1 as frame_proto,
    ext_image_copy_capture_manager_v1 as copies_proto,
    ext_image_copy_capture_session_v1 as session_proto,
};

use super::{check_window_buffer, OpenError, Shooter, ShotError, ShotWish};
use crate::capture::storage::Storage;
use crate::capture::BufferSpec;
use crate::energy::wire::{Link, Lost, Wire, POLL, SYNC_TIMEOUT};

/// How many protocol events one dispatch may carry before the compositor is
/// treated as hostile.
const MAX_EVENTS: usize = 256;
/// How many toplevel handles one opening keeps; later ones are destroyed.
const MAX_TOPLEVELS: usize = 4096;

/// The niri window id a toplevel's `identifier` names: decimal digits only,
/// no sign, no space.
fn window_id(identifier: &str) -> Option<u64> {
    if identifier.is_empty() || !identifier.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    identifier.parse().ok()
}

impl From<Lost> for ShotError {
    /// A sync that timed out is one window's; anything else is the
    /// connection's.
    fn from(lost: Lost) -> Self {
        match lost {
            Lost::Timeout => Self::TimedOut,
            _ => Self::Lost,
        }
    }
}

impl From<ShotError> for OpenError {
    /// What a sync of the opening means for the connection.
    fn from(error: ShotError) -> Self {
        match error {
            ShotError::Stopped => Self::Stopped,
            ShotError::Unavailable => Self::Unavailable,
            _ => Self::Lost,
        }
    }
}

/// The session's compositor, over a connection opened for each opening.
#[derive(Clone, Copy, Debug, Default)]
pub struct WaylandShooter;

/// One toplevel the list announced.
struct Toplevel {
    handle: handle_proto::ExtForeignToplevelHandleV1,
    /// The niri window id, once its `identifier` arrived and parsed.
    window: Option<u64>,
}

/// The connection's state: the globals bound, the toplevels listed.
#[derive(Default)]
struct ShotState {
    shm: Option<(u32, wl_shm::WlShm)>,
    list: Option<(u32, list_proto::ExtForeignToplevelListV1)>,
    sources: Option<(
        u32,
        sources_proto::ExtForeignToplevelImageCaptureSourceManagerV1,
    )>,
    copies: Option<(u32, copies_proto::ExtImageCopyCaptureManagerV1)>,
    toplevels: Vec<Toplevel>,
    /// A global this connection uses was withdrawn.
    gone: bool,
}

/// Why a frame failed, as far as the shooter cares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Reason {
    /// The buffer no longer matches the constraints: the window resized.
    Constraints,
    /// The session stopped.
    Stopped,
    Other,
}

/// One session or frame event, tagged with its shot's serial.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Note {
    Size {
        serial: u64,
        width: u32,
        height: u32,
    },
    Format {
        serial: u64,
        argb: bool,
    },
    Constrained(u64),
    Stopped(u64),
    Transform {
        serial: u64,
        normal: bool,
    },
    Ready(u64),
    Failed {
        serial: u64,
        reason: Reason,
    },
}

impl Note {
    fn serial(self) -> u64 {
        match self {
            Self::Size { serial, .. }
            | Self::Format { serial, .. }
            | Self::Transform { serial, .. }
            | Self::Failed { serial, .. } => serial,
            Self::Constrained(serial) | Self::Stopped(serial) | Self::Ready(serial) => serial,
        }
    }
}

type ShotWire = Wire<ShotState, Note>;

/// One opening's connection. Its drop destroys the handles, the list and
/// the managers, and flushes.
pub struct WindowLink {
    link: Link<ShotState, Note>,
    /// The serial of the latest shot; events of any other are stale.
    serial: u64,
}

impl Drop for WindowLink {
    fn drop(&mut self) {
        let state = &mut self.link.wire.state;
        if let Some((_, list)) = &state.list {
            list.stop();
        }
        for toplevel in state.toplevels.drain(..) {
            toplevel.handle.destroy();
        }
        if let Some((_, list)) = state.list.take() {
            list.destroy();
        }
        if let Some((_, sources)) = state.sources.take() {
            sources.destroy();
        }
        if let Some((_, copies)) = state.copies.take() {
            copies.destroy();
        }
        let _ = self.link.flush();
    }
}

impl WindowLink {
    fn handle_of(&self, window: u64) -> Option<handle_proto::ExtForeignToplevelHandleV1> {
        self.link
            .wire
            .state
            .toplevels
            .iter()
            .find(|toplevel| toplevel.window == Some(window))
            .map(|toplevel| toplevel.handle.clone())
    }
}

/// The check every wait makes: not stopped, and the globals still there.
fn live(stop: &dyn Fn() -> bool) -> impl Fn(&ShotState) -> Result<(), ShotError> + '_ {
    move |state| {
        if stop() {
            return Err(ShotError::Stopped);
        }
        if state.gone {
            return Err(ShotError::Unavailable);
        }
        Ok(())
    }
}

impl Shooter for WaylandShooter {
    type Link = WindowLink;

    fn open(&mut self, stop: &dyn Fn() -> bool) -> Result<WindowLink, OpenError> {
        if stop() {
            return Err(OpenError::Stopped);
        }
        let link = Link::connect(ShotState::default(), MAX_EVENTS).map_err(|_| OpenError::Lost)?;
        let mut link = WindowLink { link, serial: 0 };
        // The globals, then the toplevels the list announced as it was bound.
        let deadline = Instant::now() + SYNC_TIMEOUT;
        for _ in 0..2 {
            link.link.sync(deadline, live(stop))?;
        }
        let state = &link.link.wire.state;
        let whole = state.shm.is_some()
            && state.list.is_some()
            && state.sources.is_some()
            && state.copies.is_some();
        // Without them the link drops here and destroys what was bound.
        whole.then_some(link).ok_or(OpenError::Unavailable)
    }

    fn idle(&mut self, link: &mut WindowLink) -> bool {
        let alive = link.link.pump(Duration::ZERO, live(&|| false)).is_ok();
        // Notes come only from a shot's objects; none is in flight.
        link.link.wire.clear_events();
        alive
    }

    fn shoot(
        &mut self,
        link: &mut WindowLink,
        wish: &ShotWish,
        deadline: Instant,
        stop: &dyn Fn() -> bool,
    ) -> Result<Thumb, ShotError> {
        live(stop)(&link.link.wire.state)?;
        let handle = match link.handle_of(wish.window) {
            Some(handle) => handle,
            None => {
                // Perhaps it was mapped after the list was read.
                link.link.sync(deadline, live(stop))?;
                link.handle_of(wish.window).ok_or(ShotError::NotListed)?
            }
        };
        let state = &link.link.wire.state;
        let (Some((_, shm)), Some((_, sources)), Some((_, copies))) =
            (&state.shm, &state.sources, &state.copies)
        else {
            return Err(ShotError::Unavailable);
        };
        let (shm, sources, copies) = (shm.clone(), sources.clone(), copies.clone());
        link.serial = link.serial.wrapping_add(1);
        let serial = link.serial;
        let qh = link.link.qh.clone();
        let source = sources.create_source(&handle, &qh, ());
        // `Options::empty()`: the pointer is never in the picture.
        let session = copies.create_session(&source, copies_proto::Options::empty(), &qh, serial);
        source.destroy();
        let mut shot = Shot::new(serial, session);
        let taken = take(&mut link.link, &mut shot, &shm, deadline, stop);
        // Frame, session and storage go before the picture is scaled.
        drop(shot);
        let _ = link.link.flush();
        let (spec, bytes) = taken?;
        let frame = Frame {
            width: spec.width,
            height: spec.height,
            stride: spec.stride,
            format: spec.format,
            data: &bytes,
        };
        let whole = Rect::new(0, 0, spec.width, spec.height);
        let side = cover_side((spec.width, spec.height), wish.tile);
        crop_scale(&frame, whole, side).map_err(|_| ShotError::Failed)
    }
}

/// One window's capture in flight. Its drop destroys the frame, the session
/// and the storage.
struct Shot {
    serial: u64,
    session: session_proto::ExtImageCopyCaptureSessionV1,
    frame: Option<frame_proto::ExtImageCopyCaptureFrameV1>,
    storage: Option<Storage>,
    /// The geometry of `storage`.
    spec: Option<BufferSpec>,
    /// The latest constraints.
    size: Option<(u32, u32)>,
    argb: bool,
    /// Constraint events arrived since the last `done`.
    batch_open: bool,
    /// A whole batch of constraints arrived.
    constrained: bool,
    /// The frame came with a transform other than normal.
    turned: bool,
    ready: bool,
    /// The frame failed because the window resized; not yet retried.
    resized: bool,
    retried: bool,
    end: Option<ShotError>,
}

impl Shot {
    fn new(serial: u64, session: session_proto::ExtImageCopyCaptureSessionV1) -> Self {
        Self {
            serial,
            session,
            frame: None,
            storage: None,
            spec: None,
            size: None,
            argb: false,
            batch_open: false,
            constrained: false,
            turned: false,
            ready: false,
            resized: false,
            retried: false,
            end: None,
        }
    }

    /// Takes in one event; another shot's is ignored.
    fn note(&mut self, note: Note) {
        if note.serial() != self.serial {
            return;
        }
        match note {
            Note::Size { width, height, .. } => {
                self.open_batch();
                self.size = Some((width, height));
            }
            Note::Format { argb, .. } => {
                self.open_batch();
                self.argb |= argb;
            }
            Note::Constrained(_) => {
                self.batch_open = false;
                self.constrained = true;
            }
            Note::Stopped(_) => self.fail(ShotError::Refused),
            Note::Transform { normal, .. } => self.turned |= !normal,
            Note::Ready(_) => self.ready = self.frame.is_some(),
            Note::Failed { reason, .. } => match reason {
                Reason::Constraints if self.frame.is_some() => self.resized = true,
                Reason::Stopped => self.fail(ShotError::Refused),
                Reason::Constraints | Reason::Other => self.fail(ShotError::Failed),
            },
        }
    }

    /// A new batch of constraints replaces the formats of the last one.
    fn open_batch(&mut self) {
        if !self.batch_open {
            self.batch_open = true;
            self.argb = false;
        }
    }

    fn fail(&mut self, error: ShotError) {
        self.end.get_or_insert(error);
    }

    /// Destroys the frame, then its storage.
    fn drop_frame(&mut self) {
        if let Some(frame) = self.frame.take() {
            frame.destroy();
        }
        if let Some(storage) = self.storage.take() {
            storage.release();
        }
        self.spec = None;
        self.turned = false;
        self.ready = false;
    }

    /// Sizes the storage to the latest constraints and asks for the frame.
    fn start(&mut self, shm: &wl_shm::WlShm, qh: &QueueHandle<ShotWire>) -> Result<(), ShotError> {
        if !self.argb {
            return Err(ShotError::Failed);
        }
        let (width, height) = self.size.ok_or(ShotError::Failed)?;
        let spec = check_window_buffer(width, height).ok_or(ShotError::Failed)?;
        let (Ok(w), Ok(h)) = (i32::try_from(width), i32::try_from(height)) else {
            return Err(ShotError::Failed);
        };
        let storage = Storage::create(&spec, shm, qh).map_err(|_| ShotError::Failed)?;
        let frame = self.session.create_frame(qh, self.serial);
        frame.attach_buffer(&storage.buffer);
        frame.damage_buffer(0, 0, w, h);
        frame.capture();
        self.frame = Some(frame);
        self.storage = Some(storage);
        self.spec = Some(spec);
        Ok(())
    }

    /// The frame's bytes, read back once `ready` arrived.
    fn read(&self, stop: &dyn Fn() -> bool) -> Result<(BufferSpec, Vec<u8>), ShotError> {
        if self.turned {
            return Err(ShotError::Failed);
        }
        let (Some(spec), Some(storage)) = (self.spec, &self.storage) else {
            return Err(ShotError::Failed);
        };
        if stop() {
            return Err(ShotError::Stopped);
        }
        let len = usize::try_from(spec.bytes()).map_err(|_| ShotError::Failed)?;
        let mut bytes = vec![0_u8; len];
        storage
            .file
            .read_exact_at(&mut bytes, 0)
            .map_err(|_| ShotError::Failed)?;
        // Between the read and the scale: a shot given up meanwhile drops
        // the copy instead of scaling it.
        if stop() {
            return Err(ShotError::Stopped);
        }
        Ok((spec, bytes))
    }
}

impl Drop for Shot {
    fn drop(&mut self) {
        if let Some(frame) = self.frame.take() {
            frame.destroy();
        }
        self.session.destroy();
        if let Some(storage) = self.storage.take() {
            storage.release();
        }
    }
}

/// Pumps the connection for `shot` until its frame is read back, it fails,
/// the deadline passes or `stop` says so.
fn take(
    link: &mut Link<ShotState, Note>,
    shot: &mut Shot,
    shm: &wl_shm::WlShm,
    deadline: Instant,
    stop: &dyn Fn() -> bool,
) -> Result<(BufferSpec, Vec<u8>), ShotError> {
    loop {
        let remaining = deadline
            .checked_duration_since(Instant::now())
            .filter(|remaining| !remaining.is_zero())
            .ok_or(ShotError::TimedOut)?;
        link.pump(remaining.min(POLL), live(stop))?;
        for note in link.wire.take_events() {
            shot.note(note);
        }
        if shot.resized && shot.end.is_none() {
            if shot.retried {
                return Err(ShotError::Failed);
            }
            // The window resized between the constraints and the capture:
            // once more, with the constraints that follow.
            shot.drop_frame();
            shot.resized = false;
            shot.retried = true;
            link.sync(deadline, live(stop))?;
            for note in link.wire.take_events() {
                shot.note(note);
            }
        }
        if let Some(error) = shot.end {
            return Err(error);
        }
        if shot.ready {
            return shot.read(stop);
        }
        if shot.frame.is_none() && shot.constrained && !shot.batch_open {
            shot.start(shm, &link.qh)?;
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for ShotWire {
    fn event(
        wire: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        (): &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        let state = &mut wire.state;
        match event {
            wl_registry::Event::Global {
                name, interface, ..
            } => {
                if interface == wl_shm::WlShm::interface().name && state.shm.is_none() {
                    state.shm = Some((name, registry.bind(name, 1, qh, ())));
                } else if interface == list_proto::ExtForeignToplevelListV1::interface().name
                    && state.list.is_none()
                {
                    state.list = Some((name, registry.bind(name, 1, qh, ())));
                } else if interface
                    == sources_proto::ExtForeignToplevelImageCaptureSourceManagerV1::interface()
                        .name
                    && state.sources.is_none()
                {
                    state.sources = Some((name, registry.bind(name, 1, qh, ())));
                } else if interface == copies_proto::ExtImageCopyCaptureManagerV1::interface().name
                    && state.copies.is_none()
                {
                    state.copies = Some((name, registry.bind(name, 1, qh, ())));
                }
            }
            wl_registry::Event::GlobalRemove { name } => {
                let ours = [
                    state.shm.as_ref().map(|(global, _)| *global),
                    state.list.as_ref().map(|(global, _)| *global),
                    state.sources.as_ref().map(|(global, _)| *global),
                    state.copies.as_ref().map(|(global, _)| *global),
                ];
                if ours.contains(&Some(name)) {
                    state.gone = true;
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<list_proto::ExtForeignToplevelListV1, ()> for ShotWire {
    fn event(
        wire: &mut Self,
        _: &list_proto::ExtForeignToplevelListV1,
        event: list_proto::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let list_proto::Event::Toplevel { toplevel } = event {
            let toplevels = &mut wire.state.toplevels;
            if toplevels.len() < MAX_TOPLEVELS {
                toplevels.push(Toplevel {
                    handle: toplevel,
                    window: None,
                });
            } else {
                toplevel.destroy();
            }
        }
    }

    event_created_child!(ShotWire, list_proto::ExtForeignToplevelListV1, [
        list_proto::EVT_TOPLEVEL_OPCODE => (handle_proto::ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<handle_proto::ExtForeignToplevelHandleV1, ()> for ShotWire {
    fn event(
        wire: &mut Self,
        handle: &handle_proto::ExtForeignToplevelHandleV1,
        event: handle_proto::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let toplevels = &mut wire.state.toplevels;
        let Some(index) = toplevels
            .iter()
            .position(|toplevel| toplevel.handle == *handle)
        else {
            return;
        };
        match event {
            handle_proto::Event::Identifier { identifier } => {
                toplevels[index].window = window_id(&identifier);
            }
            handle_proto::Event::Closed => {
                toplevels.swap_remove(index).handle.destroy();
            }
            // Titles and app ids are never kept.
            _ => {}
        }
    }
}

impl Dispatch<session_proto::ExtImageCopyCaptureSessionV1, u64> for ShotWire {
    fn event(
        wire: &mut Self,
        _: &session_proto::ExtImageCopyCaptureSessionV1,
        event: session_proto::Event,
        serial: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let serial = *serial;
        let note = match event {
            session_proto::Event::BufferSize { width, height } => Note::Size {
                serial,
                width,
                height,
            },
            session_proto::Event::ShmFormat { format } => Note::Format {
                serial,
                argb: format == WEnum::Value(wl_shm::Format::Argb8888),
            },
            session_proto::Event::Done => Note::Constrained(serial),
            session_proto::Event::Stopped => Note::Stopped(serial),
            // Dmabuf offers are not used: one shm copy.
            _ => return,
        };
        wire.push(note);
    }
}

impl Dispatch<frame_proto::ExtImageCopyCaptureFrameV1, u64> for ShotWire {
    fn event(
        wire: &mut Self,
        _: &frame_proto::ExtImageCopyCaptureFrameV1,
        event: frame_proto::Event,
        serial: &u64,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let serial = *serial;
        let note = match event {
            frame_proto::Event::Transform { transform } => Note::Transform {
                serial,
                normal: transform == WEnum::Value(wl_output::Transform::Normal),
            },
            frame_proto::Event::Ready => Note::Ready(serial),
            frame_proto::Event::Failed { reason } => Note::Failed {
                serial,
                reason: match reason {
                    WEnum::Value(frame_proto::FailureReason::BufferConstraints) => {
                        Reason::Constraints
                    }
                    WEnum::Value(frame_proto::FailureReason::Stopped) => Reason::Stopped,
                    _ => Reason::Other,
                },
            },
            // Damage and presentation time are not used: one still picture.
            _ => return,
        };
        wire.push(note);
    }
}

delegate_noop!(ShotWire: ignore wl_shm::WlShm);
delegate_noop!(ShotWire: wl_shm_pool::WlShmPool);
delegate_noop!(ShotWire: ignore wl_buffer::WlBuffer);
delegate_noop!(ShotWire: sources_proto::ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(ShotWire: source_proto::ExtImageCaptureSourceV1);
delegate_noop!(ShotWire: copies_proto::ExtImageCopyCaptureManagerV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_identifier_that_is_not_a_window_id_is_ignored() {
        let ids: Vec<u64> = ["abc", "", "-1", "+7", " 9", "42"]
            .into_iter()
            .filter_map(window_id)
            .collect();
        assert_eq!(ids, vec![42]);
    }
}
