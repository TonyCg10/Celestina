//! Low-battery notifications: once when a device's lowest cell (the case
//! not counted) first reaches 20 %, once more at 10 %, re-armed when it
//! charges above 20 %. The button opens Turmalina.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

use celestina_core::activation::{self, TURMALINA};
use turmalina_core::device::LOW_BATTERY;
use turmalina_core::{Device, DeviceId};
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use crate::copy;
use crate::lock::LockOk;
use crate::log::log;
use crate::registry::Registry;

const LOW: u8 = LOW_BATTERY;
const VERY_LOW: u8 = 10;
const EVERY: Duration = Duration::from_secs(30);
const NAP: Duration = Duration::from_millis(500);
const ACTION: &str = "default";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    Low,
    VeryLow,
}

/// What was already said per device.
#[derive(Default)]
pub(crate) struct Notices {
    said: BTreeMap<DeviceId, Level>,
}

impl Notices {
    /// The notices due for these devices now.
    pub(crate) fn check(&mut self, devices: &[Device]) -> Vec<(Device, u8, Level)> {
        let mut due = Vec::new();
        for d in devices.iter().filter(|d| d.connected) {
            let Some(percent) = d.lowest_cell() else {
                continue;
            };
            if percent > LOW {
                self.said.remove(&d.id);
                continue;
            }
            let level = if percent <= VERY_LOW {
                Level::VeryLow
            } else {
                Level::Low
            };
            if self.said.get(&d.id).is_some_and(|said| *said >= level) {
                continue;
            }
            self.said.insert(d.id.clone(), level);
            due.push((d.clone(), percent, level));
        }
        due
    }
}

fn post(session: &Connection, device: &Device, percent: u8, level: Level) -> Option<u32> {
    let proxy = Proxy::new(
        session,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )
    .ok()?;
    let body = match level {
        Level::Low => copy::BODY_LOW,
        Level::VeryLow => copy::BODY_VERY_LOW,
    };
    let actions = vec![ACTION, copy::OPEN];
    let hints: HashMap<&str, Value> = HashMap::new();
    // Notify(app_name, replaces_id, app_icon, summary, body, actions, hints, timeout)
    proxy
        .call(
            "Notify",
            &(
                copy::APP_NAME,
                0u32,
                "org.celestina.Turmalina",
                copy::summary(&device.name, percent),
                body,
                actions,
                hints,
                -1i32,
            ),
        )
        .map_err(|e| log("notice", &format!("not posted: {e}")))
        .ok()
}

fn open_turmalina() {
    match activation::open_in(TURMALINA, &[], activation::HAND_OFF_TIMEOUT) {
        Ok(true) => {}
        Ok(false) => {
            let started = std::process::Command::new("turmalina")
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
            if let Err(e) = started {
                log("notice", &format!("turmalina not started: {e}"));
            }
        }
        Err(e) => log("notice", &format!("turmalina not reached: {e}")),
    }
}

pub(crate) struct Watcher {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

/// Checks the registry every 30 s and follows the button of its notices.
pub(crate) fn watch(registry: Registry, session: Connection) -> Watcher {
    let stop = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&stop);
    let mut posted: Vec<u32> = Vec::new();
    let join = thread::Builder::new()
        .name("turmalina-notices".into())
        .spawn(move || {
            let invoked = zbus::blocking::MessageIterator::for_match_rule(
                zbus::MatchRule::builder()
                    .msg_type(zbus::message::Type::Signal)
                    .interface("org.freedesktop.Notifications")
                    .and_then(|b| b.member("ActionInvoked"))
                    .map(|b| b.build())
                    .unwrap_or_else(|_| zbus::MatchRule::builder().build()),
                &session,
                Some(16),
            )
            .map_err(|e| log("notice", &format!("no button: {e}")))
            .ok();
            let pressed = Arc::new(std::sync::Mutex::new(Vec::<u32>::new()));
            if let Some(mut invoked) = invoked {
                let seen = Arc::clone(&pressed);
                let follow = thread::Builder::new()
                    .name("turmalina-notice-button".into())
                    .spawn(move || {
                        for message in invoked.by_ref().flatten() {
                            if let Ok((id, key)) = message.body().deserialize::<(u32, String)>() {
                                if key == ACTION {
                                    seen.lock_ok().push(id);
                                }
                            }
                        }
                    });
                if let Err(e) = follow {
                    log("notice", &format!("no button thread: {e}"));
                }
            }
            let mut notices = Notices::default();
            let mut waited = EVERY;
            while !flag.load(Ordering::Relaxed) {
                let ids: Vec<u32> = std::mem::take(&mut *pressed.lock_ok());
                if ids.iter().any(|id| posted.contains(id)) {
                    open_turmalina();
                }
                if waited >= EVERY {
                    waited = Duration::ZERO;
                    for (device, percent, level) in notices.check(&registry.snapshot()) {
                        if let Some(id) = post(&session, &device, percent, level) {
                            posted.push(id);
                            if posted.len() > 64 {
                                posted.remove(0);
                            }
                        }
                    }
                }
                thread::sleep(NAP);
                waited += NAP;
            }
        })
        .map_err(|e| log("notice", &format!("no notice thread: {e}")))
        .ok();
    Watcher { stop, join }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use turmalina_core::{Capability, Cell, CellName, Connection as Link, Kind};

    fn keyboard(percent: u8) -> Device {
        let mut d = Device::new(
            DeviceId::logitech(0xb378, 2),
            "MX Keys S",
            Kind::Keyboard,
            Link::receiver("Bolt"),
        );
        d.capabilities.push(Capability::Battery {
            cells: vec![Cell {
                name: CellName::Main,
                percent,
                charging: false,
            }],
        });
        d
    }

    fn levels(n: &mut Notices, percent: u8) -> Vec<(u8, Level)> {
        n.check(&[keyboard(percent)])
            .into_iter()
            .map(|(_, p, l)| (p, l))
            .collect()
    }

    #[test]
    fn notice_once_at_20_and_once_at_10() {
        let mut n = Notices::default();
        assert!(levels(&mut n, 25).is_empty());
        assert_eq!(levels(&mut n, 20), vec![(20, Level::Low)]);
        assert!(levels(&mut n, 18).is_empty());
        assert!(levels(&mut n, 12).is_empty());
        assert_eq!(levels(&mut n, 10), vec![(10, Level::VeryLow)]);
        assert!(levels(&mut n, 5).is_empty());
    }

    #[test]
    fn the_daemon_does_not_own_the_window_name() {
        // The button activates `TURMALINA`; owning it would answer ourselves.
        assert_ne!(turmalina_client::contract::BUS_NAME, TURMALINA.0);
    }

    #[test]
    fn notice_rearms_after_charging() {
        let mut n = Notices::default();
        assert_eq!(levels(&mut n, 15), vec![(15, Level::Low)]);
        assert!(levels(&mut n, 20).is_empty());
        assert!(levels(&mut n, 21).is_empty());
        assert_eq!(levels(&mut n, 19), vec![(19, Level::Low)]);
    }
}
