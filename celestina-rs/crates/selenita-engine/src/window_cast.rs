//! One window's picture, asked of niri itself: `org.gnome.Mutter.ScreenCast`
//! `RecordWindow`, which names a PipeWire node on the session's daemon
//! (`--record-window`). The portal is not used for a window: its backend's
//! window path cuts the stream on this compositor (SEL-6). Every call blocks
//! and runs on the recording worker.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, Value};

use crate::portal::PortalError;

const NAME: &str = "org.gnome.Mutter.ScreenCast";
const PATH: &str = "/org/gnome/Mutter/ScreenCast";
const SESSION: &str = "org.gnome.Mutter.ScreenCast.Session";
const STREAM: &str = "org.gnome.Mutter.ScreenCast.Stream";
/// `cursor-mode`: the pointer drawn into the picture.
const CURSOR_EMBEDDED: u32 = 1;
/// How long a method call may take.
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
/// How long niri gets to name the stream's node.
const NODE_DEADLINE: Duration = Duration::from_secs(10);

/// What the session or the stream said.
enum Said {
    Node(u32),
    Closed,
}

/// An open cast of one window; dropping it stops the cast.
pub struct WindowCast {
    session: Proxy<'static>,
    closed: Arc<AtomicBool>,
}

impl WindowCast {
    /// niri ended the cast: the window closed.
    #[must_use]
    pub fn gone(&self) -> bool {
        self.closed.load(Ordering::SeqCst)
    }
}

impl Drop for WindowCast {
    fn drop(&mut self) {
        if let Err(error) = self.session.call::<_, _, ()>("Stop", &()) {
            if !self.gone() {
                eprintln!("selenita: the window cast did not stop: {error}");
            }
        }
    }
}

/// Starts casting the window `window` (niri's id) and returns the node.
///
/// # Errors
///
/// [`PortalError`] for the bus, a window niri does not have, or no node in
/// time.
pub fn open(window: u64) -> Result<(WindowCast, u32), PortalError> {
    let connection: Connection = zbus::blocking::connection::Builder::session()?
        .method_timeout(CALL_TIMEOUT)
        .build()?;
    let cast = Proxy::new(&connection, NAME, PATH, NAME)?;
    let none = HashMap::<&str, Value<'_>>::new();
    let path: OwnedObjectPath = cast.call("CreateSession", &(none,))?;
    let session: Proxy<'static> = Proxy::new(&connection, NAME, path, SESSION)?;

    let closed = Arc::new(AtomicBool::new(false));
    let (said, heard) = mpsc::channel();
    let mut closings = session.receive_signal("Closed")?;
    let (flag, tell) = (Arc::clone(&closed), said.clone());
    spawn("selenita-cast-closed", move || {
        if closings.next().is_some() {
            flag.store(true, Ordering::SeqCst);
            let _ = tell.send(Said::Closed);
        }
    })?;
    // From here an early return stops the session.
    let open = WindowCast { session, closed };

    let mut options = HashMap::new();
    options.insert("window-id", Value::U64(window));
    options.insert("cursor-mode", Value::U32(CURSOR_EMBEDDED));
    options.insert("is-recording", Value::Bool(true));
    let path: OwnedObjectPath = open.session.call("RecordWindow", &(options,))?;
    let stream: Proxy<'static> = Proxy::new(&connection, NAME, path, STREAM)?;
    let mut added = stream.receive_signal("PipeWireStreamAdded")?;
    spawn("selenita-cast-node", move || {
        if let Some(message) = added.next() {
            if let Ok(node) = message.body().deserialize::<u32>() {
                let _ = said.send(Said::Node(node));
            }
        }
    })?;
    open.session.call::<_, _, ()>("Start", &())?;

    match heard.recv_timeout(NODE_DEADLINE) {
        Ok(Said::Node(node)) => Ok((open, node)),
        Ok(Said::Closed) => Err(PortalError::Bus("niri closed the window cast".to_owned())),
        Err(_) => Err(PortalError::Timeout("PipeWireStreamAdded")),
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), PortalError> {
    std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
        .map(|_| ())
        .map_err(|error| PortalError::Bus(error.to_string()))
}
