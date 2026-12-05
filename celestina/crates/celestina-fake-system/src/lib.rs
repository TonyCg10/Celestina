//! Fake system services on a private bus: UPower's display device,
//! power-profiles-daemon (under either of its two bus names), a minimal
//! NetworkManager, a minimal BlueZ and a minimal UDisks2 (drives, blocks,
//! mount and power off; nothing is ever mounted), served in-process by `zbus` on a
//! `dbus-daemon` of the caller's own (the recipe of
//! `celestina/src/tray/test_bus.rs`, repeated here because that one is
//! crate-private).
//!
//! Test support, a crate of its own: `celestina` names it only under
//! `[dev-dependencies]` (unit tests, `tests/`, `examples/`), so the library
//! and the shipped binary never link it. It is deliberately not a feature of
//! `celestina`: a self dev-dependency with a feature changes the bytes that
//! `cargo test` leaves at `target/<profile>/celestina`.
//!
//! Nothing here can reach the real system or session bus. The daemon runs on
//! a configuration of its own, with an empty service directory unless a test
//! asks for activatable names (see [`FakeSystem::start_activatable`]; those
//! only touch a marker file), and a client reaches it only through the
//! address the caller passes (`FakeSystem::address`,
//! `DBUS_SYSTEM_BUS_ADDRESS`).
//!
//! Every method call and property write the fakes serve is recorded in
//! `Calls`, so a test asserts what was and was not called. The record names
//! the call and its object arguments, never a setting's contents (a passphrase
//! sent to `AddAndActivateConnection2` is not recorded). State is simulated
//! only where a test needs to observe it: BlueZ's `Powered`, `Connected`,
//! `Paired` and `Trusted`, NetworkManager's `WirelessEnabled`,
//! power-profiles-daemon's `ActiveProfile` and UPower's display device
//! through the `set_*` mutators.
//!
//! BlueZ's `AgentManager1` records the agent a client registers.
//! [`FakeSystem::script_pairing`] adds a device that is not paired and makes
//! its `Pair` ask that agent to confirm a passkey (`Agent1.RequestConfirmation`),
//! as BlueZ does for a device with a display: the device is paired only when
//! the agent says yes.

use std::{
    collections::{HashMap, HashSet},
    fmt,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, PoisonError,
    },
};

use zbus::{
    blocking::{connection::Builder, Connection},
    fdo,
    zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value},
};

/// The bus daemon's configuration: a bus listening at `LISTEN` with a service
/// directory of its own (empty unless a test lists activatable names) and a
/// permissive policy.
const BUS_CONFIG: &str = r#"<!DOCTYPE busconfig PUBLIC "-//freedesktop//DTD D-Bus Bus Configuration 1.0//EN"
 "http://www.freedesktop.org/standards/dbus/1.0/busconfig.dtd">
<busconfig>
  <type>session</type>
  <listen>LISTEN</listen>
  <servicedir>SERVICES</servicedir>
  <keep_umask/>
  <auth>EXTERNAL</auth>
  <!-- An activatable fake never takes its name: the start fails soon. -->
  <limit name="service_start_timeout">500</limit>
  <policy context="default">
    <allow send_destination="*" eavesdrop="true"/>
    <allow eavesdrop="true"/>
    <allow own="*"/>
  </policy>
</busconfig>
"#;

/// The executable an activatable fake name runs (an absolute path, as the bus
/// requires); a test that needs activation is skipped when it is missing.
pub const TOUCH: &str = "/usr/bin/touch";

/// Why the fakes could not start.
#[derive(Debug)]
pub enum FakeError {
    /// `dbus-daemon` is not installed: a test is skipped, not failed.
    DaemonMissing,
    /// Anything else, with its cause.
    Failed(String),
}

impl fmt::Display for FakeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DaemonMissing => f.write_str("dbus-daemon is not installed"),
            Self::Failed(cause) => write!(f, "the fake system bus failed: {cause}"),
        }
    }
}

impl std::error::Error for FakeError {}

fn failed(error: impl fmt::Display) -> FakeError {
    FakeError::Failed(error.to_string())
}

/// A private bus daemon, killed and removed when dropped.
struct PrivateBus {
    child: Child,
    dir: PathBuf,
    address: String,
}

impl PrivateBus {
    fn start(name: &str, activatable: &[&str]) -> Result<Self, FakeError> {
        let dir = std::env::temp_dir().join(format!("celestina-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let config = dir.join("bus.conf");
        let listen = format!("unix:path={}", dir.join("bus").display());
        let services = dir.join("services");
        std::fs::create_dir_all(&services).map_err(failed)?;
        // An activatable name: a service file whose `Exec` only touches a
        // marker, so a test sees whether the bus was asked to start it.
        for well_known in activatable {
            let marker = dir.join(format!("activated-{well_known}"));
            std::fs::write(
                services.join(format!("{well_known}.service")),
                format!(
                    "[D-BUS Service]\nName={well_known}\nExec={TOUCH} {}\n",
                    marker.display()
                ),
            )
            .map_err(failed)?;
        }
        let config_text = BUS_CONFIG
            .replace("LISTEN", &listen)
            .replace("SERVICES", &services.display().to_string());
        std::fs::write(&config, config_text).map_err(failed)?;
        let spawned = Command::new("dbus-daemon")
            .arg(format!("--config-file={}", config.display()))
            .arg("--nofork")
            .arg("--nopidfile")
            .arg("--print-address=1")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut child = match spawned {
            Ok(child) => child,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&dir);
                return Err(if error.kind() == std::io::ErrorKind::NotFound {
                    FakeError::DaemonMissing
                } else {
                    failed(error)
                });
            }
        };
        let mut address = String::new();
        let read = child
            .stdout
            .take()
            .map(|out| BufReader::new(out).read_line(&mut address));
        if !matches!(read, Some(Ok(n)) if n > 0) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_dir_all(&dir);
            return Err(failed("dbus-daemon printed no address"));
        }
        Ok(Self {
            child,
            dir,
            address: address.trim().to_owned(),
        })
    }
}

impl Drop for PrivateBus {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The calls the fakes served, in order, as `service:Method(args)` lines
/// (`nm:ActivateConnection(/…/Settings/1,/…/Devices/1,/…/AccessPoint/2)`,
/// `bluez:Connect(/org/bluez/hci0/dev_…)`, `ppd:Set ActiveProfile=balanced`).
#[derive(Clone, Default)]
pub struct Calls(Arc<Mutex<Vec<String>>>);

impl Calls {
    fn record(&self, line: impl Into<String>) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(line.into());
    }

    /// Every recorded call, oldest first.
    #[must_use]
    pub fn all(&self) -> Vec<String> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Forgets the record (a test's setup reads are not its subject).
    pub fn clear(&self) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// How many recorded calls start with `prefix`.
    #[must_use]
    pub fn count(&self, prefix: &str) -> usize {
        self.all().iter().filter(|c| c.starts_with(prefix)).count()
    }
}

/// An owned D-Bus value from a plain one.
fn owned<'a>(value: impl Into<Value<'a>>) -> OwnedValue {
    // Only a value carrying a file descriptor fails to convert; none here does.
    value
        .into()
        .try_to_owned()
        .unwrap_or_else(|_| OwnedValue::from(false))
}

fn path(text: &str) -> OwnedObjectPath {
    OwnedObjectPath::try_from(text).unwrap_or_else(|_| OwnedObjectPath::from(ObjectPath::default()))
}

fn props<'a>(pairs: Vec<(&str, Value<'a>)>) -> HashMap<String, OwnedValue> {
    pairs
        .into_iter()
        .map(|(k, v)| (k.to_owned(), owned(v)))
        .collect()
}

// ---------------------------------------------------------------- UPower

/// The `DisplayDevice` of UPower: the machine's battery as one device.
pub const UPOWER_NAME: &str = "org.freedesktop.UPower";
pub const UPOWER_DISPLAY_PATH: &str = "/org/freedesktop/UPower/devices/DisplayDevice";

struct DisplayDevice {
    is_present: bool,
    state: u32,
    percentage: f64,
    time_to_empty: i64,
    time_to_full: i64,
}

#[zbus::interface(name = "org.freedesktop.UPower.Device")]
impl DisplayDevice {
    #[zbus(property)]
    fn is_present(&self) -> bool {
        self.is_present
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        self.state
    }

    #[zbus(property)]
    fn percentage(&self) -> f64 {
        self.percentage
    }

    #[zbus(property)]
    fn time_to_empty(&self) -> i64 {
        self.time_to_empty
    }

    #[zbus(property)]
    fn time_to_full(&self) -> i64 {
        self.time_to_full
    }
}

// ------------------------------------------------- power-profiles-daemon

/// Which bus name (and object path and interface) power-profiles-daemon is
/// served under. Current releases use the UPower-prefixed one, older ones
/// `net.hadess`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ppd {
    /// `org.freedesktop.UPower.PowerProfiles` at
    /// `/org/freedesktop/UPower/PowerProfiles`.
    Upower,
    /// `net.hadess.PowerProfiles` at `/net/hadess/PowerProfiles`.
    Hadess,
    /// Both names at once (a daemon during the transition between them).
    Both,
    /// No profile daemon.
    Absent,
}

pub const PPD_UPOWER_NAME: &str = "org.freedesktop.UPower.PowerProfiles";
pub const PPD_UPOWER_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
pub const PPD_HADESS_NAME: &str = "net.hadess.PowerProfiles";
pub const PPD_HADESS_PATH: &str = "/net/hadess/PowerProfiles";

/// The profiles the fake daemon lists, in its order.
pub const PPD_PROFILES: [&str; 3] = ["power-saver", "balanced", "performance"];

/// One power-profiles-daemon object. Both names share this body; only the
/// interface name differs, so the two structs come from one macro.
macro_rules! power_profiles {
    ($name:ident, $interface:literal, $record:literal) => {
        struct $name {
            calls: Calls,
            active: String,
            degraded: String,
        }

        #[zbus::interface(name = $interface)]
        impl $name {
            #[zbus(property)]
            fn active_profile(&self) -> String {
                self.active.clone()
            }

            #[zbus(property)]
            fn set_active_profile(&mut self, profile: String) -> zbus::Result<()> {
                self.calls
                    .record(format!("{}:Set ActiveProfile={profile}", $record));
                if !PPD_PROFILES.contains(&profile.as_str()) {
                    return Err(zbus::Error::from(fdo::Error::InvalidArgs(format!(
                        "no profile {profile}"
                    ))));
                }
                self.active = profile;
                Ok(())
            }

            #[zbus(property)]
            fn performance_degraded(&self) -> String {
                self.degraded.clone()
            }

            #[zbus(property)]
            fn profiles(&self) -> Vec<HashMap<String, OwnedValue>> {
                PPD_PROFILES
                    .iter()
                    .map(|p| {
                        props(vec![
                            ("Profile", Value::from(*p)),
                            ("Driver", Value::from("fake")),
                        ])
                    })
                    .collect()
            }
        }
    };
}

power_profiles!(PpdUpower, "org.freedesktop.UPower.PowerProfiles", "ppd");
power_profiles!(PpdHadess, "net.hadess.PowerProfiles", "ppd-hadess");

// ------------------------------------------------------- NetworkManager

const NM_NAME: &str = "org.freedesktop.NetworkManager";
pub const NM_PATH: &str = "/org/freedesktop/NetworkManager";
pub const NM_SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
pub const NM_PROFILE_PATH: &str = "/org/freedesktop/NetworkManager/Settings/1";
pub const NM_DEVICE_PATH: &str = "/org/freedesktop/NetworkManager/Devices/1";
pub const NM_AP_HOME_PATH: &str = "/org/freedesktop/NetworkManager/AccessPoint/1";
pub const NM_AP_OPEN_PATH: &str = "/org/freedesktop/NetworkManager/AccessPoint/2";
pub const NM_ACTIVE_PATH: &str = "/org/freedesktop/NetworkManager/ActiveConnection/1";
const NM_IP4_PATH: &str = "/org/freedesktop/NetworkManager/IP4Config/1";

/// The saved, active, WPA2 network and the open one the fake radio sees.
pub const NM_HOME_SSID: &str = "HomeNet";
pub const NM_OPEN_SSID: &str = "CafeOpen";
pub const NM_HOME_ADDRESS: &str = "192.168.1.20";

/// One saved profile the fake NetworkManager holds. It keeps the SSID the
/// client matches rows by, never a secret.
struct NmSaved {
    path: String,
    id: String,
    uuid: String,
    ssid: Vec<u8>,
}

/// What the NetworkManager objects share: the saved profiles and which of
/// them the radio is on.
struct NmState {
    profiles: Vec<NmSaved>,
    /// The path of the profile the active connection carries.
    active: Option<String>,
    next_profile: u32,
}

type NmShared = Arc<Mutex<NmState>>;

fn nm_lock(state: &NmShared) -> std::sync::MutexGuard<'_, NmState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

impl NmState {
    fn home() -> Self {
        Self {
            profiles: vec![NmSaved {
                path: NM_PROFILE_PATH.to_owned(),
                id: NM_HOME_SSID.to_owned(),
                uuid: "0b1e57a5-0000-4000-8000-000000000001".to_owned(),
                ssid: NM_HOME_SSID.as_bytes().to_vec(),
            }],
            active: Some(NM_PROFILE_PATH.to_owned()),
            next_profile: 2,
        }
    }

    fn active_path(&self) -> OwnedObjectPath {
        path(if self.active.is_some() {
            NM_ACTIVE_PATH
        } else {
            "/"
        })
    }
}

struct NmManager {
    calls: Calls,
    state: NmShared,
    wireless_enabled: bool,
    connectivity: u32,
    check_uri: String,
}

/// A text value of a settings section, borrowed (a secret is never copied).
fn setting_str<'a>(
    settings: &'a HashMap<String, HashMap<String, OwnedValue>>,
    section: &str,
    key: &str,
) -> Option<&'a str> {
    let value: &Value<'_> = settings.get(section)?.get(key)?;
    <&str>::try_from(value).ok()
}

#[zbus::interface(name = "org.freedesktop.NetworkManager")]
impl NmManager {
    fn get_devices(&self) -> Vec<OwnedObjectPath> {
        vec![path(NM_DEVICE_PATH)]
    }

    fn activate_connection(
        &self,
        connection: ObjectPath<'_>,
        device: ObjectPath<'_>,
        specific_object: ObjectPath<'_>,
    ) -> OwnedObjectPath {
        self.calls.record(format!(
            "nm:ActivateConnection({connection},{device},{specific_object})"
        ));
        path(NM_ACTIVE_PATH)
    }

    fn deactivate_connection(&self, active_connection: ObjectPath<'_>) {
        self.calls
            .record(format!("nm:DeactivateConnection({active_connection})"));
    }

    /// Creates a profile from the settings, makes it the active one and
    /// records two flags, `hidden` and whether a secret came along. The
    /// record never carries the settings (a passphrase, the SSID), and the
    /// passphrase is read in place and not kept.
    #[zbus(name = "AddAndActivateConnection2")]
    async fn add_and_activate_connection2(
        &self,
        connection: HashMap<String, HashMap<String, OwnedValue>>,
        _device: ObjectPath<'_>,
        _specific_object: ObjectPath<'_>,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> fdo::Result<(
        OwnedObjectPath,
        OwnedObjectPath,
        HashMap<String, OwnedValue>,
    )> {
        let hidden = connection
            .get("802-11-wireless")
            .and_then(|s| s.get("hidden"))
            .and_then(|v| bool::try_from(v).ok())
            .unwrap_or(false);
        let secret = ["psk", "wep-key0"].iter().any(|key| {
            setting_str(&connection, "802-11-wireless-security", key).is_some_and(|s| !s.is_empty())
        });
        self.calls.record(format!(
            "nm:AddAndActivate(hidden={hidden},secret={})",
            if secret { "yes" } else { "no" }
        ));
        let ssid = connection
            .get("802-11-wireless")
            .and_then(|s| s.get("ssid"))
            .and_then(|v| <Vec<u8>>::try_from(v.clone()).ok())
            .unwrap_or_default();
        let id = setting_str(&connection, "connection", "id").map_or_else(
            || String::from_utf8_lossy(&ssid).into_owned(),
            str::to_owned,
        );
        let saved = {
            let mut state = nm_lock(&self.state);
            let number = state.next_profile;
            state.next_profile += 1;
            let saved = NmSaved {
                path: format!("{NM_SETTINGS_PATH}/{number}"),
                id,
                uuid: format!("0b1e57a5-0000-4000-8000-{number:012}"),
                ssid,
            };
            let at = saved.path.clone();
            state.profiles.push(saved);
            state.active = Some(at.clone());
            at
        };
        drop(connection);
        server
            .at(
                saved.as_str(),
                NmProfile {
                    calls: self.calls.clone(),
                    state: Arc::clone(&self.state),
                    path: saved.clone(),
                },
            )
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        self.active_connections_changed(&emitter)
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))?;
        Ok((path(&saved), path(NM_ACTIVE_PATH), HashMap::new()))
    }

    #[zbus(property)]
    fn wireless_enabled(&self) -> bool {
        self.wireless_enabled
    }

    #[zbus(property)]
    fn set_wireless_enabled(&mut self, on: bool) {
        self.calls.record(format!("nm:Set WirelessEnabled={on}"));
        self.wireless_enabled = on;
    }

    #[zbus(property)]
    fn active_connections(&self) -> Vec<OwnedObjectPath> {
        let state = nm_lock(&self.state);
        if state.active.is_some() {
            vec![path(NM_ACTIVE_PATH)]
        } else {
            Vec::new()
        }
    }

    /// NM_CONNECTIVITY_*: 0 unknown, 1 none, 2 portal, 3 limited, 4 full.
    #[zbus(property)]
    fn connectivity(&self) -> u32 {
        self.connectivity
    }

    #[zbus(property)]
    fn connectivity_check_uri(&self) -> String {
        self.check_uri.clone()
    }
}

struct NmSettings {
    state: NmShared,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings")]
impl NmSettings {
    fn list_connections(&self) -> Vec<OwnedObjectPath> {
        nm_lock(&self.state)
            .profiles
            .iter()
            .map(|p| path(&p.path))
            .collect()
    }
}

struct NmProfile {
    calls: Calls,
    state: NmShared,
    path: String,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Settings.Connection")]
impl NmProfile {
    /// The profile's settings, without a secret section.
    fn get_settings(&self) -> fdo::Result<HashMap<String, HashMap<String, OwnedValue>>> {
        let state = nm_lock(&self.state);
        let saved = state
            .profiles
            .iter()
            .find(|p| p.path == self.path)
            .ok_or_else(|| fdo::Error::UnknownObject("the profile is gone".to_owned()))?;
        Ok(HashMap::from([
            (
                "connection".to_owned(),
                props(vec![
                    ("id", Value::from(saved.id.as_str())),
                    ("type", Value::from("802-11-wireless")),
                    ("uuid", Value::from(saved.uuid.as_str())),
                ]),
            ),
            (
                "802-11-wireless".to_owned(),
                props(vec![("ssid", Value::from(saved.ssid.as_slice()))]),
            ),
        ]))
    }

    /// Persists a volatile profile (the join follower calls it once the
    /// network is reached); the fake only records it.
    fn save(&self) {
        self.calls.record(format!("nm:Save({})", self.path));
    }

    async fn delete(&self, #[zbus(object_server)] server: &zbus::ObjectServer) -> fdo::Result<()> {
        let was_active = {
            let mut state = nm_lock(&self.state);
            let before = state.profiles.len();
            state.profiles.retain(|p| p.path != self.path);
            if state.profiles.len() == before {
                return Err(fdo::Error::UnknownObject("the profile is gone".to_owned()));
            }
            let was_active = state.active.as_deref() == Some(self.path.as_str());
            if was_active {
                state.active = None;
            }
            was_active
        };
        self.calls.record(format!("nm:Delete({})", self.path));
        if was_active {
            // The link went with its profile: say so, as every other path
            // that changes the active connection does.
            let failed = |e: zbus::Error| fdo::Error::Failed(e.to_string());
            let manager = server
                .interface::<_, NmManager>(NM_PATH)
                .await
                .map_err(failed)?;
            manager
                .get()
                .await
                .active_connections_changed(manager.signal_emitter())
                .await
                .map_err(failed)?;
        }
        server
            .remove::<Self, _>(self.path.as_str())
            .await
            .map(drop)
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }
}

struct NmDevice {
    state: NmShared,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device")]
impl NmDevice {
    #[zbus(property)]
    fn device_type(&self) -> u32 {
        2 // NM_DEVICE_TYPE_WIFI
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        100 // NM_DEVICE_STATE_ACTIVATED
    }

    #[zbus(property)]
    fn interface(&self) -> String {
        "wlan0".to_owned()
    }

    #[zbus(property)]
    fn active_connection(&self) -> OwnedObjectPath {
        nm_lock(&self.state).active_path()
    }

    #[zbus(property, name = "Ip4Config")]
    fn ip4_config(&self) -> OwnedObjectPath {
        path(NM_IP4_PATH)
    }
}

struct NmWireless {
    calls: Calls,
    /// `LastScan`: milliseconds on NetworkManager's boot clock; each scan
    /// request moves it forward.
    last_scan: i64,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Device.Wireless")]
impl NmWireless {
    fn get_all_access_points(&self) -> Vec<OwnedObjectPath> {
        vec![path(NM_AP_HOME_PATH), path(NM_AP_OPEN_PATH)]
    }

    async fn request_scan(
        &mut self,
        _options: HashMap<String, OwnedValue>,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.calls
            .record(format!("nm:RequestScan({NM_DEVICE_PATH})"));
        self.last_scan += 1000;
        self.last_scan_changed(&emitter)
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    #[zbus(property)]
    fn last_scan(&self) -> i64 {
        self.last_scan
    }
}

struct NmAccessPoint {
    ssid: &'static str,
    strength: u8,
    wpa_flags: u32,
    rsn_flags: u32,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.AccessPoint")]
impl NmAccessPoint {
    #[zbus(property)]
    fn ssid(&self) -> Vec<u8> {
        self.ssid.as_bytes().to_vec()
    }

    #[zbus(property)]
    fn strength(&self) -> u8 {
        self.strength
    }

    #[zbus(property)]
    fn flags(&self) -> u32 {
        u32::from(self.rsn_flags != 0) // NM_802_11_AP_FLAGS_PRIVACY
    }

    #[zbus(property, name = "WpaFlags")]
    fn wpa_flags(&self) -> u32 {
        self.wpa_flags
    }

    #[zbus(property, name = "RsnFlags")]
    fn rsn_flags(&self) -> u32 {
        self.rsn_flags
    }
}

struct NmActive {
    state: NmShared,
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.Connection.Active")]
impl NmActive {
    #[zbus(property)]
    fn connection(&self) -> OwnedObjectPath {
        let state = nm_lock(&self.state);
        path(state.active.as_deref().unwrap_or("/"))
    }

    #[zbus(property)]
    fn state(&self) -> u32 {
        2 // NM_ACTIVE_CONNECTION_STATE_ACTIVATED
    }

    #[zbus(property)]
    fn id(&self) -> String {
        let state = nm_lock(&self.state);
        state
            .profiles
            .iter()
            .find(|p| state.active.as_deref() == Some(p.path.as_str()))
            .map(|p| p.id.clone())
            .unwrap_or_default()
    }
}

struct NmIp4Config;

#[zbus::interface(name = "org.freedesktop.NetworkManager.IP4Config")]
impl NmIp4Config {
    #[zbus(property)]
    fn address_data(&self) -> Vec<HashMap<String, OwnedValue>> {
        vec![props(vec![
            ("address", Value::from(NM_HOME_ADDRESS)),
            ("prefix", Value::from(24_u32)),
        ])]
    }
}

// ----------------------------------------------------------------- BlueZ

const BLUEZ_NAME: &str = "org.bluez";
pub const BLUEZ_ADAPTER_PATH: &str = "/org/bluez/hci0";
/// A paired, connected headset with a battery (80 %).
pub const BLUEZ_HEADSET_ADDRESS: &str = "AA:BB:CC:00:00:01";
pub const BLUEZ_HEADSET_PATH: &str = "/org/bluez/hci0/dev_AA_BB_CC_00_00_01";
/// A paired keyboard, not connected, without a battery interface.
pub const BLUEZ_KEYBOARD_ADDRESS: &str = "AA:BB:CC:00:00:02";
pub const BLUEZ_KEYBOARD_PATH: &str = "/org/bluez/hci0/dev_AA_BB_CC_00_00_02";

/// A device nearby that is not paired; served only once
/// [`FakeSystem::script_pairing`] was called.
pub const BLUEZ_PHONE_ADDRESS: &str = "AA:BB:CC:00:00:03";
pub const BLUEZ_PHONE_PATH: &str = "/org/bluez/hci0/dev_AA_BB_CC_00_00_03";
pub const BLUEZ_PHONE_ALIAS: &str = "Phone";
pub const BLUEZ_AGENT_MANAGER_PATH: &str = "/org/bluez";

/// The agent a client registered and what a scripted pairing shows.
#[derive(Default)]
struct BluezPairing {
    /// The registered agent: its owner's unique bus name and its path.
    agent: Option<(String, OwnedObjectPath)>,
    /// The passkey `Pair` asks the agent to confirm; `None` pairs nothing.
    passkey: Option<u32>,
}

type BluezShared = Arc<Mutex<BluezPairing>>;

fn bluez_lock(state: &BluezShared) -> std::sync::MutexGuard<'_, BluezPairing> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The errors BlueZ answers a pairing the agent did not confirm with.
#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum BluezError {
    #[zbus(error)]
    ZBus(zbus::Error),
    AuthenticationRejected(String),
    AuthenticationCanceled(String),
}

struct BluezAgentManager {
    calls: Calls,
    state: BluezShared,
}

#[zbus::interface(name = "org.bluez.AgentManager1")]
impl BluezAgentManager {
    fn register_agent(
        &self,
        agent: ObjectPath<'_>,
        capability: String,
        #[zbus(header)] header: zbus::message::Header<'_>,
    ) {
        self.calls
            .record(format!("bluez:RegisterAgent({agent},{capability})"));
        let owner = header.sender().map(ToString::to_string);
        bluez_lock(&self.state).agent = owner.map(|owner| (owner, agent.into()));
    }

    fn request_default_agent(&self, agent: ObjectPath<'_>) {
        self.calls
            .record(format!("bluez:RequestDefaultAgent({agent})"));
    }

    fn unregister_agent(&self, agent: ObjectPath<'_>) {
        self.calls.record(format!("bluez:UnregisterAgent({agent})"));
        bluez_lock(&self.state).agent = None;
    }
}

struct BluezAdapter {
    calls: Calls,
    powered: bool,
}

#[zbus::interface(name = "org.bluez.Adapter1")]
impl BluezAdapter {
    fn start_discovery(&self) {
        self.calls.record("bluez:StartDiscovery");
    }

    fn stop_discovery(&self) {
        self.calls.record("bluez:StopDiscovery");
    }

    fn remove_device(&self, device: ObjectPath<'_>) {
        self.calls.record(format!("bluez:RemoveDevice({device})"));
    }

    #[zbus(property)]
    fn powered(&self) -> bool {
        self.powered
    }

    #[zbus(property)]
    fn set_powered(&mut self, on: bool) {
        self.calls.record(format!("bluez:Set Powered={on}"));
        self.powered = on;
    }

    #[zbus(property)]
    fn discovering(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn address(&self) -> String {
        "00:11:22:33:44:55".to_owned()
    }
}

struct BluezDevice {
    calls: Calls,
    path: &'static str,
    address: &'static str,
    alias: &'static str,
    icon: &'static str,
    connected: bool,
    /// Set by a scripted `Pair`, which holds the object only for reading.
    paired: AtomicBool,
    trusted: bool,
    pairing: BluezShared,
}

#[zbus::interface(name = "org.bluez.Device1")]
impl BluezDevice {
    async fn connect(
        &mut self,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.calls.record(format!("bluez:Connect({})", self.path));
        self.connected = true;
        self.connected_changed(&emitter)
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    async fn disconnect(
        &mut self,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.calls
            .record(format!("bluez:Disconnect({})", self.path));
        self.connected = false;
        self.connected_changed(&emitter)
            .await
            .map_err(|e| fdo::Error::Failed(e.to_string()))
    }

    /// Records the call. With a pairing scripted and an agent registered it
    /// then asks that agent to confirm the passkey, and the device is paired
    /// only when the agent says yes; otherwise nothing more happens.
    async fn pair(
        &self,
        #[zbus(connection)] connection: &zbus::Connection,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> Result<(), BluezError> {
        self.calls.record(format!("bluez:Pair({})", self.path));
        let (agent, passkey) = {
            let pairing = bluez_lock(&self.pairing);
            (pairing.agent.clone(), pairing.passkey)
        };
        let (Some((owner, agent)), Some(passkey)) = (agent, passkey) else {
            return Ok(());
        };
        let confirmed = connection
            .call_method(
                Some(owner.as_str()),
                agent.as_str(),
                Some("org.bluez.Agent1"),
                "RequestConfirmation",
                &(path(self.path), passkey),
            )
            .await;
        match confirmed {
            Ok(_) => {
                self.paired.store(true, Ordering::Release);
                self.paired_changed(&emitter).await?;
                Ok(())
            }
            Err(zbus::Error::MethodError(name, ..)) if name.as_str().ends_with(".Rejected") => {
                Err(BluezError::AuthenticationRejected(String::new()))
            }
            Err(_) => Err(BluezError::AuthenticationCanceled(String::new())),
        }
    }

    fn cancel_pairing(&self) {
        self.calls
            .record(format!("bluez:CancelPairing({})", self.path));
    }

    #[zbus(property)]
    fn address(&self) -> String {
        self.address.to_owned()
    }

    #[zbus(property)]
    fn name(&self) -> String {
        self.alias.to_owned()
    }

    #[zbus(property)]
    fn alias(&self) -> String {
        self.alias.to_owned()
    }

    #[zbus(property)]
    fn icon(&self) -> String {
        self.icon.to_owned()
    }

    #[zbus(property)]
    fn paired(&self) -> bool {
        self.paired.load(Ordering::Acquire)
    }

    #[zbus(property)]
    fn connected(&self) -> bool {
        self.connected
    }

    #[zbus(property)]
    fn trusted(&self) -> bool {
        self.trusted
    }

    #[zbus(property)]
    fn set_trusted(&mut self, on: bool) {
        self.calls
            .record(format!("bluez:Set Trusted={on}({})", self.path));
        self.trusted = on;
    }
}

struct BluezBattery {
    percentage: u8,
}

#[zbus::interface(name = "org.bluez.Battery1")]
impl BluezBattery {
    #[zbus(property)]
    fn percentage(&self) -> u8 {
        self.percentage
    }
}

// ---------------------------------------------------------------- UDisks2

/// The well-known name of udisks2.
pub const UDISKS_NAME: &str = "org.freedesktop.UDisks2";
const UDISKS_ROOT: &str = "/org/freedesktop/UDisks2";
const UDISKS_BUSY: &str = "org.freedesktop.UDisks2.Error.DeviceBusy";

/// A drive the fake udisks exports, with the properties the shell reads.
#[derive(Debug, Clone)]
pub struct FakeDrive {
    pub name: &'static str,
    pub vendor: &'static str,
    pub model: &'static str,
    pub size: u64,
    pub removable: bool,
    pub bus: &'static str,
    pub optical: bool,
    pub can_power_off: bool,
    pub ejectable: bool,
    pub volumes: Vec<FakeVolume>,
}

/// A partition of a [`FakeDrive`], exported as a block device.
#[derive(Debug, Clone)]
pub struct FakeVolume {
    pub name: &'static str,
    pub label: &'static str,
    pub id_type: &'static str,
    pub size: u64,
    pub hint_auto: bool,
    /// Whether `Block.Configuration` holds an `fstab` entry.
    pub configured: bool,
    /// A mount point the volume already has when exported.
    pub mounted_at: Option<&'static str>,
    /// Whether the `Filesystem` interface is exported with the block (else
    /// [`FakeSystem::udisks_add_filesystem_later`] adds it).
    pub filesystem_interface: bool,
}

impl FakeDrive {
    /// A removable USB stick with one `vfat` volume (`sdc`, `sdc1`), the
    /// recorded flags of a real USB disk.
    #[must_use]
    pub fn usb_stick() -> Self {
        Self {
            name: "sdc",
            vendor: "KINGSTON",
            model: "DataTraveler 3.0",
            size: 31_914_983_424,
            removable: true,
            bus: "usb",
            optical: false,
            can_power_off: true,
            ejectable: false,
            volumes: vec![FakeVolume {
                name: "sdc1",
                label: "STICK",
                id_type: "vfat",
                size: 31_913_934_848,
                hint_auto: true,
                configured: false,
                mounted_at: None,
                filesystem_interface: true,
            }],
        }
    }

    /// An internal NVMe disk: not removable, no bus, a system volume.
    #[must_use]
    pub fn internal_nvme() -> Self {
        Self {
            name: "nvme0n1",
            vendor: "",
            model: "Fake NVMe",
            size: 512_110_190_592,
            removable: false,
            bus: "",
            optical: false,
            can_power_off: false,
            ejectable: false,
            volumes: vec![FakeVolume {
                name: "nvme0n1p2",
                label: "",
                id_type: "ext4",
                size: 511_000_000_000,
                hint_auto: false,
                configured: true,
                mounted_at: Some("/"),
                filesystem_interface: true,
            }],
        }
    }
}

#[derive(Default)]
struct UState {
    drives: Vec<FakeDrive>,
    mounts: HashMap<String, Vec<String>>,
    filesystems: HashSet<String>,
    mount_errors: HashMap<String, &'static str>,
    unmount_errors: HashMap<String, &'static str>,
    /// Volumes whose next `Unmount` never answers.
    unmount_stalls: std::collections::HashSet<String>,
}

type UShared = Arc<Mutex<UState>>;

fn udisks_lock(state: &UShared) -> std::sync::MutexGuard<'_, UState> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

fn drive_path(name: &str) -> String {
    format!("{UDISKS_ROOT}/drives/{name}")
}

fn block_path(name: &str) -> String {
    format!("{UDISKS_ROOT}/block_devices/{name}")
}

/// A D-Bus error with a name chosen at run time (a scripted udisks error).
#[derive(Debug)]
struct UError {
    name: String,
    text: String,
}

impl UError {
    fn new(name: &str, text: impl Into<String>) -> Self {
        Self {
            name: name.to_owned(),
            text: text.into(),
        }
    }

    fn failed(error: impl fmt::Display) -> Self {
        Self::new("org.freedesktop.UDisks2.Error.Failed", error.to_string())
    }
}

impl fmt::Display for UError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.name, self.text)
    }
}

impl std::error::Error for UError {}

impl zbus::DBusError for UError {
    fn create_reply(
        &self,
        msg: &zbus::message::Header<'_>,
    ) -> zbus::Result<zbus::message::Message> {
        zbus::message::Message::error(msg, self.name())?.build(&self.text)
    }

    fn name(&self) -> zbus::names::ErrorName<'_> {
        zbus::names::ErrorName::try_from(self.name.as_str()).unwrap_or_else(|_| {
            zbus::names::ErrorName::from_static_str_unchecked(
                "org.freedesktop.UDisks2.Error.Failed",
            )
        })
    }

    fn description(&self) -> Option<&str> {
        Some(&self.text)
    }
}

struct UDrive {
    calls: Calls,
    state: UShared,
    drive: FakeDrive,
}

impl UDrive {
    /// `PowerOff` and `Eject`: refused while a volume has a mount point.
    async fn leave(&self, verb: &str, server: &zbus::ObjectServer) -> Result<(), UError> {
        let name = self.drive.name;
        let busy = {
            let state = udisks_lock(&self.state);
            self.drive
                .volumes
                .iter()
                .any(|v| state.mounts.get(v.name).is_some_and(|m| !m.is_empty()))
        };
        if busy {
            self.calls.record(format!("UDisks2.{verb}(refused) {name}"));
            return Err(UError::new(
                UDISKS_BUSY,
                format!("{name} has a mounted volume"),
            ));
        }
        self.calls.record(format!("UDisks2.{verb} {name}"));
        remove_drive_objects(server, &self.state, name)
            .await
            .map_err(UError::failed)
    }
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Drive")]
impl UDrive {
    async fn power_off(
        &self,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> Result<(), UError> {
        self.leave("PowerOff", server).await
    }

    async fn eject(
        &self,
        _options: HashMap<String, OwnedValue>,
        #[zbus(object_server)] server: &zbus::ObjectServer,
    ) -> Result<(), UError> {
        self.leave("Eject", server).await
    }

    #[zbus(property)]
    fn vendor(&self) -> String {
        self.drive.vendor.to_owned()
    }

    #[zbus(property)]
    fn model(&self) -> String {
        self.drive.model.to_owned()
    }

    #[zbus(property)]
    fn size(&self) -> u64 {
        self.drive.size
    }

    #[zbus(property)]
    fn removable(&self) -> bool {
        self.drive.removable
    }

    #[zbus(property)]
    fn connection_bus(&self) -> String {
        self.drive.bus.to_owned()
    }

    #[zbus(property)]
    fn optical(&self) -> bool {
        self.drive.optical
    }

    #[zbus(property)]
    fn can_power_off(&self) -> bool {
        self.drive.can_power_off
    }

    #[zbus(property)]
    fn ejectable(&self) -> bool {
        self.drive.ejectable
    }
}

struct UBlock {
    drive: String,
    hint_system: bool,
    hint_auto: bool,
    id_type: &'static str,
    id_label: &'static str,
    size: u64,
    configured: bool,
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Block")]
impl UBlock {
    #[zbus(property)]
    fn drive(&self) -> OwnedObjectPath {
        path(&self.drive)
    }

    #[zbus(property)]
    fn hint_system(&self) -> bool {
        self.hint_system
    }

    #[zbus(property)]
    fn hint_ignore(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn hint_auto(&self) -> bool {
        self.hint_auto
    }

    #[zbus(property)]
    fn id_usage(&self) -> String {
        if self.id_type.is_empty() {
            String::new()
        } else {
            "filesystem".to_owned()
        }
    }

    #[zbus(property)]
    fn id_type(&self) -> String {
        self.id_type.to_owned()
    }

    #[zbus(property)]
    fn id_label(&self) -> String {
        self.id_label.to_owned()
    }

    #[zbus(property)]
    fn size(&self) -> u64 {
        self.size
    }

    #[zbus(property)]
    fn configuration(&self) -> Vec<(String, HashMap<String, OwnedValue>)> {
        if !self.configured {
            return Vec::new();
        }
        let entry = props(vec![
            ("dir", Value::from(b"/mnt/fake\0".to_vec())),
            ("opts", Value::from(b"nofail\0".to_vec())),
        ]);
        vec![("fstab".to_owned(), entry)]
    }
}

struct UPartitionTable;

#[zbus::interface(name = "org.freedesktop.UDisks2.PartitionTable")]
impl UPartitionTable {
    #[zbus(property, name = "Type")]
    fn table_type(&self) -> String {
        "gpt".to_owned()
    }
}

struct UFilesystem {
    calls: Calls,
    state: UShared,
    volume: &'static str,
    label: &'static str,
}

#[zbus::interface(name = "org.freedesktop.UDisks2.Filesystem")]
impl UFilesystem {
    async fn mount(
        &self,
        _options: HashMap<String, OwnedValue>,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> Result<String, UError> {
        self.calls.record(format!("UDisks2.Mount {}", self.volume));
        let target = format!("/run/media/fake/{}", self.label);
        {
            let mut state = udisks_lock(&self.state);
            if let Some(name) = state.mount_errors.remove(self.volume) {
                return Err(UError::new(name, "scripted mount error"));
            }
            let points = state.mounts.entry(self.volume.to_owned()).or_default();
            if !points.is_empty() {
                return Err(UError::new(
                    "org.freedesktop.UDisks2.Error.AlreadyMounted",
                    format!("{} is mounted", self.volume),
                ));
            }
            points.push(target.clone());
        }
        self.mount_points_changed(&emitter)
            .await
            .map_err(UError::failed)?;
        Ok(target)
    }

    async fn unmount(
        &self,
        _options: HashMap<String, OwnedValue>,
        #[zbus(signal_emitter)] emitter: zbus::object_server::SignalEmitter<'_>,
    ) -> Result<(), UError> {
        self.calls
            .record(format!("UDisks2.Unmount {}", self.volume));
        let stalled = udisks_lock(&self.state).unmount_stalls.remove(self.volume);
        if stalled {
            // A caller that bounds its call gives up; this one never ends.
            std::future::pending::<()>().await;
        }
        {
            let mut state = udisks_lock(&self.state);
            if let Some(name) = state.unmount_errors.remove(self.volume) {
                return Err(UError::new(name, "scripted unmount error"));
            }
            let points = state.mounts.entry(self.volume.to_owned()).or_default();
            if points.is_empty() {
                return Err(UError::new(
                    "org.freedesktop.UDisks2.Error.NotMounted",
                    format!("{} is not mounted", self.volume),
                ));
            }
            points.clear();
        }
        self.mount_points_changed(&emitter)
            .await
            .map_err(UError::failed)
    }

    #[zbus(property)]
    fn mount_points(&self) -> Vec<Vec<u8>> {
        udisks_lock(&self.state)
            .mounts
            .get(self.volume)
            .into_iter()
            .flatten()
            .map(|point| {
                let mut bytes = point.as_bytes().to_vec();
                bytes.push(0);
                bytes
            })
            .collect()
    }

    #[zbus(property)]
    fn size(&self) -> u64 {
        0
    }
}

fn block_for(drive: &FakeDrive, volume: Option<&FakeVolume>) -> UBlock {
    match volume {
        Some(volume) => UBlock {
            drive: drive_path(drive.name),
            hint_system: !drive.removable,
            hint_auto: volume.hint_auto,
            id_type: volume.id_type,
            id_label: volume.label,
            size: volume.size,
            configured: volume.configured,
        },
        None => UBlock {
            drive: drive_path(drive.name),
            hint_system: !drive.removable,
            hint_auto: false,
            id_type: "",
            id_label: "",
            size: drive.size,
            configured: false,
        },
    }
}

fn filesystem_for(calls: &Calls, state: &UShared, volume: &FakeVolume) -> UFilesystem {
    UFilesystem {
        calls: calls.clone(),
        state: Arc::clone(state),
        volume: volume.name,
        label: volume.label,
    }
}

/// Removes every object of the drive and emits `InterfacesRemoved` through
/// the object manager; the drive leaves the shared state first.
async fn remove_drive_objects(
    server: &zbus::ObjectServer,
    state: &UShared,
    name: &str,
) -> zbus::Result<()> {
    let (drive, exported) = {
        let mut state = udisks_lock(state);
        let Some(index) = state.drives.iter().position(|d| d.name == name) else {
            return Ok(());
        };
        let drive = state.drives.remove(index);
        let exported: Vec<bool> = drive
            .volumes
            .iter()
            .map(|v| state.filesystems.remove(v.name))
            .collect();
        for volume in &drive.volumes {
            state.mounts.remove(volume.name);
        }
        (drive, exported)
    };
    for (volume, filesystem) in drive.volumes.iter().zip(exported) {
        let at = block_path(volume.name);
        if filesystem {
            server.remove::<UFilesystem, _>(at.as_str()).await?;
        }
        server.remove::<UBlock, _>(at.as_str()).await?;
    }
    let disk = block_path(drive.name);
    if !drive.volumes.is_empty() {
        server.remove::<UPartitionTable, _>(disk.as_str()).await?;
    }
    server.remove::<UBlock, _>(disk.as_str()).await?;
    server
        .remove::<UDrive, _>(drive_path(drive.name).as_str())
        .await?;
    Ok(())
}

// ------------------------------------------------------------ the system

/// Which fake services to serve.
#[derive(Debug, Clone, Copy)]
pub struct Services {
    pub upower: bool,
    pub ppd: Ppd,
    pub network_manager: bool,
    pub bluez: bool,
    pub udisks: bool,
}

impl Services {
    /// Everything, power-profiles-daemon under the current name.
    #[must_use]
    pub fn all() -> Self {
        Self {
            upower: true,
            ppd: Ppd::Upower,
            network_manager: true,
            bluez: true,
            udisks: false,
        }
    }

    /// The bus only: every name unowned (`ServiceUnknown`).
    #[must_use]
    pub fn none() -> Self {
        Self {
            upower: false,
            ppd: Ppd::Absent,
            network_manager: false,
            bluez: false,
            udisks: false,
        }
    }

    /// The bus with udisks2 only.
    #[must_use]
    pub fn with_udisks() -> Self {
        Self {
            udisks: true,
            ..Self::none()
        }
    }
}

fn serve<I: zbus::object_server::Interface>(
    connection: &Connection,
    at: &str,
    interface: I,
) -> Result<(), FakeError> {
    connection
        .object_server()
        .at(at, interface)
        .map(drop)
        .map_err(failed)
}

/// A private bus with the chosen fake services on it. Dropping it closes the
/// services and kills the daemon.
pub struct FakeSystem {
    // Connections first: they close before the daemon goes.
    upower: Option<Connection>,
    ppd_upower: Option<Connection>,
    ppd_hadess: Option<Connection>,
    nm: Option<Connection>,
    bluez: Option<Connection>,
    udisks: Option<Connection>,
    udisks_state: UShared,
    bluez_pairing: BluezShared,
    calls: Calls,
    bus: PrivateBus,
}

impl FakeSystem {
    /// Starts a bus named `name` (a directory under the temp directory, made
    /// unique by the process id) and serves `services` on it.
    pub fn start(name: &str, services: Services) -> Result<Self, FakeError> {
        Self::start_activatable(name, services, &[])
    }

    /// [`FakeSystem::start`] where each of `activatable` is also a bus name
    /// the daemon can start on demand: asking for one runs [`TOUCH`] on a
    /// marker file (the name never gets an owner), so
    /// [`FakeSystem::activated`] tells whether anything asked the bus to
    /// start it.
    pub fn start_activatable(
        name: &str,
        services: Services,
        activatable: &[&str],
    ) -> Result<Self, FakeError> {
        let bus = PrivateBus::start(name, activatable)?;
        let calls = Calls::default();
        let connect = |wanted: &[&str]| -> Result<Connection, FakeError> {
            let mut builder = Builder::address(bus.address.as_str()).map_err(failed)?;
            for well_known in wanted {
                builder = builder.name(*well_known).map_err(failed)?;
            }
            builder.build().map_err(failed)
        };

        let upower = if services.upower {
            let connection = connect(&[UPOWER_NAME])?;
            serve(
                &connection,
                UPOWER_DISPLAY_PATH,
                DisplayDevice {
                    is_present: true,
                    state: 2, // discharging
                    percentage: 64.0,
                    time_to_empty: 7200,
                    time_to_full: 0,
                },
            )?;
            Some(connection)
        } else {
            None
        };

        let ppd_upower = if matches!(services.ppd, Ppd::Upower | Ppd::Both) {
            let connection = connect(&[PPD_UPOWER_NAME])?;
            serve(
                &connection,
                PPD_UPOWER_PATH,
                PpdUpower {
                    calls: calls.clone(),
                    active: "balanced".to_owned(),
                    degraded: String::new(),
                },
            )?;
            Some(connection)
        } else {
            None
        };
        let ppd_hadess = if matches!(services.ppd, Ppd::Hadess | Ppd::Both) {
            let connection = connect(&[PPD_HADESS_NAME])?;
            serve(
                &connection,
                PPD_HADESS_PATH,
                PpdHadess {
                    calls: calls.clone(),
                    active: "balanced".to_owned(),
                    degraded: String::new(),
                },
            )?;
            Some(connection)
        } else {
            None
        };

        let nm = if services.network_manager {
            let connection = connect(&[NM_NAME])?;
            let state: NmShared = Arc::new(Mutex::new(NmState::home()));
            serve(
                &connection,
                NM_PATH,
                NmManager {
                    calls: calls.clone(),
                    state: Arc::clone(&state),
                    wireless_enabled: true,
                    connectivity: 4, // NM_CONNECTIVITY_FULL
                    check_uri: String::new(),
                },
            )?;
            serve(
                &connection,
                NM_SETTINGS_PATH,
                NmSettings {
                    state: Arc::clone(&state),
                },
            )?;
            serve(
                &connection,
                NM_PROFILE_PATH,
                NmProfile {
                    calls: calls.clone(),
                    state: Arc::clone(&state),
                    path: NM_PROFILE_PATH.to_owned(),
                },
            )?;
            serve(
                &connection,
                NM_DEVICE_PATH,
                NmDevice {
                    state: Arc::clone(&state),
                },
            )?;
            serve(
                &connection,
                NM_DEVICE_PATH,
                NmWireless {
                    calls: calls.clone(),
                    last_scan: 1000,
                },
            )?;
            serve(
                &connection,
                NM_AP_HOME_PATH,
                NmAccessPoint {
                    ssid: NM_HOME_SSID,
                    strength: 80,
                    wpa_flags: 0,
                    rsn_flags: 0x100, // NM_802_11_AP_SEC_KEY_MGMT_PSK
                },
            )?;
            serve(
                &connection,
                NM_AP_OPEN_PATH,
                NmAccessPoint {
                    ssid: NM_OPEN_SSID,
                    strength: 40,
                    wpa_flags: 0,
                    rsn_flags: 0,
                },
            )?;
            serve(&connection, NM_ACTIVE_PATH, NmActive { state })?;
            serve(&connection, NM_IP4_PATH, NmIp4Config)?;
            Some(connection)
        } else {
            None
        };

        let bluez_pairing = BluezShared::default();
        let bluez = if services.bluez {
            let connection = connect(&[BLUEZ_NAME])?;
            serve(&connection, "/", zbus::fdo::ObjectManager)?;
            serve(
                &connection,
                BLUEZ_AGENT_MANAGER_PATH,
                BluezAgentManager {
                    calls: calls.clone(),
                    state: Arc::clone(&bluez_pairing),
                },
            )?;
            serve(
                &connection,
                BLUEZ_ADAPTER_PATH,
                BluezAdapter {
                    calls: calls.clone(),
                    powered: true,
                },
            )?;
            serve(
                &connection,
                BLUEZ_HEADSET_PATH,
                BluezDevice {
                    calls: calls.clone(),
                    path: BLUEZ_HEADSET_PATH,
                    address: BLUEZ_HEADSET_ADDRESS,
                    alias: "Auriculares",
                    icon: "audio-headset",
                    connected: true,
                    paired: AtomicBool::new(true),
                    trusted: true,
                    pairing: Arc::clone(&bluez_pairing),
                },
            )?;
            serve(
                &connection,
                BLUEZ_HEADSET_PATH,
                BluezBattery { percentage: 80 },
            )?;
            serve(
                &connection,
                BLUEZ_KEYBOARD_PATH,
                BluezDevice {
                    calls: calls.clone(),
                    path: BLUEZ_KEYBOARD_PATH,
                    address: BLUEZ_KEYBOARD_ADDRESS,
                    alias: "Teclado",
                    icon: "input-keyboard",
                    connected: false,
                    paired: AtomicBool::new(true),
                    trusted: true,
                    pairing: Arc::clone(&bluez_pairing),
                },
            )?;
            Some(connection)
        } else {
            None
        };

        let udisks_state = UShared::default();
        let udisks = if services.udisks {
            let connection = connect(&[UDISKS_NAME])?;
            serve(&connection, UDISKS_ROOT, zbus::fdo::ObjectManager)?;
            Some(connection)
        } else {
            None
        };

        Ok(Self {
            upower,
            ppd_upower,
            ppd_hadess,
            nm,
            bluez,
            udisks,
            udisks_state,
            bluez_pairing,
            calls,
            bus,
        })
    }

    /// The private bus's address: what `DBUS_SYSTEM_BUS_ADDRESS` is set to.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.bus.address
    }

    /// The activatable names the bus was asked to start so far (a marker
    /// file appears when the daemon runs the service's `Exec`).
    #[must_use]
    pub fn activated(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(&self.bus.dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                entry
                    .file_name()
                    .to_str()
                    .and_then(|file| file.strip_prefix("activated-"))
                    .map(str::to_owned)
            })
            .collect();
        names.sort();
        names
    }

    /// The well-known names being served, in a fixed order.
    #[must_use]
    pub fn serving(&self) -> Vec<&'static str> {
        [
            (UPOWER_NAME, self.upower.is_some()),
            (PPD_UPOWER_NAME, self.ppd_upower.is_some()),
            (PPD_HADESS_NAME, self.ppd_hadess.is_some()),
            (NM_NAME, self.nm.is_some()),
            (BLUEZ_NAME, self.bluez.is_some()),
            (UDISKS_NAME, self.udisks.is_some()),
        ]
        .into_iter()
        .filter_map(|(name, served)| served.then_some(name))
        .collect()
    }

    fn udisks_connection(&self) -> Result<&Connection, FakeError> {
        self.udisks.as_ref().ok_or_else(|| failed("no UDisks2"))
    }

    /// Exports the drive's objects (`drives/<name>`, `block_devices/<name>`
    /// and one block per volume) and publishes `InterfacesAdded` through the
    /// object manager.
    pub fn udisks_add_drive(&self, drive: FakeDrive) -> Result<(), FakeError> {
        let connection = self.udisks_connection()?;
        {
            let mut state = udisks_lock(&self.udisks_state);
            if state.drives.iter().any(|d| d.name == drive.name) {
                return Err(failed(format!("drive {} exists", drive.name)));
            }
            for volume in &drive.volumes {
                state.mounts.insert(
                    volume.name.to_owned(),
                    volume.mounted_at.map(str::to_owned).into_iter().collect(),
                );
                if volume.filesystem_interface {
                    state.filesystems.insert(volume.name.to_owned());
                }
            }
            state.drives.push(drive.clone());
        }
        serve(
            connection,
            &drive_path(drive.name),
            UDrive {
                calls: self.calls.clone(),
                state: Arc::clone(&self.udisks_state),
                drive: drive.clone(),
            },
        )?;
        serve(connection, &block_path(drive.name), block_for(&drive, None))?;
        if !drive.volumes.is_empty() {
            serve(connection, &block_path(drive.name), UPartitionTable)?;
        }
        for volume in &drive.volumes {
            let at = block_path(volume.name);
            serve(connection, &at, block_for(&drive, Some(volume)))?;
            if volume.filesystem_interface {
                serve(
                    connection,
                    &at,
                    filesystem_for(&self.calls, &self.udisks_state, volume),
                )?;
            }
        }
        Ok(())
    }

    /// Adds the `Filesystem` interface of a volume exported without it, in a
    /// second `InterfacesAdded` signal (a block that was probed late).
    pub fn udisks_add_filesystem_later(&self, volume: &str) -> Result<(), FakeError> {
        let connection = self.udisks_connection()?;
        let found = udisks_lock(&self.udisks_state)
            .drives
            .iter()
            .flat_map(|d| d.volumes.iter())
            .find(|v| v.name == volume)
            .cloned()
            .ok_or_else(|| failed(format!("no volume {volume}")))?;
        udisks_lock(&self.udisks_state)
            .filesystems
            .insert(found.name.to_owned());
        serve(
            connection,
            &block_path(found.name),
            filesystem_for(&self.calls, &self.udisks_state, &found),
        )
    }

    /// Removes the drive's objects and publishes `InterfacesRemoved`, as a
    /// device that was pulled out. Mount points go with it.
    pub fn udisks_remove_drive(&self, name: &str) -> Result<(), FakeError> {
        let connection = self.udisks_connection()?;
        zbus::block_on(remove_drive_objects(
            connection.object_server().inner(),
            &self.udisks_state,
            name,
        ))
        .map_err(failed)
    }

    /// The next `Unmount` of `volume` fails with the D-Bus error `name`.
    pub fn udisks_script_unmount_error(&self, volume: &str, name: &'static str) {
        udisks_lock(&self.udisks_state)
            .unmount_errors
            .insert(volume.to_owned(), name);
    }

    /// The next `Unmount` of `volume` never answers (a flush that hangs).
    pub fn udisks_stall_unmount(&self, volume: &str) {
        udisks_lock(&self.udisks_state)
            .unmount_stalls
            .insert(volume.to_owned());
    }

    /// The next `Mount` of `volume` fails with the D-Bus error `name`.
    pub fn udisks_script_mount_error(&self, volume: &str, name: &'static str) {
        udisks_lock(&self.udisks_state)
            .mount_errors
            .insert(volume.to_owned(), name);
    }

    /// The mount points the fake reports for `volume` now.
    #[must_use]
    pub fn udisks_mount_points(&self, volume: &str) -> Vec<String> {
        udisks_lock(&self.udisks_state)
            .mounts
            .get(volume)
            .cloned()
            .unwrap_or_default()
    }

    /// The recorded calls.
    #[must_use]
    pub fn calls(&self) -> &Calls {
        &self.calls
    }

    /// Changes the display device and publishes `PropertiesChanged`.
    pub fn set_battery(&self, percentage: f64, state: u32) -> Result<(), FakeError> {
        let connection = self.upower.as_ref().ok_or_else(|| failed("no UPower"))?;
        let reference = connection
            .object_server()
            .interface::<_, DisplayDevice>(UPOWER_DISPLAY_PATH)
            .map_err(failed)?;
        let mut device = reference.get_mut();
        device.percentage = percentage;
        device.state = state;
        zbus::block_on(async {
            device
                .percentage_changed(reference.signal_emitter())
                .await?;
            device.state_changed(reference.signal_emitter()).await
        })
        .map_err(failed)
    }

    /// Changes `ActiveProfile` under every name being served and publishes
    /// `PropertiesChanged`, as another client's change would.
    pub fn set_active_profile(&self, profile: &str) -> Result<(), FakeError> {
        if let Some(connection) = &self.ppd_upower {
            let reference = connection
                .object_server()
                .interface::<_, PpdUpower>(PPD_UPOWER_PATH)
                .map_err(failed)?;
            let mut daemon = reference.get_mut();
            daemon.active = profile.to_owned();
            zbus::block_on(daemon.active_profile_changed(reference.signal_emitter()))
                .map_err(failed)?;
        }
        if let Some(connection) = &self.ppd_hadess {
            let reference = connection
                .object_server()
                .interface::<_, PpdHadess>(PPD_HADESS_PATH)
                .map_err(failed)?;
            let mut daemon = reference.get_mut();
            daemon.active = profile.to_owned();
            zbus::block_on(daemon.active_profile_changed(reference.signal_emitter()))
                .map_err(failed)?;
        }
        Ok(())
    }

    /// Scripts a pairing: serves a device that is not paired at
    /// [`BLUEZ_PHONE_PATH`], and from now on a `Pair` asks the registered
    /// agent to confirm `passkey` (`Agent1.RequestConfirmation`) and pairs
    /// the device only when the agent says yes. With no agent registered
    /// `Pair` is recorded and pairs nothing.
    pub fn script_pairing(&self, passkey: u32) -> Result<(), FakeError> {
        let connection = self.bluez.as_ref().ok_or_else(|| failed("no BlueZ"))?;
        bluez_lock(&self.bluez_pairing).passkey = Some(passkey);
        serve(
            connection,
            BLUEZ_PHONE_PATH,
            BluezDevice {
                calls: self.calls.clone(),
                path: BLUEZ_PHONE_PATH,
                address: BLUEZ_PHONE_ADDRESS,
                alias: BLUEZ_PHONE_ALIAS,
                icon: "phone",
                connected: false,
                paired: AtomicBool::new(false),
                trusted: false,
                pairing: Arc::clone(&self.bluez_pairing),
            },
        )
    }

    /// Whether the device at `path` reads paired now.
    pub fn paired(&self, path: &str) -> Result<bool, FakeError> {
        let connection = self.bluez.as_ref().ok_or_else(|| failed("no BlueZ"))?;
        let reference = connection
            .object_server()
            .interface::<_, BluezDevice>(path)
            .map_err(failed)?;
        let paired = reference.get().paired.load(Ordering::Acquire);
        Ok(paired)
    }

    /// Sets NetworkManager's `Connectivity` (any value: 0 unknown, 1 none,
    /// 2 portal, 3 limited, 4 full are the real ones) and publishes
    /// `PropertiesChanged`.
    pub fn set_connectivity(&self, value: u32) -> Result<(), FakeError> {
        let reference = self.nm_manager()?;
        let mut manager = reference.get_mut();
        manager.connectivity = value;
        zbus::block_on(manager.connectivity_changed(reference.signal_emitter())).map_err(failed)
    }

    /// Sets NetworkManager's `ConnectivityCheckUri` and publishes
    /// `PropertiesChanged`.
    pub fn set_connectivity_check_uri(&self, uri: &str) -> Result<(), FakeError> {
        let reference = self.nm_manager()?;
        let mut manager = reference.get_mut();
        manager.check_uri = uri.to_owned();
        zbus::block_on(manager.connectivity_check_uri_changed(reference.signal_emitter()))
            .map_err(failed)
    }

    /// Drops NetworkManager's active connection, as a link that went down:
    /// the saved profile stays, nothing is active, and `ActiveConnections`
    /// is published.
    pub fn drop_active_connection(&self) -> Result<(), FakeError> {
        let reference = self.nm_manager()?;
        let manager = reference.get_mut();
        nm_lock(&manager.state).active = None;
        zbus::block_on(manager.active_connections_changed(reference.signal_emitter()))
            .map_err(failed)
    }

    fn nm_manager(
        &self,
    ) -> Result<zbus::blocking::object_server::InterfaceRef<NmManager>, FakeError> {
        self.nm
            .as_ref()
            .ok_or_else(|| failed("no NetworkManager"))?
            .object_server()
            .interface::<_, NmManager>(NM_PATH)
            .map_err(failed)
    }

    /// Whether NetworkManager's `WirelessEnabled` is on now.
    pub fn wireless_enabled(&self) -> Result<bool, FakeError> {
        let connection = self
            .nm
            .as_ref()
            .ok_or_else(|| failed("no NetworkManager"))?;
        let reference = connection
            .object_server()
            .interface::<_, NmManager>(NM_PATH)
            .map_err(failed)?;
        let enabled = reference.get().wireless_enabled;
        Ok(enabled)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::blocking::Proxy;

    const PASSPHRASE: &str = "correct-horse-battery-staple";
    const SECRET_SSID: &str = "SecretSsidNet";

    fn system(name: &str) -> Option<FakeSystem> {
        match FakeSystem::start(name, Services::all()) {
            Ok(system) => Some(system),
            Err(FakeError::DaemonMissing) => {
                eprintln!("dbus-daemon is not installed: the fake bus test is skipped");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    fn client(system: &FakeSystem) -> Connection {
        match Builder::address(system.address()).and_then(Builder::build) {
            Ok(connection) => connection,
            Err(error) => panic!("cannot connect to the fake bus: {error}"),
        }
    }

    fn nm_proxy<'a>(connection: &Connection, at: &'a str, interface: &'a str) -> Proxy<'a> {
        // No property cache: a test reads a value again after it changed.
        let built = zbus::blocking::proxy::Builder::new(connection)
            .destination(NM_NAME)
            .and_then(|b| b.path(at))
            .and_then(|b| b.interface(interface))
            .map(|b| b.cache_properties(zbus::proxy::CacheProperties::No))
            .and_then(|b| b.build());
        match built {
            Ok(proxy) => proxy,
            Err(error) => panic!("cannot build a proxy: {error}"),
        }
    }

    /// The reply of `AddAndActivateConnection2`: profile, active connection.
    type Added = (OwnedObjectPath, OwnedObjectPath);

    fn join(
        connection: &Connection,
        ssid: &str,
        hidden: bool,
        passphrase: Option<&str>,
    ) -> zbus::Result<Added> {
        let mut settings: HashMap<&str, HashMap<&str, Value<'_>>> = HashMap::new();
        settings.insert(
            "connection",
            HashMap::from([
                ("id", Value::from(ssid)),
                ("type", Value::from("802-11-wireless")),
            ]),
        );
        let mut wireless = HashMap::from([
            ("ssid", Value::from(ssid.as_bytes())),
            ("mode", Value::from("infrastructure")),
        ]);
        if hidden {
            wireless.insert("hidden", Value::from(true));
        }
        settings.insert("802-11-wireless", wireless);
        if let Some(passphrase) = passphrase {
            settings.insert(
                "802-11-wireless-security",
                HashMap::from([
                    ("key-mgmt", Value::from("wpa-psk")),
                    ("psk", Value::from(passphrase)),
                ]),
            );
        }
        let options: HashMap<&str, Value<'_>> =
            HashMap::from([("persist", Value::from("volatile"))]);
        let ap = if hidden { "/" } else { NM_AP_OPEN_PATH };
        let (profile, active, _): (
            OwnedObjectPath,
            OwnedObjectPath,
            HashMap<String, OwnedValue>,
        ) = nm_proxy(connection, NM_PATH, NM_NAME).call(
            "AddAndActivateConnection2",
            &(
                settings,
                ObjectPath::try_from(NM_DEVICE_PATH)?,
                ObjectPath::try_from(ap)?,
                options,
            ),
        )?;
        Ok((profile, active))
    }

    fn profiles(connection: &Connection) -> Vec<OwnedObjectPath> {
        match nm_proxy(
            connection,
            NM_SETTINGS_PATH,
            "org.freedesktop.NetworkManager.Settings",
        )
        .call("ListConnections", &())
        {
            Ok(list) => list,
            Err(error) => panic!("ListConnections failed: {error}"),
        }
    }

    #[test]
    fn a_join_with_a_passphrase_is_recorded_as_a_flag_and_activates_the_network() {
        let Some(system) = system("fake-join") else {
            return;
        };
        let connection = client(&system);
        let (profile, active) = match join(&connection, "CafeOpen", true, Some(PASSPHRASE)) {
            Ok(added) => added,
            Err(error) => panic!("the join failed: {error}"),
        };
        assert_eq!(
            system.calls().all(),
            vec!["nm:AddAndActivate(hidden=true,secret=yes)"]
        );
        assert_eq!(active.as_str(), NM_ACTIVE_PATH);
        assert!(profiles(&connection).contains(&profile));
        let link = nm_proxy(
            &connection,
            NM_ACTIVE_PATH,
            "org.freedesktop.NetworkManager.Connection.Active",
        );
        let current: OwnedObjectPath = link.get_property("Connection").expect("Connection");
        assert_eq!(current, profile);
        assert_eq!(link.get_property::<u32>("State").expect("State"), 2);

        // An open, visible join records the other two flags.
        system.calls().clear();
        if let Err(error) = join(&connection, "CafeOpen", false, None) {
            panic!("the open join failed: {error}");
        }
        assert_eq!(
            system.calls().all(),
            vec!["nm:AddAndActivate(hidden=false,secret=no)"]
        );
    }

    #[test]
    fn the_record_of_a_join_holds_neither_the_passphrase_nor_the_ssid() {
        let Some(system) = system("fake-join-secret") else {
            return;
        };
        let connection = client(&system);
        if let Err(error) = join(&connection, SECRET_SSID, false, Some(PASSPHRASE)) {
            panic!("the join failed: {error}");
        }
        let text = system.calls().all().join("\n");
        assert!(text.contains("secret=yes"));
        assert!(!text.contains(PASSPHRASE));
        assert!(!text.contains(SECRET_SSID));
    }

    #[test]
    fn deleting_a_saved_profile_is_recorded_and_removes_it() {
        let Some(system) = system("fake-delete") else {
            return;
        };
        let connection = client(&system);
        assert!(profiles(&connection)
            .iter()
            .any(|p| p.as_str() == NM_PROFILE_PATH));
        let profile = nm_proxy(
            &connection,
            NM_PROFILE_PATH,
            "org.freedesktop.NetworkManager.Settings.Connection",
        );
        if let Err(error) = profile.call::<_, _, ()>("Delete", &()) {
            panic!("Delete failed: {error}");
        }
        assert_eq!(
            system.calls().all(),
            vec![format!("nm:Delete({NM_PROFILE_PATH})")]
        );
        assert!(!profiles(&connection)
            .iter()
            .any(|p| p.as_str() == NM_PROFILE_PATH));
        // The object is gone: a second call is refused.
        assert!(profile.call::<_, _, ()>("Delete", &()).is_err());
    }

    #[test]
    fn a_scan_request_is_recorded_and_moves_last_scan() {
        let Some(system) = system("fake-scan") else {
            return;
        };
        let connection = client(&system);
        let wireless = nm_proxy(
            &connection,
            NM_DEVICE_PATH,
            "org.freedesktop.NetworkManager.Device.Wireless",
        );
        let before: i64 = wireless.get_property("LastScan").expect("LastScan");
        let options: HashMap<&str, Value<'_>> = HashMap::new();
        if let Err(error) = wireless.call::<_, _, ()>("RequestScan", &(options,)) {
            panic!("RequestScan failed: {error}");
        }
        assert_eq!(
            system.calls().all(),
            vec![format!("nm:RequestScan({NM_DEVICE_PATH})")]
        );
        let after: i64 = wireless.get_property("LastScan").expect("LastScan");
        assert!(after > before);
    }

    #[test]
    fn connectivity_and_its_check_uri_are_served_and_settable() {
        let Some(system) = system("fake-connectivity") else {
            return;
        };
        let connection = client(&system);
        let manager = nm_proxy(&connection, NM_PATH, NM_NAME);
        assert_eq!(
            manager.get_property::<u32>("Connectivity").expect("read"),
            4
        );
        assert_eq!(
            manager
                .get_property::<String>("ConnectivityCheckUri")
                .expect("read"),
            ""
        );
        system.set_connectivity(3).expect("set connectivity");
        system
            .set_connectivity_check_uri("http://check.invalid/")
            .expect("set the uri");
        assert_eq!(
            manager.get_property::<u32>("Connectivity").expect("read"),
            3
        );
        assert_eq!(
            manager
                .get_property::<String>("ConnectivityCheckUri")
                .expect("read"),
            "http://check.invalid/"
        );
        assert_eq!(system.calls().all(), Vec::<String>::new());
    }

    /// A pairing agent of the test's own: it answers every confirmation
    /// the way it was built, and keeps the passkeys it was shown.
    struct TestAgent {
        confirm: bool,
        shown: Shown,
    }

    /// The device path and passkey of every confirmation an agent was asked.
    type Shown = Arc<Mutex<Vec<(String, u32)>>>;

    #[zbus::interface(name = "org.bluez.Agent1")]
    impl TestAgent {
        fn request_confirmation(&self, device: ObjectPath<'_>, passkey: u32) -> fdo::Result<()> {
            self.shown
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((device.to_string(), passkey));
            if self.confirm {
                Ok(())
            } else {
                Err(fdo::Error::Failed("refused".to_owned()))
            }
        }
    }

    const AGENT_PATH: &str = "/test/agent";

    fn bluez_proxy<'a>(connection: &Connection, at: &'a str, interface: &'a str) -> Proxy<'a> {
        let built = zbus::blocking::proxy::Builder::new(connection)
            .destination(BLUEZ_NAME)
            .and_then(|b| b.path(at))
            .and_then(|b| b.interface(interface))
            .map(|b| b.cache_properties(zbus::proxy::CacheProperties::No))
            .and_then(|b| b.build());
        match built {
            Ok(proxy) => proxy,
            Err(error) => panic!("cannot build a proxy: {error}"),
        }
    }

    /// A client that serves a `TestAgent` and registered it.
    fn agent_client(system: &FakeSystem, confirm: bool) -> (Connection, Shown) {
        let connection = client(system);
        let shown = Arc::new(Mutex::new(Vec::new()));
        let agent = TestAgent {
            confirm,
            shown: Arc::clone(&shown),
        };
        assert!(connection.object_server().at(AGENT_PATH, agent).is_ok());
        let manager = bluez_proxy(
            &connection,
            BLUEZ_AGENT_MANAGER_PATH,
            "org.bluez.AgentManager1",
        );
        assert!(manager
            .call::<_, _, ()>("RegisterAgent", &(path(AGENT_PATH), "KeyboardDisplay"))
            .is_ok());
        assert!(manager
            .call::<_, _, ()>("RequestDefaultAgent", &(path(AGENT_PATH),))
            .is_ok());
        (connection, shown)
    }

    #[test]
    fn a_scripted_pairing_asks_the_registered_agent_and_pairs_on_yes() {
        let Some(system) = system("fake-bluez-pair") else {
            return;
        };
        assert!(system.script_pairing(123_456).is_ok());
        assert_eq!(system.paired(BLUEZ_PHONE_PATH).ok(), Some(false));
        let (connection, shown) = agent_client(&system, true);
        let phone = bluez_proxy(&connection, BLUEZ_PHONE_PATH, "org.bluez.Device1");

        assert!(phone.call::<_, _, ()>("Pair", &()).is_ok());

        assert_eq!(
            *shown.lock().unwrap_or_else(PoisonError::into_inner),
            vec![(BLUEZ_PHONE_PATH.to_owned(), 123_456)]
        );
        assert_eq!(system.paired(BLUEZ_PHONE_PATH).ok(), Some(true));
        assert!(phone
            .get_property::<bool>("Paired")
            .is_ok_and(|paired| paired));
        assert!(phone.set_property("Trusted", true).is_ok());
        assert_eq!(
            system.calls().all(),
            vec![
                format!("bluez:RegisterAgent({AGENT_PATH},KeyboardDisplay)"),
                format!("bluez:RequestDefaultAgent({AGENT_PATH})"),
                format!("bluez:Pair({BLUEZ_PHONE_PATH})"),
                format!("bluez:Set Trusted=true({BLUEZ_PHONE_PATH})"),
            ]
        );
    }

    #[test]
    fn a_pairing_the_agent_refuses_fails_and_pairs_nothing() {
        let Some(system) = system("fake-bluez-refuse") else {
            return;
        };
        assert!(system.script_pairing(42).is_ok());
        let (connection, shown) = agent_client(&system, false);
        let phone = bluez_proxy(&connection, BLUEZ_PHONE_PATH, "org.bluez.Device1");

        let refused = phone.call::<_, _, ()>("Pair", &());

        assert!(matches!(
            refused,
            Err(zbus::Error::MethodError(name, ..))
                if name.as_str() == "org.bluez.Error.AuthenticationCanceled"
        ));
        assert_eq!(
            shown.lock().unwrap_or_else(PoisonError::into_inner).len(),
            1
        );
        assert_eq!(system.paired(BLUEZ_PHONE_PATH).ok(), Some(false));
    }

    #[test]
    fn a_pairing_with_no_agent_or_no_script_is_recorded_and_pairs_nothing() {
        let Some(system) = system("fake-bluez-unscripted") else {
            return;
        };
        let connection = client(&system);
        // No script: the two paired devices only, and `Pair` asks nobody.
        let keyboard = bluez_proxy(&connection, BLUEZ_KEYBOARD_PATH, "org.bluez.Device1");
        assert!(keyboard.call::<_, _, ()>("Pair", &()).is_ok());
        let unserved = bluez_proxy(&connection, BLUEZ_PHONE_PATH, "org.bluez.Device1");
        assert!(unserved.get_property::<bool>("Paired").is_err());

        // A script and no agent: recorded, not paired.
        assert!(system.script_pairing(1).is_ok());
        assert!(unserved.call::<_, _, ()>("Pair", &()).is_ok());
        assert_eq!(system.paired(BLUEZ_PHONE_PATH).ok(), Some(false));

        // An agent that unregistered is asked nothing either.
        let (agent, shown) = agent_client(&system, true);
        let manager = bluez_proxy(&agent, BLUEZ_AGENT_MANAGER_PATH, "org.bluez.AgentManager1");
        assert!(manager
            .call::<_, _, ()>("UnregisterAgent", &(path(AGENT_PATH),))
            .is_ok());
        assert!(unserved.call::<_, _, ()>("Pair", &()).is_ok());
        assert!(shown
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty());
        assert_eq!(system.calls().count("bluez:Pair("), 3);
        assert_eq!(system.calls().count("bluez:UnregisterAgent("), 1);
    }

    // ------------------------------------------------------------ UDisks2

    type Managed = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

    const STICK_FS: &str = "/org/freedesktop/UDisks2/block_devices/sdc1";
    const STICK_DRIVE: &str = "/org/freedesktop/UDisks2/drives/sdc";

    fn udisks_system(name: &str) -> Option<FakeSystem> {
        match FakeSystem::start(name, Services::with_udisks()) {
            Ok(system) => Some(system),
            Err(FakeError::DaemonMissing) => {
                eprintln!("dbus-daemon is not installed: the fake bus test is skipped");
                None
            }
            Err(error) => panic!("{error}"),
        }
    }

    fn udisks_proxy<'a>(connection: &Connection, at: &'a str, interface: &'a str) -> Proxy<'a> {
        let built = zbus::blocking::proxy::Builder::new(connection)
            .destination(UDISKS_NAME)
            .and_then(|b| b.path(at))
            .and_then(|b| b.interface(interface))
            .map(|b| b.cache_properties(zbus::proxy::CacheProperties::No))
            .and_then(|b| b.build());
        match built {
            Ok(proxy) => proxy,
            Err(error) => panic!("cannot build a proxy: {error}"),
        }
    }

    fn managed(connection: &Connection) -> Managed {
        match udisks_proxy(
            connection,
            "/org/freedesktop/UDisks2",
            "org.freedesktop.DBus.ObjectManager",
        )
        .call("GetManagedObjects", &())
        {
            Ok(objects) => objects,
            Err(error) => panic!("GetManagedObjects failed: {error}"),
        }
    }

    fn no_options() -> HashMap<String, OwnedValue> {
        HashMap::new()
    }

    fn error_name(error: &zbus::Error) -> String {
        match error {
            zbus::Error::MethodError(name, _, _) => name.to_string(),
            other => panic!("not a method error: {other}"),
        }
    }

    #[test]
    fn the_fake_udisks_serves_the_manager_and_lists_a_stick() {
        let Some(system) = udisks_system("fake-udisks-list") else {
            return;
        };
        assert_eq!(system.serving(), vec![UDISKS_NAME]);
        let connection = client(&system);
        assert!(managed(&connection).is_empty());
        assert!(system.udisks_add_drive(FakeDrive::usb_stick()).is_ok());
        assert!(system.udisks_add_drive(FakeDrive::internal_nvme()).is_ok());

        let objects = managed(&connection);
        let drive = &objects[&path(STICK_DRIVE)]["org.freedesktop.UDisks2.Drive"];
        assert_eq!(
            String::try_from(drive["Vendor"].try_clone().unwrap()).unwrap(),
            "KINGSTON"
        );
        assert_eq!(
            u64::try_from(drive["Size"].try_clone().unwrap()).unwrap(),
            31_914_983_424
        );
        assert!(bool::try_from(drive["Removable"].try_clone().unwrap()).unwrap());
        assert_eq!(
            String::try_from(drive["ConnectionBus"].try_clone().unwrap()).unwrap(),
            "usb"
        );
        assert!(bool::try_from(drive["CanPowerOff"].try_clone().unwrap()).unwrap());
        assert!(!bool::try_from(drive["Ejectable"].try_clone().unwrap()).unwrap());
        assert!(!bool::try_from(drive["Optical"].try_clone().unwrap()).unwrap());

        let block = &objects[&path(STICK_FS)];
        let properties = &block["org.freedesktop.UDisks2.Block"];
        assert_eq!(
            OwnedObjectPath::try_from(properties["Drive"].try_clone().unwrap()).unwrap(),
            path(STICK_DRIVE)
        );
        assert!(!bool::try_from(properties["HintSystem"].try_clone().unwrap()).unwrap());
        assert!(!bool::try_from(properties["HintIgnore"].try_clone().unwrap()).unwrap());
        assert!(bool::try_from(properties["HintAuto"].try_clone().unwrap()).unwrap());
        assert_eq!(
            String::try_from(properties["IdType"].try_clone().unwrap()).unwrap(),
            "vfat"
        );
        assert!(block.contains_key("org.freedesktop.UDisks2.Filesystem"));
        let nobody: Vec<Vec<u8>> = Vec::try_from(
            block["org.freedesktop.UDisks2.Filesystem"]["MountPoints"]
                .try_clone()
                .unwrap(),
        )
        .unwrap();
        assert!(nobody.is_empty());

        // The whole-disk block carries a partition table; the partition does not.
        let disk = &objects[&path("/org/freedesktop/UDisks2/block_devices/sdc")];
        assert!(disk.contains_key("org.freedesktop.UDisks2.PartitionTable"));
        assert!(!block.contains_key("org.freedesktop.UDisks2.PartitionTable"));

        // The internal disk reads as a system disk with no bus.
        let internal = &objects[&path("/org/freedesktop/UDisks2/drives/nvme0n1")];
        let internal = &internal["org.freedesktop.UDisks2.Drive"];
        assert!(!bool::try_from(internal["Removable"].try_clone().unwrap()).unwrap());
        assert_eq!(
            String::try_from(internal["ConnectionBus"].try_clone().unwrap()).unwrap(),
            ""
        );
    }

    #[test]
    fn mount_and_unmount_change_mount_points_and_are_recorded() {
        let Some(system) = udisks_system("fake-udisks-mount") else {
            return;
        };
        let connection = client(&system);
        assert!(system.udisks_add_drive(FakeDrive::usb_stick()).is_ok());
        let filesystem = udisks_proxy(&connection, STICK_FS, "org.freedesktop.UDisks2.Filesystem");

        let mounted: String = filesystem.call("Mount", &(no_options(),)).unwrap();
        assert_eq!(mounted, "/run/media/fake/STICK");
        assert_eq!(system.udisks_mount_points("sdc1"), vec![mounted.clone()]);
        let points: Vec<Vec<u8>> = filesystem.get_property("MountPoints").unwrap();
        assert_eq!(points, vec![b"/run/media/fake/STICK\0".to_vec()]);

        assert!(filesystem
            .call::<_, _, ()>("Unmount", &(no_options(),))
            .is_ok());
        assert!(system.udisks_mount_points("sdc1").is_empty());

        // A scripted error fails the next call only, with that name.
        system.udisks_script_mount_error(
            "sdc1",
            "org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain",
        );
        let error = filesystem
            .call::<_, _, String>("Mount", &(no_options(),))
            .unwrap_err();
        assert_eq!(
            error_name(&error),
            "org.freedesktop.UDisks2.Error.NotAuthorizedCanObtain"
        );
        assert!(system.udisks_mount_points("sdc1").is_empty());
        assert!(filesystem
            .call::<_, _, String>("Mount", &(no_options(),))
            .is_ok());
        system.udisks_script_unmount_error("sdc1", "org.freedesktop.UDisks2.Error.DeviceBusy");
        let error = filesystem
            .call::<_, _, ()>("Unmount", &(no_options(),))
            .unwrap_err();
        assert_eq!(
            error_name(&error),
            "org.freedesktop.UDisks2.Error.DeviceBusy"
        );
        assert_eq!(system.udisks_mount_points("sdc1").len(), 1);

        assert_eq!(
            system.calls().all(),
            vec![
                "UDisks2.Mount sdc1",
                "UDisks2.Unmount sdc1",
                "UDisks2.Mount sdc1",
                "UDisks2.Mount sdc1",
                "UDisks2.Unmount sdc1",
            ]
        );
    }

    #[test]
    fn power_off_is_refused_while_mounted_and_removes_the_drive_after() {
        let Some(system) = udisks_system("fake-udisks-poweroff") else {
            return;
        };
        let connection = client(&system);
        assert!(system.udisks_add_drive(FakeDrive::usb_stick()).is_ok());
        let filesystem = udisks_proxy(&connection, STICK_FS, "org.freedesktop.UDisks2.Filesystem");
        let drive = udisks_proxy(&connection, STICK_DRIVE, "org.freedesktop.UDisks2.Drive");
        let _: String = filesystem.call("Mount", &(no_options(),)).unwrap();

        for method in ["PowerOff", "Eject"] {
            let error = drive
                .call::<_, _, ()>(method, &(no_options(),))
                .unwrap_err();
            assert_eq!(
                error_name(&error),
                "org.freedesktop.UDisks2.Error.DeviceBusy"
            );
        }
        assert!(managed(&connection).contains_key(&path(STICK_DRIVE)));

        assert!(filesystem
            .call::<_, _, ()>("Unmount", &(no_options(),))
            .is_ok());
        assert!(drive.call::<_, _, ()>("PowerOff", &(no_options(),)).is_ok());
        let objects = managed(&connection);
        assert!(!objects.contains_key(&path(STICK_DRIVE)));
        assert!(!objects.contains_key(&path(STICK_FS)));
        // zbus keeps the emptied parent nodes (`drives`, `block_devices`).
        assert!(objects.values().all(HashMap::is_empty), "{objects:?}");
        assert_eq!(
            system.calls().all(),
            vec![
                "UDisks2.Mount sdc1",
                "UDisks2.PowerOff(refused) sdc",
                "UDisks2.Eject(refused) sdc",
                "UDisks2.Unmount sdc1",
                "UDisks2.PowerOff sdc",
            ]
        );
    }
}
