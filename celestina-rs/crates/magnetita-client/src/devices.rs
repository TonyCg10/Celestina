//! The `org.celestina.Devices1` client — the app reads the same contract Siderita
//! does, from the magnetitad service.
//!
//! Read-only and best-effort: no Magnetita on the bus means no devices, never an
//! error the user must act on. The `Changed` signal drives live refresh.

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::mpsc;
use std::time::Duration;

use magnetita_core::MediaAction;
use zbus::blocking::fdo::DBusProxy;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedValue;

const SERVICE: &str = "org.celestina.Magnetita";
const OBJECT: &str = "/org/celestina/Devices1";
const INTERFACE: &str = "org.celestina.Devices1";
/// The screen mirror is a sibling contract under the same bus name, not part of
/// the device contract: it rides on Android debugging, not KDE Connect.
const MIRROR_OBJECT: &str = "/org/celestina/Mirror1";
const MIRROR_INTERFACE: &str = "org.celestina.Mirror1";

/// A device Magnetita reports as connected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub device_type: String,
    pub connected: bool,
    pub mounted: bool,
    pub paired: bool,
    pub mount_path: String,
    /// Battery percent, or -1 when unknown.
    pub battery: i32,
    pub charging: bool,
    /// Symmetric short code for the active pairing exchange, empty otherwise.
    pub verification_key: String,
    /// The phone's call: "" or "ringing", "answered", "missed"; and who.
    pub call_state: String,
    pub call_name: String,
    /// Missed calls not yet seen; 0 against a daemon that does not say.
    pub missed_calls: u32,
    /// The phone's now-playing, for the media card. `media_player` empty means
    /// nothing is playing; the `can_*` flags gate the transport buttons.
    pub media_player: String,
    pub media_title: String,
    pub media_artist: String,
    pub media_album: String,
    pub media_now_playing: String,
    pub media_playing: bool,
    pub media_can_pause: bool,
    pub media_can_play: bool,
    pub media_can_next: bool,
    pub media_can_previous: bool,
    pub media_can_seek: bool,
    pub media_length: i64,
    pub media_position: i64,
    pub media_artwork_url: String,
    /// The IP the phone's link came from; empty against a daemon that does not say.
    pub address: String,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            device_type: String::new(),
            connected: false,
            mounted: false,
            paired: false,
            mount_path: String::new(),
            battery: -1,
            charging: false,
            verification_key: String::new(),
            call_state: String::new(),
            call_name: String::new(),
            missed_calls: 0,
            media_player: String::new(),
            media_title: String::new(),
            media_artist: String::new(),
            media_album: String::new(),
            media_now_playing: String::new(),
            media_playing: false,
            media_can_pause: false,
            media_can_play: false,
            media_can_next: false,
            media_can_previous: false,
            media_can_seek: false,
            media_length: -1,
            media_position: -1,
            media_artwork_url: String::new(),
            address: String::new(),
        }
    }
}

/// A paired device from the trust store, for the Settings surface — includes
/// devices remembered but currently offline.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Paired {
    pub id: String,
    pub name: String,
    pub fingerprint: String,
    pub connected: bool,
}

/// One coherent Settings read. Either both daemon methods answered or this
/// snapshot is unavailable and the previous confirmed values stay untouched.
pub struct SettingsSnapshot {
    pub paired: Vec<Paired>,
    pub plugins: HashMap<String, bool>,
}

/// One connection-log entry from the daemon.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogEntry {
    pub device: String,
    pub message: String,
    pub failure: bool,
    pub time_ms: i64,
}

fn confirmed<T, E: Display>(context: &str, result: Result<T, E>) -> Result<T, String> {
    result.map_err(|error| format!("{context}: {error}"))
}

/// Lists the devices Magnetita reports. An empty confirmed list is distinct
/// from an unavailable bus or daemon.
pub fn list_devices() -> Result<Vec<Device>, String> {
    let connection = confirmed("bus de sesi\u{f3}n no disponible", Connection::session())?;
    let proxy = confirmed(
        "Magnetita no disponible",
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE),
    )?;
    let raw: Vec<HashMap<String, OwnedValue>> =
        confirmed("ListDevices fall\u{f3}", proxy.call("ListDevices", &()))?;
    Ok(raw.iter().map(parse_device).collect())
}

/// The recent confirmed connection log, oldest first.
pub fn recent_log() -> Result<Vec<LogEntry>, String> {
    let connection = confirmed("bus de sesi\u{f3}n no disponible", Connection::session())?;
    let proxy = confirmed(
        "Magnetita no disponible",
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE),
    )?;
    let raw: Vec<HashMap<String, OwnedValue>> =
        confirmed("RecentLog fall\u{f3}", proxy.call("RecentLog", &()))?;
    Ok(raw.iter().map(parse_log).collect())
}

/// Blocks watching the device-set `Changed` signal, coalesced, until the
/// owner closes.
pub fn watch_changes<F: Fn() + Send + 'static>(
    guard: crate::lifecycle::Guard,
    on_change: F,
) -> Result<(), String> {
    watch("Changed", guard, on_change)
}

/// Blocks watching the connection-log `Event` signal, coalesced, until the
/// owner closes.
pub fn watch_events<F: Fn() + Send + 'static>(
    guard: crate::lifecycle::Guard,
    on_event: F,
) -> Result<(), String> {
    watch("Event", guard, on_event)
}

/// The shared signal-watch loop: subscribe, coalesce a burst, call back. The
/// match rule is set up even if Magnetita is not up yet. A second bus watcher
/// reports service owner acquisition/loss, so stale device or log snapshots are
/// cleared when the daemon exits without getting a chance to emit a signal.
/// Returns when the owner closes; the two bus threads end with their
/// connections, which the return drops.
fn watch<F: Fn() + Send + 'static>(
    signal: &'static str,
    guard: crate::lifecycle::Guard,
    on_change: F,
) -> Result<(), String> {
    let connection = Connection::session()
        .map_err(|error| format!("bus de sesi\u{f3}n no disponible: {error}"))?;
    let proxy = Proxy::new(&connection, SERVICE, OBJECT, INTERFACE)
        .map_err(|error| format!("Magnetita no disponible: {error}"))?;
    let signals = proxy
        .receive_signal(signal)
        .map_err(|error| format!("Magnetita: {error}"))?;

    let (tx, rx) = mpsc::channel::<()>();
    let signal_tx = tx.clone();
    std::thread::spawn(move || {
        for _ in signals {
            if signal_tx.send(()).is_err() {
                break;
            }
        }
    });

    let owner_tx = tx;
    let owner_guard = guard.clone();
    std::thread::spawn(move || {
        let Ok(connection) = Connection::session() else {
            return;
        };
        if !owner_guard.open() {
            return;
        }
        let Ok(proxy) = DBusProxy::new(&connection) else {
            return;
        };
        let Ok(changes) = proxy.receive_name_owner_changed_with_args(&[(0, SERVICE)]) else {
            return;
        };
        for _ in changes {
            if owner_tx.send(()).is_err() {
                break;
            }
        }
    });

    while guard.open() {
        // Wake regularly so a closing owner is noticed within a slice.
        match rx.recv_timeout(Duration::from_millis(250)) {
            Ok(()) => {}
            Err(mpsc::RecvTimeoutError::Timeout) => continue,
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
        while rx.recv_timeout(Duration::from_millis(200)).is_ok() {}
        if !guard.open() {
            break;
        }
        on_change();
    }
    drop(connection);
    Ok(())
}

/// Ask Magnetita to pair with the connected device (best-effort).
pub fn request_pair(device_id: &str) -> Result<(), String> {
    call_method("RequestPair", device_id)
}

/// Arm the own wire's pairing window and get the text the QR shows.
pub fn start_pairing() -> Result<String, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("StartPairing", &())
        .map_err(|error| error.to_string())
}

/// One conversation as the daemon lists it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conversation {
    pub thread: u64,
    pub label: String,
    /// The peers' raw addresses (numbers or alphanumeric sender ids), which
    /// [`crate::messages::group`] classifies.
    pub addresses: Vec<String>,
    pub snippet: String,
    pub timestamp: u64,
    pub unread: u32,
}

/// One message of a thread as the daemon holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub from_me: bool,
    pub name: String,
    pub body: String,
    pub timestamp: u64,
}

/// The phone's conversations as the daemon holds them; the daemon asks the
/// phone only until it has a list.
pub fn sms_conversations(device_id: &str) -> Result<Vec<Conversation>, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    let raw: Vec<HashMap<String, OwnedValue>> = proxy
        .call("SmsConversations", &(device_id,))
        .map_err(|error| error.to_string())?;
    Ok(raw
        .iter()
        .map(|d| Conversation {
            thread: u64_field(d, "thread"),
            label: str_field(d, "label"),
            addresses: strings_field(d, "addresses"),
            snippet: str_field(d, "snippet"),
            timestamp: u64_field(d, "timestamp"),
            unread: u64_field(d, "unread") as u32,
        })
        .collect())
}

/// One thread's cached page, oldest first.
pub fn sms_thread(device_id: &str, thread: u64) -> Result<Vec<Message>, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    let raw: Vec<HashMap<String, OwnedValue>> = proxy
        .call("SmsThread", &(device_id, thread))
        .map_err(|error| error.to_string())?;
    Ok(raw
        .iter()
        .map(|d| Message {
            from_me: bool_field(d, "fromMe"),
            name: str_field(d, "name"),
            body: str_field(d, "body"),
            timestamp: u64_field(d, "timestamp"),
        })
        .collect())
}

/// Asks the phone for its conversation list again; `Changed` follows the
/// answer.
pub fn sms_refresh(device_id: &str) -> Result<(), String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("RefreshSms", &(device_id,))
        .map_err(|error| error.to_string())
}

/// Send `body` in `thread` from the phone.
pub fn sms_send(device_id: &str, thread: u64, body: &str) -> Result<(), String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("SmsSend", &(device_id, thread, body))
        .map_err(|error| error.to_string())
}

/// "Mute", "Answer" or "HangUp" the phone's call.
pub fn call_action(device_id: &str, action: &str) -> Result<(), String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("CallAction", &(device_id, action))
        .map_err(|error| error.to_string())
}

/// How a call in the log went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CallKind {
    In,
    Out,
    Missed,
    Rejected,
}

/// One call of the phone's log as the daemon holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallLogEntry {
    pub number: String,
    /// The phone's or the contact book's name; empty when unknown.
    pub name: String,
    pub kind: CallKind,
    pub start: u64,
    pub duration: u32,
    /// A missed call the person has not marked seen.
    pub unseen: bool,
}

fn call_entry(d: &HashMap<String, OwnedValue>) -> CallLogEntry {
    CallLogEntry {
        number: str_field(d, "number"),
        name: str_field(d, "name"),
        kind: match str_field(d, "kind").as_str() {
            "out" => CallKind::Out,
            "missed" => CallKind::Missed,
            "rejected" => CallKind::Rejected,
            _ => CallKind::In,
        },
        start: u64_field(d, "start"),
        duration: u64_field(d, "duration") as u32,
        unseen: bool_field(d, "unseen"),
    }
}

/// The phone's call log, newest first; the daemon asks the phone only until
/// it has one.
pub fn call_log(device_id: &str) -> Result<Vec<CallLogEntry>, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    let raw: Vec<HashMap<String, OwnedValue>> = proxy
        .call("CallLog", &(device_id,))
        .map_err(|error| error.to_string())?;
    Ok(raw.iter().map(call_entry).collect())
}

/// Asks the phone for its call log again; `Changed` follows the answer.
pub fn refresh_calls(device_id: &str) -> Result<(), String> {
    call_method("RefreshCalls", device_id)
}

/// Dials `number` from the phone. A refusal by the phone arrives later as an
/// `Event` log entry.
pub fn dial(device_id: &str, number: &str) -> Result<(), String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("Dial", &(device_id, number))
        .map_err(|error| error.to_string())
}

/// The person saw the missed calls: the daemon's count goes to zero.
pub fn mark_calls_seen(device_id: &str) -> Result<(), String> {
    call_method("MarkCallsSeen", device_id)
}

/// The phone's contacts as raw vCards, for [`crate::messages::ContactIndex`].
pub fn contacts(device_id: &str) -> Result<Vec<String>, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("Contacts", &(device_id,))
        .map_err(|error| error.to_string())
}

fn u64_field(dict: &HashMap<String, OwnedValue>, key: &str) -> u64 {
    dict.get(key)
        .and_then(|value| {
            u64::try_from(value)
                .ok()
                .or_else(|| u32::try_from(value).ok().map(u64::from))
                .or_else(|| {
                    i64::try_from(value)
                        .ok()
                        .and_then(|v| u64::try_from(v).ok())
                })
        })
        .unwrap_or(0)
}

/// One registered command as the daemon holds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegisteredCommand {
    pub id: u32,
    pub name: String,
    pub program: String,
    pub args: Vec<String>,
}

pub fn list_commands() -> Result<Vec<RegisteredCommand>, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    let raw: Vec<HashMap<String, OwnedValue>> = proxy
        .call("ListCommands", &())
        .map_err(|error| error.to_string())?;
    Ok(raw
        .iter()
        .map(|d| RegisteredCommand {
            id: u64_field(d, "id") as u32,
            name: str_field(d, "name"),
            program: str_field(d, "program"),
            args: d
                .get("args")
                .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
                .unwrap_or_default(),
        })
        .collect())
}

/// Adds (`id` 0) or replaces a registered command.
pub fn set_command(id: u32, name: &str, program: &str, args: &[String]) -> Result<u32, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("SetCommand", &(id, name, program, args))
        .map_err(|error| error.to_string())
}

pub fn remove_command(id: u32) -> Result<bool, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("RemoveCommand", &(id,))
        .map_err(|error| error.to_string())
}

/// Sends one local file to `device_id`, named by its percent-encoded
/// `file://` URI (`SendFileUri`), so a name that is not valid UTF-8 reaches
/// the daemon as the bytes on disk.
pub fn send_file(
    connection: &Connection,
    device_id: &str,
    path: &std::path::Path,
) -> Result<(), String> {
    let uri = celestina_core::file_uri::from_path(path)
        .ok_or_else(|| format!("{} no es una ruta absoluta", path.display()))?;
    let proxy =
        Proxy::new(connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("SendFileUri", &(device_id, uri.as_str()))
        .map_err(|error| error.to_string())
}

/// Sends `text` to `device_id`'s clipboard (`SendText`).
pub fn send_text(connection: &Connection, device_id: &str, text: &str) -> Result<(), String> {
    let proxy =
        Proxy::new(connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("SendText", &(device_id, text))
        .map_err(|error| error.to_string())
}

/// Ask Magnetita to drop the pairing (best-effort).
pub fn unpair(device_id: &str) -> Result<(), String> {
    call_method("Unpair", device_id)
}

/// Ask Magnetita to ring the device (find-my-phone).
pub fn ring(device_id: &str) -> Result<(), String> {
    call_method("Ring", device_id)
}

/// Ask Magnetita to drive the phone's media. The enum is converted to the
/// stable D-Bus string only at this external boundary.
pub fn media_action(device_id: &str, action: MediaAction) -> Result<(), String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("MediaAction", &(device_id, action.as_str()))
        .map_err(|error| error.to_string())
}

/// Ask Magnetita to forget (unpair) a device — connected or not.
pub fn forget(device_id: &str) -> Result<(), String> {
    call_method("Forget", device_id)
}

/// Read the Settings surface without publishing one method's success beside
/// another method's failure as if both formed a confirmed snapshot.
pub fn settings_snapshot() -> Result<SettingsSnapshot, String> {
    let connection = confirmed("bus de sesi\u{f3}n no disponible", Connection::session())?;
    let proxy = confirmed(
        "Magnetita no disponible",
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE),
    )?;
    let raw: Vec<HashMap<String, OwnedValue>> =
        confirmed("ListPaired fall\u{f3}", proxy.call("ListPaired", &()))?;
    let plugins = confirmed(
        "PluginSettings fall\u{f3}",
        proxy.call("PluginSettings", &()),
    )?;
    Ok(SettingsSnapshot {
        paired: raw.iter().map(parse_paired).collect(),
        plugins,
    })
}

/// Enable or disable a plugin (best-effort).
pub fn set_plugin(plugin: &str, enabled: bool) -> Result<(), String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call("SetPlugin", &(plugin, enabled))
        .map_err(|error| error.to_string())
}

/// What the daemon confirms about the mirror. Read whole so the state and the
/// reason that explains it can never be shown from different moments.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MirrorSnapshot {
    pub state: String,
    pub can_pair: bool,
    pub reason: String,
    /// The mirror options as the daemon's contract names them.
    pub options: HashMap<String, String>,
    /// The phone's adb answers: the whole phone and one app mirror over it.
    /// False against a daemon without the adb source.
    pub adb_ready: bool,
    /// Why the link mirror failed (`LinkReason`); empty unless it did.
    pub link_reason: String,
    /// `PairState`: `idle`, `waiting`, `found`, `pairing`, `done` or
    /// `failed:<reason>`; `idle` against a daemon without it.
    pub pair_state: String,
}

/// The confirmed mirror state. An unavailable daemon is an error, not an idle
/// mirror, so the app can say so rather than offer a button that cannot work.
pub fn mirror_snapshot() -> Result<MirrorSnapshot, String> {
    let connection = confirmed("session bus unavailable", Connection::session())?;
    let proxy = confirmed(
        "Magnetita unavailable",
        Proxy::new(&connection, SERVICE, MIRROR_OBJECT, MIRROR_INTERFACE),
    )?;
    let link = proxy
        .get_property::<String>("LinkState")
        .unwrap_or_default();
    let state: String = confirmed("State read failed", proxy.get_property("State"))?;
    // The link mirror, when up, is the mirror the card shows.
    let state = match link.as_str() {
        "streaming" => "mirroring".to_owned(),
        "starting" => "connecting".to_owned(),
        _ => state,
    };
    Ok(MirrorSnapshot {
        state,
        can_pair: confirmed("CanPair read failed", proxy.get_property("CanPair"))?,
        reason: confirmed("Reason read failed", proxy.get_property("Reason"))?,
        options: confirmed("Options read failed", proxy.get_property("Options"))?,
        adb_ready: proxy.get_property("AdbReady").unwrap_or(false),
        link_reason: match link.as_str() {
            "failed" => proxy.get_property("LinkReason").unwrap_or_default(),
            _ => String::new(),
        },
        pair_state: proxy
            .get_property("PairState")
            .unwrap_or_else(|_| "idle".to_owned()),
    })
}

/// Start mirroring; the daemon picks the source (adb when it answers, else
/// the phone's own link). The error is the daemon's reason word.
pub fn mirror_start() -> Result<(), String> {
    mirror_proxy()?.call("StartLink", &()).map_err(bus_reason)
}

/// Start the mirror from one source: `adb-full`, `adb-app` with the app's
/// package, or `phone`. The daemon's error names the reason
/// (`adb-unavailable`, …).
pub fn mirror_start_from(source: &str, package: &str) -> Result<(), String> {
    mirror_proxy()?
        .call("StartLinkFrom", &(source, package))
        .map_err(bus_reason)
}

/// The phone's launchable apps as `(label, package)`, sorted by label. Slow
/// (seconds): call it from a worker.
pub fn mirror_list_apps() -> Result<Vec<(String, String)>, String> {
    mirror_proxy()?.call("ListApps", &()).map_err(bus_reason)
}

/// The icons the daemon holds, as `(package, versionCode, PNG)`.
pub type AppIconBytes = (String, u64, Vec<u8>);

/// The icons of the apps `known` names (package to the `versionCode` the
/// caller holds, 0 for none) that the daemon holds in another version. They
/// reach the daemon over the own link after `ListApps`, so an empty answer
/// is not final: the daemon's `Changed` says when to ask again.
pub fn mirror_app_icons(known: &HashMap<String, u64>) -> Result<Vec<AppIconBytes>, String> {
    mirror_proxy()?
        .call("AppIcons", &(known,))
        .map_err(bus_reason)
}

/// The daemon's reason word from a failed call, not zbus's wrapping.
fn bus_reason(error: zbus::Error) -> String {
    match error {
        zbus::Error::MethodError(_, Some(detail), _) => detail,
        other => other.to_string(),
    }
}

/// Stop mirroring on whichever path is up, and stop reconnecting.
pub fn mirror_stop() -> Result<(), String> {
    MirrorBus::open()?.stop()
}

/// Change one mirror option. The daemon refuses a value outside its contract,
/// so the app never has to guess whether one was accepted — the next snapshot
/// says.
pub fn mirror_set_option(key: &str, value: &str) -> Result<(), String> {
    mirror_proxy()?
        .call("SetOption", &(key, value))
        .map_err(|error| error.to_string())
}

/// Pair with the code the phone is showing right now.
pub fn mirror_pair(code: &str) -> Result<(), String> {
    mirror_proxy()?
        .call("Pair", &(code,))
        .map_err(|error| error.to_string())
}

/// A new QR for Android's "pair device with QR code" screen: its text. The
/// daemon waits for the phone that scans it; `PairState` follows.
pub fn mirror_pair_qr() -> Result<String, String> {
    mirror_proxy()?.call("PairQr", &()).map_err(bus_reason)
}

/// Stop waiting for the QR's phone.
pub fn mirror_pair_qr_cancel() -> Result<(), String> {
    mirror_proxy()?
        .call("PairQrCancel", &())
        .map_err(bus_reason)
}

/// One session-bus connection and its `Mirror1` proxy, kept by the thread
/// that uses it: the mirror window's input worker and its link watcher each
/// hold one for their life instead of connecting per touch or per poll.
pub struct MirrorBus {
    proxy: Proxy<'static>,
}

impl MirrorBus {
    pub fn open() -> Result<Self, String> {
        Self::on(&Connection::session().map_err(|error| error.to_string())?)
    }

    /// The same, on a connection the caller already holds.
    fn on(connection: &Connection) -> Result<Self, String> {
        Ok(Self {
            proxy: mirror_proxy_on(connection)?,
        })
    }

    /// The link mirror as one line, `state|video|width height|reason|input`,
    /// so a watcher compares it whole; `input` is `off` when the phone
    /// cannot play touches. Empty against a daemon without the link mirror.
    pub fn link(&self) -> Result<String, String> {
        let state: String = self
            .proxy
            .get_property("LinkState")
            .map_err(|error| error.to_string())?;
        let video: String = self.proxy.get_property("LinkVideo").unwrap_or_default();
        let picture: String = self.proxy.get_property("LinkPicture").unwrap_or_default();
        let reason: String = self.proxy.get_property("LinkReason").unwrap_or_default();
        let input_off: bool = self.proxy.get_property("LinkInputOff").unwrap_or(false);
        let input = if input_off { "off" } else { "" };
        Ok(format!("{state}|{video}|{picture}|{reason}|{input}"))
    }

    /// Stop mirroring on whichever path is up, and stop reconnecting.
    pub fn stop(&self) -> Result<(), String> {
        let _: Result<(), zbus::Error> = self.proxy.call("StopLink", &());
        self.proxy
            .call("Stop", &())
            .map_err(|error| error.to_string())
    }
}

impl crate::mirror_input::MirrorSink for MirrorBus {
    /// A touch (`action` 0 down, 1 move, 2 up, in the streamed picture's
    /// pixels), an Android key, `Back`/`Home`/`Recents`, or the stop.
    fn send(&mut self, op: &crate::mirror_input::Outbound) -> Result<(), String> {
        use crate::mirror_input::Outbound;
        let sent: Result<(), zbus::Error> = match op {
            Outbound::Touch { action, x, y } => {
                self.proxy.call("LinkTouch", &(*action, *x, *y, 0u8))
            }
            Outbound::Key { keycode, pressed } => self.proxy.call("LinkKey", &(*keycode, *pressed)),
            Outbound::Global(action) => self.proxy.call("LinkGlobal", &(action.as_str(),)),
            Outbound::Stop => return self.stop(),
        };
        sent.map_err(|error| error.to_string())
    }
}

fn mirror_proxy() -> Result<Proxy<'static>, String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    mirror_proxy_on(&connection)
}

/// `Mirror1` on `connection`, reading every property from the daemon. A
/// proxy caches properties by default and refreshes them only on
/// `PropertiesChanged`, which the daemon does not emit for the link mirror:
/// a proxy kept for a watcher's life would read its first `LinkState`
/// forever.
fn mirror_proxy_on(connection: &Connection) -> Result<Proxy<'static>, String> {
    zbus::blocking::proxy::Builder::<Proxy<'static>>::new(connection)
        .destination(SERVICE)
        .and_then(|builder| builder.path(MIRROR_OBJECT))
        .and_then(|builder| builder.interface(MIRROR_INTERFACE))
        .map(|builder| builder.cache_properties(zbus::proxy::CacheProperties::No))
        .and_then(|builder| builder.build())
        .map_err(|error| error.to_string())
}

fn call_method(method: &'static str, device_id: &str) -> Result<(), String> {
    let connection = Connection::session().map_err(|error| error.to_string())?;
    let proxy =
        Proxy::new(&connection, SERVICE, OBJECT, INTERFACE).map_err(|error| error.to_string())?;
    proxy
        .call(method, &(device_id,))
        .map_err(|error| error.to_string())
}

fn parse_device(dict: &HashMap<String, OwnedValue>) -> Device {
    let media_player = str_field(dict, "mediaPlayer");
    // `mediaCanPlay` was added to the stable dictionary after `mediaPlayer`.
    // Against an older daemon, preserve the former usable play/pause control
    // whenever a player is confirmed; an explicit false from a new daemon is
    // still authoritative.
    let media_can_play =
        optional_bool_field(dict, "mediaCanPlay").unwrap_or(!media_player.is_empty());
    Device {
        id: str_field(dict, "id"),
        name: str_field(dict, "name"),
        device_type: str_field(dict, "type"),
        connected: bool_field(dict, "connected"),
        mounted: bool_field(dict, "mounted"),
        paired: bool_field(dict, "paired"),
        mount_path: str_field(dict, "mountPath"),
        battery: i32_field(dict, "battery"),
        charging: bool_field(dict, "charging"),
        verification_key: str_field(dict, "verificationKey"),
        call_state: str_field(dict, "callState"),
        call_name: str_field(dict, "callName"),
        missed_calls: u64_field(dict, "missedCalls") as u32,
        media_player,
        media_title: str_field(dict, "mediaTitle"),
        media_artist: str_field(dict, "mediaArtist"),
        media_album: str_field(dict, "mediaAlbum"),
        media_now_playing: str_field(dict, "mediaNowPlaying"),
        media_playing: bool_field(dict, "mediaPlaying"),
        media_can_pause: bool_field(dict, "mediaCanPause"),
        media_can_play,
        media_can_next: bool_field(dict, "mediaCanNext"),
        media_can_previous: bool_field(dict, "mediaCanPrevious"),
        media_can_seek: bool_field(dict, "mediaCanSeek"),
        media_length: i64_field_or(dict, "mediaLength", -1),
        media_position: i64_field_or(dict, "mediaPosition", -1),
        media_artwork_url: str_field(dict, "mediaArtworkUrl"),
        address: str_field(dict, "address"),
    }
}

fn parse_paired(dict: &HashMap<String, OwnedValue>) -> Paired {
    Paired {
        id: str_field(dict, "id"),
        name: str_field(dict, "name"),
        fingerprint: str_field(dict, "fingerprint"),
        connected: bool_field(dict, "connected"),
    }
}

fn parse_log(dict: &HashMap<String, OwnedValue>) -> LogEntry {
    LogEntry {
        device: str_field(dict, "device"),
        message: str_field(dict, "message"),
        failure: bool_field(dict, "failure"),
        time_ms: i64_field(dict, "time"),
    }
}

fn str_field(dict: &HashMap<String, OwnedValue>, key: &str) -> String {
    dict.get(key)
        .and_then(|value| String::try_from(value.clone()).ok())
        .unwrap_or_default()
}

/// An `as` entry; a missing or mistyped key is an empty list.
fn strings_field(dict: &HashMap<String, OwnedValue>, key: &str) -> Vec<String> {
    dict.get(key)
        .and_then(|value| Vec::<String>::try_from(value.clone()).ok())
        .unwrap_or_default()
}

fn bool_field(dict: &HashMap<String, OwnedValue>, key: &str) -> bool {
    optional_bool_field(dict, key).unwrap_or(false)
}

fn optional_bool_field(dict: &HashMap<String, OwnedValue>, key: &str) -> Option<bool> {
    dict.get(key)
        .and_then(|value| bool::try_from(value.clone()).ok())
}

fn i64_field(dict: &HashMap<String, OwnedValue>, key: &str) -> i64 {
    i64_field_or(dict, key, 0)
}

fn i64_field_or(dict: &HashMap<String, OwnedValue>, key: &str, default: i64) -> i64 {
    dict.get(key)
        .and_then(|value| i64::try_from(value.clone()).ok())
        .unwrap_or(default)
}

/// A D-Bus `i` (int32) field — the battery is sent as one, so `i64::try_from`
/// (which only matches `x`) would miss it and read 0.
fn i32_field(dict: &HashMap<String, OwnedValue>, key: &str) -> i32 {
    dict.get(key)
        .and_then(|value| i32::try_from(value.clone()).ok())
        .unwrap_or(-1)
}

#[cfg(test)]
mod mirror_bus_tests {
    use super::{MirrorBus, MIRROR_OBJECT, SERVICE};
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::Arc;
    use zbus::blocking::connection::Builder;

    /// A stand-in `Mirror1` whose link state moves when the test says.
    struct Mirror(Arc<AtomicU32>);

    #[zbus::interface(name = "org.celestina.Mirror1")]
    impl Mirror {
        #[zbus(property)]
        fn link_state(&self) -> String {
            ["idle", "starting", "streaming"][self.0.load(Ordering::SeqCst) as usize % 3].into()
        }
        #[zbus(property)]
        fn link_video(&self) -> String {
            String::new()
        }
        #[zbus(property)]
        fn link_picture(&self) -> String {
            String::new()
        }
        #[zbus(property)]
        fn link_reason(&self) -> String {
            String::new()
        }
        #[zbus(property)]
        fn link_input_off(&self) -> bool {
            self.0.load(Ordering::SeqCst) % 3 == 2
        }
    }

    /// A private bus of the test's own, killed when dropped.
    struct Bus(Child, String);

    impl Drop for Bus {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn private_bus() -> Option<Bus> {
        let mut child = Command::new("dbus-daemon")
            .args(["--session", "--nofork", "--print-address=1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let mut address = String::new();
        BufReader::new(child.stdout.take()?)
            .read_line(&mut address)
            .ok()?;
        Some(Bus(child, address.trim().to_owned()))
    }

    /// The watcher keeps one bus for its life: every read must be the
    /// daemon's current state, not the first one it saw.
    #[test]
    fn a_long_lived_mirror_bus_reads_the_current_link_state() {
        let bus = private_bus()
            .expect("this test starts a private bus with dbus-daemon, which must be on PATH");
        let state = Arc::new(AtomicU32::new(0));
        let _daemon = Builder::address(bus.1.as_str())
            .unwrap()
            .name(SERVICE)
            .unwrap()
            .serve_at(MIRROR_OBJECT, Mirror(Arc::clone(&state)))
            .unwrap()
            .build()
            .unwrap();
        let client = Builder::address(bus.1.as_str()).unwrap().build().unwrap();
        let watcher = MirrorBus::on(&client).unwrap();
        assert_eq!(watcher.link().unwrap(), "idle||||");
        state.store(1, Ordering::SeqCst);
        assert_eq!(watcher.link().unwrap(), "starting||||");
        state.store(2, Ordering::SeqCst);
        // The phone said its accessibility service is off.
        assert_eq!(watcher.link().unwrap(), "streaming||||off");
    }
}

#[cfg(test)]
mod tests {
    use super::{confirmed, parse_device};
    use std::collections::HashMap;
    use zbus::zvariant::{OwnedValue, Value};

    #[test]
    fn an_unavailable_read_is_not_a_confirmed_empty_snapshot() {
        let failure = confirmed::<Vec<i32>, _>("ListDevices fall\u{f3}", Err("offline"));
        assert_eq!(failure.unwrap_err(), "ListDevices fall\u{f3}: offline");
        assert_eq!(
            confirmed("ListDevices", Ok::<_, &str>(Vec::<i32>::new())).unwrap(),
            Vec::<i32>::new()
        );
    }

    #[test]
    fn a_new_media_snapshot_parses_artwork_and_progress() {
        let fields = [
            ("mediaAlbum", Value::from("Lista")),
            ("mediaCanSeek", Value::from(true)),
            ("mediaCanPlay", Value::from(true)),
            ("mediaCanPause", Value::from(true)),
            ("mediaNowPlaying", Value::from("Canal - V\u{ed}deo")),
            ("mediaLength", Value::from(120_000_i64)),
            ("mediaPosition", Value::from(30_000_i64)),
            ("verificationKey", Value::from("7C6FA008")),
            (
                "mediaArtworkUrl",
                Value::from("file:///run/user/1000/cover.img"),
            ),
        ];
        let dict: HashMap<String, OwnedValue> = fields
            .into_iter()
            .map(|(key, value)| {
                (
                    key.to_owned(),
                    OwnedValue::try_from(value).expect("basic test value converts"),
                )
            })
            .collect();
        let device = parse_device(&dict);
        assert_eq!(device.media_album, "Lista");
        assert!(device.media_can_seek);
        assert!(device.media_can_play);
        assert!(device.media_can_pause);
        assert_eq!(device.media_now_playing, "Canal - V\u{ed}deo");
        assert_eq!(device.media_length, 120_000);
        assert_eq!(device.media_position, 30_000);
        assert_eq!(device.media_artwork_url, "file:///run/user/1000/cover.img");
        assert_eq!(device.verification_key, "7C6FA008");
    }

    #[test]
    fn an_older_daemon_without_progress_keys_stays_compatible() {
        let fields = [("mediaPlayer", Value::from("Spotify"))];
        let dict = fields
            .into_iter()
            .map(|(key, value)| {
                (
                    key.to_owned(),
                    OwnedValue::try_from(value).expect("basic test value converts"),
                )
            })
            .collect();
        let device = parse_device(&dict);
        assert!(device.media_can_play);
        assert_eq!(device.media_length, -1);
        assert_eq!(device.media_position, -1);
        assert!(device.media_artwork_url.is_empty());
        assert!(device.verification_key.is_empty());
    }

    #[test]
    fn a_call_log_entry_and_the_missed_count_decode() {
        let to_dict = |fields: Vec<(&str, Value<'_>)>| -> HashMap<String, OwnedValue> {
            fields
                .into_iter()
                .map(|(k, v)| (k.to_owned(), OwnedValue::try_from(v).expect("basic")))
                .collect()
        };
        let entry = super::call_entry(&to_dict(vec![
            ("number", Value::from("+34600000000")),
            ("name", Value::from("Ana")),
            ("kind", Value::from("missed")),
            ("start", Value::from(1_788_927_033_443_u64)),
            ("duration", Value::from(61_u32)),
            ("unseen", Value::from(true)),
        ]));
        assert_eq!(entry.kind, super::CallKind::Missed);
        assert_eq!(
            (entry.start, entry.duration, entry.unseen),
            (1_788_927_033_443, 61, true)
        );
        assert_eq!(entry.name, "Ana");
        let device = parse_device(&to_dict(vec![("missedCalls", Value::from(3_u32))]));
        assert_eq!(device.missed_calls, 3);
        assert_eq!(parse_device(&HashMap::new()).missed_calls, 0);
        let device = parse_device(&to_dict(vec![("address", Value::from("10.0.0.92"))]));
        assert_eq!(device.address, "10.0.0.92");
        assert_eq!(parse_device(&HashMap::new()).address, "");
    }

    #[test]
    fn a_battery_snapshot_preserves_charging_state() {
        let fields = [
            ("battery", Value::from(47_i32)),
            ("charging", Value::from(true)),
        ];
        let dict: HashMap<String, OwnedValue> = fields
            .into_iter()
            .map(|(key, value)| {
                (
                    key.to_owned(),
                    OwnedValue::try_from(value).expect("basic test value converts"),
                )
            })
            .collect();

        let device = parse_device(&dict);
        assert_eq!(device.battery, 47);
        assert!(device.charging);
    }
}
