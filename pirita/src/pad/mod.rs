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

/// Longest the thread sleeps, so a stop request is seen within this.
const MAX_WAIT: Duration = Duration::from_millis(250);
/// A new node's permissions (uaccess) arrive after the node: retry the open.
const OPEN_RETRY: Duration = Duration::from_millis(100);
const OPEN_ATTEMPTS: u32 = 10;

/// Owns the reader thread; dropping it stops and joins the thread.
pub struct PadHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for PadHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            // A panicked reader has nothing left to clean up.
            let _ = thread.join();
        }
    }
}

/// Starts the reader. `post` returns false once its receiver is gone, which ends the thread.
/// If the thread cannot start, the handle is inert: no gamepad navigation.
pub fn spawn(post: impl Fn(PadEvent) -> bool + Send + 'static) -> PadHandle {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let thread = std::thread::Builder::new()
        .name("pirita-pad".into())
        .spawn(move || run(&flag, &post))
        .ok();
    PadHandle { stop, thread }
}

struct Pending {
    path: PathBuf,
    due: Instant,
    left: u32,
}

fn run(stop: &AtomicBool, post: &dyn Fn(PadEvent) -> bool) {
    let dir = PathBuf::from(INPUT_DIR);
    let watch = Watch::new(&dir).ok();
    let mut pads: Vec<Pad> = Vec::new();
    for path in devices::event_nodes(&dir) {
        if let Ok(Some(pad)) = devices::open_pad(&path) {
            pads.push(pad);
        }
    }
    let mut pending: Vec<Pending> = Vec::new();

    while !stop.load(Ordering::Acquire) {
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
                            out.extend(pad.mapper.feed(raw, now));
                        }
                    }
                    Err(_) => gone.push(idx),
                }
            }
            out.extend(pad.mapper.tick(now));
        }
        for idx in gone.into_iter().rev() {
            pads.swap_remove(idx);
        }
        for event in out {
            if !post(event) {
                return;
            }
        }
    }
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
