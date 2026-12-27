//! The picture loader: a keyed, bounded queue of decodes for the pictures an
//! app shows (a wallpaper grid, a history list), built from the pool the
//! Cuprita wallpaper scan used to own.
//!
//! A request is a key, a path and a target size. The files are the person's
//! and may be huge, truncated, not images or FIFOs: each decode goes through
//! `celestina_image::decode_cover_file`, which bounds it, and runs on one of
//! at most `decoders` worker threads, never on the caller's. A newer request
//! for a key drops the older one (queued, or decoded and not polled yet), so
//! a stale picture never comes out. Nothing is cached: a decoded picture
//! waits in the loader only until the next [`Loader::poll`] uploads it, and
//! the textures are the app's to hold and release.
//!
//! The workers start with the requests (none for a loader never asked) and
//! end when the loader drops: a worker mid-decode finishes that one picture,
//! which is bounded by the decoder, and the drop waits for it.
#![forbid(unsafe_code)]

use std::{
    collections::{HashMap, VecDeque},
    panic::{catch_unwind, AssertUnwindSafe},
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    thread::{self, JoinHandle},
};

use celestina_image::{decode_cover_file, decode_fitted_file};

use crate::image::{ImageHandle, ThumbState, Upload};

#[cfg(test)]
mod tests;

/// A decoded picture, straight RGBA8, waiting for the window's next frame to
/// upload it.
#[derive(Clone, PartialEq, Eq)]
pub struct Decoded {
    pub rgba: Vec<u8>,
    /// Width and height in pixels.
    pub size: (u32, u32),
}

impl std::fmt::Debug for Decoded {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Decoded").field("size", &self.size).finish()
    }
}

/// The real decode: `path` covered into `target_px` by `celestina-image`.
/// `None` when the file cannot be read or decoded within its bounds.
pub fn decode_file(path: &Path, target_px: (u32, u32)) -> Option<Decoded> {
    decode_cover_file(path, target_px)
        .ok()
        .map(|decoded| Decoded {
            size: (decoded.width, decoded.height),
            rgba: decoded.rgba,
        })
}

/// [`decode_file`] that keeps the picture's own size when it is smaller than
/// `max_px`: it fits the box, never enlarging.
pub fn decode_fitted(path: &Path, max_px: (u32, u32)) -> Option<Decoded> {
    decode_fitted_file(path, max_px)
        .ok()
        .map(|decoded| Decoded {
            size: (decoded.width, decoded.height),
            rgba: decoded.rgba,
        })
}

/// How a loader decodes a file (the tests' and the fake mode's stand-ins).
type Decode = dyn Fn(&Path, (u32, u32)) -> Option<Decoded> + Send + Sync;

/// What tells the app a picture is ready to be polled.
type Wake = dyn Fn() + Send + Sync;

struct Job {
    key: u64,
    generation: u64,
    path: PathBuf,
    target: (u32, u32),
}

struct Done {
    key: u64,
    generation: u64,
    picture: Option<Decoded>,
}

#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    done: Vec<Done>,
    closing: bool,
}

struct Shared {
    queue: Mutex<Queue>,
    work: Condvar,
    wake: Mutex<Option<Arc<Wake>>>,
    decode: Box<Decode>,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The keyed, bounded picture loader; see the module's account.
pub struct Loader {
    shared: Arc<Shared>,
    decoders: usize,
    workers: Vec<JoinHandle<()>>,
    /// The generation of the newest request of each key still awaited.
    latest: HashMap<u64, u64>,
    generation: u64,
}

impl std::fmt::Debug for Loader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Loader")
            .field("decoders", &self.decoders)
            .field("pending", &self.latest.len())
            .finish()
    }
}

impl Loader {
    /// A loader that decodes up to `decoders` pictures at once (at least
    /// one) with `celestina-image`. `celestina-image` bounds each decode at
    /// `MAX_DECODE_BYTES` (320 MiB), so this bounds the loader at `decoders`
    /// times that.
    pub fn new(decoders: usize) -> Loader {
        Loader::with_decode(decoders, decode_file)
    }

    /// [`Loader::new`] over any way of decoding a file: the tests' stand-in,
    /// or the real decode slowed down (a fake mode that lets the loading
    /// tiles be looked at).
    pub fn with_decode(
        decoders: usize,
        decode: impl Fn(&Path, (u32, u32)) -> Option<Decoded> + Send + Sync + 'static,
    ) -> Loader {
        Loader {
            shared: Arc::new(Shared {
                queue: Mutex::new(Queue::default()),
                work: Condvar::new(),
                wake: Mutex::new(None),
                decode: Box::new(decode),
            }),
            decoders: decoders.max(1),
            workers: Vec::new(),
            latest: HashMap::new(),
            generation: 0,
        }
    }

    /// Calls `wake`, from a worker's thread, each time a picture is ready
    /// for [`Loader::poll`]: how an app asks its window for a frame.
    /// Replaces the previous one.
    pub fn set_wake(&mut self, wake: impl Fn() + Send + Sync + 'static) {
        *locked(&self.shared.wake) = Some(Arc::new(wake));
    }

    /// How many pictures decode at most at once.
    pub fn decoders(&self) -> usize {
        self.decoders
    }

    /// How many keys are awaited: asked for and not given out by a poll
    /// (nor cancelled) yet.
    pub fn pending(&self) -> usize {
        self.latest.len()
    }

    /// Asks for the picture at `path` covered into `target_px`, under `key`.
    /// A request still awaited for the same key is dropped: its result, if
    /// it ever comes, is not given out. Never blocks.
    pub fn request(&mut self, key: u64, path: PathBuf, target_px: (u32, u32)) {
        self.generation += 1;
        let generation = self.generation;
        self.latest.insert(key, generation);
        {
            let mut queue = locked(&self.shared.queue);
            queue.jobs.retain(|job| job.key != key);
            queue.jobs.push_back(Job {
                key,
                generation,
                path,
                target: target_px,
            });
        }
        self.start_worker();
        self.shared.work.notify_one();
    }

    /// Forgets `key`: nothing of it comes out of a poll, and it is not
    /// decoded if it has not started.
    pub fn cancel(&mut self, key: u64) {
        self.latest.remove(&key);
        locked(&self.shared.queue).jobs.retain(|job| job.key != key);
    }

    /// Forgets every key (the app shows another folder).
    pub fn cancel_all(&mut self) {
        self.latest.clear();
        locked(&self.shared.queue).jobs.clear();
    }

    /// The start of a frame: uploads each picture decoded since the last poll
    /// and gives out its state under its key: `Ready` with the handle the app
    /// now holds (and releases), or `Failed` when the file could not be
    /// decoded or the window refused the upload. Only the newest request of a
    /// key is given out.
    pub fn poll(&mut self, cx: &mut impl Upload) -> Vec<(u64, ThumbState)> {
        self.poll_with(|rgba, size| cx.upload(rgba, size))
    }

    /// [`Loader::poll`] over any way of uploading (an `ImageCx` needs a
    /// window's painter, so the tests give a stand-in).
    pub fn poll_with(
        &mut self,
        mut upload: impl FnMut(&[u8], (u32, u32)) -> Option<ImageHandle>,
    ) -> Vec<(u64, ThumbState)> {
        let done = std::mem::take(&mut locked(&self.shared.queue).done);
        let mut out = Vec::new();
        for Done {
            key,
            generation,
            picture,
        } in done
        {
            if self.latest.get(&key) != Some(&generation) {
                continue;
            }
            self.latest.remove(&key);
            let state = picture
                .and_then(|picture| upload(&picture.rgba, picture.size))
                .map_or(ThumbState::Failed, ThumbState::Ready);
            out.push((key, state));
        }
        out
    }

    /// Starts one more worker while there are fewer than `decoders`. When the
    /// system refuses the thread and no worker runs, the newest job is
    /// answered as unreadable so its key is not awaited forever.
    fn start_worker(&mut self) {
        if self.workers.len() >= self.decoders {
            return;
        }
        let shared = Arc::clone(&self.shared);
        let spawned = thread::Builder::new()
            .name("celestina-pictures".to_owned())
            .spawn(move || work(&shared));
        match spawned {
            Ok(handle) => self.workers.push(handle),
            Err(error) => {
                tracing::warn!(%error, "cannot start a picture decoder");
                if self.workers.is_empty() {
                    {
                        let mut queue = locked(&self.shared.queue);
                        while let Some(job) = queue.jobs.pop_front() {
                            queue.done.push(Done {
                                key: job.key,
                                generation: job.generation,
                                picture: None,
                            });
                        }
                    }
                    self.shared.wake();
                }
            }
        }
    }
}

impl Drop for Loader {
    fn drop(&mut self) {
        {
            let mut queue = locked(&self.shared.queue);
            queue.closing = true;
            queue.jobs.clear();
        }
        self.shared.work.notify_all();
        for worker in self.workers.drain(..) {
            // A worker that unwound has nothing more to say.
            let _ = worker.join();
        }
    }
}

/// A worker: takes the oldest job, decodes it, hands the result over and
/// wakes the app, until the loader closes.
fn work(shared: &Shared) {
    loop {
        let job = {
            let mut queue = locked(&shared.queue);
            loop {
                if queue.closing {
                    return;
                }
                if let Some(job) = queue.jobs.pop_front() {
                    break job;
                }
                queue = shared
                    .work
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        let picture = catch_unwind(AssertUnwindSafe(|| (shared.decode)(&job.path, job.target)))
            .unwrap_or(None);
        locked(&shared.queue).done.push(Done {
            key: job.key,
            generation: job.generation,
            picture,
        });
        shared.wake();
    }
}

impl Shared {
    /// Tells the app a picture is ready. A wake that panics does not take
    /// the worker with it.
    fn wake(&self) {
        let wake = locked(&self.wake).clone();
        if let Some(wake) = wake {
            if catch_unwind(AssertUnwindSafe(|| wake())).is_err() {
                tracing::warn!("pictures: the wake panicked");
            }
        }
    }
}
