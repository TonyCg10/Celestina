//! The NetworkManager client: `Network` over NetworkManager's D-Bus API on the
//! system bus, plus a watcher that reports its changes. Every call blocks, so
//! both belong on a worker thread, never on the Qt thread.
//!
//! Reading is unprivileged. Activating, deactivating or deleting a connection
//! may ask polkit, which prompts in its own window; a refusal comes back as
//! `NetworkError::Denied`.

mod join;
mod scan;
mod watch;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

use crate::bus;
use crate::error::NetworkError;
use crate::model::{
    Connectivity, JoinFailure, Network as NetworkEntry, NetworkKind, NetworkSnapshot, NetworkState,
    Security,
};
use crate::network::Network;
use crate::order::order_networks;
use scan::{aggregate_scans, is_scan_refusal, ScanAttempt, ScanWindow};

pub use join::{join_failure, join_outcome, JoinOutcome};
pub use watch::{watch, WatchHandle};

const NM: &str = "org.freedesktop.NetworkManager";
const NM_PATH: &str = "/org/freedesktop/NetworkManager";
const SETTINGS_PATH: &str = "/org/freedesktop/NetworkManager/Settings";
const IFACE_DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const IFACE_WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const IFACE_AP: &str = "org.freedesktop.NetworkManager.AccessPoint";
const IFACE_ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const IFACE_SETTINGS: &str = "org.freedesktop.NetworkManager.Settings";
const IFACE_CONNECTION: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const IFACE_IP4_CONFIG: &str = "org.freedesktop.NetworkManager.IP4Config";
const IFACE_PROPERTIES: &str = "org.freedesktop.DBus.Properties";

/// `NM_DEVICE_TYPE_ETHERNET` and `NM_DEVICE_TYPE_WIFI`.
const DEVICE_ETHERNET: u32 = 1;
const DEVICE_WIFI: u32 = 2;
/// `NM_802_11_AP_SEC_KEY_MGMT_802_1X`.
const KEY_MGMT_802_1X: u32 = 0x200;
/// `NM_802_11_AP_FLAGS_PRIVACY`: WEP when no WPA or RSN flag is set.
const AP_PRIVACY: u32 = 0x1;
/// `NM_ACTIVE_CONNECTION_STATE_*`.
const ACTIVE_ACTIVATING: u32 = 1;
const ACTIVE_ACTIVATED: u32 = 2;
#[cfg(test)]
const ACTIVE_DEACTIVATING: u32 = 3;
const ACTIVE_DEACTIVATED: u32 = 4;
/// The longest any NetworkManager call may take on the client's connection.
/// Activating or deleting a profile may wait for a polkit prompt in its own
/// window; 120 s leaves the person room to answer it, while a hung
/// NetworkManager still frees the network worker and the commands queued
/// behind it. Set once for the whole connection (`bus::system_connection`).
const CALL_TIMEOUT: Duration = Duration::from_secs(120);
/// The empty object path NetworkManager uses for "none".
const NO_PATH: &str = "/";

/// Where the client's notices go: the controller turns them into the
/// window's notice pill. Called from the client's own threads.
pub type Notify = Arc<dyn Fn(String) + Send + Sync>;

/// The SSIDs whose last join failed, and why; their rows read `Failed` until a
/// join succeeds. Shared with the threads that follow a join.
type FailedJoins = Arc<Mutex<HashMap<Vec<u8>, JoinFailure>>>;

/// The settings of a new connection, as `AddAndActivateConnection2` takes them.
type NewSettings<'a> = HashMap<&'a str, HashMap<&'a str, Value<'a>>>;

/// The longest `ConnectivityCheckUri` kept, in bytes.
const MAX_PORTAL_URI: usize = 2048;
/// A Wi-Fi network's name is at most 32 bytes.
const MAX_SSID: usize = 32;

/// One access point as a network row. `known` says a saved connection carries
/// its SSID and `active` that the device is on it.
#[must_use]
pub fn ap_to_network(
    ssid: &[u8],
    strength: u8,
    flags: u32,
    wpa_flags: u32,
    rsn_flags: u32,
    known: bool,
    active: bool,
) -> NetworkEntry {
    let security = if rsn_flags & KEY_MGMT_802_1X != 0 || wpa_flags & KEY_MGMT_802_1X != 0 {
        Security::Enterprise
    } else if wep_only(flags, wpa_flags, rsn_flags) {
        // Shown as such: `connect` refuses it.
        Security::Wep
    } else if rsn_flags | wpa_flags != 0 {
        Security::Psk
    } else {
        Security::Open
    };
    NetworkEntry {
        id: wifi_id(ssid),
        kind: NetworkKind::Wifi,
        name: String::from_utf8_lossy(ssid).into_owned(),
        state: if active {
            NetworkState::Connected
        } else {
            NetworkState::Disconnected
        },
        signal: Some(strength.min(100)),
        security,
        known,
        address: None,
    }
}

/// The `address` of the first entry of an `IP4Config.AddressData` list.
#[must_use]
pub fn first_address(data: &[HashMap<String, OwnedValue>]) -> Option<String> {
    data.first()
        .and_then(|entry| entry.get("address"))
        .and_then(|value| String::try_from(value.clone()).ok())
        .filter(|address| !address.is_empty())
}

/// An access point that offers only WEP: the privacy flag without any WPA or
/// RSN flag.
#[must_use]
pub fn wep_only(flags: u32, wpa_flags: u32, rsn_flags: u32) -> bool {
    flags & AP_PRIVACY != 0 && wpa_flags | rsn_flags == 0
}

/// A device's `NMDeviceState` as the row's state.
#[must_use]
pub fn device_state_to_state(state: u32) -> NetworkState {
    match state {
        100 => NetworkState::Connected,
        40..=90 => NetworkState::Connecting,
        120 => NetworkState::Failed,
        _ => NetworkState::Disconnected,
    }
}

/// A Wi-Fi row's state: from the active connection carrying its SSID when
/// there is one (`NMActiveConnectionState`), and `Failed` while its last join
/// failed and nothing newer is under way.
#[must_use]
pub fn wifi_row_state(active: Option<u32>, failed: bool) -> NetworkState {
    match active {
        Some(ACTIVE_ACTIVATING) => NetworkState::Connecting,
        Some(ACTIVE_ACTIVATED) => NetworkState::Connected,
        _ if failed => NetworkState::Failed,
        _ => NetworkState::Disconnected,
    }
}

/// An active connection's `NMActiveConnectionState` as a VPN row's state.
fn active_state_to_state(state: u32) -> NetworkState {
    wifi_row_state(Some(state), false)
}

/// A Wi-Fi row's id: the SSID's bytes in hex, so two SSIDs that decode to the
/// same text still make two rows.
fn wifi_id(ssid: &[u8]) -> String {
    let hex: String = ssid.iter().map(|b| format!("{b:02x}")).collect();
    format!("wifi:{hex}")
}

/// NetworkManager's `NMConnectivityState` as the snapshot's value; a number
/// this client does not know reads `Unknown`.
#[must_use]
pub fn connectivity_of(state: u32) -> Connectivity {
    match state {
        1 => Connectivity::None,
        2 => Connectivity::Portal,
        3 => Connectivity::Limited,
        4 => Connectivity::Full,
        _ => Connectivity::Unknown,
    }
}

/// `ConnectivityCheckUri` as the address the shell may open for a captive
/// portal. The text comes from the bus, so only a short `http://` or
/// `https://` address with something after the scheme and no whitespace or
/// control character is kept; empty and anything else is `None`.
#[must_use]
pub fn portal_uri_of(raw: &str) -> Option<String> {
    if raw.len() > MAX_PORTAL_URI {
        return None;
    }
    let after_scheme = |scheme: &str| {
        raw.get(..scheme.len())
            .filter(|head| head.eq_ignore_ascii_case(scheme))
            .map(|_| &raw[scheme.len()..])
    };
    let rest = after_scheme("http://").or_else(|| after_scheme("https://"))?;
    if rest.is_empty() || raw.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    Some(raw.to_owned())
}

/// A WPA passphrase NetworkManager accepts (`nm_utils_wpa_psk_valid`): 8 to
/// 63 bytes of any content, or exactly 64 hexadecimal digits (a raw key).
/// Checked before a call changes anything, so a refused one never reaches the
/// bus; the error does not carry the passphrase.
fn check_psk(passphrase: &str) -> Result<(), NetworkError> {
    let valid = match passphrase.len() {
        8..=63 => true,
        64 => passphrase.bytes().all(|b| b.is_ascii_hexdigit()),
        _ => false,
    };
    if valid {
        Ok(())
    } else {
        Err(NetworkError::invalid_passphrase())
    }
}

/// Everything `rejoin` checks before it changes anything. `saved`: the row
/// has a saved profile. `active`: its connection is up or coming up, whose
/// own follower could otherwise record a result over the new join's.
fn rejoin_check(
    security: Security,
    saved: bool,
    active: bool,
    password: &str,
) -> Result<(), NetworkError> {
    if !saved {
        return Err(NetworkError::NotFound(String::new()));
    }
    match security {
        Security::Psk => {}
        Security::Enterprise => return Err(NetworkError::enterprise_unsupported()),
        Security::Wep => return Err(NetworkError::wep_unsupported()),
        Security::Open => return Err(NetworkError::not_passphrase()),
    }
    if password.is_empty() {
        return Err(NetworkError::password_required());
    }
    check_psk(password)?;
    if active {
        return Err(NetworkError::Busy);
    }
    Ok(())
}

/// The name of a hidden network: 1 to 32 bytes.
fn check_hidden_ssid(ssid: &str) -> Result<(), NetworkError> {
    if (1..=MAX_SSID).contains(&ssid.len()) {
        Ok(())
    } else {
        Err(NetworkError::invalid_ssid())
    }
}

/// The settings of a new Wi-Fi profile. A passphrase makes it `wpa-psk`;
/// without one it is open. `hidden` marks a network that does not broadcast
/// its name. The passphrase is only borrowed: the map lives for one call.
fn wifi_settings<'a>(ssid: &'a [u8], password: Option<&'a str>, hidden: bool) -> NewSettings<'a> {
    let mut settings: NewSettings<'a> = HashMap::new();
    settings.insert(
        "connection",
        HashMap::from([
            (
                "id",
                Value::from(String::from_utf8_lossy(ssid).into_owned()),
            ),
            ("type", Value::from("802-11-wireless")),
        ]),
    );
    let mut wireless = HashMap::from([
        ("ssid", Value::from(ssid)),
        ("mode", Value::from("infrastructure")),
    ]);
    if hidden {
        wireless.insert("hidden", Value::from(true));
    }
    settings.insert("802-11-wireless", wireless);
    if let Some(password) = password {
        settings.insert(
            "802-11-wireless-security",
            HashMap::from([
                ("key-mgmt", Value::from("wpa-psk")),
                ("psk", Value::from(password)),
            ]),
        );
    }
    settings
}

/// The settings of a new profile for a hidden network.
fn hidden_settings<'a>(ssid: &'a [u8], password: Option<&'a str>) -> NewSettings<'a> {
    wifi_settings(ssid, password, true)
}

/// A D-Bus failure as the section's error; the classification is shared with
/// the BlueZ client (`bus.rs`).
fn map_error(error: zbus::Error) -> NetworkError {
    bus::fault(error).into()
}

/// What a row's id leads back to when a command names it. Rebuilt with every
/// snapshot: NetworkManager's object paths are only valid while they exist.
#[derive(Debug, Clone)]
enum Route {
    Ethernet {
        device: OwnedObjectPath,
        active: Option<OwnedObjectPath>,
    },
    Wifi {
        device: OwnedObjectPath,
        ap: OwnedObjectPath,
        ssid: Vec<u8>,
        security: Security,
        saved: Option<OwnedObjectPath>,
        active: Option<OwnedObjectPath>,
    },
    Vpn {
        connection: OwnedObjectPath,
        active: Option<OwnedObjectPath>,
    },
}

/// A saved connection profile, as much of it as the rows need.
struct Saved {
    path: OwnedObjectPath,
    kind: String,
    id: String,
    uuid: String,
    interface: String,
    ssid: Option<Vec<u8>>,
}

type Settings = HashMap<String, HashMap<String, OwnedValue>>;

/// The best access point seen so far for one SSID, across every radio.
struct WifiCandidate {
    row: NetworkEntry,
    route: Route,
}

/// The `Network` backend over NetworkManager.
pub struct NmNetwork {
    connection: Connection,
    /// Cuprita's own flag, in memory only: NetworkManager has no airplane
    /// mode of its own.
    airplane: bool,
    routes: HashMap<String, Route>,
    failed: FailedJoins,
    notify: Option<Notify>,
    /// The scan `scan` asked for, while it still reads as running.
    scanning: Option<ScanWindow>,
    /// The Wi-Fi radio could not be read on the last snapshot: said once.
    radio_failed: bool,
}

impl NmNetwork {
    /// Connects to the system bus. NetworkManager itself is reached lazily:
    /// a missing service reports `Unavailable` on the first read.
    pub fn connect_system() -> Result<Self, NetworkError> {
        let connection = bus::system_connection::<NetworkError>(CALL_TIMEOUT)?;
        Ok(Self {
            connection,
            airplane: false,
            routes: HashMap::new(),
            failed: Arc::default(),
            notify: None,
            scanning: None,
            radio_failed: false,
        })
    }

    /// Where notices that arrive outside a command go: a join that failed
    /// after its call returned, a radio that cannot be read.
    pub fn set_notify(&mut self, notify: impl Fn(String) + Send + Sync + 'static) {
        self.notify = Some(Arc::new(notify));
    }

    fn say(&self, text: String) {
        if let Some(notify) = &self.notify {
            notify(text);
        }
    }

    fn proxy<'a>(&self, path: &'a str, interface: &'a str) -> Result<Proxy<'a>, NetworkError> {
        proxy(&self.connection, path, interface)
    }

    fn manager(&self) -> Result<Proxy<'static>, NetworkError> {
        self.proxy(NM_PATH, NM)
    }

    fn saved_connections(&self) -> Result<Vec<Saved>, NetworkError> {
        let paths: Vec<OwnedObjectPath> = self
            .proxy(SETTINGS_PATH, IFACE_SETTINGS)?
            .call("ListConnections", &())
            .map_err(map_error)?;
        let mut saved = Vec::with_capacity(paths.len());
        for path in paths {
            // A profile that vanished or cannot be read is skipped, not fatal.
            let Ok(settings) = self.proxy(path.as_str(), IFACE_CONNECTION).and_then(|p| {
                p.call::<_, _, Settings>("GetSettings", &())
                    .map_err(map_error)
            }) else {
                continue;
            };
            let text = |section: &str, key: &str| {
                settings
                    .get(section)
                    .and_then(|s| s.get(key))
                    .and_then(|v| String::try_from(v.clone()).ok())
                    .unwrap_or_default()
            };
            let ssid = settings
                .get("802-11-wireless")
                .and_then(|s| s.get("ssid"))
                .and_then(|v| Vec::<u8>::try_from(v.clone()).ok());
            saved.push(Saved {
                kind: text("connection", "type"),
                id: text("connection", "id"),
                uuid: text("connection", "uuid"),
                interface: text("connection", "interface-name"),
                ssid,
                path,
            });
        }
        Ok(saved)
    }

    /// Every active connection, by the saved profile it activates: its own
    /// path and its state.
    fn active_connections(
        &self,
        manager: &Proxy<'_>,
    ) -> Result<HashMap<String, (OwnedObjectPath, u32)>, NetworkError> {
        let paths: Vec<OwnedObjectPath> = manager
            .get_property("ActiveConnections")
            .map_err(map_error)?;
        let mut active = HashMap::new();
        for path in paths {
            let Ok(proxy) = self.proxy(path.as_str(), IFACE_ACTIVE) else {
                continue;
            };
            let profile = proxy.get_property::<OwnedObjectPath>("Connection");
            let state = proxy.get_property::<u32>("State");
            drop(proxy);
            if let (Ok(profile), Ok(state)) = (profile, state) {
                active.insert(profile.as_str().to_owned(), (path, state));
            }
        }
        Ok(active)
    }

    /// The device's first IPv4 address (`Ip4Config.AddressData[0].address`),
    /// or `None` while it has no configuration or it cannot be read.
    fn device_address(&self, device: &OwnedObjectPath) -> Option<String> {
        let config: OwnedObjectPath = self
            .proxy(device.as_str(), IFACE_DEVICE)
            .ok()?
            .get_property("Ip4Config")
            .ok()?;
        if config.as_str() == NO_PATH {
            return None;
        }
        let data: Vec<HashMap<String, OwnedValue>> = self
            .proxy(config.as_str(), IFACE_IP4_CONFIG)
            .ok()?
            .get_property("AddressData")
            .ok()?;
        first_address(&data)
    }

    fn active_id(&self, active: &OwnedObjectPath) -> Option<String> {
        self.proxy(active.as_str(), IFACE_ACTIVE)
            .ok()?
            .get_property::<String>("Id")
            .ok()
    }

    /// Adds one radio's access points to `best`. The SSID the radio's active
    /// connection carries takes its state from that connection, even while no
    /// access point is active yet (preparing) or any more (failed).
    fn read_wifi(
        &self,
        device: &OwnedObjectPath,
        saved: &[Saved],
        active: &HashMap<String, (OwnedObjectPath, u32)>,
        best: &mut HashMap<Vec<u8>, WifiCandidate>,
    ) -> Result<(), NetworkError> {
        let wireless = self.proxy(device.as_str(), IFACE_WIRELESS)?;
        let device_active: OwnedObjectPath = self
            .proxy(device.as_str(), IFACE_DEVICE)?
            .get_property("ActiveConnection")
            .map_err(map_error)?;
        // The SSID this radio is joining or on, by its profile's settings.
        let carried: Option<(Vec<u8>, OwnedObjectPath, u32)> = active
            .iter()
            .find(|(_, (path, _))| *path == device_active)
            .and_then(|(profile, (path, state))| {
                let ssid = saved
                    .iter()
                    .find(|s| s.path.as_str() == profile)
                    .and_then(|s| s.ssid.clone())?;
                Some((ssid, path.clone(), *state))
            });
        // Read once per radio, and only while it carries a connection.
        let address = carried.as_ref().and_then(|_| self.device_address(device));
        let aps: Vec<OwnedObjectPath> = wireless
            .call("GetAllAccessPoints", &())
            .map_err(map_error)?;
        // A copy: the join followers must not wait on these D-Bus reads.
        let failed = self
            .failed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for ap in aps {
            let Ok(proxy) = self.proxy(ap.as_str(), IFACE_AP) else {
                continue;
            };
            let Ok(ssid) = proxy.get_property::<Vec<u8>>("Ssid") else {
                continue;
            };
            // A hidden network has no name to show or to join by.
            if ssid.is_empty() {
                continue;
            }
            let strength = proxy.get_property::<u8>("Strength").unwrap_or(0);
            let flags = proxy.get_property::<u32>("Flags").unwrap_or(0);
            let wpa = proxy.get_property::<u32>("WpaFlags").unwrap_or(0);
            let rsn = proxy.get_property::<u32>("RsnFlags").unwrap_or(0);
            drop(proxy);
            let profile = saved
                .iter()
                .find(|s| s.ssid.as_deref() == Some(ssid.as_slice()))
                .map(|s| s.path.clone());
            let link = carried.as_ref().filter(|(s, _, _)| *s == ssid);
            let mut row = ap_to_network(&ssid, strength, flags, wpa, rsn, profile.is_some(), false);
            row.state = wifi_row_state(link.map(|(_, _, s)| *s), failed.contains_key(&ssid));
            if row.state == NetworkState::Connected {
                row.address = address.clone();
            }
            let route = Route::Wifi {
                device: device.clone(),
                ap,
                ssid: ssid.clone(),
                security: row.security,
                saved: profile,
                active: link.map(|(_, path, _)| path.clone()),
            };
            // One row per SSID: the radio carrying it wins, then the strongest.
            let replace = best.get(&ssid).is_none_or(|kept| {
                (link.is_some(), row.signal) > (kept_carried(&kept.route), kept.row.signal)
            });
            if replace {
                best.insert(ssid, WifiCandidate { row, route });
            }
        }
        Ok(())
    }

    fn route(&self, id: &str) -> Result<Route, NetworkError> {
        self.routes
            .get(id)
            .cloned()
            .ok_or_else(|| NetworkError::NotFound(id.to_owned()))
    }

    fn activate(
        &self,
        connection: &str,
        device: &str,
        specific: &str,
    ) -> Result<OwnedObjectPath, NetworkError> {
        let connection = object_path(connection)?;
        let device = object_path(device)?;
        let specific = object_path(specific)?;
        self.manager()?
            .call::<_, _, OwnedObjectPath>("ActivateConnection", &(connection, device, specific))
            .map_err(map_error)
    }

    fn deactivate(&self, active: Option<OwnedObjectPath>) -> Result<(), NetworkError> {
        // Not active: nothing to leave.
        let Some(active) = active else {
            return Ok(());
        };
        self.manager()?
            .call::<_, _, ()>("DeactivateConnection", &(active,))
            .map_err(map_error)
    }

    fn delete(&self, profile: &OwnedObjectPath) -> Result<(), NetworkError> {
        self.proxy(profile.as_str(), IFACE_CONNECTION)?
            .call::<_, _, ()>("Delete", &())
            .map_err(map_error)
    }

    /// Joins a Wi-Fi network that has no saved profile. The profile starts
    /// volatile (`persist: volatile`): the join's follower saves it to disk
    /// once the network is reached and deletes it if the join fails, so a
    /// mistyped passphrase never leaves a saved profile behind. The
    /// passphrase lives in NetworkManager's profile, never in Cuprita.
    fn add_and_activate(
        &self,
        device: &OwnedObjectPath,
        ap: &OwnedObjectPath,
        ssid: &[u8],
        password: Option<&str>,
    ) -> Result<(), NetworkError> {
        self.add_and_activate_with(wifi_settings(ssid, password, false), device, ap, ssid, None)
    }

    /// `AddAndActivateConnection2` with ready settings, followed like any
    /// join. `ap` is `"/"` for a hidden network, which has none in view.
    /// `replaces` is a saved profile the follower deletes once this join
    /// works.
    fn add_and_activate_with(
        &self,
        settings: NewSettings<'_>,
        device: &OwnedObjectPath,
        ap: &OwnedObjectPath,
        ssid: &[u8],
        replaces: Option<OwnedObjectPath>,
    ) -> Result<(), NetworkError> {
        let options: HashMap<&str, Value<'_>> =
            HashMap::from([("persist", Value::from("volatile"))]);
        let (profile, active, _) = self
            .manager()?
            .call::<_, _, (
                OwnedObjectPath,
                OwnedObjectPath,
                HashMap<String, OwnedValue>,
            )>(
                "AddAndActivateConnection2",
                &(settings, device, ap, options),
            )
            .map_err(map_error)?;
        self.follow(active, device, Some(profile), replaces, ssid);
        Ok(())
    }

    /// The Wi-Fi radios, in the manager's order.
    fn wifi_devices(&self) -> Result<Vec<OwnedObjectPath>, NetworkError> {
        let devices: Vec<OwnedObjectPath> =
            self.manager()?.call("GetDevices", &()).map_err(map_error)?;
        Ok(devices
            .into_iter()
            .filter(|device| {
                self.proxy(device.as_str(), IFACE_DEVICE)
                    .and_then(|p| p.get_property::<u32>("DeviceType").map_err(map_error))
                    .is_ok_and(|kind| kind == DEVICE_WIFI)
            })
            .collect())
    }

    /// The newest `LastScan` among the radios (the time their last scan
    /// finished), or `None` when none can be read.
    fn last_scan(&self, devices: &[OwnedObjectPath]) -> Option<i64> {
        devices
            .iter()
            .filter_map(|device| {
                self.proxy(device.as_str(), IFACE_WIRELESS)
                    .ok()?
                    .get_property::<i64>("LastScan")
                    .ok()
            })
            .max()
    }

    /// Whether the scan `scan` asked for still reads as running at `now`.
    fn scanning_at(&mut self, now: Instant) -> bool {
        if self.scanning.is_none() {
            return false;
        }
        let last = self
            .wifi_devices()
            .ok()
            .and_then(|devices| self.last_scan(&devices));
        let running = self
            .scanning
            .as_ref()
            .is_some_and(|window| window.is_running(now, last));
        if !running {
            self.scanning = None;
        }
        running
    }

    /// Follows a Wi-Fi join to its outcome on a thread of its own.
    fn follow(
        &self,
        active: OwnedObjectPath,
        device: &OwnedObjectPath,
        volatile: Option<OwnedObjectPath>,
        replaces: Option<OwnedObjectPath>,
        ssid: &[u8],
    ) {
        join::follow(join::Join {
            connection: self.connection.clone(),
            active,
            device: device.clone(),
            volatile,
            replaces,
            ssid: ssid.to_vec(),
            failed: Arc::clone(&self.failed),
            notify: self.notify.clone(),
        });
    }
}

/// A `RequestScan` failure that only says the scan came too soon.
fn refused_scan(error: &zbus::Error) -> bool {
    bus::error_name(error).is_some_and(|(name, _)| is_scan_refusal(&name))
}

fn kept_carried(route: &Route) -> bool {
    matches!(
        route,
        Route::Wifi {
            active: Some(_),
            ..
        }
    )
}

/// A proxy to one of NetworkManager's objects (built in `bus::proxy`, shared
/// with the BlueZ client); it only fixes the service and the error type.
fn proxy<'a>(
    connection: &Connection,
    path: &'a str,
    interface: &'a str,
) -> Result<Proxy<'a>, NetworkError> {
    bus::proxy(connection, NM, path, interface)
}

fn object_path(path: &str) -> Result<OwnedObjectPath, NetworkError> {
    OwnedObjectPath::try_from(path).map_err(|e| NetworkError::Failed(e.to_string()))
}

impl Network for NmNetwork {
    fn snapshot(&mut self) -> Result<NetworkSnapshot, NetworkError> {
        let manager = self.manager()?;
        let wifi_enabled: bool = manager.get_property("WirelessEnabled").map_err(map_error)?;
        // Best effort: an older NetworkManager lacks the check address, and a
        // reading that fails must not hide the networks.
        let connectivity = manager
            .get_property::<u32>("Connectivity")
            .map_or(Connectivity::Unknown, connectivity_of);
        let portal_uri = manager
            .get_property::<String>("ConnectivityCheckUri")
            .ok()
            .and_then(|uri| portal_uri_of(&uri));
        let saved = self.saved_connections()?;
        let active = self.active_connections(&manager)?;
        let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).map_err(map_error)?;

        let mut rows = Vec::new();
        let mut routes = HashMap::new();
        let mut best = HashMap::new();
        let mut radio_error = None;
        for device in devices {
            let Ok(proxy) = self.proxy(device.as_str(), IFACE_DEVICE) else {
                continue;
            };
            let Ok(kind) = proxy.get_property::<u32>("DeviceType") else {
                continue;
            };
            match kind {
                DEVICE_ETHERNET => {
                    let state = proxy.get_property::<u32>("State").unwrap_or(0);
                    let interface = proxy
                        .get_property::<String>("Interface")
                        .unwrap_or_default();
                    let link = proxy
                        .get_property::<OwnedObjectPath>("ActiveConnection")
                        .ok()
                        .filter(|p| p.as_str() != NO_PATH);
                    let name = link
                        .as_ref()
                        .and_then(|p| self.active_id(p))
                        .unwrap_or_else(|| interface.clone());
                    // Known: a saved wired profile this device may use.
                    let known = saved.iter().any(|s| {
                        s.kind == "802-3-ethernet"
                            && (s.interface.is_empty() || s.interface == interface)
                    });
                    let id = format!("ethernet:{interface}");
                    routes.insert(
                        id.clone(),
                        Route::Ethernet {
                            device: device.clone(),
                            active: link,
                        },
                    );
                    rows.push(NetworkEntry {
                        id,
                        kind: NetworkKind::Ethernet,
                        name,
                        state: device_state_to_state(state),
                        signal: None,
                        security: Security::Open,
                        known,
                        address: (device_state_to_state(state) == NetworkState::Connected)
                            .then(|| self.device_address(&device))
                            .flatten(),
                    });
                }
                DEVICE_WIFI if wifi_enabled => {
                    drop(proxy);
                    // One unreadable radio must not hide the wired link.
                    if let Err(error) = self.read_wifi(&device, &saved, &active, &mut best) {
                        eprintln!("Cuprita: the Wi-Fi radio {device} could not be read: {error}");
                        radio_error = Some(error);
                    }
                }
                _ => {}
            }
        }
        match radio_error {
            Some(error) if !self.radio_failed => {
                self.radio_failed = true;
                self.say(error.message_es());
            }
            Some(_) => {}
            None => self.radio_failed = false,
        }
        for candidate in best.into_values() {
            routes.insert(candidate.row.id.clone(), candidate.route);
            rows.push(candidate.row);
        }

        let mut seen = HashSet::new();
        for profile in saved
            .iter()
            .filter(|s| s.kind == "vpn" || s.kind == "wireguard")
        {
            if !seen.insert(profile.uuid.clone()) {
                continue;
            }
            let link = active.get(profile.path.as_str());
            let id = format!("vpn:{}", profile.uuid);
            routes.insert(
                id.clone(),
                Route::Vpn {
                    connection: profile.path.clone(),
                    active: link.map(|(path, _)| path.clone()),
                },
            );
            rows.push(NetworkEntry {
                id,
                kind: NetworkKind::Vpn,
                name: profile.id.clone(),
                state: link.map_or(NetworkState::Disconnected, |(_, s)| {
                    active_state_to_state(*s)
                }),
                signal: None,
                security: Security::Open,
                known: true,
                address: None,
            });
        }

        // Why each failed Wi-Fi row failed, by the SSID its route carries.
        let join_failures = {
            let failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
            rows.iter()
                .filter(|row| row.kind == NetworkKind::Wifi && row.state == NetworkState::Failed)
                .filter_map(|row| match routes.get(&row.id) {
                    Some(Route::Wifi { ssid, .. }) => {
                        failed.get(ssid).map(|failure| (row.id.clone(), *failure))
                    }
                    _ => None,
                })
                .collect()
        };
        order_networks(&mut rows);
        self.routes = routes;
        Ok(NetworkSnapshot {
            wifi_enabled,
            airplane: self.airplane,
            networks: rows,
            connectivity,
            scanning: self.scanning_at(Instant::now()),
            portal_uri,
            join_failures,
        })
    }

    fn set_wifi_enabled(&mut self, on: bool) -> Result<(), NetworkError> {
        self.manager()?
            .set_property("WirelessEnabled", on)
            .map_err(bus::map_fdo::<NetworkError>)
    }

    /// Airplane mode is Cuprita's, kept in memory: here it turns the Wi-Fi
    /// radio off (and back on); the controller powers the Bluetooth adapter
    /// through its own trait.
    fn set_airplane(&mut self, on: bool) -> Result<(), NetworkError> {
        self.set_wifi_enabled(!on)?;
        self.airplane = on;
        Ok(())
    }

    fn connect(&mut self, id: &str, password: Option<&str>) -> Result<(), NetworkError> {
        match self.route(id)? {
            Route::Ethernet { device, .. } => {
                self.activate(NO_PATH, device.as_str(), NO_PATH).map(drop)
            }
            Route::Wifi {
                security: Security::Wep,
                ..
            } => Err(NetworkError::wep_unsupported()),
            Route::Wifi {
                device,
                ap,
                ssid,
                saved: Some(profile),
                ..
            } => {
                let active = self.activate(profile.as_str(), device.as_str(), ap.as_str())?;
                self.follow(active, &device, None, None, &ssid);
                Ok(())
            }
            Route::Wifi {
                security: Security::Enterprise,
                ..
            } => Err(NetworkError::enterprise_unsupported()),
            Route::Wifi {
                device,
                ap,
                ssid,
                security: Security::Psk,
                ..
            } => match password {
                Some(password) => {
                    check_psk(password)?;
                    self.add_and_activate(&device, &ap, &ssid, Some(password))
                }
                None => Err(NetworkError::password_required()),
            },
            Route::Wifi {
                device, ap, ssid, ..
            } => self.add_and_activate(&device, &ap, &ssid, None),
            Route::Vpn { connection, .. } => self
                .activate(connection.as_str(), NO_PATH, NO_PATH)
                .map(drop),
        }
    }

    /// Joins a network that does not broadcast its name, as a new profile
    /// that is saved once the join works. Nothing here keeps the password.
    fn connect_hidden(&mut self, ssid: &str, password: Option<&str>) -> Result<(), NetworkError> {
        check_hidden_ssid(ssid)?;
        if let Some(password) = password {
            if password.is_empty() {
                return Err(NetworkError::password_required());
            }
            check_psk(password)?;
        }
        let device = self
            .wifi_devices()?
            .into_iter()
            .next()
            .ok_or(NetworkError::Unavailable)?;
        let none = object_path(NO_PATH)?;
        self.add_and_activate_with(
            hidden_settings(ssid.as_bytes(), password),
            &device,
            &none,
            ssid.as_bytes(),
            None,
        )
    }

    /// Joins a saved passphrase network again with a new password, so a
    /// changed password needs no agent.
    ///
    /// Everything is checked first (see `rejoin_check`, the passphrase, and
    /// that the access point and the radio can still be read), then the new
    /// profile is added and activated beside the old one. The old profile is
    /// deleted by the join's follower only once the new one works and is
    /// saved; when the join fails the old profile stays, the row stays saved
    /// and carries the failure, so the person can try again. The old
    /// profile's own settings (static addresses, autoconnect priority) are
    /// lost only then. A row whose connection is up or coming up is refused
    /// with `Busy`: disconnect it first.
    fn rejoin(&mut self, id: &str, password: &str) -> Result<(), NetworkError> {
        let Route::Wifi {
            device,
            ap,
            ssid,
            security,
            saved,
            active,
        } = self.route(id)?
        else {
            return Err(NetworkError::NotFound(id.to_owned()));
        };
        rejoin_check(security, saved.is_some(), active.is_some(), password).map_err(|error| {
            match error {
                NetworkError::NotFound(_) => NetworkError::NotFound(id.to_owned()),
                other => other,
            }
        })?;
        let Some(profile) = saved else {
            return Err(NetworkError::NotFound(id.to_owned()));
        };
        // The access point and the radio are still there.
        let seen = self
            .proxy(ap.as_str(), IFACE_AP)?
            .get_property::<Vec<u8>>("Ssid")
            .map_err(map_error)?;
        if seen != ssid {
            return Err(NetworkError::NotFound(id.to_owned()));
        }
        self.proxy(device.as_str(), IFACE_DEVICE)?
            .get_property::<u32>("DeviceType")
            .map_err(map_error)?;
        self.add_and_activate_with(
            wifi_settings(&ssid, Some(password), false),
            &device,
            &ap,
            &ssid,
            Some(profile),
        )
    }

    /// Asks every Wi-Fi radio for a scan. NetworkManager's refusal for
    /// scanning too soon after the last one is not an error.
    fn scan(&mut self) -> Result<(), NetworkError> {
        let devices = self.wifi_devices()?;
        if devices.is_empty() {
            return Err(NetworkError::Unavailable);
        }
        let baseline = self.last_scan(&devices);
        let attempts = devices
            .iter()
            .map(|device| {
                let options: HashMap<&str, Value<'_>> = HashMap::new();
                let asked = self
                    .proxy(device.as_str(), IFACE_WIRELESS)
                    .map(|p| p.call::<_, _, ()>("RequestScan", &(options,)));
                match asked {
                    Err(error) => ScanAttempt::Failed(error),
                    Ok(Ok(())) => ScanAttempt::Accepted,
                    Ok(Err(error)) if refused_scan(&error) => ScanAttempt::Refused,
                    Ok(Err(error)) => ScanAttempt::Failed(map_error(error)),
                }
            })
            .collect();
        if aggregate_scans(attempts)? {
            self.scanning = Some(ScanWindow::start(Instant::now(), baseline));
        }
        Ok(())
    }

    fn disconnect(&mut self, id: &str) -> Result<(), NetworkError> {
        match self.route(id)? {
            Route::Ethernet { active, .. }
            | Route::Wifi { active, .. }
            | Route::Vpn { active, .. } => self.deactivate(active),
        }
    }

    fn forget(&mut self, id: &str) -> Result<(), NetworkError> {
        match self.route(id)? {
            Route::Wifi {
                saved: Some(profile),
                ..
            }
            | Route::Vpn {
                connection: profile,
                ..
            } => self.delete(&profile),
            _ => Err(NetworkError::NotFound(id.to_owned())),
        }
    }

    fn set_vpn_active(&mut self, id: &str, on: bool) -> Result<(), NetworkError> {
        match self.route(id)? {
            Route::Vpn { connection, .. } if on => self
                .activate(connection.as_str(), NO_PATH, NO_PATH)
                .map(drop),
            Route::Vpn { active, .. } => self.deactivate(active),
            _ => Err(NetworkError::NotFound(id.to_owned())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `NM_802_11_AP_SEC_PAIR_CCMP | GROUP_CCMP | KEY_MGMT_PSK`.
    const RSN_WPA2_PSK: u32 = 0x8 | 0x80 | 0x100;
    const RSN_WPA2_EAP: u32 = 0x8 | 0x80 | KEY_MGMT_802_1X;

    #[test]
    fn a_wpa2_psk_access_point_is_psk() {
        let row = ap_to_network(b"Home", 72, AP_PRIVACY, 0, RSN_WPA2_PSK, true, false);
        assert_eq!(row.security, Security::Psk);
        assert_eq!(row.kind, NetworkKind::Wifi);
        assert_eq!(row.name, "Home");
        assert_eq!(row.signal, Some(72));
        assert!(row.known);
        assert_eq!(row.state, NetworkState::Disconnected);
        assert!(!wep_only(AP_PRIVACY, 0, RSN_WPA2_PSK));
    }

    #[test]
    fn an_802_1x_access_point_is_enterprise() {
        let row = ap_to_network(b"Campus", 50, AP_PRIVACY, 0, RSN_WPA2_EAP, false, false);
        assert_eq!(row.security, Security::Enterprise);
    }

    #[test]
    fn an_open_access_point_is_open() {
        let row = ap_to_network(b"Cafe", 20, 0, 0, 0, false, true);
        assert_eq!(row.security, Security::Open);
        assert_eq!(row.state, NetworkState::Connected);
        assert!(!wep_only(0, 0, 0));
    }

    #[test]
    fn a_wep_access_point_reads_wep_and_is_flagged() {
        let row = ap_to_network(b"Old", 30, AP_PRIVACY, 0, 0, false, false);
        assert_eq!(row.security, Security::Wep);
        assert!(wep_only(AP_PRIVACY, 0, 0));
    }

    #[test]
    fn ssid_bytes_decode_lossily_and_ids_keep_the_bytes() {
        let row = ap_to_network(&[0x43, 0xff, 0x61], 10, 0, 0, 0, false, false);
        assert_eq!(row.name, "C\u{fffd}a");
        assert_eq!(row.id, "wifi:43ff61");
        // Same text, different bytes: different rows.
        let other = ap_to_network(&[0x43, 0xfe, 0x61], 10, 0, 0, 0, false, false);
        assert_eq!(other.name, row.name);
        assert_ne!(other.id, row.id);
    }

    #[test]
    fn the_first_ipv4_entry_is_the_address() {
        let entry = |address: &str| {
            HashMap::from([
                (
                    "address".to_owned(),
                    OwnedValue::try_from(Value::from(address)).unwrap(),
                ),
                (
                    "prefix".to_owned(),
                    OwnedValue::try_from(Value::from(24_u32)).unwrap(),
                ),
            ])
        };
        assert_eq!(
            first_address(&[entry("192.168.1.23"), entry("10.0.0.2")]).as_deref(),
            Some("192.168.1.23")
        );
        assert_eq!(first_address(&[]), None);
        assert_eq!(first_address(&[entry("")]), None);
    }

    #[test]
    fn device_states_map() {
        assert_eq!(device_state_to_state(100), NetworkState::Connected);
        assert_eq!(device_state_to_state(40), NetworkState::Connecting);
        assert_eq!(device_state_to_state(90), NetworkState::Connecting);
        assert_eq!(device_state_to_state(120), NetworkState::Failed);
        assert_eq!(device_state_to_state(30), NetworkState::Disconnected);
    }

    #[test]
    fn wifi_rows_follow_the_active_connection() {
        assert_eq!(
            wifi_row_state(Some(ACTIVE_ACTIVATING), false),
            NetworkState::Connecting
        );
        assert_eq!(
            wifi_row_state(Some(ACTIVE_ACTIVATED), false),
            NetworkState::Connected
        );
        assert_eq!(
            wifi_row_state(Some(ACTIVE_DEACTIVATING), false),
            NetworkState::Disconnected
        );
        assert_eq!(
            wifi_row_state(Some(ACTIVE_DEACTIVATED), false),
            NetworkState::Disconnected
        );
        assert_eq!(wifi_row_state(None, false), NetworkState::Disconnected);
        // A failed join shows until a new one is under way or succeeds.
        assert_eq!(wifi_row_state(None, true), NetworkState::Failed);
        assert_eq!(
            wifi_row_state(Some(ACTIVE_DEACTIVATED), true),
            NetworkState::Failed
        );
        assert_eq!(
            wifi_row_state(Some(ACTIVE_ACTIVATING), true),
            NetworkState::Connecting
        );
    }

    #[test]
    fn connectivity_states_map() {
        assert_eq!(connectivity_of(0), Connectivity::Unknown);
        assert_eq!(connectivity_of(1), Connectivity::None);
        assert_eq!(connectivity_of(2), Connectivity::Portal);
        assert_eq!(connectivity_of(3), Connectivity::Limited);
        assert_eq!(connectivity_of(4), Connectivity::Full);
        assert_eq!(connectivity_of(5), Connectivity::Unknown);
        assert_eq!(connectivity_of(u32::MAX), Connectivity::Unknown);
    }

    #[test]
    fn a_hidden_profile_is_hidden_and_has_a_key_only_with_a_password() {
        let with = hidden_settings(b"Trastero", Some("hunter22"));
        assert_eq!(with["802-11-wireless"]["hidden"], Value::from(true));
        assert_eq!(
            with["802-11-wireless"]["ssid"],
            Value::from(&b"Trastero"[..])
        );
        assert_eq!(
            with["802-11-wireless-security"]["key-mgmt"],
            Value::from("wpa-psk")
        );
        assert_eq!(
            with["802-11-wireless-security"]["psk"],
            Value::from("hunter22")
        );
        assert_eq!(with["connection"]["type"], Value::from("802-11-wireless"));
        let without = hidden_settings(b"Trastero", None);
        assert_eq!(without["802-11-wireless"]["hidden"], Value::from(true));
        assert!(!without.contains_key("802-11-wireless-security"));
    }

    #[test]
    fn a_visible_profile_is_not_marked_hidden() {
        let settings = wifi_settings(b"Home", Some("hunter22"), false);
        assert!(!settings["802-11-wireless"].contains_key("hidden"));
    }

    #[test]
    fn the_portal_address_is_a_short_web_address_or_nothing() {
        assert_eq!(
            portal_uri_of("http://nmcheck.gnome.org/check_network_status.txt").as_deref(),
            Some("http://nmcheck.gnome.org/check_network_status.txt")
        );
        assert_eq!(
            portal_uri_of("https://example.org/x?y=1").as_deref(),
            Some("https://example.org/x?y=1")
        );
        assert_eq!(
            portal_uri_of("HTTP://example.org").as_deref(),
            Some("HTTP://example.org")
        );
        assert_eq!(portal_uri_of(""), None);
        assert_eq!(portal_uri_of("http://"), None);
        assert_eq!(portal_uri_of("file:///etc/passwd"), None);
        assert_eq!(portal_uri_of("javascript:alert(1)"), None);
        assert_eq!(portal_uri_of("ftp://example.org"), None);
        assert_eq!(portal_uri_of("http://a b"), None);
        assert_eq!(portal_uri_of("http://a\nb"), None);
        let long = format!("http://example.org/{}", "a".repeat(2048));
        assert_eq!(portal_uri_of(&long), None);
        let exact = format!("http://example.org/{}", "a".repeat(2048 - 19));
        assert_eq!(exact.len(), 2048);
        assert_eq!(portal_uri_of(&exact).as_deref(), Some(exact.as_str()));
    }

    #[test]
    fn a_hidden_name_is_one_to_thirty_two_bytes() {
        assert!(check_hidden_ssid("").is_err());
        assert!(check_hidden_ssid("a").is_ok());
        assert!(check_hidden_ssid(&"a".repeat(32)).is_ok());
        assert!(check_hidden_ssid(&"a".repeat(33)).is_err());
        // Bytes, not characters: 17 two-byte characters are 34 bytes.
        assert!(check_hidden_ssid(&"\u{f1}".repeat(17)).is_err());
        assert!(check_hidden_ssid(&"\u{f1}".repeat(16)).is_ok());
    }

    #[test]
    fn a_passphrase_is_eight_to_sixty_three_bytes_or_sixty_four_hex_digits() {
        assert!(check_psk("12345678").is_ok());
        assert!(check_psk(&"a".repeat(63)).is_ok());
        assert!(check_psk("pass phrase with spaces!~").is_ok());
        // NetworkManager counts bytes and looks at no content below 64.
        assert!(check_psk("clave\u{f1}ucha").is_ok());
        assert!(check_psk("tab\there123").is_ok());
        assert!(check_psk("12345678\u{7f}").is_ok());
        assert!(check_psk(&"\u{f1}".repeat(31)).is_ok());
        assert!(check_psk(&"a".repeat(64)).is_ok());
        assert!(check_psk(&"Ab09".repeat(16)).is_ok());
        assert!(check_psk("1234567").is_err());
        assert!(check_psk("\u{f1}\u{f1}\u{f1}").is_err());
        assert!(check_psk("").is_err());
        assert!(check_psk(&"a".repeat(65)).is_err());
        assert!(check_psk(&"g".repeat(64)).is_err());
        // 32 two-byte characters are 64 bytes and not hex.
        assert!(check_psk(&"\u{f1}".repeat(32)).is_err());
    }

    #[test]
    fn a_refused_passphrase_never_shows_it() {
        let secret = "short!";
        let error = check_psk(secret).unwrap_err();
        assert!(!format!("{error:?}").contains(secret));
        assert!(!error.message_es().contains(secret));
    }

    #[test]
    fn rejoin_is_checked_before_anything_changes() {
        let ok = rejoin_check(Security::Psk, true, false, "12345678");
        assert_eq!(ok, Ok(()));
        assert!(matches!(
            rejoin_check(Security::Psk, false, false, "12345678"),
            Err(NetworkError::NotFound(_))
        ));
        assert_eq!(
            rejoin_check(Security::Open, true, false, "12345678"),
            Err(NetworkError::not_passphrase())
        );
        assert_eq!(
            rejoin_check(Security::Enterprise, true, false, "12345678"),
            Err(NetworkError::enterprise_unsupported())
        );
        assert_eq!(
            rejoin_check(Security::Wep, true, false, "12345678"),
            Err(NetworkError::wep_unsupported())
        );
        assert_eq!(
            rejoin_check(Security::Psk, true, false, ""),
            Err(NetworkError::password_required())
        );
        assert_eq!(
            rejoin_check(Security::Psk, true, false, "short"),
            Err(NetworkError::invalid_passphrase())
        );
        // A connection under way or up would race its own follower.
        assert_eq!(
            rejoin_check(Security::Psk, true, true, "12345678"),
            Err(NetworkError::Busy)
        );
    }

    #[test]
    fn a_polkit_refusal_is_denied() {
        assert_eq!(
            bus::map_fdo::<NetworkError>(zbus::fdo::Error::AccessDenied("polkit".to_owned())),
            NetworkError::Denied
        );
    }
}
