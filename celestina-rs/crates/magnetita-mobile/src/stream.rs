//! Storage streams on the phone (`open_read`, `open_write`): a large file read
//! or written on one bulk QUIC stream, at most a few at a time per session.

use std::fs::{File, OpenOptions};
use std::future::Future;
use std::io::{ErrorKind, Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError};

use magnetita_link::{Expected, LinkError, SendStream, Session};
use magnetita_proto::capability;
use magnetita_proto::storage::{OpenRead, OpenWrite};

use crate::phone::{PhoneSession, STREAM_WAIT};
use crate::storage::{done, local};

/// One disk read or write, reused for the whole file.
const BUFFER: usize = 256 * 1024;

/// The longest a write stream's bytes wait in memory before they are stored.
/// The stream itself may stay quiet for hours: a program writing to the mount
/// slowly pauses, and a dead link ends the stream by itself.
#[cfg(not(test))]
const WRITE_IDLE: std::time::Duration = std::time::Duration::from_secs(1);
#[cfg(test)]
const WRITE_IDLE: std::time::Duration = std::time::Duration::from_millis(100);

/// Stream tasks one session runs at once; a further open is refused.
pub(crate) const MAX_STREAM_TASKS: usize = 4;

impl PhoneSession {
    /// Sends the file under `root` from `offset` to its end on the stream
    /// `transfer`, in a task of its own. A failed or short read resets the
    /// stream; only the whole file ever ends it cleanly.
    pub async fn serve_open_read(&self, root: &Path, m: OpenRead) -> Result<(), LinkError> {
        self.gate(capability::STORAGE)?;
        let request = m.request;
        let path = local(root, &m.path);
        let task = read_task(Arc::clone(&self.session), path, m);
        self.start_stream(request, task).await
    }

    /// Writes the stream `transfer` into the file under `root` from `offset`,
    /// in a task of its own. Answers `done` when ready for the stream (or
    /// refusing it), and again once the bytes are synced or lost.
    pub async fn serve_open_write(&self, root: &Path, m: OpenWrite) -> Result<(), LinkError> {
        self.gate(capability::STORAGE)?;
        let request = m.request;
        let path = local(root, &m.path);
        let task = write_task(Arc::clone(&self.session), path, m);
        self.start_stream(request, task).await
    }

    async fn start_stream(
        &self,
        request: u32,
        task: impl Future<Output = ()> + Send + 'static,
    ) -> Result<(), LinkError> {
        {
            // Dropping the session drops the set, which aborts its tasks.
            let mut streams = self.streams.lock().unwrap_or_else(PoisonError::into_inner);
            while streams.try_join_next().is_some() {}
            if streams.len() < MAX_STREAM_TASKS {
                streams.spawn(task);
                return Ok(());
            }
        }
        self.send_storage(done(request, false, "busy")).await
    }
}

async fn answer(session: &Session, request: u32, result: Result<(), String>) -> bool {
    let env = match result {
        Ok(()) => done(request, true, ""),
        Err(why) => done(request, false, &why),
    };
    session
        .send_message(env.capability, env.kind, env.body)
        .await
        .is_ok()
}

/// Runs file work off the runtime's two workers.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> std::io::Result<T> + Send + 'static,
) -> Result<T, String> {
    match tokio::task::spawn_blocking(work).await {
        Ok(result) => result.map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    }
}

/// A stream that is reset unless finished on purpose: dropping a quinn stream
/// finishes it, which the desktop would read as the end of the file.
struct ResetOnDrop(Option<SendStream>);

impl Drop for ResetOnDrop {
    fn drop(&mut self) {
        if let Some(mut stream) = self.0.take() {
            let _ = stream.reset(1u32.into());
        }
    }
}

/// Opens `path` at `offset`; the bytes left to the end of the file.
fn open_source(path: &Path, offset: u64) -> std::io::Result<(File, u64)> {
    // Checked before the open: opening a FIFO would block.
    if !std::fs::metadata(path)?.is_file() {
        return Err(std::io::Error::other("not a file"));
    }
    let mut file = File::open(path)?;
    let left = file
        .metadata()?
        .len()
        .checked_sub(offset)
        .ok_or_else(|| std::io::Error::other("offset past the end of the file"))?;
    file.seek(SeekFrom::Start(offset))?;
    Ok((file, left))
}

async fn read_task(session: Arc<Session>, path: PathBuf, m: OpenRead) {
    let (mut file, mut left) = match blocking(move || open_source(&path, m.offset)).await {
        Ok(source) => source,
        Err(why) => {
            answer(&session, m.request, Err(why)).await;
            return;
        }
    };
    let mut stream = match session.transfers().open(m.transfer).await {
        Ok(stream) => ResetOnDrop(Some(stream)),
        Err(e) => {
            answer(&session, m.request, Err(e.to_string())).await;
            return;
        }
    };
    let mut buffer = vec![0u8; BUFFER];
    while left > 0 {
        let want = left.min(BUFFER as u64) as usize;
        let read = blocking(move || loop {
            match file.read(&mut buffer[..want]) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Ok(0) => return Err(std::io::Error::other("the file got shorter")),
                Ok(n) => return Ok((file, buffer, n)),
                Err(e) => return Err(e),
            }
        })
        .await;
        let n;
        (file, buffer, n) = match read {
            Ok(read) => read,
            Err(why) => {
                drop(stream);
                answer(&session, m.request, Err(why)).await;
                return;
            }
        };
        let Some(out) = stream.0.as_mut() else {
            return;
        };
        // Stopped by the desktop, or the connection is gone.
        if out.write_all(&buffer[..n]).await.is_err() {
            return;
        }
        left -= n as u64;
    }
    if let Some(mut out) = stream.0.take() {
        let _ = out.finish();
    }
}

fn open_target(path: &Path, offset: u64) -> std::io::Result<File> {
    if std::fs::metadata(path).is_ok_and(|meta| !meta.is_file()) {
        return Err(std::io::Error::other("not a file"));
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(path)?;
    file.seek(SeekFrom::Start(offset))?;
    Ok(file)
}

async fn write_task(session: Arc<Session>, path: PathBuf, m: OpenWrite) {
    // Reserved before the desktop is told to open the stream: the phone
    // stops any stream nobody expects.
    let expected = match session.transfers().expect(m.transfer) {
        Ok(expected) => expected,
        Err(e) => {
            answer(&session, m.request, Err(e.to_string())).await;
            return;
        }
    };
    let file = match blocking(move || open_target(&path, m.offset)).await {
        Ok(file) => file,
        Err(why) => {
            answer(&session, m.request, Err(why)).await;
            return;
        }
    };
    if !answer(&session, m.request, Ok(())).await {
        return;
    }
    let result = receive(expected, file).await;
    answer(&session, m.request, result).await;
}

/// Writes the expected stream into `file` and syncs it. Only a finished
/// stream is a success; returning early drops the stream, which stops it.
async fn receive(expected: Expected, mut file: File) -> Result<(), String> {
    let mut stream = tokio::time::timeout(STREAM_WAIT, expected.stream())
        .await
        .map_err(|_| "the stream did not come".to_owned())?
        .map_err(|e| e.to_string())?;
    let mut buffer = vec![0u8; BUFFER];
    let mut ended = false;
    while !ended {
        let mut filled = 0;
        // Set by the first byte held, so a steady trickle cannot keep it in
        // memory.
        let mut store_by = None;
        while filled < BUFFER && !ended {
            let read = stream.read(&mut buffer[filled..]);
            // `read` is cancel safe, so a timeout loses no byte.
            let read = match store_by {
                None => read.await,
                Some(at) => match tokio::time::timeout_at(at, read).await {
                    Ok(read) => read,
                    Err(_) => break,
                },
            };
            match read.map_err(|e| e.to_string())? {
                Some(n) => {
                    store_by.get_or_insert_with(|| tokio::time::Instant::now() + WRITE_IDLE);
                    filled += n;
                }
                None => ended = true,
            }
        }
        (file, buffer) = blocking(move || {
            file.write_all(&buffer[..filled])?;
            Ok((file, buffer))
        })
        .await?;
    }
    blocking(move || file.sync_all()).await
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use magnetita_proto::storage::{Done, STREAM_TRANSFER_BASE};

    use super::*;
    use crate::phone::tests::{paired, scratch};

    const ID: u32 = STREAM_TRANSFER_BASE;

    fn open_read(path: &str, offset: u64, transfer: u32) -> OpenRead {
        OpenRead {
            request: transfer - ID,
            path: path.into(),
            offset,
            transfer,
        }
    }

    fn open_write(path: &str, offset: u64) -> OpenWrite {
        OpenWrite {
            request: 9,
            path: path.into(),
            offset,
            transfer: ID,
        }
    }

    async fn done_of(desktop: &Session) -> Done {
        let env = tokio::time::timeout(Duration::from_secs(5), desktop.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (env.capability, env.kind),
            (capability::STORAGE, Done::KIND)
        );
        Done::decode(&env.body).unwrap()
    }

    async fn idle(phone: &PhoneSession) {
        tokio::time::timeout(Duration::from_secs(2), async {
            loop {
                {
                    let mut streams = phone.streams.lock().unwrap();
                    while streams.try_join_next().is_some() {}
                    if streams.is_empty() {
                        return;
                    }
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        })
        .await
        .unwrap();
    }

    /// A shared root holding `big`, large enough to fill the stream's window.
    fn root(tag: &str) -> (PathBuf, PathBuf) {
        let dir = scratch(tag);
        let root = dir.join("root");
        std::fs::create_dir_all(&root).unwrap();
        File::create(root.join("big"))
            .unwrap()
            .set_len(32 * 1024 * 1024)
            .unwrap();
        (dir, root)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_read_stream_carries_the_file_from_the_offset() {
        let (dir, root) = root("stream-read");
        let bytes: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(root.join("a"), &bytes).unwrap();
        let (_endpoint, desktop, phone) = paired(&dir).await;
        let expected = desktop.transfers().expect(ID).unwrap();
        phone
            .serve_open_read(&root, open_read("a", 5, ID))
            .await
            .unwrap();
        let mut stream = expected.stream().await.unwrap();
        assert_eq!(stream.read_to_end(1 << 20).await.unwrap(), bytes[5..]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_stopped_read_stream_ends_the_task() {
        let (dir, root) = root("stream-stop");
        let (_endpoint, desktop, phone) = paired(&dir).await;
        let expected = desktop.transfers().expect(ID).unwrap();
        phone
            .serve_open_read(&root, open_read("big", 0, ID))
            .await
            .unwrap();
        let mut stream = expected.stream().await.unwrap();
        stream.stop(0u32.into()).unwrap();
        idle(&phone).await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_file_that_shrinks_resets_the_stream() {
        let (dir, root) = root("stream-short");
        let (_endpoint, desktop, phone) = paired(&dir).await;
        let expected = desktop.transfers().expect(ID).unwrap();
        phone
            .serve_open_read(&root, open_read("big", 0, ID))
            .await
            .unwrap();
        let mut stream = expected.stream().await.unwrap();
        File::create(root.join("big")).unwrap();
        assert!(stream.read_to_end(64 << 20).await.is_err());
        assert!(!done_of(&desktop).await.ok);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn opens_past_the_limit_and_of_no_file_are_refused() {
        let (dir, root) = root("stream-busy");
        let (_endpoint, desktop, phone) = paired(&dir).await;
        phone
            .serve_open_read(&root, open_read("absent", 0, ID + 9))
            .await
            .unwrap();
        assert!(!done_of(&desktop).await.ok);
        idle(&phone).await;
        for i in 0..=MAX_STREAM_TASKS as u32 {
            phone
                .serve_open_read(&root, open_read("big", 0, ID + i))
                .await
                .unwrap();
        }
        let refused = done_of(&desktop).await;
        assert_eq!(
            (refused.request, refused.error.as_str()),
            (MAX_STREAM_TASKS as u32, "busy")
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_write_stream_is_synced_then_done() {
        let (dir, root) = root("stream-write");
        std::fs::write(root.join("a"), b"head").unwrap();
        let (_endpoint, desktop, phone) = paired(&dir).await;
        phone
            .serve_open_write(&root, open_write("a", 4))
            .await
            .unwrap();
        assert!(done_of(&desktop).await.ok);
        let bytes: Vec<u8> = (0..700_000u32).map(|i| (i % 251) as u8).collect();
        let mut stream = desktop.transfers().open(ID).await.unwrap();
        stream.write_all(&bytes).await.unwrap();
        stream.finish().unwrap();
        assert!(done_of(&desktop).await.ok);
        let written = std::fs::read(root.join("a")).unwrap();
        assert_eq!(&written[..4], b"head");
        assert_eq!(written[4..], bytes);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_write_that_fails_answers_done_with_the_reason() {
        let (dir, root) = root("stream-fail");
        let (_endpoint, desktop, phone) = paired(&dir).await;

        // Refused: one `done`, no stream.
        phone
            .serve_open_write(&root, open_write("no/such", 0))
            .await
            .unwrap();
        let refused = done_of(&desktop).await;
        assert!(!refused.ok && !refused.error.is_empty());

        // A reset stream is not the end of the file.
        phone
            .serve_open_write(&root, open_write("a", 0))
            .await
            .unwrap();
        assert!(done_of(&desktop).await.ok);
        let mut stream = desktop.transfers().open(ID).await.unwrap();
        stream.write_all(b"half").await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        stream.reset(0u32.into()).unwrap();
        assert!(!done_of(&desktop).await.ok);

        // A desktop that goes quiet keeps its stream, its bytes stored.
        phone
            .serve_open_write(&root, open_write("b", 0))
            .await
            .unwrap();
        assert!(done_of(&desktop).await.ok);
        let mut quiet = desktop.transfers().open(ID).await.unwrap();
        quiet.write_all(b"part").await.unwrap();
        tokio::time::sleep(WRITE_IDLE * 5).await;
        assert_eq!(std::fs::read(root.join("b")).unwrap(), b"part");
        quiet.finish().unwrap();
        assert!(done_of(&desktop).await.ok);

        // A full disk.
        let expected = phone.session.transfers().expect(ID + 1).unwrap();
        let mut stream = desktop.transfers().open(ID + 1).await.unwrap();
        stream.write_all(b"data").await.unwrap();
        stream.finish().unwrap();
        let full = OpenOptions::new().write(true).open("/dev/full").unwrap();
        assert!(receive(expected, full).await.is_err());
    }
}
