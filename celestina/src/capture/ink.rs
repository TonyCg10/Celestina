//! How light the background under an opening menu is: one small screen
//! capture per opening, reduced to a luma grid the menu reads its text ink from.
//!
//! - **Who and when.** The Island asks when a menu or its page opens with
//!   text written straight on the background, once per opening. Nothing here
//!   captures on a timer or by itself.
//! - **What.** One `wlr-screencopy` frame, without the cursor, of the region
//!   the menu will fill, clipped to its output ([`InkRegion::clipped`]). The
//!   shell's own surfaces are in it as they are at that moment.
//! - **What is kept.** Only a [`LumaGrid`]: one mean luminance per cell of
//!   [`CELL`] logical px. The frame is read one row at a time and freed
//!   before the reply. No pixel is logged, written or sent, and `Debug`
//!   prints the grid's size only.
//! - **Bounds.** The compositor's `buffer` event passes [`admit`] before a
//!   byte is allocated: [`check_buffer`], the size the region predicts and
//!   [`MAX_INK_BYTES`]. A request ends at [`INK_TIMEOUT`].
//! - **One at a time.** Each request has a thread and a connection of its
//!   own that end with it. A newer request gives the older one up
//!   ([`InkLink::ask`]) and waits, within its own deadline, until the older
//!   one has let go of [`IN_FLIGHT`]. The overview has another mark: neither
//!   refuses the other.

use std::fmt;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use wayland_client::protocol::wl_output::Transform;

use celestina_paint::Rect;
use celestina_shell::thumbnail::ThumbError;
use celestina_wayland::Sender;

use super::worker::Ticket;
use super::{check_buffer, luma, side_fits, BufferSpec, MAX_SCALE};
use crate::message::Message;
use crate::providers::{Reaper, Worker};

mod wayland;

/// How long one request may take, connection included.
pub const INK_TIMEOUT: Duration = Duration::from_millis(100);
/// The most bytes the frame of one request may hold: a whole 4K output.
pub const MAX_INK_BYTES: u64 = 32 * 1024 * 1024;
/// The side of a grid cell, in logical px.
const CELL: u32 = 8;
/// How often a request looks whether the one before it has let go.
const MARK_POLL: Duration = Duration::from_millis(2);

/// The process-wide mark of the live ink captures: at most one runs.
static IN_FLIGHT: AtomicBool = AtomicBool::new(false);

/// A part of an output, in whole logical px from its top left corner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InkRegion {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl InkRegion {
    /// `rect` grown to whole px and cut to an output of size `output`;
    /// `None` when nothing of it is left.
    #[must_use]
    pub fn clipped(rect: Rect, output: (f32, f32)) -> Option<Self> {
        let side = |from: f32, len: f32, max: f32| {
            let max = max.max(0.0).floor();
            let start = from.max(0.0).min(max).floor();
            let end = (from + len).max(start).min(max).ceil();
            (start as i32, (end - start) as u32)
        };
        let (x, w) = side(rect.x, rect.w, output.0);
        let (y, h) = side(rect.y, rect.h, output.1);
        (w > 0 && h > 0).then_some(Self { x, y, w, h })
    }
}

/// What one opening asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct InkRequest {
    /// The opening, echoed in the reply.
    pub opening: u64,
    /// The output's connector name.
    pub output: String,
    pub region: InkRegion,
    /// Buffer pixels per logical pixel, or the ceiling of it.
    pub scale: f64,
}

/// The answer to one request; no grid when the capture failed.
#[derive(Clone, Debug, PartialEq)]
pub struct InkReply {
    pub opening: u64,
    pub grid: Option<LumaGrid>,
}

/// The mean luminance of each cell of a region, row by row.
#[derive(Clone, PartialEq)]
pub struct LumaGrid {
    region: InkRegion,
    cols: usize,
    rows: usize,
    cells: Vec<u8>,
}

impl fmt::Debug for LumaGrid {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "LumaGrid({}x{})", self.cols, self.rows)
    }
}

impl LumaGrid {
    /// How light what lies under `rect` is, 0 to 255, in the output's logical
    /// px: the mean of the cells it touches, or of the nearest ones where it
    /// lies outside the grid; 0 with no cell.
    #[must_use]
    pub fn mean(&self, rect: Rect) -> f32 {
        let span = |from: f32, len: f32, origin: i32, count: usize| {
            let cell = CELL as f32;
            let from = from - origin as f32;
            let last = count.saturating_sub(1);
            // The casts saturate: what lies before the grid is cell 0.
            let first = ((from / cell).floor() as usize).min(last);
            let end = ((from + len) / cell).ceil() as usize;
            first..=end.saturating_sub(1).clamp(first, last)
        };
        let cols = span(rect.x, rect.w, self.region.x, self.cols);
        let rows = span(rect.y, rect.h, self.region.y, self.rows);
        let (mut sum, mut count) = (0.0, 0.0);
        for row in rows {
            for cell in cols
                .clone()
                .filter_map(|col| self.cells.get(row * self.cols + col))
            {
                sum += f32::from(*cell);
                count += 1.0;
            }
        }
        if count > 0.0 {
            sum / count
        } else {
            0.0
        }
    }

    /// A grid over `region` whose cells `luma_at(column, row)` gives.
    #[cfg(test)]
    pub(crate) fn of(region: InkRegion, luma_at: impl Fn(usize, usize) -> u8) -> Self {
        let cols = region.w.div_ceil(CELL) as usize;
        let rows = region.h.div_ceil(CELL) as usize;
        let cells = (0..rows)
            .flat_map(|row| (0..cols).map(move |col| (col, row)))
            .map(|(col, row)| luma_at(col, row))
            .collect();
        Self {
            region,
            cols,
            rows,
            cells,
        }
    }
}

/// Why the compositor's buffer was refused.
#[derive(Debug, PartialEq, thiserror::Error)]
pub enum BufferRefusal {
    #[error(transparent)]
    Buffer(#[from] ThumbError),
    #[error("a {width}x{height} frame does not match the region's size and scale")]
    Mismatch { width: u32, height: u32 },
    #[error("a frame of {0} bytes is past the budget")]
    Budget(u64),
}

/// How a frame's pixels lie over the picture. The compositor sends a frame
/// as the output scans it out, so one of a turned output comes turned.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Turn {
    /// The frame's columns are the picture's rows.
    swap: bool,
    /// The picture's column runs against the frame side it comes from.
    back_x: bool,
    /// The same of the picture's row.
    back_y: bool,
}

impl Turn {
    /// The turn of an output's frames.
    #[must_use]
    pub fn of(transform: Transform) -> Self {
        let (swap, back_x, back_y) = match transform {
            Transform::_90 => (true, true, false),
            Transform::_180 => (false, true, true),
            Transform::_270 => (true, false, true),
            Transform::Flipped => (false, true, false),
            Transform::Flipped90 => (true, false, false),
            Transform::Flipped180 => (false, false, true),
            Transform::Flipped270 => (true, true, true),
            _ => (false, false, false),
        };
        Self {
            swap,
            back_x,
            back_y,
        }
    }

    /// This turn over a frame whose rows come bottom first.
    #[must_use]
    pub fn inverted(mut self, y_invert: bool) -> Self {
        if self.swap {
            self.back_x ^= y_invert;
        } else {
            self.back_y ^= y_invert;
        }
        self
    }
}

/// The announced buffer `(format, width, height, stride)`, checked for
/// `region` at `scale` before anything is allocated.
///
/// # Errors
///
/// The refusal.
pub fn admit(
    region: InkRegion,
    scale: f64,
    turn: Turn,
    (format, width, height, stride): (u32, u32, u32, u32),
) -> Result<BufferSpec, BufferRefusal> {
    let spec = check_buffer(format, width, height, stride)?;
    let scale_ok = scale.is_finite() && scale > 0.0 && scale <= MAX_SCALE;
    let (w, h) = if turn.swap {
        (height, width)
    } else {
        (width, height)
    };
    if !(scale_ok && side_fits(region.w, w, scale) && side_fits(region.h, h, scale)) {
        return Err(BufferRefusal::Mismatch { width, height });
    }
    if spec.bytes() > MAX_INK_BYTES {
        return Err(BufferRefusal::Budget(spec.bytes()));
    }
    Ok(spec)
}

/// The grid of `region` from its frame, described by `spec`.
/// `read_row(offset, bytes)` fills `bytes` from `offset` of the frame, one
/// row per call; `turn` says how the frame lies.
///
/// # Errors
///
/// The failure to read a row.
pub fn reduce(
    spec: &BufferSpec,
    turn: Turn,
    region: InkRegion,
    mut read_row: impl FnMut(u64, &mut [u8]) -> io::Result<()>,
) -> io::Result<LumaGrid> {
    let cols = region.w.div_ceil(CELL) as usize;
    let rows = region.h.div_ceil(CELL) as usize;
    // The cell of a pixel's centre along a side of `px` buffer pixels.
    let cell_of = |at: u32, px: u32, logical: u32, back: bool| {
        let at = if back { px - 1 - at } else { at };
        let centre = (u64::from(at) * 2 + 1) * u64::from(logical) / (u64::from(px) * 2);
        centre as usize / CELL as usize
    };
    // What a step along the frame's row, or down to its next one, adds to
    // the index of the cell.
    let along: Vec<usize> = (0..spec.width)
        .map(|x| match turn.swap {
            false => cell_of(x, spec.width, region.w, turn.back_x),
            true => cell_of(x, spec.width, region.h, turn.back_y) * cols,
        })
        .collect();
    let mut sums = vec![(0_u64, 0_u64); cols * rows];
    let mut bytes = vec![0_u8; spec.width as usize * 4];
    for y in 0..spec.height {
        read_row(u64::from(y) * u64::from(spec.stride), &mut bytes)?;
        let start = match turn.swap {
            false => cell_of(y, spec.height, region.h, turn.back_y) * cols,
            true => cell_of(y, spec.height, region.w, turn.back_x),
        };
        // Both accepted formats are little-endian: blue, green, red, alpha.
        for (pixel, col) in bytes.as_chunks::<4>().0.iter().zip(&along) {
            if let Some((sum, count)) = sums.get_mut(start + col) {
                *sum += luma(pixel[2], pixel[1], pixel[0]);
                *count += 1;
            }
        }
    }
    let cells = sums
        .into_iter()
        .map(|(sum, count)| sum.checked_div(count).unwrap_or(0).min(255) as u8)
        .collect();
    Ok(LumaGrid {
        region,
        cols,
        rows,
        cells,
    })
}

/// What turns a request into a grid: the compositor, or a test's stand-in.
pub trait Taker: Send + 'static {
    /// The grid of `request`, or `None` past `deadline`, when `shutdown` is
    /// raised or on a failure, which it logs in one line.
    fn take(
        self,
        request: &InkRequest,
        deadline: Instant,
        shutdown: &AtomicBool,
    ) -> Option<LumaGrid>;
}

/// Starts the thread that serves `request` over `taker`, once `in_flight` is
/// free. `publish` gets the one reply, unless `shutdown` was raised.
///
/// # Errors
///
/// The failure to start the thread.
pub fn spawn(
    taker: impl Taker,
    request: InkRequest,
    publish: impl FnOnce(InkReply) + Send + 'static,
    shutdown: &Arc<AtomicBool>,
    in_flight: &'static AtomicBool,
) -> io::Result<Worker> {
    let flag = Arc::clone(shutdown);
    Worker::spawn("menu-ink", shutdown, move || {
        let deadline = Instant::now() + INK_TIMEOUT;
        let ticket = loop {
            if flag.load(Ordering::Acquire) {
                return;
            }
            let ticket = Ticket::take(in_flight);
            if ticket.is_some() || Instant::now() >= deadline {
                break ticket;
            }
            thread::sleep(MARK_POLL);
        };
        let grid = ticket.and_then(|_held| taker.take(&request, deadline, &flag));
        if !flag.load(Ordering::Acquire) {
            publish(InkReply {
                opening: request.opening,
                grid,
            });
        }
    })
}

/// How a request comes to be served: the seam between the rules and the
/// compositor.
pub trait Spawner {
    /// Starts a worker for `request`. `shutdown` must be a flag of its own.
    ///
    /// # Errors
    ///
    /// The failure to start the thread.
    fn spawn(&self, request: InkRequest, shutdown: &Arc<AtomicBool>) -> io::Result<Worker>;
}

/// The real spawner: the session's compositor, the reply into the loop as
/// [`Message::MenuInk`].
#[derive(Clone)]
pub struct Live(pub Sender<Message>);

impl Spawner for Live {
    fn spawn(&self, request: InkRequest, shutdown: &Arc<AtomicBool>) -> io::Result<Worker> {
        let sender = self.0.clone();
        spawn(
            wayland::WaylandTaker,
            request,
            move |reply| {
                let _ = sender.send(Message::MenuInk(reply));
            },
            shutdown,
            &IN_FLIGHT,
        )
    }
}

/// The app's hold on the request in flight. Nothing is joined on the loop's
/// thread.
#[derive(Debug, Default)]
pub struct InkLink {
    running: Option<(u64, Arc<AtomicBool>, Worker)>,
}

impl InkLink {
    /// Serves `request` through `spawner`, giving up the one in flight: a
    /// menu that opens takes the place of the one before it.
    ///
    /// # Errors
    ///
    /// The failure to start the worker; the menu then keeps its own ink.
    pub fn ask(&mut self, request: InkRequest, spawner: &dyn Spawner) -> io::Result<()> {
        self.cancel();
        let shutdown = Arc::new(AtomicBool::new(false));
        let opening = request.opening;
        let worker = spawner.spawn(request, &shutdown)?;
        self.running = Some((opening, shutdown, worker));
        Ok(())
    }

    /// The reply of `opening` arrived: its worker is done.
    pub fn replied(&mut self, opening: u64) {
        if self.running.as_ref().is_some_and(|(of, ..)| *of == opening) {
            self.cancel();
        }
    }

    /// Gives up the request in flight, if any.
    pub fn cancel(&mut self) {
        if let Some((_, shutdown, worker)) = self.running.take() {
            shutdown.store(true, Ordering::Release);
            drop(Reaper::spawn("menu-ink", move || drop(worker)));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::sync::mpsc;

    use super::*;

    const REGION: InkRegion = InkRegion {
        x: 100,
        y: 50,
        w: 160,
        h: 80,
    };

    fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect { x, y, w, h }
    }

    /// The grid of `region` at `scale` when buffer pixel `(x, y)` of `(w, h)`
    /// is the grey `grey(x / w, y / h)`. Rows carry 8 bytes of padding.
    fn shot(
        region: InkRegion,
        scale: f64,
        invert: bool,
        grey: impl Fn(f64, f64) -> u8,
    ) -> LumaGrid {
        let px = |side: u32| (f64::from(side) * scale).round() as u32;
        let (w, h) = (px(region.w), px(region.h));
        let stride = w * 4 + 8;
        let Ok(spec) = admit(region, scale.ceil(), Turn::default(), (1, w, h, stride)) else {
            panic!("the buffer was refused");
        };
        let grid = reduce(
            &spec,
            Turn::default().inverted(invert),
            region,
            |offset, bytes| {
                let y = offset / u64::from(stride);
                assert_eq!(offset % u64::from(stride), 0);
                assert_eq!(bytes.len(), w as usize * 4);
                for (x, pixel) in bytes.chunks_exact_mut(4).enumerate() {
                    let v = grey(x as f64 / f64::from(w), y as f64 / f64::from(h));
                    pixel.copy_from_slice(&[v, v, v, 0]);
                }
                Ok(())
            },
        );
        match grid {
            Ok(grid) => grid,
            Err(err) => panic!("{err}"),
        }
    }

    /// Whether the cells under `rect` are on the light side of the scale.
    fn is_bright(grid: &LumaGrid, rect: Rect) -> bool {
        grid.mean(rect) > 127.0
    }

    #[test]
    fn a_grid_says_light_or_dark_at_every_scale() {
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let light = shot(REGION, scale, false, |_, _| 230);
            assert_eq!((light.cols, light.rows), (20, 10), "at {scale}");
            assert!(light.cells.iter().all(|c| *c >= 229), "at {scale}");
            assert!(is_bright(&light, rect(110.0, 60.0, 50.0, 16.0)));
            let dark = shot(REGION, scale, false, |_, _| 20);
            assert!(!is_bright(&dark, rect(110.0, 60.0, 50.0, 16.0)));
        }
    }

    #[test]
    fn each_rect_reads_the_cells_under_it() {
        for scale in [1.0, 1.25, 2.0] {
            // Light on the left half, dark on the right.
            let grid = shot(REGION, scale, false, |x, _| if x < 0.5 { 240 } else { 10 });
            assert!(is_bright(&grid, rect(104.0, 60.0, 40.0, 16.0)));
            assert!(!is_bright(&grid, rect(200.0, 60.0, 40.0, 16.0)));
            // Mostly over the light half, then mostly over the dark one.
            assert!(is_bright(&grid, rect(108.0, 60.0, 88.0, 16.0)));
            assert!(!is_bright(&grid, rect(156.0, 60.0, 88.0, 16.0)));
        }
    }

    #[test]
    fn a_rect_outside_the_grid_reads_the_nearest_cells() {
        let grid = shot(REGION, 1.0, false, |_, y| if y > 0.5 { 240 } else { 10 });
        assert!(!is_bright(&grid, rect(120.0, -400.0, 40.0, 16.0)), "above");
        assert!(is_bright(&grid, rect(120.0, 900.0, 40.0, 16.0)), "below");
        assert!(!is_bright(&grid, rect(-900.0, 52.0, 40.0, 16.0)), "left");
        assert!(is_bright(&grid, rect(5000.0, 120.0, 40.0, 4.0)), "right");
        assert!(!is_bright(&grid, rect(f32::NAN, f32::NAN, 0.0, 0.0)));
    }

    /// Class: compositor frames read without the output's transform.
    #[test]
    fn a_frame_of_a_turned_output_is_read_upright() {
        // Where the picture's top left corner lies in the frame, as niri
        // turns it: (right, bottom).
        for (transform, corner) in [
            (Transform::Normal, (false, false)),
            (Transform::_90, (false, true)),
            (Transform::_180, (true, true)),
            (Transform::_270, (true, false)),
            (Transform::Flipped, (true, false)),
            (Transform::Flipped90, (false, false)),
            (Transform::Flipped180, (false, true)),
            (Transform::Flipped270, (true, true)),
        ] {
            let turn = Turn::of(transform);
            let (w, h) = if turn.swap { (80, 160) } else { (160, 80) };
            let Ok(spec) = admit(REGION, 1.0, turn, (1, w, h, w * 4)) else {
                panic!("{transform:?} was refused");
            };
            let grid = reduce(&spec, turn, REGION, |offset, bytes| {
                let low = offset / u64::from(w * 4) >= u64::from(h / 2);
                for (x, pixel) in bytes.chunks_exact_mut(4).enumerate() {
                    let right = x >= w as usize / 2;
                    pixel.fill(if (right, low) == corner { 240 } else { 10 });
                }
                Ok(())
            });
            let Ok(grid) = grid else {
                panic!("{transform:?} was not read");
            };
            assert!(
                is_bright(&grid, rect(104.0, 52.0, 60.0, 24.0)),
                "{transform:?}"
            );
            assert!(
                !is_bright(&grid, rect(190.0, 52.0, 60.0, 24.0)),
                "{transform:?}"
            );
            assert!(
                !is_bright(&grid, rect(104.0, 96.0, 60.0, 24.0)),
                "{transform:?}"
            );
        }
    }

    #[test]
    fn an_inverted_frame_is_read_upright() {
        let grid = shot(REGION, 1.0, true, |_, y| if y < 0.5 { 240 } else { 10 });
        assert!(!is_bright(&grid, rect(120.0, 52.0, 40.0, 16.0)));
        assert!(is_bright(&grid, rect(120.0, 110.0, 40.0, 16.0)));
    }

    #[test]
    fn a_row_that_cannot_be_read_gives_no_grid() {
        let spec = admit(REGION, 1.0, Turn::default(), (0, 160, 80, 640));
        let Ok(spec) = spec else {
            panic!("the buffer was refused");
        };
        let grid = reduce(&spec, Turn::default(), REGION, |_, _| {
            Err(io::ErrorKind::UnexpectedEof.into())
        });
        assert!(grid.is_err());
    }

    #[test]
    fn a_region_is_cut_to_its_output() {
        let output = (1536.0, 864.0);
        let whole = InkRegion::clipped(rect(10.4, 20.6, 100.0, 50.0), output);
        assert_eq!(
            whole,
            Some(InkRegion {
                x: 10,
                y: 20,
                w: 101,
                h: 51
            })
        );
        let cut = InkRegion::clipped(rect(1500.0, -20.0, 100.0, 60.0), output);
        assert_eq!(
            cut,
            Some(InkRegion {
                x: 1500,
                y: 0,
                w: 36,
                h: 40
            })
        );
        for outside in [
            rect(1600.0, 0.0, 50.0, 50.0),
            rect(0.0, -90.0, 50.0, 50.0),
            rect(0.0, 0.0, 0.0, 50.0),
            rect(f32::NAN, 0.0, f32::NAN, 50.0),
        ] {
            assert_eq!(InkRegion::clipped(outside, output), None, "{outside:?}");
        }
        // A clipped region keeps its cells where they are on the output.
        if let Some(region) = cut {
            let grid = shot(region, 1.25, false, |x, _| if x > 0.5 { 240 } else { 10 });
            assert!(!is_bright(&grid, rect(1500.0, 0.0, 12.0, 16.0)));
            assert!(is_bright(&grid, rect(1522.0, 0.0, 14.0, 16.0)));
        }
    }

    #[test]
    fn a_buffer_past_the_bounds_is_refused_before_it_is_allocated() {
        let refused = |scale: f64, buffer| admit(REGION, scale, Turn::default(), buffer).is_err();
        assert!(!refused(2.0, (0, 200, 100, 800)), "1.25 announced as 2");
        assert!(refused(1.0, (7, 160, 80, 640)), "an unknown format");
        assert!(refused(1.0, (0, 0, 80, 640)), "no width");
        assert!(refused(1.0, (0, 160, 80, 636)), "a stride under a row");
        assert!(refused(1.0, (0, 1920, 1080, 7680)), "the whole output");
        assert!(refused(1.0, (0, 80, 160, 640)), "a turned frame");
        assert!(refused(f64::NAN, (0, 160, 80, 640)), "no scale");
        let huge = InkRegion {
            x: 0,
            y: 0,
            w: 8192,
            h: 8192,
        };
        assert_eq!(
            admit(huge, 1.0, Turn::default(), (0, 8192, 8192, 8192 * 4)),
            Err(BufferRefusal::Budget(256 * 1024 * 1024))
        );
        let uhd = InkRegion {
            x: 0,
            y: 0,
            w: 3840,
            h: 2160,
        };
        assert!(admit(uhd, 1.0, Turn::default(), (0, 3840, 2160, 3840 * 4)).is_ok());
    }

    #[test]
    fn debug_prints_no_cell() {
        let grid = LumaGrid::of(REGION, |_, _| 77);
        assert_eq!(format!("{grid:?}"), "LumaGrid(20x10)");
    }

    fn request(opening: u64) -> InkRequest {
        InkRequest {
            opening,
            output: "DP-1".to_owned(),
            region: REGION,
            scale: 1.0,
        }
    }

    /// Answers with a light grid; the opening 0 fails and the opening 1
    /// lasts until it is given up.
    struct Fake;

    impl Taker for Fake {
        fn take(self, request: &InkRequest, _: Instant, shutdown: &AtomicBool) -> Option<LumaGrid> {
            while request.opening == 1 && !shutdown.load(Ordering::Acquire) {
                thread::sleep(Duration::from_millis(1));
            }
            (request.opening > 1).then(|| LumaGrid::of(request.region, |_, _| 255))
        }
    }

    struct FakeSpawner {
        replies: mpsc::Sender<InkReply>,
        mark: &'static AtomicBool,
        asked: RefCell<Vec<u64>>,
    }

    impl Spawner for FakeSpawner {
        fn spawn(&self, request: InkRequest, shutdown: &Arc<AtomicBool>) -> io::Result<Worker> {
            self.asked.borrow_mut().push(request.opening);
            let replies = self.replies.clone();
            let publish = move |reply| drop(replies.send(reply));
            spawn(Fake, request, publish, shutdown, self.mark)
        }
    }

    fn fake(mark: &'static AtomicBool) -> (FakeSpawner, mpsc::Receiver<InkReply>) {
        let (replies, inbox) = mpsc::channel();
        let asked = RefCell::default();
        (
            FakeSpawner {
                replies,
                mark,
                asked,
            },
            inbox,
        )
    }

    const LONG: Duration = Duration::from_secs(5);

    #[test]
    fn a_failure_is_a_reply_without_a_grid() {
        static MARK: AtomicBool = AtomicBool::new(false);
        let (spawner, inbox) = fake(&MARK);
        let mut link = InkLink::default();
        assert!(link.ask(request(0), &spawner).is_ok());
        let reply = inbox.recv_timeout(LONG);
        assert_eq!(
            reply,
            Ok(InkReply {
                opening: 0,
                grid: None
            })
        );
        link.replied(0);
        assert!(link.running.is_none());
    }

    #[test]
    fn a_newer_opening_gives_the_older_capture_up() {
        static MARK: AtomicBool = AtomicBool::new(false);
        let (spawner, inbox) = fake(&MARK);
        let mut link = InkLink::default();
        assert!(link.ask(request(1), &spawner).is_ok());
        assert!(link.ask(request(2), &spawner).is_ok());
        // Only the newer one answers. Its grid depends on the older thread
        // leaving within the deadline, so it is not asserted.
        assert_eq!(inbox.recv_timeout(LONG).map(|r| r.opening), Ok(2));
        assert_eq!(*spawner.asked.borrow(), [1, 2]);
        link.replied(1);
        assert!(link.running.is_some(), "a stale reply keeps the worker");
        link.cancel();
        assert!(inbox.try_recv().is_err());
    }

    #[test]
    fn a_capture_that_never_ends_leaves_the_next_without_a_grid() {
        static MARK: AtomicBool = AtomicBool::new(true);
        let (spawner, inbox) = fake(&MARK);
        let mut link = InkLink::default();
        assert!(link.ask(request(2), &spawner).is_ok());
        let reply = inbox.recv_timeout(LONG);
        assert_eq!(reply.map(|r| r.grid), Ok(None));
        assert!(MARK.load(Ordering::Acquire), "another's mark stays set");
    }
}
