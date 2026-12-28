//! `turmalinad`, Turmalina's resident daemon: discovery, device drivers,
//! actions, profiles and the `org.celestina.Peripherals1` bus. Never run it
//! against the real session from a development session.
#![forbid(unsafe_code)]

use std::error::Error;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use celestina_core::xdg;
use turmalina_client::contract::{BUS_NAME, INTERFACE, OBJECT_PATH};
use zbus::blocking::connection::Builder;
use zbus::blocking::Connection;

mod act;
mod bindings;
mod buds;
mod bus;
mod copy;
mod daemon;
mod discover;
mod driver;
mod focus;
mod gamepad;
mod generic;
mod lock;
mod log;
mod logitech;
mod notices;
mod registry;
mod shutdown;
mod store;
#[cfg(test)]
mod testbus;
mod xbox;

use daemon::{Daemon, Roots};
use log::log;
use registry::{Changed, Registry};
use store::Store;

/// zbus waits this long for any answer; a peer that never answers must not
/// hold a thread.
const BUS_TIMEOUT: Duration = Duration::from_secs(3);

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            log("error", &error.to_string());
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    // First, so a stop during startup is waited for too, never a kill.
    let termination = shutdown::Termination::install()?;
    let dir = xdg::config_home()
        .ok_or("no XDG config home for the settings file")?
        .join("turmalina");
    xdg::ensure_private_dir(&dir)?;
    let store = Arc::new(Store::load(&dir.join("devices.toml")));
    let session = Builder::session()?.method_timeout(BUS_TIMEOUT).build()?;
    let emitter = session.clone();
    let changed = Changed::spawn(Some(Box::new(move |device: &turmalina_core::DeviceId| {
        // Best-effort: a broken bus is not fatal.
        let _ = emitter.emit_signal(
            Option::<&str>::None,
            OBJECT_PATH,
            INTERFACE,
            "Changed",
            &(device.as_str(),),
        );
    })));
    let registry = Registry::new(changed);
    let profiles = Arc::new(focus::Profiles {
        registry: registry.clone(),
        store: Arc::clone(&store),
        focus: focus::Focus::default(),
    });
    let roots = Roots::system();
    let xbox = Arc::new(xbox::Hub::new(
        registry.clone(),
        Arc::new(xbox::Uinput),
        roots.sys.clone(),
        roots.proc.clone(),
    ));
    let daemon = Arc::new(Daemon {
        registry: registry.clone(),
        store: Arc::clone(&store),
        profiles: Arc::clone(&profiles),
        xbox: Arc::clone(&xbox),
    });
    // Before the name is taken, so no holder can leave unseen.
    let holders = bus::watch_holders(&session, daemon.clone())?;
    session
        .object_server()
        .at(OBJECT_PATH, bus::Peripherals::new(registry.clone(), daemon))?;
    session.request_name(BUS_NAME)?;
    log("dbus", &format!("serving {INTERFACE} as {BUS_NAME}"));
    let system = match system_bus() {
        Ok(connection) => Some(connection),
        Err(error) => {
            log("bluez", &format!("no system bus: {error}"));
            None
        }
    };
    let niri = std::env::var_os("NIRI_SOCKET").map(std::path::PathBuf::from);
    let actor = Arc::new(act::Actor {
        keys: Box::new(act::input::Uinput::new()),
        niri: Box::new(act::niri::Socket { path: niri.clone() }),
        runner: act::command::Runner::new(act::command::COMMAND_TIMEOUT),
        app_dirs: celestina_core::desktop_entry::application_search_dirs(),
    });
    focus::watch(niri, Arc::clone(&profiles));
    let drivers: Vec<Box<dyn driver::Driver>> = vec![
        Box::new(logitech::Logitech::new(
            registry.clone(),
            Arc::clone(&store),
            roots.proc.clone(),
            profiles.focus.clone(),
            actor,
        )),
        Box::new(gamepad::Gamepad::new(
            registry.clone(),
            Arc::clone(&store),
            roots.proc.clone(),
            xbox,
        )),
        Box::new(buds::Buds::new(registry.clone(), system.clone())),
    ];
    let notices = notices::watch(registry.clone(), session.clone());
    let discovery = discover::run::Discovery::start(roots, registry, store, system, drivers);
    log("stop", termination.wait());
    drop(holders);
    drop(discovery);
    drop(notices);
    drop(session);
    Ok(())
}

fn system_bus() -> zbus::Result<Connection> {
    Builder::system()?.method_timeout(BUS_TIMEOUT).build()
}
