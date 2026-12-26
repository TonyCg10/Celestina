//! The bus names Siderita serves on the session bus: the portal's file and
//! app choosers and `FileManager1`. `FileManager1`'s handlers answer with a message
//! for the window.

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};

use celestina_app::worker::Delivery;
use zbus::blocking::Connection;

use crate::{
    app::Message,
    args::Mode,
    chooser::service::{AppChooser, OwnerWatch},
    picker::service::FileChooser,
};

/// The xdg-desktop-portal backend name the portal front-end activates.
pub const PORTAL_NAME: &str = "org.freedesktop.impl.portal.desktop.celestina";
/// The "show in file manager" service other programs call.
pub const FILE_MANAGER_NAME: &str = "org.freedesktop.FileManager1";
/// Where `FileManager1` is served.
pub const FILE_MANAGER_PATH: &str = "/org/freedesktop/FileManager1";
/// Where the portal's `FileChooser` and `AppChooser` are served.
pub const PORTAL_PATH: &str = "/org/freedesktop/portal/desktop";

/// The window's delivery, shared by every object served: they may be called
/// from any of zbus's executor threads.
pub type Post = Arc<Mutex<Delivery<Message>>>;

/// Hands `message` to the window; `false` when it has gone.
pub fn deliver(post: &Post, message: Message) -> bool {
    post.lock().map(|post| post(message)).unwrap_or(false)
}

/// The well-known names a process in `mode` requests: both for a launch and
/// for the `FileManager1` activation, the chooser's alone for the portal's.
pub fn claims(mode: Mode) -> &'static [&'static str] {
    match mode {
        Mode::Portal => &[PORTAL_NAME],
        Mode::Window | Mode::FileManager => &[PORTAL_NAME, FILE_MANAGER_NAME],
    }
}

/// What serves the objects and claims the names: the session bus, or a stand-in.
pub type Connector<'a> =
    dyn Fn(Mode, FileManager1, FileChooser, AppChooser) -> Result<Connection, String> + 'a;

/// The services' handle: the connection that serves them, kept alive.
#[derive(Debug)]
pub struct Services {
    _connection: Connection,
}

/// Starts the services on the session bus. A bus that cannot be reached or a
/// name that is taken is logged and gives `None`: the caller decides whether
/// a process the bus started has anything left to do.
pub fn start(mode: Mode, post: Delivery<Message>) -> Option<Services> {
    start_with(mode, post, &connect)
}

/// [`start`] through `connector`, which gets the mode and the objects to serve and answers the connection that serves them (tests give
/// their own).
pub fn start_with(
    mode: Mode,
    post: Delivery<Message>,
    connector: &Connector<'_>,
) -> Option<Services> {
    let post: Post = Arc::new(Mutex::new(post));
    let objects = (
        FileManager1::shared(Arc::clone(&post)),
        FileChooser::new(Arc::clone(&post)),
        AppChooser::new(post, OwnerWatch::default()),
    );
    match connector(mode, objects.0, objects.1, objects.2) {
        Ok(connection) => Some(Services {
            _connection: connection,
        }),
        Err(error) => {
            eprintln!("siderita: services unavailable: {error}");
            None
        }
    }
}

/// The names whose loss leaves a process the bus started with nothing to
/// do: the one it was started for. A launch needs none.
pub fn required(mode: Mode) -> &'static [&'static str] {
    match mode {
        Mode::Window => &[],
        Mode::Portal => &[PORTAL_NAME],
        Mode::FileManager => &[FILE_MANAGER_NAME],
    }
}

/// Connects to the session bus, serves `FileManager1` and the portal's
/// `FileChooser`, and asks for each name of `mode` on its own with
/// `DoNotQueue`, so a second owner answers `Exists` instead of waiting in the
/// name's queue. A name another process holds is logged; only losing one of
/// [`required`] fails, so a live `--portal` process does not stop a
/// `--file-manager` one from serving `FileManager1`.
fn connect(
    mode: Mode,
    object: FileManager1,
    chooser: FileChooser,
    apps: AppChooser,
) -> Result<Connection, String> {
    let owner = apps.owner();
    let built = zbus::blocking::connection::Builder::session()
        .and_then(|builder| builder.serve_at(FILE_MANAGER_PATH, object))
        .and_then(|builder| builder.serve_at(PORTAL_PATH, chooser))
        .and_then(|builder| builder.serve_at(PORTAL_PATH, apps))
        .and_then(zbus::blocking::connection::Builder::build)
        .map_err(|error| error.to_string())?;
    owner.follow(&built);
    for &name in claims(mode) {
        if let Err(error) =
            built.request_name_with_flags(name, zbus::fdo::RequestNameFlags::DoNotQueue.into())
        {
            if required(mode).contains(&name) {
                return Err(format!("{name}: {error}"));
            }
            eprintln!("siderita: {name} is not ours: {error}");
        }
    }
    Ok(built)
}

/// The served object: it forwards each request to the window and touches
/// nothing else.
pub struct FileManager1 {
    post: Post,
}

impl FileManager1 {
    pub fn new(post: Delivery<Message>) -> FileManager1 {
        FileManager1::shared(Arc::new(Mutex::new(post)))
    }

    /// Over a delivery the chooser shares.
    pub fn shared(post: Post) -> FileManager1 {
        FileManager1 { post }
    }

    fn show(&self, folders: Vec<PathBuf>, select: Vec<PathBuf>) {
        if let Ok(post) = self.post.lock() {
            let _ = post(Message::Show { folders, select });
        }
    }
}

#[zbus::interface(name = "org.freedesktop.FileManager1")]
impl FileManager1 {
    fn show_folders(&self, uris: Vec<String>, _startup_id: String) {
        self.show(folders_of(&uris, Target::Folders), Vec::new());
    }

    fn show_items(&self, uris: Vec<String>, _startup_id: String) {
        self.show(folders_of(&uris, Target::Items), items_of(&uris));
    }

    fn show_item_properties(&self, uris: Vec<String>, _startup_id: String) {
        // The properties dialog is the window's: land in the folder and select.
        self.show(folders_of(&uris, Target::Items), items_of(&uris));
    }
}

/// What the URIs of a request name: the folders themselves, or items whose
/// containing folder is shown.
#[derive(Clone, Copy)]
pub enum Target {
    Folders,
    Items,
}

/// The local folders a request resolves to, each once. Any session peer may
/// call; a URI naming another host, or carrying a query or a fragment, names
/// no local folder, and neither does an item without a parent.
pub fn folders_of(uris: &[String], target: Target) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for folder in uris.iter().filter_map(|uri| match target {
        Target::Folders => celestina_core::file_uri::to_path(uri).ok(),
        Target::Items => parent_folder(uri),
    }) {
        if !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}

/// The local items the URIs name, for the window to select.
pub fn items_of(uris: &[String]) -> Vec<PathBuf> {
    uris.iter()
        .filter_map(|uri| celestina_core::file_uri::to_path(uri).ok())
        .collect()
}

/// The containing folder of a `file://` item URI naming a local file.
pub fn parent_folder(uri: &str) -> Option<PathBuf> {
    celestina_core::file_uri::to_path(uri)
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
}

#[cfg(test)]
mod tests;
