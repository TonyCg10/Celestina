//! The focused application and per-app profiles: niri's event stream on its
//! own thread, and only the difference sent to a device when its effective
//! profile changes (focus moved, or a profile was edited).

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use turmalina_core::profile::{diff, resolve, Diff, Effective};
use turmalina_core::{AppId, DeviceId, DeviceSettings, SetValue};
use turmalina_niri::{Event, Events};

use crate::lock::LockOk;
use crate::log::log;
use crate::registry::{Command, Registry};
use crate::store::Store;

const BACKOFF_FIRST: Duration = Duration::from_secs(1);
const BACKOFF_MAX: Duration = Duration::from_secs(30);

#[derive(Default)]
struct State {
    app: Option<AppId>,
    windows: Vec<String>,
}

/// What niri last said: the focused app and the open windows' app ids.
#[derive(Clone, Default)]
pub(crate) struct Focus {
    state: Arc<Mutex<State>>,
}

impl Focus {
    pub(crate) fn app(&self) -> Option<AppId> {
        self.state.lock_ok().app.clone()
    }

    pub(crate) fn windows(&self) -> Vec<String> {
        self.state.lock_ok().windows.clone()
    }

    /// Returns the app focused before.
    fn set_app(&self, app: Option<AppId>) -> Option<AppId> {
        std::mem::replace(&mut self.state.lock_ok().app, app)
    }
}

/// A device's base with the overlay of `app`, when it has one.
pub(crate) fn effective(settings: &DeviceSettings, app: Option<&AppId>) -> Effective {
    let overlay = app
        .and_then(|a| settings.apps.get(a))
        .cloned()
        .unwrap_or_default();
    resolve(&settings.base, &overlay)
}

pub(crate) struct Profiles {
    pub(crate) registry: Registry,
    pub(crate) store: Arc<Store>,
    pub(crate) focus: Focus,
}

impl Profiles {
    pub(crate) fn effective(&self, id: &DeviceId) -> Effective {
        let app = self.focus.app();
        self.store.read(|s| {
            effective(
                &s.devices.get(id).cloned().unwrap_or_default(),
                app.as_ref(),
            )
        })
    }

    /// Sends what moves a device from `before` to its effective profile now.
    /// A device that is not connected gets it on its next connection.
    pub(crate) fn push(&self, id: &DeviceId, before: &Effective) -> Result<(), String> {
        let wanted = self.effective(id);
        self.send(id, &diff(before, &wanted))
    }

    fn send(&self, id: &DeviceId, d: &Diff) -> Result<(), String> {
        if d.is_empty() || !self.registry.device(id).is_some_and(|d| d.connected) {
            return Ok(());
        }
        let Some(handle) = self.registry.handle(id) else {
            return Ok(());
        };
        let bindings = d
            .bindings
            .iter()
            .map(|(control, action)| SetValue::Binding {
                control: *control,
                action: action.clone(),
            });
        let mut first = Ok(());
        for value in d.sets.iter().cloned().chain(bindings) {
            let sent = handle.call(Command::Set(value));
            if first.is_ok() {
                first = sent;
            }
        }
        first
    }

    /// Focus moved to `app`: every device with settings gets its difference.
    pub(crate) fn focused(&self, app: Option<AppId>) {
        let before = self.focus.set_app(app.clone());
        if before == app {
            return;
        }
        let devices: Vec<(DeviceId, DeviceSettings)> = self.store.read(|s| {
            s.devices
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect()
        });
        for (id, settings) in devices {
            let d = diff(
                &effective(&settings, before.as_ref()),
                &effective(&settings, app.as_ref()),
            );
            if let Err(e) = self.send(&id, &d) {
                log("profiles", &format!("{id}: {e}"));
            }
        }
    }
}

/// Follows niri's focus until the daemon ends; reconnects with a capped
/// back-off. Without a socket path the base profile stays.
pub(crate) fn watch(path: Option<PathBuf>, profiles: Arc<Profiles>) {
    let Some(path) = path else {
        log(
            "niri",
            "no NIRI_SOCKET; every device keeps its base profile",
        );
        return;
    };
    // The thread blocks on the stream and is never joined: it ends with the process.
    let spawned = thread::Builder::new()
        .name("turmalina-focus".into())
        .spawn(move || {
            let mut backoff = BACKOFF_FIRST;
            let mut up: Option<bool> = None;
            loop {
                match Events::open(&path) {
                    Ok(events) => {
                        if up != Some(true) {
                            log("niri", "following focus");
                            up = Some(true);
                        }
                        backoff = BACKOFF_FIRST;
                        for event in events {
                            match event {
                                Ok(Event::Focused { app_id }) => profiles
                                    .focused(app_id.as_deref().and_then(AppId::from_untrusted)),
                                Ok(Event::Windows(w)) => {
                                    profiles.focus.state.lock_ok().windows = w;
                                }
                                Err(e) => {
                                    log("niri", &format!("stream ended: {e}"));
                                    up = Some(false);
                                    break;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        if up != Some(false) {
                            log("niri", &format!("not reachable: {e}"));
                            up = Some(false);
                        }
                    }
                }
                profiles.focused(None);
                thread::sleep(backoff);
                backoff = (backoff * 2).min(BACKOFF_MAX);
            }
        });
    if let Err(e) = spawned {
        log("niri", &format!("no focus thread: {e}"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::discover::hidraw::tests::Tree;
    use crate::registry::{Changed, Handle};
    use turmalina_core::profile::{Field, Profile};
    use turmalina_core::{Action, Connection, ControlId, Device, Kind, NiriAction};

    fn profiles(
        tag: &str,
    ) -> (
        Profiles,
        DeviceId,
        std::sync::mpsc::Receiver<crate::registry::Request>,
        Tree,
    ) {
        let tree = Tree::new(tag);
        let registry = Registry::new(Changed::spawn(None));
        let store = Arc::new(Store::load(&tree.0.join("devices.toml")));
        let id = DeviceId::logitech(0xb034, 1);
        let (handle, requests) = Handle::new();
        registry.upsert(
            Device::new(
                id.clone(),
                "MX Master 3S",
                Kind::Mouse,
                Connection::receiver("Bolt"),
            ),
            Some(handle),
        );
        let app = AppId::new("org.example.Editor").unwrap_or_else(|_| panic!("app id"));
        store
            .edit(|s| {
                let d = s.devices.entry(id.clone()).or_default();
                d.base.pointer_speed = Some(800);
                d.base
                    .bindings
                    .insert(ControlId(0xc3), Action::Niri(NiriAction::ToggleOverview));
                let overlay = Profile {
                    pointer_speed: Field::Own(1600),
                    ..Profile::default()
                };
                d.apps.insert(app, overlay);
            })
            .unwrap_or_else(|e| panic!("{e}"));
        let focus = Focus::default();
        (
            Profiles {
                registry,
                store,
                focus,
            },
            id,
            requests,
            tree,
        )
    }

    #[test]
    fn focus_change_writes_only_the_difference() {
        let (profiles, _, requests, _tree) = profiles("focus-diff");
        let answer = thread::spawn(move || {
            let mut seen = Vec::new();
            while let Ok(r) = requests.recv_timeout(Duration::from_secs(1)) {
                if let Some(reply) = r.reply {
                    let _ = reply.send(Ok(()));
                }
                seen.push(r.command);
            }
            seen
        });
        profiles.focused(AppId::from_untrusted("org.example.Editor"));
        drop(profiles);
        let seen = answer.join().unwrap_or_default();
        assert_eq!(seen, vec![Command::Set(SetValue::PointerSpeed(1600))]);
    }

    #[test]
    fn no_niri_keeps_the_base() {
        let (profiles, id, requests, _tree) = profiles("focus-none");
        let profiles = Arc::new(profiles);
        watch(None, Arc::clone(&profiles));
        assert_eq!(profiles.focus.app(), None);
        assert_eq!(profiles.effective(&id).pointer_speed, Some(800));
        assert!(requests.try_recv().is_err());
    }
}
