//! The ink capture over the compositor: one `capture_output_region` frame on
//! a connection opened for it, reduced to its luma grid.

use std::io;
use std::os::unix::fs::FileExt;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use wayland_client::Proxy;
use wayland_protocols_wlr::screencopy::v1::client::zwlr_screencopy_frame_v1::ZwlrScreencopyFrameV1;

use super::{admit, reduce, BufferRefusal, InkRequest, LumaGrid, Taker, Turn};
use crate::capture::storage::Storage;
use crate::capture::worker::{live, open_session, Failure, Note, Session, FLAG_Y_INVERT};
use crate::capture::BufferSpec;
use crate::energy::wire::POLL;

/// The session's compositor.
pub(super) struct WaylandTaker;

impl Taker for WaylandTaker {
    fn take(
        self,
        request: &InkRequest,
        deadline: Instant,
        shutdown: &AtomicBool,
    ) -> Option<LumaGrid> {
        match capture(request, deadline, shutdown) {
            Ok(grid) => Some(grid),
            Err(InkError::Session(Failure::Stopped)) => None,
            Err(error) => {
                tracing::warn!(
                    "capture: menu ink on {}: {}",
                    request.output,
                    crate::error_chain(&error)
                );
                None
            }
        }
    }
}

/// Why a request gave no grid.
#[derive(Debug, thiserror::Error)]
enum InkError {
    #[error(transparent)]
    Session(#[from] Failure),
    #[error("the compositor does not offer the output")]
    NoOutput,
    #[error("the region does not fit the protocol")]
    Region,
    #[error("the buffer was refused")]
    Refused(#[from] BufferRefusal),
    #[error("the frame's events came out of order")]
    Order,
    #[error("the compositor failed the frame")]
    Failed,
    #[error("the compositor did not answer in time")]
    Late,
    #[error("cannot allocate the frame")]
    Allocate(#[source] io::Error),
    #[error("cannot read the frame back")]
    Read(#[source] io::Error),
}

/// The frame in flight; its drop destroys the frame, then its storage.
struct Shot {
    frame: ZwlrScreencopyFrameV1,
    spec: Option<BufferSpec>,
    y_invert: bool,
    storage: Option<Storage>,
}

impl Drop for Shot {
    fn drop(&mut self) {
        self.frame.destroy();
        if let Some(storage) = self.storage.take() {
            storage.release();
        }
    }
}

fn capture(
    request: &InkRequest,
    deadline: Instant,
    shutdown: &AtomicBool,
) -> Result<LumaGrid, InkError> {
    let mut session = open_session(deadline, shutdown)?;
    let grid = take(&mut session, request, deadline, shutdown);
    session.manager.destroy();
    let _ = session.link.flush();
    grid
}

fn take(
    session: &mut Session,
    request: &InkRequest,
    deadline: Instant,
    shutdown: &AtomicBool,
) -> Result<LumaGrid, InkError> {
    let region = request.region;
    let side = |v: u32| i32::try_from(v).map_err(|_| InkError::Region);
    let (w, h) = (side(region.w)?, side(region.h)?);
    let (output, transform) = session.output(&request.output).ok_or(InkError::NoOutput)?;
    let turn = Turn::of(transform);
    // `overlay_cursor = 0`: the pointer is never in the picture.
    let frame = session.manager.capture_output_region(
        0,
        output,
        region.x,
        region.y,
        w,
        h,
        &session.link.qh,
        0,
    );
    let mut shot = Shot {
        frame,
        spec: None,
        y_invert: false,
        storage: None,
    };
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(InkError::Late);
        }
        session.link.pump(remaining.min(POLL), live(shutdown))?;
        for note in session.link.wire.take_events() {
            match note {
                Note::Buffer {
                    format,
                    width,
                    height,
                    stride,
                    ..
                } => {
                    if shot.spec.is_some() {
                        return Err(InkError::Order);
                    }
                    let buffer = (format, width, height, stride);
                    shot.spec = Some(admit(region, request.scale, turn, buffer)?);
                    // Before version 3 there is no `buffer_done`.
                    if shot.frame.version() < 3 {
                        copy(&mut shot, session)?;
                    }
                }
                Note::Flags { flags, .. } => shot.y_invert = flags & FLAG_Y_INVERT != 0,
                Note::BufferDone(_) => copy(&mut shot, session)?,
                Note::Ready(_) => {
                    let (Some(spec), Some(storage)) = (&shot.spec, &shot.storage) else {
                        return Err(InkError::Order);
                    };
                    return reduce(spec, turn.inverted(shot.y_invert), region, |offset, row| {
                        storage.file.read_exact_at(row, offset)
                    })
                    .map_err(InkError::Read);
                }
                Note::Failed(_) => return Err(InkError::Failed),
            }
        }
    }
}

/// Allocates the admitted buffer and asks for the copy, once.
fn copy(shot: &mut Shot, session: &Session) -> Result<(), InkError> {
    let Some(spec) = shot.spec.filter(|_| shot.storage.is_none()) else {
        return Err(InkError::Order);
    };
    let storage =
        Storage::create(&spec, &session.shm, &session.link.qh).map_err(InkError::Allocate)?;
    shot.frame.copy(&storage.buffer);
    shot.storage = Some(storage);
    Ok(())
}
