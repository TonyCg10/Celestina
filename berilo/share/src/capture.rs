//! The capture behind a share: the ScreenCast portal (the person picks a
//! monitor or a window in the portal's own dialog), then `gst-launch-1.0`
//! reading the PipeWire node as Selenita does, scaled to 1920×1080 RGBA at
//! most 30 a second, into [`Latest`]. Dropping the [`Capture`] kills and
//! reaps the child and closes the portal session.

use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, PoisonError,
    },
};

use super::transport::{Latest, FRAME_BYTES, HEIGHT, WIDTH};

const GST: &str = "/usr/bin/gst-launch-1.0";

/// The pipeline: the portal's remote on standard input (fd 0).
fn argv(node: u32, remote: bool) -> Vec<String> {
    let mut source = vec!["-q".to_owned(), "pipewiresrc".to_owned()];
    if remote {
        source.push("fd=0".to_owned());
    }
    source.extend([
        format!("path={node}"),
        "do-timestamp=true".to_owned(),
        "keepalive-time=1000".to_owned(),
        "!".to_owned(),
        "videorate".to_owned(),
        "max-rate=30".to_owned(),
        "drop-only=true".to_owned(),
        "!".to_owned(),
        "videoconvert".to_owned(),
        "!".to_owned(),
        "videoscale".to_owned(),
        "add-borders=true".to_owned(),
        "!".to_owned(),
        format!("video/x-raw,format=RGBA,width={WIDTH},height={HEIGHT},pixel-aspect-ratio=1/1"),
        "!".to_owned(),
        "fdsink".to_owned(),
        "fd=1".to_owned(),
        "sync=false".to_owned(),
    ]);
    source
}

/// What the capture thread tells the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// The portal answered: true when a stream runs.
    Started(bool),
    /// A frame is waiting in [`Latest`].
    Frame,
    /// The stream ended on its own.
    Ended,
}

#[derive(Default)]
struct Shared {
    child: Mutex<Option<Child>>,
    stopped: AtomicBool,
}

fn end_child(shared: &Shared) {
    let child = shared
        .child
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    if let Some(mut child) = child {
        let _ = child.kill();
        let _ = child.wait();
    }
}

pub struct Capture {
    shared: Arc<Shared>,
    pub latest: Latest,
}

impl Capture {
    /// Starts the portal on its own thread; `post` returns false once the
    /// window is gone.
    pub fn start(post: impl Fn(Event) -> bool + Send + 'static) -> Option<Self> {
        let shared = Arc::new(Shared::default());
        let latest = Latest::default();
        let (thread_shared, thread_latest) = (Arc::clone(&shared), latest.clone());
        std::thread::Builder::new()
            .name("berilo-share".to_owned())
            .spawn(move || run(&thread_shared, &thread_latest, &post))
            .ok()?;
        Some(Self { shared, latest })
    }
}

impl Drop for Capture {
    fn drop(&mut self) {
        self.shared.stopped.store(true, Ordering::SeqCst);
        // Still in the portal's dialog: close it.
        selenita_engine::portal::cancel_pending();
        end_child(&self.shared);
    }
}

fn run(shared: &Shared, latest: &Latest, post: &dyn Fn(Event) -> bool) {
    let Ok((session, stream)) = selenita_engine::portal::open_monitor_or_window() else {
        let _ = post(Event::Started(false));
        return;
    };
    if shared.stopped.load(Ordering::SeqCst) {
        return;
    }
    let mut command = Command::new(GST);
    command
        .args(argv(stream.node, stream.fd.is_some()))
        .env_clear()
        .env("PATH", "/usr/bin")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    for key in ["XDG_RUNTIME_DIR", "HOME", "PIPEWIRE_RUNTIME_DIR"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    command.stdin(stream.fd.map_or_else(Stdio::null, Stdio::from));
    let Ok(mut child) = command.spawn() else {
        let _ = post(Event::Started(false));
        return;
    };
    let Some(mut out) = child.stdout.take() else {
        let _ = child.kill();
        let _ = child.wait();
        let _ = post(Event::Started(false));
        return;
    };
    *shared.child.lock().unwrap_or_else(PoisonError::into_inner) = Some(child);
    // Stopped while the child started: the drop may have run already.
    if shared.stopped.load(Ordering::SeqCst) {
        end_child(shared);
        return;
    }
    if !post(Event::Started(true)) {
        end_child(shared);
        return;
    }
    loop {
        let mut frame = vec![0u8; FRAME_BYTES];
        if out.read_exact(&mut frame).is_err() || shared.stopped.load(Ordering::SeqCst) {
            break;
        }
        if latest.put(frame) && !post(Event::Frame) {
            break;
        }
    }
    end_child(shared);
    drop(session);
    if !shared.stopped.load(Ordering::SeqCst) {
        let _ = post(Event::Ended);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pipeline_is_raw_capped_and_scaled() {
        let args = argv(42, true).join(" ");
        assert!(args.contains("pipewiresrc fd=0 path=42"));
        assert!(args.contains("max-rate=30"));
        assert!(args.contains("format=RGBA,width=1920,height=1080"));
        assert!(args.ends_with("fdsink fd=1 sync=false"));
        assert!(
            !args.contains("pulsesrc") && !args.contains("audio"),
            "no audio in v1"
        );
        assert!(!argv(42, false).join(" ").contains("fd=0"));
    }
}
