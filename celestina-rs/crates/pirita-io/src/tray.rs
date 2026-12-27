//! Pirita's tray icon: a StatusNotifierItem with a dbusmenu, served from a
//! worker that also watches whether a tray can show it (system tray, bandeja).

mod item;
pub mod visibility;

use std::{
    io,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::{self, RecvTimeoutError},
        Arc, Mutex, PoisonError,
    },
    thread,
    time::Duration,
};

use zbus::blocking::{connection::Builder, Connection};

use item::{Item, Menu, Shared, ITEM_PATH, MENU_INTERFACE, MENU_PATH};

const WATCHER_NAME: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
/// How often the watcher is looked at: a shell that restarts must find the
/// icon again, and a tray that goes must give the window back.
const PERIOD: Duration = Duration::from_secs(1);
const CALL_TIMEOUT: Duration = Duration::from_secs(1);
/// Failures in a row that count as a lost tray: a shell busy for a moment
/// must not bring the window over a game.
const FAILURES: u8 = 3;

/// The icon while it exists: its title, its theme name and its menu, with
/// the words the window chose.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrayMenu {
    pub title: String,
    pub icon: String,
    /// One disabled line per live game.
    pub games: Vec<String>,
    pub open: String,
    pub hide: String,
    /// Whether there is a window to hide.
    pub window_shown: bool,
    pub hide_on_launch: String,
    pub hide_on_launch_on: bool,
    pub quit: String,
}

/// What the tray tells the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrayEvent {
    /// Whether a tray can show the icon now. `false` also when publishing
    /// it failed.
    Host(bool),
    /// A left click.
    Toggle,
    Open,
    Hide,
    HideOnLaunch(bool),
    Quit,
}

type Events = Arc<dyn Fn(TrayEvent) + Send + Sync>;

enum Command {
    Set(Option<TrayMenu>),
    Stop,
}

/// The worker; dropping it removes the icon.
#[derive(Debug)]
pub struct Tray {
    sender: mpsc::Sender<Command>,
    worker: Option<thread::JoinHandle<()>>,
}

impl Tray {
    /// Shows the icon with `menu`, or removes it.
    pub fn set(&self, menu: Option<TrayMenu>) {
        // A worker that is gone has no icon to change.
        let _ = self.sender.send(Command::Set(menu));
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let _ = self.sender.send(Command::Stop);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

/// Starts the tray on the session bus. `events` hears [`TrayEvent::Host`]
/// first, then every change and click.
///
/// # Errors
///
/// The worker thread could not start.
pub fn publish(events: impl Fn(TrayEvent) + Send + Sync + 'static) -> io::Result<Tray> {
    publish_on(None, Arc::new(events))
}

/// [`publish`] on the bus at `address`, the session's without one.
fn publish_on(address: Option<String>, events: Events) -> io::Result<Tray> {
    let (sender, receiver) = mpsc::channel();
    let worker = thread::Builder::new()
        .name("pirita-tray".to_owned())
        .spawn(move || {
            let mut state = Worker {
                address,
                events,
                monitor: None,
                wanted: None,
                served: None,
                health: Health::default(),
            };
            let mut host = None;
            loop {
                let now = state.refresh();
                if host != Some(now) {
                    host = Some(now);
                    (state.events)(TrayEvent::Host(now));
                }
                match receiver.recv_timeout(PERIOD) {
                    Ok(Command::Set(menu)) => state.wanted = menu,
                    Err(RecvTimeoutError::Timeout) => {}
                    Ok(Command::Stop) | Err(RecvTimeoutError::Disconnected) => break,
                }
            }
            state.remove();
        })?;
    Ok(Tray {
        sender,
        worker: Some(worker),
    })
}

/// Whether a tray can show the icon, across the looks that fail.
#[derive(Debug, Default)]
struct Health {
    host: bool,
    failures: u8,
}

impl Health {
    fn answered(&mut self, host: bool) -> bool {
        self.failures = 0;
        self.host = host;
        host
    }

    /// Nothing owns the watcher's name.
    fn gone(&mut self) -> bool {
        self.answered(false)
    }

    fn failed(&mut self) -> bool {
        self.failures = self.failures.saturating_add(1);
        if self.failures >= FAILURES {
            self.host = false;
        }
        self.host
    }
}

/// Whether `error` says the name, or its owner, is not on the bus.
fn absent(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, ..) if matches!(
        name.as_str(),
        "org.freedesktop.DBus.Error.NameHasNoOwner" | "org.freedesktop.DBus.Error.ServiceUnknown"
    ))
}

/// The icon's own connection: closing it removes the icon from the tray.
struct Served {
    connection: Connection,
    name: String,
    menu: Shared,
    /// The watcher owner that knows the item.
    registered_with: Option<String>,
}

struct Worker {
    address: Option<String>,
    events: Events,
    monitor: Option<Connection>,
    wanted: Option<TrayMenu>,
    served: Option<Served>,
    health: Health,
}

fn builder(address: Option<&str>) -> zbus::Result<Builder<'static>> {
    let builder = match address {
        Some(address) => Builder::address(address.to_owned().as_str())?,
        None => Builder::session()?,
    };
    Ok(builder.method_timeout(CALL_TIMEOUT))
}

/// The watcher's owner and whether a host registered with it.
fn watcher(connection: &Connection) -> zbus::Result<(String, bool)> {
    let owner: String = connection
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "GetNameOwner",
            &WATCHER_NAME,
        )?
        .body()
        .deserialize()?;
    let host: zbus::zvariant::OwnedValue = connection
        .call_method(
            Some(owner.as_str()),
            WATCHER_PATH,
            Some("org.freedesktop.DBus.Properties"),
            "Get",
            &(WATCHER_NAME, "IsStatusNotifierHostRegistered"),
        )?
        .body()
        .deserialize()?;
    Ok((owner, bool::try_from(host).unwrap_or(false)))
}

impl Worker {
    /// Brings the bus in line with `wanted`; whether a tray can show the icon.
    fn refresh(&mut self) -> bool {
        if self.monitor.is_none() {
            let built = builder(self.address.as_deref()).and_then(Builder::build);
            self.monitor = built.ok();
        }
        let Some(monitor) = &self.monitor else {
            return self.failed();
        };
        let found = watcher(monitor);
        if let Err(zbus::Error::InputOutput(_)) = &found {
            self.monitor = None;
        }
        if self.wanted.is_none() {
            self.remove();
        }
        let (owner, host) = match found {
            Ok(found) => found,
            Err(error) if absent(&error) => {
                if let Some(served) = self.served.as_mut() {
                    served.registered_with = None;
                }
                return self.health.gone();
            }
            Err(_) => return self.failed(),
        };
        match self.show(&owner) {
            Ok(()) => self.health.answered(host),
            Err(error) => {
                eprintln!("pirita: cannot show the tray icon: {error}");
                self.failed()
            }
        }
    }

    /// One more look that failed; the icon goes once the tray counts as lost.
    fn failed(&mut self) -> bool {
        let host = self.health.failed();
        if !host {
            self.remove();
        }
        host
    }

    /// Serves and registers the wanted item with the watcher at `owner`.
    fn show(&mut self, owner: &str) -> zbus::Result<()> {
        let Some(wanted) = self.wanted.clone() else {
            return Ok(());
        };
        if self.served.is_none() {
            self.served = Some(self.serve(wanted.clone())?);
        }
        let Some(served) = self.served.as_mut() else {
            return Ok(());
        };
        let changed = {
            let mut menu = served.menu.lock().unwrap_or_else(PoisonError::into_inner);
            let changed = menu.1 != wanted;
            if changed {
                *menu = (menu.0.wrapping_add(1), wanted);
            }
            changed.then_some(menu.0)
        };
        if let Some(revision) = changed {
            served.connection.emit_signal(
                None::<&str>,
                MENU_PATH,
                MENU_INTERFACE,
                "LayoutUpdated",
                &(revision, 0i32),
            )?;
        }
        if served.registered_with.as_deref() != Some(owner) {
            served.connection.call_method(
                Some(owner),
                WATCHER_PATH,
                Some(WATCHER_NAME),
                "RegisterStatusNotifierItem",
                &served.name.as_str(),
            )?;
            served.registered_with = Some(owner.to_owned());
        }
        Ok(())
    }

    fn serve(&self, menu: TrayMenu) -> zbus::Result<Served> {
        static COUNT: AtomicU32 = AtomicU32::new(1);
        let name = format!(
            "org.kde.StatusNotifierItem-{}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let item = Item {
            title: menu.title.clone(),
            icon: menu.icon.clone(),
            events: Arc::clone(&self.events),
        };
        let menu: Shared = Arc::new(Mutex::new((1, menu)));
        let connection = builder(self.address.as_deref())?
            .serve_at(ITEM_PATH, item)?
            .serve_at(
                MENU_PATH,
                Menu {
                    shared: Arc::clone(&menu),
                    events: Arc::clone(&self.events),
                },
            )?
            .name(name.clone())?
            .build()?;
        Ok(Served {
            connection,
            name,
            menu,
            registered_with: None,
        })
    }

    fn remove(&mut self) {
        if let Some(served) = self.served.take() {
            // A bus already gone has nothing left to close.
            let _ = served.connection.close();
        }
    }
}

#[cfg(test)]
mod tests;
