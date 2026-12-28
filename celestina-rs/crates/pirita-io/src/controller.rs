//! A program's controller mode: a lease on Turmalina's Xbox mode that the
//! watcher holds while the program runs. `turmalinad` owns the undo.

use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

use pirita_core::ControllerMode;
use turmalina_client::{Client, ClientError};
use turmalina_core::{Capability, Device, DeviceId, XboxState};
use zbus::blocking::connection::Builder;

use crate::sandbox::virtual_pad_present;

/// Longer than the daemon waits for its device thread.
const BUS_TIMEOUT: Duration = Duration::from_secs(5);
/// How long the pad has to reach the asked mode.
const SETTLE: Duration = Duration::from_secs(3);
const STEP: Duration = Duration::from_millis(50);

#[derive(Debug, thiserror::Error)]
enum ControllerError {
    #[error("no session bus: {0}")]
    Bus(#[from] zbus::Error),
    #[error("Turmalina: {0}")]
    Turmalina(#[from] ClientError),
    #[error("no connected gamepad with Xbox mode")]
    NoPad,
    #[error("the gamepad did not reach the asked mode")]
    NotReached,
}

/// The lease; dropping it gives the pad back.
pub struct Hold {
    client: Client,
    device: DeviceId,
}

impl Drop for Hold {
    fn drop(&mut self) {
        // Leaving the bus ends the lease too, so a failure only needs saying.
        if let Err(error) = self.client.release_xbox(&self.device) {
            eprintln!("pirita: controller not released: {error}");
        }
    }
}

/// Holds `mode` for this process; `None` when there is nothing to hold or the
/// pad did not get there, and the program starts as it would anyway.
pub fn hold(mode: ControllerMode) -> Option<Hold> {
    let on = match mode {
        ControllerMode::Turmalina => return None,
        ControllerMode::Xbox => true,
        ControllerMode::DualSense => false,
    };
    connect()
        .and_then(|client| {
            hold_on(
                client,
                on,
                || virtual_pad_present(Path::new("/sys")),
                SETTLE,
            )
        })
        .map_err(|error| eprintln!("pirita: controller mode not applied: {error}"))
        .ok()
}

/// Whether Turmalina runs and has a gamepad whose mode can be leased.
pub fn available() -> bool {
    connect().and_then(|client| pad(&client, true)).is_ok()
}

fn connect() -> Result<Client, ControllerError> {
    let connection = Builder::session()?.method_timeout(BUS_TIMEOUT).build()?;
    Ok(Client::on(&connection)?)
}

/// The first connected gamepad that has an Xbox mode. To turn the mode off,
/// one that is not off comes first: it is the one driving the virtual pad.
fn pad(client: &Client, on: bool) -> Result<DeviceId, ControllerError> {
    choose(client.snapshot()?, on).ok_or(ControllerError::NoPad)
}

fn choose(devices: Vec<Device>, on: bool) -> Option<DeviceId> {
    let mut pads: Vec<(DeviceId, XboxState)> = devices
        .into_iter()
        .filter(|device| device.connected)
        .filter_map(|device| Some((device.id, state_of(&device.capabilities)?)))
        .collect();
    if !on {
        pads.sort_by_key(|(_, state)| *state == XboxState::Off);
    }
    pads.into_iter().next().map(|(id, _)| id)
}

fn state_of(capabilities: &[Capability]) -> Option<XboxState> {
    capabilities.iter().find_map(|c| match c {
        Capability::XboxMode { state } => Some(*state),
        _ => None,
    })
}

/// Leases `on` and waits until the pad is there. With `on`, the virtual pad
/// must exist too: the sandbox hides the DualSense only then, and the daemon
/// says `On` before it has made it.
fn hold_on(
    client: Client,
    on: bool,
    virtual_present: impl Fn() -> bool,
    settle: Duration,
) -> Result<Hold, ControllerError> {
    let device = pad(&client, on)?;
    client.lease_xbox(&device, on)?;
    // From here on, an early return releases.
    let hold = Hold { client, device };
    let deadline = Instant::now() + settle;
    loop {
        let state = hold
            .client
            .snapshot()?
            .iter()
            .find(|d| d.id == hold.device)
            .and_then(|d| state_of(&d.capabilities));
        match state {
            Some(XboxState::On) if on && virtual_present() => return Ok(hold),
            Some(XboxState::Off) if !on => return Ok(hold),
            Some(XboxState::Failed) | None => return Err(ControllerError::NotReached),
            _ if Instant::now() >= deadline => return Err(ControllerError::NotReached),
            _ => thread::sleep(STEP),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use turmalina_client::contract::{Snapshot, OBJECT_PATH};
    use turmalina_core::{Connection, Kind};
    use zbus::blocking::Connection as Bus;
    use zbus::connection::socket::Channel;

    use super::*;

    type Calls = Arc<Mutex<Vec<String>>>;

    /// A daemon with one pad that takes the mode it is leased, or `stuck`.
    struct Stub {
        calls: Calls,
        on: bool,
        stuck: Option<XboxState>,
    }

    #[zbus::interface(name = "org.celestina.Peripherals1")]
    impl Stub {
        fn snapshot(&self) -> String {
            let mut device = Device::new(
                DeviceId::usb(0x054c, 0x0ce6, None),
                "DualSense",
                Kind::Gamepad,
                Connection::Usb,
            );
            let state = self.stuck.unwrap_or(if self.on {
                XboxState::On
            } else {
                XboxState::Off
            });
            device.capabilities.push(Capability::XboxMode { state });
            Snapshot::new(vec![device]).encode().unwrap_or_default()
        }

        fn lease_xbox(&mut self, _device: String, on: bool) {
            self.on = on;
            self.note(format!("lease {on}"));
        }

        fn release_xbox(&mut self, _device: String) {
            self.note("release".to_owned());
        }
    }

    impl Stub {
        fn note(&self, line: String) {
            if let Ok(mut calls) = self.calls.lock() {
                calls.push(line);
            }
        }
    }

    fn daemon(stuck: Option<XboxState>) -> (Client, Calls, Bus) {
        let calls = Calls::default();
        let stub = Stub {
            calls: calls.clone(),
            on: false,
            stuck,
        };
        let (to_server, to_client) = Channel::pair();
        let guid = zbus::Guid::generate();
        let served = guid.clone();
        let server = thread::spawn(move || -> zbus::Result<Bus> {
            zbus::blocking::connection::Builder::authenticated_socket(to_server, served)?
                .p2p()
                .serve_at(OBJECT_PATH, stub)?
                .build()
        });
        let connection = zbus::blocking::connection::Builder::authenticated_socket(to_client, guid)
            .expect("a client builder")
            .p2p()
            .build()
            .expect("a client");
        let server = server.join().expect("a server thread").expect("a server");
        (Client::on(&connection).expect("a proxy"), calls, server)
    }

    fn said(calls: &Calls) -> Vec<String> {
        calls.lock().map(|c| c.clone()).unwrap_or_default()
    }

    #[test]
    fn a_hold_lasts_until_it_is_dropped() {
        for on in [true, false] {
            let (client, calls, _server) = daemon(None);
            let held = hold_on(client, on, || true, SETTLE).expect("a hold");
            assert_eq!(said(&calls), vec![format!("lease {on}")]);
            drop(held);
            assert_eq!(said(&calls).last().map(String::as_str), Some("release"));
        }
    }

    #[test]
    fn a_pad_that_does_not_get_there_is_released() {
        for (stuck, present) in [
            (Some(XboxState::Failed), true),
            (Some(XboxState::PausedForSteam), true),
            (None, false),
        ] {
            let (client, calls, _server) = daemon(stuck);
            let held = hold_on(client, true, || present, Duration::from_millis(100));
            assert!(held.is_err());
            assert_eq!(said(&calls), vec!["lease true", "release"]);
        }
    }

    #[test]
    fn turning_the_mode_off_takes_the_pad_that_drives_it() {
        let pad = |product, state| {
            let mut device = Device::new(
                DeviceId::usb(0x054c, product, None),
                "DualSense",
                Kind::Gamepad,
                Connection::Usb,
            );
            device.capabilities.push(Capability::XboxMode { state });
            device
        };
        let pads = vec![pad(0x0ce6, XboxState::Off), pad(0x0df2, XboxState::On)];
        let driving = pads[1].id.clone();
        assert_eq!(choose(pads.clone(), false), Some(driving));
        assert_eq!(choose(pads.clone(), true), Some(pads[0].id.clone()));
        assert_eq!(choose(Vec::new(), true), None);
    }

    #[test]
    fn turmalinas_own_setting_leases_nothing() {
        assert!(hold(ControllerMode::Turmalina).is_none());
    }
}
