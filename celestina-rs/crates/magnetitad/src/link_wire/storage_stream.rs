//! Storage streams: a large file of the phone read or written on one bulk
//! stream instead of one request per range, and what the mount keeps per open
//! file to choose between the two.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use magnetita_link::{RecvStream, SendStream};
use magnetita_proto::storage::{Done, OpenRead, OpenWrite, MAX_RANGE};
use magnetita_proto::Envelope;
use tokio::sync::oneshot;
use tokio::time::timeout;

use super::storage::{StorageClient, CLOSED, REQUEST_TIMEOUT};
use crate::lock::LockOk;

/// A file is read or written by range up to here: below it the ranged path
/// costs fewer round trips, and its first window already holds the bytes.
const STREAM_AFTER: u64 = MAX_RANGE as u64;
/// What a wait that made no progress for [`REQUEST_TIMEOUT`] answers.
const STALLED: &str = "the phone did not answer";
/// Why a read of a file that lost bytes under its stream fails.
const SHRANK: &str = "the file ended before its size";

/// Why the phone's `done` says an operation failed.
fn refusal(env: Result<Envelope, oneshot::error::RecvError>) -> Result<(), String> {
    let env = env.map_err(|_| CLOSED.to_owned())?;
    let done = Done::decode(&env.body).map_err(|e| e.to_string())?;
    if done.ok {
        Ok(())
    } else {
        Err(done.error)
    }
}

/// A file arriving from the phone, from the offset it was opened at. Dropping
/// it stops the stream, which ends the phone's read.
pub(crate) struct ReadStream {
    stream: RecvStream,
}

impl ReadStream {
    pub(crate) async fn open(
        client: &StorageClient,
        path: &str,
        offset: u64,
    ) -> Result<Self, String> {
        let (request, transfer, expected) = client.reserve_stream()?;
        let open = OpenRead {
            request,
            path: path.to_owned(),
            offset,
            transfer,
        };
        let mut refused = client.post(OpenRead::KIND, open.encode(), request)?;
        let stream = timeout(REQUEST_TIMEOUT, async {
            tokio::select! {
                stream = expected.stream() => stream.map_err(|e| e.to_string()),
                done = &mut refused => Err(refusal(done)
                    .err()
                    .unwrap_or_else(|| "a read answered done".into())),
            }
        })
        .await
        .unwrap_or_else(|_| Err(STALLED.into()));
        client.forget_request(request);
        Ok(Self { stream: stream? })
    }

    /// The next `len` bytes, fewer only where the stream ends; a reset
    /// stream is an error.
    pub(crate) async fn next(&mut self, len: usize) -> Result<Vec<u8>, String> {
        let mut out = vec![0; len];
        let mut got = 0;
        // One deadline for the whole call, so a peer dripping bytes cannot
        // hold the file system's thread.
        timeout(REQUEST_TIMEOUT, async {
            while got < len {
                match self.stream.read(&mut out[got..]).await {
                    Ok(Some(n)) => got += n,
                    Ok(None) => break,
                    Err(e) => return Err(e.to_string()),
                }
            }
            Ok(())
        })
        .await
        .map_err(|_| STALLED.to_owned())??;
        out.truncate(got);
        Ok(out)
    }
}

/// A file going to the phone. [`Self::finish`] is what says it got there:
/// the bytes of a [`Self::push`] are only queued.
pub(crate) struct WriteStream {
    stream: SendStream,
    done: oneshot::Receiver<Envelope>,
    /// The offset the next byte pushed lands at.
    end: u64,
}

impl WriteStream {
    pub(crate) async fn open(
        client: &StorageClient,
        path: &str,
        offset: u64,
    ) -> Result<Self, String> {
        let (request, transfer) = client.stream_ids();
        let open = OpenWrite {
            request,
            path: path.to_owned(),
            offset,
            transfer,
        };
        let ready = client.post(OpenWrite::KIND, open.encode(), request)?;
        let ready = timeout(REQUEST_TIMEOUT, ready).await;
        if ready.is_err() {
            client.forget_request(request);
        }
        refusal(ready.map_err(|_| STALLED.to_owned())?)?;
        // Registered before a byte leaves, so no `done` finds nobody waiting.
        let done = client.register(request)?;
        let stream = timeout(REQUEST_TIMEOUT, client.open_stream(transfer))
            .await
            .map_err(|_| STALLED.to_owned())??;
        Ok(Self {
            stream,
            done,
            end: offset,
        })
    }

    pub(crate) async fn push(&mut self, bytes: &[u8]) -> Result<(), String> {
        if let Ok(env) = self.done.try_recv() {
            return Err(refusal(Ok(env))
                .err()
                .unwrap_or_else(|| "the phone ended the write early".into()));
        }
        match timeout(REQUEST_TIMEOUT, self.stream.write_all(bytes)).await {
            Ok(Ok(())) => {
                self.end += bytes.len() as u64;
                Ok(())
            }
            Ok(Err(e)) => {
                // The phone stopped the stream; its `done` says why.
                let why = timeout(REQUEST_TIMEOUT, &mut self.done).await;
                Err(why
                    .ok()
                    .and_then(|done| refusal(done).err())
                    .unwrap_or_else(|| e.to_string()))
            }
            Err(_) => Err(STALLED.into()),
        }
    }

    /// Ends the file and waits until the phone says it is on its disk.
    pub(crate) async fn finish(mut self) -> Result<(), String> {
        // A stream the phone already stopped cannot finish; its `done` says why.
        let _ = self.stream.finish();
        let delivered = timeout(REQUEST_TIMEOUT, self.stream.stopped()).await;
        if delivered.is_err() {
            return Err(STALLED.into());
        }
        refusal(
            timeout(REQUEST_TIMEOUT, &mut self.done)
                .await
                .map_err(|_| STALLED.to_owned())?,
        )
    }
}

/// A reset on every way out: a dropped quinn stream is a finished one, which
/// the phone would take for the whole file. After [`WriteStream::finish`] saw
/// the bytes delivered, the reset changes nothing.
impl Drop for WriteStream {
    fn drop(&mut self) {
        let _ = self.stream.reset(0u32.into());
    }
}

/// The reads of one open file: ranged until contiguous ones pass
/// [`STREAM_AFTER`], then one stream for as long as they stay so.
#[derive(Default)]
pub(crate) struct Reading {
    /// The stream and the file's size when it was opened.
    stream: Option<(ReadStream, u64)>,
    next: Option<u64>,
    /// Contiguous bytes asked for since the last seek.
    run: u64,
    /// Set once a stream could not be opened, so the handle stays on ranges.
    ranged: bool,
    /// Why a stream broke. Every later read answers it: the kernel asks
    /// again after an error, and a ranged answer for a file that shrank
    /// would end it short.
    failed: Option<String>,
}

impl Reading {
    /// `size` bytes at `offset` of a file of `len`, from the stream; `None`
    /// when a ranged read should serve them.
    pub(crate) async fn read(
        &mut self,
        client: &StorageClient,
        path: &str,
        offset: u64,
        size: u32,
        len: u64,
    ) -> Result<Option<Vec<u8>>, String> {
        if let Some(why) = &self.failed {
            return Err(why.clone());
        }
        let sequential = self.next == Some(offset);
        self.next = Some(offset + u64::from(size));
        let before = if sequential { self.run } else { 0 };
        self.run = before + u64::from(size);
        if !sequential {
            self.stream = None;
            return Ok(None);
        }
        // A file that shrank would answer short and end a copy of it as if
        // whole; one that grew is read by a new stream.
        match self.stream.as_ref().map(|(_, opened)| *opened) {
            Some(opened) if len < opened => return Err(self.fail(SHRANK.into())),
            Some(opened) if len > opened => self.stream = None,
            _ => {}
        }
        if offset >= len {
            return Ok(None);
        }
        let mut stream = match self.stream.take() {
            Some((stream, _)) => stream,
            None if self.ranged || !client.supports_streams() => return Ok(None),
            None if self.run <= STREAM_AFTER => return Ok(None),
            None => match ReadStream::open(client, path, offset).await {
                Ok(stream) => stream,
                Err(why) => {
                    // Refused perhaps because the file is no longer that long.
                    let now = client.stat(path).await?;
                    if now.is_none_or(|entry| entry.size < len) {
                        return Err(self.fail(SHRANK.into()));
                    }
                    crate::runtime::log("storage", &format!("{path:?}: no read stream: {why}"));
                    self.ranged = true;
                    return Ok(None);
                }
            },
        };
        let wanted = u64::from(size).min(len - offset) as usize;
        // The kernel takes a short reply as the end of the file.
        match stream.next(wanted).await {
            Ok(bytes) if bytes.len() == wanted => {
                self.stream = Some((stream, len));
                Ok(Some(bytes))
            }
            Ok(_) => Err(self.fail(SHRANK.into())),
            Err(why) => Err(self.fail(why)),
        }
    }

    fn fail(&mut self, why: String) -> String {
        self.failed = Some(why.clone());
        why
    }

    pub(crate) fn drop_stream(&mut self) {
        self.stream = None;
        self.next = None;
        self.run = 0;
    }
}

/// The writes of one open file: ranged until contiguous ones pass
/// [`STREAM_AFTER`], then a stream for those that continue them.
#[derive(Default)]
pub(crate) struct Writing {
    stream: Option<WriteStream>,
    next: Option<u64>,
    /// Contiguous bytes written since the last flush.
    run: u64,
    ranged: bool,
    /// The first failure; every later write and flush answers it, so a
    /// `close` after a lost write never succeeds.
    failed: Option<String>,
}

impl Writing {
    /// Takes `bytes` at `offset` into the stream; `false` when a ranged write
    /// should carry them.
    pub(crate) async fn write(
        &mut self,
        client: &StorageClient,
        path: &str,
        offset: u64,
        bytes: &[u8],
    ) -> Result<bool, String> {
        if let Some(why) = &self.failed {
            return Err(why.clone());
        }
        let continues = self.next == Some(offset);
        self.next = Some(offset + bytes.len() as u64);
        if self.stream.is_some() && !continues {
            self.finish().await?;
            self.ranged = true;
        }
        let before = if continues { self.run } else { 0 };
        self.run = before + bytes.len() as u64;
        if self.stream.is_none() {
            if !continues || self.run <= STREAM_AFTER || self.ranged || !client.supports_streams() {
                return Ok(false);
            }
            match WriteStream::open(client, path, offset).await {
                Ok(stream) => self.stream = Some(stream),
                Err(why) => {
                    crate::runtime::log("storage", &format!("{path:?}: no write stream: {why}"));
                    self.ranged = true;
                    return Ok(false);
                }
            }
        }
        let Some(stream) = self.stream.as_mut() else {
            return Ok(false);
        };
        if let Err(why) = stream.push(bytes).await {
            self.stream = None;
            self.failed = Some(why.clone());
            return Err(why);
        }
        Ok(true)
    }

    /// Ends the stream, if there is one, and reports how the writes went.
    pub(crate) async fn finish(&mut self) -> Result<(), String> {
        self.run = 0;
        if let Some(stream) = self.stream.take() {
            if let Err(why) = stream.finish().await {
                self.failed = Some(why);
            }
        }
        match &self.failed {
            Some(why) => Err(why.clone()),
            None => Ok(()),
        }
    }

    /// The offset the open stream reaches: what the file's size is at least,
    /// whatever the phone has stored so far.
    pub(crate) fn streamed_end(&self) -> u64 {
        self.stream.as_ref().map_or(0, |stream| stream.end)
    }
}

/// One open file of the mount.
pub(crate) struct OpenFile {
    pub(crate) ino: u64,
    /// [`Writing::streamed_end`], readable while the handle is busy.
    pub(crate) end: AtomicU64,
    pub(crate) reading: Mutex<Reading>,
    pub(crate) writing: Mutex<Writing>,
}

/// The mount's open files by file handle.
#[derive(Default)]
pub(crate) struct OpenFiles {
    next: AtomicU64,
    files: Mutex<HashMap<u64, Arc<OpenFile>>>,
}

impl OpenFiles {
    pub(crate) fn open(&self, ino: u64) -> u64 {
        let handle = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        let file = OpenFile {
            ino,
            end: AtomicU64::new(0),
            reading: Mutex::default(),
            writing: Mutex::default(),
        };
        self.files.lock_ok().insert(handle, Arc::new(file));
        handle
    }

    pub(crate) fn get(&self, handle: u64) -> Option<Arc<OpenFile>> {
        self.files.lock_ok().get(&handle).cloned()
    }

    pub(crate) fn close(&self, handle: u64) {
        self.files.lock_ok().remove(&handle);
    }

    pub(crate) fn of(&self, ino: u64) -> Vec<Arc<OpenFile>> {
        let files = self.files.lock_ok();
        files.values().filter(|f| f.ino == ino).cloned().collect()
    }

    /// The least size `ino` has, counting bytes still on their way.
    pub(crate) fn streamed_end(&self, ino: u64) -> u64 {
        let files = self.files.lock_ok();
        let ends = files.values().filter(|f| f.ino == ino);
        ends.map(|f| f.end.load(Ordering::Relaxed))
            .max()
            .unwrap_or(0)
    }
}
