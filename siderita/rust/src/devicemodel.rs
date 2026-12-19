//! The two device workers: UDisks2 volumes on the system bus and Magnetita's
//! phones on the session bus, each over one connection kept for the life of
//! the process (Qt `devicemodel.rs`, rewritten over the window's posts).
//!
//! Each lists once at start and again after every change signal (coalesced
//! over a short burst) or explicit reload, and tells the window the answer.
//! The phone actions (ring, media keys, send a file) ride the Magnetita
//! worker too. Both are best-effort: a bus that is not there is an empty
//! section or an error line, never a freeze.

use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};

use celestina_app::worker::Posts;
use zbus::blocking::Connection;

use crate::{app::Message, devices::Device, volumes::Volume};

/// How long a burst of change signals is gathered before listing again.
pub const COALESCE: Duration = Duration::from_millis(300);

/// What the Magnetita worker is asked to do.
#[derive(Debug, Eq, PartialEq)]
pub enum PhoneRequest {
    Reload,
    Ring(String),
    Media(String, String),
    Send(String, PathBuf),
}

/// The handles that ask the two workers for something.
#[derive(Debug)]
pub struct DeviceModel {
    volumes: Sender<()>,
    phones: Sender<PhoneRequest>,
}

impl DeviceModel {
    /// Starts both workers over the buses (a real run only); `None` when the
    /// loop does not run or no thread can be had.
    pub fn start(posts: &Posts<Message>) -> Option<DeviceModel> {
        let to_volumes = posts.delivery()?;
        let to_phones = posts.delivery()?;
        let (volumes, volume_requests) = mpsc::channel();
        let (phones, phone_requests) = mpsc::channel();
        let again = volumes.clone();
        spawn("siderita-udisks", move || {
            run_volumes(
                crate::volumes::system_bus(),
                &volume_requests,
                again,
                |listed| {
                    to_volumes(Message::Volumes(listed));
                },
            );
        })?;
        let reload = phones.clone();
        spawn("siderita-magnetita", move || {
            let bus = Connection::session().map_err(|error| error.to_string());
            run_phones(bus, &phone_requests, reload, |listed| {
                to_phones(Message::Phones(listed));
            });
        })?;
        Some(DeviceModel { volumes, phones })
    }

    /// Asks for a fresh volume listing: UDisks2 reports a mount or an unmount
    /// as a property change, not as a hotplug.
    pub fn reload_volumes(&self) {
        let _ = self.volumes.send(());
    }

    pub fn ring(&self, device_id: &str) {
        let _ = self.phones.send(PhoneRequest::Ring(device_id.to_owned()));
    }

    pub fn media(&self, device_id: &str, action: &str) {
        let _ = self
            .phones
            .send(PhoneRequest::Media(device_id.to_owned(), action.to_owned()));
    }

    pub fn send_file(&self, device_id: &str, path: PathBuf) {
        let _ = self
            .phones
            .send(PhoneRequest::Send(device_id.to_owned(), path));
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) -> Option<()> {
    match std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(work)
    {
        Ok(_) => Some(()),
        Err(error) => {
            eprintln!("siderita-rust: could not start the {name} worker: {error}");
            None
        }
    }
}

/// The UDisks2 worker: a listing at start and after every coalesced hotplug
/// or reload request; `publish` hears each one. Returns when the window is
/// gone (its request channel closes).
pub fn run_volumes(
    connection: Result<Connection, String>,
    requests: &Receiver<()>,
    sender: Sender<()>,
    publish: impl Fn(Result<Vec<Volume>, String>),
) {
    let connection = match connection {
        Ok(connection) => connection,
        Err(message) => {
            publish(Err(message));
            return;
        }
    };
    if let Err(error) = crate::volumes::forward_changes(&connection, move || {
        let _ = sender.send(());
    }) {
        eprintln!("siderita-rust: device hotplug watch unavailable: {error}");
    }
    loop {
        publish(crate::volumes::list_volumes(&connection));
        if requests.recv().is_err() {
            return;
        }
        while requests.recv_timeout(COALESCE).is_ok() {}
    }
}

/// The Magnetita worker: listings at start and after every coalesced change
/// or reload, and the phone actions in between. A missing bus is an empty
/// list.
pub fn run_phones(
    connection: Result<Connection, String>,
    requests: &Receiver<PhoneRequest>,
    sender: Sender<PhoneRequest>,
    publish: impl Fn(Vec<Device>),
) {
    let connection = match connection {
        Ok(connection) => connection,
        Err(error) => {
            eprintln!("siderita-rust: session bus unavailable for Magnetita: {error}");
            publish(Vec::new());
            return;
        }
    };
    if let Err(error) = crate::devices::forward_changes(&connection, move || {
        let _ = sender.send(PhoneRequest::Reload);
    }) {
        eprintln!("siderita-rust: Magnetita change watch unavailable: {error}");
    }
    let mut reload = true;
    loop {
        if reload {
            publish(crate::devices::list_devices(&connection));
        }
        let Ok(first) = requests.recv() else {
            return;
        };
        let (again, actions) = gather(requests, first, COALESCE);
        for action in actions {
            match action {
                PhoneRequest::Ring(id) => crate::devices::ring(&connection, &id),
                PhoneRequest::Media(id, action) => {
                    crate::devices::media_action(&connection, &id, &action);
                }
                PhoneRequest::Send(id, path) => crate::devices::send_file(&connection, &id, &path),
                PhoneRequest::Reload => {}
            }
        }
        reload = again;
    }
}

/// Collects a burst that started with `first`: whether any of it asked for a
/// reload, and the actions, in order. Actions end the wait at once (a person
/// pressed a button) while reloads keep gathering until `quiet` passes
/// without one.
pub fn gather(
    requests: &Receiver<PhoneRequest>,
    first: PhoneRequest,
    quiet: Duration,
) -> (bool, Vec<PhoneRequest>) {
    let mut reload = false;
    let mut actions = Vec::new();
    let mut next = Some(first);
    while let Some(request) = next.take() {
        match request {
            PhoneRequest::Reload => {
                reload = true;
                next = requests.recv_timeout(quiet).ok();
            }
            action => {
                actions.push(action);
                next = requests.try_recv().ok();
            }
        }
    }
    (reload, actions)
}

#[cfg(test)]
mod tests;
