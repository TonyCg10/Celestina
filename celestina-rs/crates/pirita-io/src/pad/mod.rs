//! Gamepad navigation: one thread reads every pad, posts `PadEvent`s, never grabs a device.
//! Hot-plug by inotify on `/dev/input`.

mod devices;
pub mod map;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use rustix::event::{poll, PollFd, PollFlags, Timespec};

use devices::{Change, Pad, Watch, INPUT_DIR};

/// A direction of navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

/// What a gamepad asks of the interface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadEvent {
    Nav(Dir),
    Accept,
    Back,
    Menu,
    Guide,
}

/// Sony's USB vendor id: DualSense, DualSense Edge and DualShock 4.
const SONY_VENDOR: u16 = 0x054c;

/// Which glyph set a pad's buttons are drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadKind {
    Sony,
    Generic,
}

/// The kind of pad whose USB vendor id is `vendor`. Turmalina's virtual pad
/// claims to be an Xbox one, but the hands are on a DualSense.
pub fn kind_of(vendor: u16, name: Option<&str>) -> PadKind {
    if vendor == SONY_VENDOR || name.is_some_and(|name| name.contains("Turmalina")) {
        PadKind::Sony
    } else {
        PadKind::Generic
    }
}

/// The device the person used last, which decides the hint bar's glyphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputDevice {
    Keys,
    Pad(PadKind),
}

/// The last input device and how many times it changed, so a view can start
/// one fade per change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LastInput {
    device: InputDevice,
    changes: u32,
}

impl Default for LastInput {
    fn default() -> Self {
        Self {
            device: InputDevice::Keys,
            changes: 0,
        }
    }
}

impl LastInput {
    /// Records an input; true when the device differs from the last one.
    pub fn note(&mut self, device: InputDevice) -> bool {
        if self.device == device {
            return false;
        }
        self.device = device;
        self.changes = self.changes.wrapping_add(1);
        true
    }

    pub fn device(&self) -> InputDevice {
        self.device
    }

    pub fn changes(&self) -> u32 {
        self.changes
    }
}

/// Longest the thread sleeps, so a stop request is seen within this.
const MAX_WAIT: Duration = Duration::from_millis(250);
/// A new node's permissions (uaccess) arrive after the node: retry the open.
const OPEN_RETRY: Duration = Duration::from_millis(100);
const OPEN_ATTEMPTS: u32 = 10;

/// What the handle tells the reader thread.
struct Ask {
    stop: AtomicBool,
    listen: AtomicBool,
}

/// Owns the reader thread; dropping it stops and joins the thread.
pub struct PadHandle {
    ask: Arc<Ask>,
    thread: Option<JoinHandle<()>>,
}

impl PadHandle {
    /// Whether the pads are read. While they are not, their nodes are closed and the thread
    /// sleeps: a DualSense reports some 250 times a second even when nobody touches it.
    pub fn listen(&self, on: bool) {
        if self.ask.listen.swap(on, Ordering::AcqRel) != on {
            self.wake();
        }
    }

    fn wake(&self) {
        if let Some(thread) = &self.thread {
            thread.thread().unpark();
        }
    }
}

impl Drop for PadHandle {
    fn drop(&mut self) {
        self.ask.stop.store(true, Ordering::Release);
        self.wake();
        if let Some(thread) = self.thread.take() {
            // A panicked reader has nothing left to clean up.
            let _ = thread.join();
        }
    }
}

/// Starts the reader, listening. `post` returns false once its receiver is gone, which ends the thread.
/// If the thread cannot start, the handle is inert: no gamepad navigation.
pub fn spawn(post: impl Fn(PadKind, PadEvent) -> bool + Send + 'static) -> PadHandle {
    let ask = Arc::new(Ask {
        stop: AtomicBool::new(false),
        listen: AtomicBool::new(true),
    });
    let asked = Arc::clone(&ask);
    let thread = std::thread::Builder::new()
        .name("pirita-pad".into())
        .spawn(move || {
            while !asked.stop.load(Ordering::Acquire) {
                if !asked.listen.load(Ordering::Acquire) {
                    std::thread::park();
                } else if !read_while(
                    || !asked.stop.load(Ordering::Acquire) && asked.listen.load(Ordering::Acquire),
                    &post,
                ) {
                    return;
                }
            }
        })
        .ok();
    PadHandle { ask, thread }
}

struct Pending {
    path: PathBuf,
    due: Instant,
    left: u32,
}

/// Opens every pad and reads them while `wanted`; false once `post`'s receiver is gone.
fn read_while(wanted: impl Fn() -> bool, post: &dyn Fn(PadKind, PadEvent) -> bool) -> bool {
    let dir = PathBuf::from(INPUT_DIR);
    let watch = Watch::new(&dir).ok();
    let mut pads: Vec<Pad> = Vec::new();
    for path in devices::event_nodes(&dir) {
        if let Ok(Some(pad)) = devices::open_pad(&path) {
            pads.push(pad);
        }
    }
    let mut pending: Vec<Pending> = Vec::new();

    while wanted() {
        let now = Instant::now();
        let mut wait = MAX_WAIT;
        let deadlines = pads
            .iter()
            .filter_map(|p| p.mapper.next_deadline())
            .chain(pending.iter().map(|p| p.due));
        if let Some(next) = deadlines.min() {
            wait = wait.min(next.saturating_duration_since(now));
        }

        let ready = wait_ready(&pads, watch.as_ref(), wait);
        let now = Instant::now();

        if ready.watch {
            if let Some(watch) = &watch {
                for change in watch.drain(&dir) {
                    match change {
                        Change::Added(path) => pending.push(Pending {
                            path,
                            due: now,
                            left: OPEN_ATTEMPTS,
                        }),
                        Change::Removed(path) => {
                            pads.retain(|p| p.path != path);
                            pending.retain(|p| p.path != path);
                        }
                    }
                }
            }
        }

        let mut i = 0;
        while i < pending.len() {
            if pending[i].due > now {
                i += 1;
                continue;
            }
            match devices::open_pad(&pending[i].path) {
                Ok(Some(pad)) => {
                    pads.push(pad);
                    pending.swap_remove(i);
                }
                Ok(None) => {
                    pending.swap_remove(i);
                }
                Err(_) if pending[i].left > 1 => {
                    pending[i].left -= 1;
                    pending[i].due = now + OPEN_RETRY;
                    i += 1;
                }
                Err(_) => {
                    pending.swap_remove(i);
                }
            }
        }

        let mut out = Vec::new();
        let mut gone = Vec::new();
        for (idx, pad) in pads.iter_mut().enumerate() {
            if ready.pads.get(idx).copied().unwrap_or(false) {
                match devices::read_events(&mut pad.device) {
                    Ok(raws) => {
                        for raw in raws {
                            out.extend(
                                pad.mapper.feed(raw, now).into_iter().map(|e| (pad.kind, e)),
                            );
                        }
                    }
                    Err(_) => gone.push(idx),
                }
            }
            out.extend(pad.mapper.tick(now).into_iter().map(|e| (pad.kind, e)));
        }
        for idx in gone.into_iter().rev() {
            pads.swap_remove(idx);
        }
        for (kind, event) in out {
            if !post(kind, event) {
                return false;
            }
        }
    }
    true
}

struct Ready {
    watch: bool,
    pads: Vec<bool>,
}

/// Waits up to `wait` for the watch or any pad; pads that errored count as ready so the read drops them.
fn wait_ready(pads: &[Pad], watch: Option<&Watch>, wait: Duration) -> Ready {
    let watch_fd = watch.map(Watch::fd);
    let mut fds: Vec<PollFd<'_>> = pads
        .iter()
        .map(|p| PollFd::new(&p.device, PollFlags::IN))
        .collect();
    if let Some(fd) = watch_fd.as_ref() {
        fds.push(PollFd::new(fd, PollFlags::IN));
    }
    let timeout = Timespec {
        tv_sec: 0,
        tv_nsec: i64::from(wait.subsec_nanos()),
    };
    let mut ready = Ready {
        watch: false,
        pads: vec![false; pads.len()],
    };
    match poll(&mut fds, Some(&timeout)) {
        Ok(n) if n > 0 => {
            for (i, fd) in fds.iter().enumerate() {
                let hit = !fd.revents().is_empty();
                if i < pads.len() {
                    ready.pads[i] = hit;
                } else {
                    ready.watch = hit;
                }
            }
        }
        Ok(_) => {}
        Err(_) => std::thread::sleep(wait),
    }
    ready
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reader_told_not_to_listen_sleeps_and_still_stops() {
        let pad = spawn(|_, _| true);
        pad.listen(false);
        pad.listen(true);
        pad.listen(false);
        std::thread::sleep(MAX_WAIT + Duration::from_millis(50));
        let start = Instant::now();
        drop(pad);
        assert!(start.elapsed() < MAX_WAIT, "a parked reader is woken");
    }

    #[test]
    fn sony_vendor_is_sony() {
        assert_eq!(kind_of(0x054c, None), PadKind::Sony);
        assert_eq!(kind_of(0x045e, Some("Xbox 360 pad")), PadKind::Generic);
    }

    #[test]
    fn turmalinas_pad_keeps_playstation_glyphs() {
        assert_eq!(kind_of(0x045e, Some("Turmalina Xbox pad")), PadKind::Sony);
    }

    #[test]
    fn last_input_counts_changes_only() {
        let mut last = LastInput::default();
        assert!(!last.note(InputDevice::Keys));
        assert!(last.note(InputDevice::Pad(PadKind::Sony)));
        assert!(!last.note(InputDevice::Pad(PadKind::Sony)));
        assert!(last.note(InputDevice::Pad(PadKind::Generic)));
        assert!(last.note(InputDevice::Keys));
        assert_eq!(last.changes(), 3);
        assert_eq!(last.device(), InputDevice::Keys);
    }
}
