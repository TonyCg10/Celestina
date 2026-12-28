//! The file chooser through xdg-desktop-portal: `FileChooser.OpenFile` and
//! `SaveFile` on a thread named `celestina-portal`, one request at a time.
#![forbid(unsafe_code)]

use std::{
    collections::HashMap,
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc,
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use async_io::Timer;
use celestina_core::file_uri;
use futures_lite::{future, StreamExt};
use zbus::{
    message::Type,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
    Connection, MatchRule, MessageStream,
};

const THREAD: &str = "celestina-portal";
const PORTAL_NAME: &str = "org.freedesktop.portal.Desktop";
const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// How often a waiting thread looks at its cancel flag; bounds the join when
/// the window closes with a dialog open.
const POLL: Duration = Duration::from_millis(200);

/// A named set of glob patterns the open dialog offers (`*.pdf`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFilter {
    pub name: String,
    pub globs: Vec<String>,
}

impl FileFilter {
    /// The portal's `(sa(us))`; every pattern is a glob (kind 0).
    fn wire(&self) -> (String, Vec<(u32, String)>) {
        let globs = self.globs.iter().map(|g| (0, g.clone())).collect();
        (self.name.clone(), globs)
    }
}

/// What the dialog is asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    Open {
        multiple: bool,
        /// Offered in this order, the first one chosen; empty offers none.
        filters: Vec<FileFilter>,
    },
    /// One folder instead of files: `OpenFile` with `directory`.
    OpenFolder,
    Save {
        current_name: String,
        folder: Option<PathBuf>,
    },
}

/// The one dialog a window may have open.
#[derive(Default)]
pub struct Chooser {
    flight: Option<Flight>,
}

struct Flight {
    cancel: Arc<AtomicBool>,
    thread: JoinHandle<()>,
}

impl Chooser {
    /// Starts `ask` on a new thread: `connect` makes the bus connection
    /// there, and `post` takes the chosen paths (none when dismissed or when
    /// anything failed). `parent` is the window's xdg-foreign handle. `false`
    /// when a dialog is already open (it stays, this one is refused) or the
    /// thread could not start.
    pub fn start(
        &mut self,
        ask: Ask,
        parent: Option<&str>,
        connect: impl FnOnce() -> zbus::Result<Connection> + Send + 'static,
        post: impl FnOnce(Vec<PathBuf>) + Send + 'static,
    ) -> bool {
        if self.flight.is_some() {
            tracing::warn!("file chooser: a dialog is already open; request refused");
            return false;
        }
        let parent = parent.map_or_else(String::new, |handle| format!("wayland:{handle}"));
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&cancel);
        let spawned = thread::Builder::new()
            .name(THREAD.to_owned())
            .spawn(move || {
                let paths = match connect() {
                    Ok(conn) => async_io::block_on(choose(&conn, &parent, &ask, &flag)),
                    Err(error) => {
                        tracing::warn!(%error, "file chooser: no session bus");
                        Vec::new()
                    }
                };
                post(paths);
            });
        match spawned {
            Ok(thread) => {
                self.flight = Some(Flight { cancel, thread });
                true
            }
            Err(error) => {
                tracing::warn!(%error, "file chooser: cannot start the thread");
                false
            }
        }
    }

    /// The answer was delivered: the thread is done and a new dialog may open.
    pub fn finished(&mut self) {
        if let Some(flight) = self.flight.take() {
            if flight.thread.join().is_err() {
                tracing::warn!("file chooser: the thread panicked");
            }
        }
    }
}

impl Drop for Chooser {
    fn drop(&mut self) {
        if let Some(flight) = &self.flight {
            flight.cancel.store(true, Ordering::Release);
        }
        self.finished();
    }
}

async fn choose(conn: &Connection, parent: &str, ask: &Ask, cancel: &AtomicBool) -> Vec<PathBuf> {
    request(conn, parent, ask, cancel)
        .await
        .unwrap_or_else(|error| {
            tracing::warn!(%error, "file chooser: the portal request failed");
            Vec::new()
        })
}

/// The path the portal gives a request: the sender without its `:` and with
/// `.` as `_`, then the token (portal request spec). A private connection
/// with no bus has no name.
fn request_path(unique_name: Option<&str>, token: &str) -> String {
    let sender = unique_name.map_or_else(
        || "p2p".to_owned(),
        |name| name.trim_start_matches(':').replace('.', "_"),
    );
    format!("/org/freedesktop/portal/desktop/request/{sender}/{token}")
}

fn options<'a>(ask: &'a Ask, token: &'a str) -> HashMap<&'static str, Value<'a>> {
    let mut options = HashMap::from([("handle_token", Value::from(token))]);
    match ask {
        Ask::Open { multiple, filters } => {
            options.insert("multiple", Value::from(*multiple));
            if let Some(first) = filters.first() {
                let all: Vec<_> = filters.iter().map(FileFilter::wire).collect();
                options.insert("filters", Value::from(all));
                options.insert("current_filter", Value::from(first.wire()));
            }
        }
        Ask::OpenFolder => {
            options.insert("multiple", Value::from(false));
            options.insert("directory", Value::from(true));
        }
        Ask::Save {
            current_name,
            folder,
        } => {
            options.insert("current_name", Value::from(current_name.as_str()));
            if let Some(folder) = folder {
                options.insert("current_folder", Value::from(nul_terminated(folder)));
            }
        }
    }
    options
}

/// A path as the portal's `ay` strings carry it.
fn nul_terminated(path: &Path) -> Vec<u8> {
    let mut bytes = path.as_os_str().as_bytes().to_vec();
    bytes.push(0);
    bytes
}

async fn request(
    conn: &Connection,
    parent: &str,
    ask: &Ask,
    cancel: &AtomicBool,
) -> zbus::Result<Vec<PathBuf>> {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let token = format!(
        "celestina_{}_{}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    );
    let expected = request_path(conn.unique_name().map(|name| name.as_str()), &token);
    // Subscribed before the call: the answer cannot beat the subscription.
    let rule = MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(REQUEST)?
        .member("Response")?
        .path(expected.as_str())?
        .build();
    let mut responses = MessageStream::for_match_rule(rule, conn, None).await?;

    let method = match ask {
        Ask::Open { .. } | Ask::OpenFolder => "OpenFile",
        Ask::Save { .. } => "SaveFile",
    };
    // The title stays empty: this crate holds no product copy.
    let reply = conn
        .call_method(
            Some(PORTAL_NAME),
            PORTAL_PATH,
            Some(CHOOSER),
            method,
            &(parent, "", options(ask, &token)),
        )
        .await?;
    let portal = reply.header().sender().map(|name| name.as_str().to_owned());
    let handle: OwnedObjectPath = reply.body().deserialize()?;

    loop {
        if cancel.load(Ordering::Acquire) {
            close(conn, portal.as_deref(), &handle).await;
            return Ok(Vec::new());
        }
        let next = future::or(async { Some(responses.next().await) }, async {
            Timer::after(POLL).await;
            None
        })
        .await;
        let Some(next) = next else { continue };
        let Some(Ok(message)) = next else {
            return Ok(Vec::new());
        };
        // Only the portal's own answer counts.
        if message.header().sender().map(|name| name.as_str()) != portal.as_deref() {
            continue;
        }
        let (code, results): (u32, HashMap<String, OwnedValue>) = message.body().deserialize()?;
        return Ok(if code == 0 {
            local_paths(results)
        } else {
            Vec::new()
        });
    }
}

async fn close(conn: &Connection, portal: Option<&str>, handle: &ObjectPath<'_>) {
    let closed = conn
        .call_method(portal, handle, Some(REQUEST), "Close", &())
        .await;
    if let Err(error) = closed {
        tracing::debug!(%error, "file chooser: Close failed");
    }
}

/// The local paths among the answer's `uris`; any other URI is dropped.
fn local_paths(mut results: HashMap<String, OwnedValue>) -> Vec<PathBuf> {
    let Some(uris) = results
        .remove("uris")
        .and_then(|value| Vec::<String>::try_from(value).ok())
    else {
        return Vec::new();
    };
    uris.iter()
        .filter_map(|uri| match file_uri::to_path(uri) {
            Ok(path) => Some(path),
            Err(error) => {
                tracing::info!(%error, "file chooser: a URI that is not a local file was dropped");
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
