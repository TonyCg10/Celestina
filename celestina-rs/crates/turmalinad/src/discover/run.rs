//! The discovery thread: a pass at start, on every `hidraw` change and every
//! few seconds (BlueZ and batteries are polled), feeding drivers and the
//! generic rows.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use zbus::blocking::Connection;

use crate::daemon::Roots;
use crate::driver::{Driver, Found};
use crate::generic;
use crate::log::{log, Once};
use crate::registry::{Registry, Source};
use crate::store::Store;

use super::{bluez, hidraw, power};

/// How often BlueZ and the power supplies are read again.
const POLL: Duration = Duration::from_secs(5);

pub(crate) struct Discovery {
    stop: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl Discovery {
    pub(crate) fn start(
        roots: Roots,
        registry: Registry,
        store: Arc<Store>,
        system: Option<Connection>,
        mut drivers: Vec<Box<dyn Driver>>,
    ) -> Discovery {
        let stop = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&stop);
        let join = thread::Builder::new()
            .name("turmalina-discovery".into())
            .spawn(move || {
                let watch = match hidraw::Watch::new(&roots.dev) {
                    Ok(watch) => Some(watch),
                    Err(error) => {
                        log(
                            "discovery",
                            &format!("no hot-plug watch on {}: {error}", roots.dev.display()),
                        );
                        None
                    }
                };
                let mut bluez_fault = Once::default();
                let mut last = Instant::now() - POLL;
                while !flag.load(Ordering::Relaxed) {
                    let changed = match &watch {
                        Some(watch) => !watch.wait(Duration::from_millis(500)).is_empty(),
                        None => {
                            thread::sleep(Duration::from_millis(500));
                            false
                        }
                    };
                    if !changed && last.elapsed() < POLL {
                        continue;
                    }
                    last = Instant::now();
                    let found = pass(&roots, &store, system.as_ref(), &mut bluez_fault);
                    for driver in &mut drivers {
                        driver.update(&found);
                    }
                    registry.set_hidden(found.hidden.clone());
                    let rows = generic::rows(
                        &found.nodes,
                        &found.bluetooth,
                        &found.supplies,
                        &found.hidden,
                        |node| drivers.iter().any(|d| d.claims_node(node)),
                        |bt| drivers.iter().any(|d| d.claims_bluetooth(bt)),
                    );
                    registry.replace(Source::Generic, rows);
                }
                // Dropping the drivers ends their device threads.
                drop(drivers);
            })
            .ok();
        Discovery { stop, join }
    }
}

fn pass(roots: &Roots, store: &Store, system: Option<&Connection>, fault: &mut Once) -> Found {
    let bluetooth = match system {
        Some(connection) => match bluez::paired(connection, Some(bluez::SERVICE)) {
            Ok(devices) => {
                fault.clear("bluez", "reachable again");
                devices
            }
            Err(error) => {
                fault.fault("bluez", &format!("unavailable: {error}"));
                Vec::new()
            }
        },
        None => Vec::new(),
    };
    Found {
        nodes: hidraw::scan(&roots.sys, &roots.dev),
        bluetooth,
        supplies: power::read(&roots.sys),
        hidden: store.read(|s| s.hidden.clone()),
    }
}

impl Drop for Discovery {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}
