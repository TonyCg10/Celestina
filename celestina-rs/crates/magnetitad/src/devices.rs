//! `org.celestina.Devices1` — the suite's first internal contract.
//!
//! Magnetita holds the phone; Siderita wants to draw it. Rather than reach into
//! Magnetita's private state, Siderita reads this: a session-bus interface that
//! lists the connected devices and, for each, the one thing a file manager needs
//! — the **mount path** — plus name, type and state. The filesystem carries the
//! bytes; this contract carries what a directory listing cannot.
//!
//! It is deliberately small and versioned by its name (`…Devices1`). Each device
//! is a `a{sv}` dict so a key can be added without breaking a consumer, and a
//! `Changed` signal tells consumers to re-read [`list_devices`](Devices::list_devices)
//! rather than have them poll. Battery is carried now (as `-1`, unknown) so the
//! shape is stable before CP3 fills it.

use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use celestina_core::percent;
use magnetita_core::{MediaAction, PlayerState};
use magnetita_net::TrustStore;
use magnetita_proto::bound;
use zbus::zvariant::{OwnedValue, Value};

use crate::lock::LockOk;
use crate::revocation::{RequestError, Revocations};
use crate::settings::Settings;

/// The bus name Magnetita owns.
pub const BUS_NAME: &str = "org.celestina.Magnetita";
/// The object path the device list lives at.
pub const OBJECT_PATH: &str = "/org/celestina/Devices1";
/// The interface name.
pub const INTERFACE: &str = "org.celestina.Devices1";
/// The signal emitted when the device set or any device's state changes.
pub const CHANGED_SIGNAL: &str = "Changed";
/// The signal emitted when a new connection-log entry is recorded.
pub const EVENT_SIGNAL: &str = "Event";
/// How many recent log entries to keep for the app to read on open.
const LOG_CAPACITY: usize = 200;
/// Local action bursts are bounded per live device; revocation has its own
/// tombstone path and can never be trapped behind this queue.
const COMMAND_QUEUE_CAPACITY: usize = 32;
/// `Device::pump` wakes once per second, so two seconds covers one in-flight
/// read plus command processing without letting a D-Bus call hang forever.
const FORGET_ACK_TIMEOUT: Duration = Duration::from_secs(2);
/// How long a call this daemon makes on its bus connection may wait.
const OUTGOING_CALL_TIMEOUT: Duration = Duration::from_secs(3);

/// One connected device, as the contract exposes it.
#[derive(Clone, Debug)]
pub struct DeviceEntry {
    pub id: String,
    pub name: String,
    /// "phone", "tablet", "laptop", "desktop", "tv", or "unknown".
    pub device_type: String,
    pub connected: bool,
    pub mounted: bool,
    /// Whether we trust this device (paired). A connected-but-unpaired device is
    /// waiting on a pairing.
    pub paired: bool,
    /// The local path the device is mounted at, or empty when not mounted.
    pub mount_path: String,
    /// The phone's call, additively: "" when none, else "ringing",
    /// "answered", "missed" or "ended", with the number and the name the
    /// contact book resolved.
    pub call_state: String,
    pub call_number: String,
    pub call_name: String,
    /// Missed calls the person has not seen yet, from the phone's call log.
    pub missed_calls: u32,
    /// Battery percent, or -1 when unknown.
    pub battery: i32,
    /// Whether the phone is charging.
    pub charging: bool,
    /// Stable SHA-256 certificate fingerprint pinned by the trust store.
    pub fingerprint: String,
    /// Short symmetric code for the pairing completed on this live link. Empty
    /// on a restored session because there is no fresh pairing timestamp.
    pub verification_key: String,
    /// The phone's currently-reported media, for the app's now-playing card.
    /// `media_player` is empty when nothing is playing; the rest is that
    /// player's state, and the `can_*` flags gate the transport buttons.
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
    /// Percent-encoded local file URL exposed to QML, empty until a requested
    /// cover has been received and verified.
    pub media_artwork_url: String,
    /// The IP the phone's session came from, empty when unknown (`address`).
    pub address: String,
    /// Peer-local art identifier and generated local path stay daemon-private.
    pub(crate) media_artwork_source: String,
    pub(crate) media_artwork_path: PathBuf,
}

impl DeviceEntry {
    pub fn connected(id: String, name: String, device_type: String, fingerprint: String) -> Self {
        Self {
            id,
            name,
            device_type,
            connected: true,
            mounted: false,
            paired: false,
            mount_path: String::new(),
            call_state: String::new(),
            call_number: String::new(),
            call_name: String::new(),
            missed_calls: 0,
            battery: -1,
            charging: false,
            fingerprint,
            verification_key: String::new(),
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
            media_artwork_source: String::new(),
            media_artwork_path: PathBuf::new(),
        }
    }

    /// The device as a `a{sv}` dict for the wire.
    fn to_dict(&self) -> HashMap<String, OwnedValue> {
        let fields = [
            ("id", Value::from(self.id.clone())),
            ("name", Value::from(self.name.clone())),
            ("type", Value::from(self.device_type.clone())),
            ("connected", Value::from(self.connected)),
            ("mounted", Value::from(self.mounted)),
            ("paired", Value::from(self.paired)),
            ("mountPath", Value::from(self.mount_path.clone())),
            ("callState", Value::from(self.call_state.clone())),
            ("callNumber", Value::from(self.call_number.clone())),
            ("callName", Value::from(self.call_name.clone())),
            ("missedCalls", Value::from(self.missed_calls)),
            ("battery", Value::from(self.battery)),
            ("charging", Value::from(self.charging)),
            ("fingerprint", Value::from(self.fingerprint.clone())),
            (
                "verificationKey",
                Value::from(self.verification_key.clone()),
            ),
            ("mediaPlayer", Value::from(self.media_player.clone())),
            ("mediaTitle", Value::from(self.media_title.clone())),
            ("mediaArtist", Value::from(self.media_artist.clone())),
            ("mediaAlbum", Value::from(self.media_album.clone())),
            (
                "mediaNowPlaying",
                Value::from(self.media_now_playing.clone()),
            ),
            ("mediaPlaying", Value::from(self.media_playing)),
            ("mediaCanPause", Value::from(self.media_can_pause)),
            ("mediaCanPlay", Value::from(self.media_can_play)),
            ("mediaCanNext", Value::from(self.media_can_next)),
            ("mediaCanPrevious", Value::from(self.media_can_previous)),
            ("mediaCanSeek", Value::from(self.media_can_seek)),
            ("mediaLength", Value::from(self.media_length)),
            ("mediaPosition", Value::from(self.media_position)),
            (
                "mediaArtworkUrl",
                Value::from(self.media_artwork_url.clone()),
            ),
            ("address", Value::from(self.address.clone())),
        ];
        fields
            .into_iter()
            .map(|(key, value)| {
                (
                    key.to_owned(),
                    OwnedValue::try_from(value).expect("a basic value always converts"),
                )
            })
            .collect()
    }
}

/// Replace the confirmed media snapshot. A changed cover identifier clears the
/// previous local URL immediately and returns its generated path for cleanup.
pub fn set_media(
    registry: &Registry,
    device_id: &str,
    state: Option<&PlayerState>,
) -> Option<PathBuf> {
    let mut registry = registry.lock_ok();
    let entry = registry.get_mut(device_id)?;
    let (next_player, next_artwork_source) = state
        .map(|state| (state.player.as_str(), state.album_art_url.as_str()))
        .unwrap_or_default();
    let stale_artwork =
        if entry.media_player != next_player || entry.media_artwork_source != next_artwork_source {
            entry.media_artwork_source = next_artwork_source.to_owned();
            entry.media_artwork_url.clear();
            (!entry.media_artwork_path.as_os_str().is_empty())
                .then(|| std::mem::take(&mut entry.media_artwork_path))
        } else {
            None
        };

    match state {
        Some(state) => {
            entry.media_player = state.player.clone();
            entry.media_title = state.title.clone();
            entry.media_artist = state.artist.clone();
            entry.media_album = state.album.clone();
            entry.media_now_playing = state.now_playing.clone();
            entry.media_playing = state.is_playing;
            entry.media_can_pause = state.can_pause;
            entry.media_can_play = state.can_play;
            entry.media_can_next = state.can_go_next;
            entry.media_can_previous = state.can_go_previous;
            entry.media_can_seek = state.can_seek;
            entry.media_length = state.length;
            entry.media_position = state.pos;
        }
        None => {
            entry.media_player.clear();
            entry.media_title.clear();
            entry.media_artist.clear();
            entry.media_album.clear();
            entry.media_now_playing.clear();
            entry.media_playing = false;
            entry.media_can_pause = false;
            entry.media_can_play = false;
            entry.media_can_next = false;
            entry.media_can_previous = false;
            entry.media_can_seek = false;
            entry.media_length = -1;
            entry.media_position = -1;
        }
    }
    stale_artwork
}

/// The connected devices, keyed by id and shared between the daemon (which
/// writes) and the served interface (which reads).
pub type Registry = Arc<Mutex<BTreeMap<String, DeviceEntry>>>;

/// How the served interface arms the own wire's pairing: the QR text for
/// one phone, valid for two minutes. Carried as a closure so this module
/// stays ignorant of the wire.
pub type OwnPairing = Arc<dyn Fn() -> String + Send + Sync>;

/// One connection-log entry — the app's answer to "why won't it connect".
#[derive(Clone, Debug)]
pub struct LogEntry {
    pub device: String,
    /// The line in the user's words (Spanish, this being a personal suite).
    pub message: String,
    /// A failure worth surfacing in red, versus an informational milestone.
    pub failure: bool,
    /// Millisecond wall-clock stamp for ordering.
    pub time_ms: i64,
}

impl LogEntry {
    fn to_dict(&self) -> HashMap<String, OwnedValue> {
        let fields = [
            ("device", Value::from(self.device.clone())),
            ("message", Value::from(self.message.clone())),
            ("failure", Value::from(self.failure)),
            ("time", Value::from(self.time_ms)),
        ];
        fields
            .into_iter()
            .map(|(key, value)| {
                (
                    key.to_owned(),
                    OwnedValue::try_from(value).expect("a basic value always converts"),
                )
            })
            .collect()
    }
}

/// The recent connection log, oldest first, capped so it never grows unbounded.
pub type Log = Arc<Mutex<VecDeque<LogEntry>>>;

/// Appends an entry, dropping the oldest past [`LOG_CAPACITY`].
pub fn push_log(log: &Log, entry: LogEntry) {
    let mut log = log.lock_ok();
    log.push_back(entry);
    while log.len() > LOG_CAPACITY {
        log.pop_front();
    }
}

/// A control action the app asks of a live session, delivered to the task
/// that holds it.
#[derive(Clone, Debug)]
pub enum Command {
    /// Ring the device (find-my-phone).
    Ring,
    /// Send this local file to the device.
    ///
    /// A `PathBuf`, not a `String`: a Linux filename is a byte string that is
    /// not required to be UTF-8, and the whole point of
    /// [`Devices::send_file_uri`] is that those bytes reach `serve_file`
    /// unaltered.
    SendFile(PathBuf),
    /// Send a text or an address, which the phone puts on its clipboard.
    SendText(String),
    /// Send a media transport verb ("PlayPause", "Next", "Previous") to the
    /// phone's active player.
    Media(MediaAction),
    /// Press a button of one of the phone's notifications (own wire).
    NotificationAction { key: String, action: u16 },
    /// Answer one of the phone's notifications inline (own wire).
    NotificationReply { key: String, text: String },
    /// Dismiss one of the phone's notifications (own wire).
    NotificationDismiss { key: String },
    /// Ask the phone for its conversation list (own wire).
    SmsList,
    /// Ask the phone for a page of one thread, older than `before_ms`.
    SmsThread { thread: u64, before_ms: Option<u64> },
    /// Send an SMS in a conversation (own wire).
    SmsSend { thread: u64, body: String },
    /// Do something about the phone's call (own wire).
    CallAction(magnetita_proto::phone::telephony::CallAction),
    /// Ask the phone for its call log again (own wire).
    CallLogRefresh,
    /// Dial a number checked by `valid_dial_number` (own wire).
    Dial(String),
    /// The missed-call count was reset: tell consumers (own wire).
    CallsSeen,
    /// The registered commands changed: publish the list again (own wire).
    CommandsChanged,
    /// The same phone opened a newer session: close this one and leave.
    Superseded,
}

/// The command `SendText` queues, or why its text is refused.
fn text_command(text: String) -> zbus::fdo::Result<Command> {
    if text.len() > bound::MAX_TEXT {
        return Err(zbus::fdo::Error::InvalidArgs(
            "el texto es demasiado largo".into(),
        ));
    }
    Ok(Command::SendText(text))
}

/// Why a URI handed to [`Devices::send_file_uri`] names no local file.
///
/// Each variant is a different mistake by the caller, distinguished so the
/// D-Bus refusal can say which rather than only that something was wrong.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FileUriError {
    /// Not a `file://` URI at all.
    NotFileScheme,
    /// A `file://` URI carrying an authority that is not this host.
    NotLocal,
    /// A `%` escape that is not two hexadecimal digits, an empty path, or a
    /// path that is not absolute.
    Malformed,
}

impl std::fmt::Display for FileUriError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Product copy: this reaches the caller as the D-Bus error message.
        formatter.write_str(match self {
            Self::NotFileScheme => "se esperaba un URI file://",
            Self::NotLocal => "el URI file:// apunta a otro equipo",
            Self::Malformed => "el URI file:// está mal formado",
        })
    }
}

/// The local path a percent-encoded `file://` URI names, decoded by bytes.
///
/// The inverse of the encoder Siderita's `dbus::path_to_uri` and the suite's
/// clipboard already use, and it adds no codec: the escapes are
/// [`celestina_core::percent`]'s, in its strict reading, because a malformed
/// escape here means the sender is not speaking this contract and guessing at
/// its intent is how a transfer reaches the wrong file.
fn path_for_file_uri(uri: &str) -> Result<PathBuf, FileUriError> {
    let rest = uri
        .strip_prefix("file://")
        .ok_or(FileUriError::NotFileScheme)?;
    let encoded = match rest.find('/') {
        // No authority: the path starts immediately.
        Some(0) => rest,
        // `file://localhost/...` is the same host spelled the long way.
        Some(index) if &rest[..index] == "localhost" => &rest[index..],
        Some(_) => return Err(FileUriError::NotLocal),
        None if rest.is_empty() => return Err(FileUriError::Malformed),
        None => return Err(FileUriError::NotLocal),
    };
    let bytes = percent::decode_strict(encoded).ok_or(FileUriError::Malformed)?;
    // A NUL cannot appear in a filename, and a path holding one would be
    // truncated by every syscall that received it.
    if bytes.is_empty() || bytes.contains(&0) {
        return Err(FileUriError::Malformed);
    }
    let path = percent::path_from_bytes(&bytes);
    if !path.is_absolute() {
        return Err(FileUriError::Malformed);
    }
    Ok(path)
}

/// The per-device command channels, keyed by device id. A link registers its
/// sender while it runs; the served interface looks one up to forward a request.
pub type Commands = Arc<Mutex<HashMap<String, std::sync::mpsc::SyncSender<Command>>>>;

pub fn command_channel() -> (
    std::sync::mpsc::SyncSender<Command>,
    std::sync::mpsc::Receiver<Command>,
) {
    std::sync::mpsc::sync_channel(COMMAND_QUEUE_CAPACITY)
}

/// The object served at [`OBJECT_PATH`].
pub struct Devices {
    registry: Registry,
    log: Log,
    commands: Commands,
    /// The pinned peers — for listing and forgetting from the Settings surface,
    /// including devices that are not currently connected.
    trust: Arc<Mutex<TrustStore>>,
    /// Pairing revocations are tombstones, not ordinary queued commands: they
    /// must win over an already-read `Paired` event.
    revocations: Arc<Revocations>,
    /// The per-plugin toggles the app reads and writes.
    settings: Arc<Mutex<Settings>>,
    /// Where those toggles persist.
    settings_path: PathBuf,
    /// The own wire's pairing window, armed by `StartPairing`.
    pairing: OwnPairing,
}

impl Devices {
    pub fn new(
        registry: Registry,
        log: Log,
        commands: Commands,
        trust: Arc<Mutex<TrustStore>>,
        revocations: Arc<Revocations>,
        settings: Arc<Mutex<Settings>>,
        settings_path: PathBuf,
    ) -> Devices {
        Devices {
            registry,
            log,
            commands,
            trust,
            revocations,
            settings,
            settings_path,
            pairing: Arc::new(String::new),
        }
    }

    /// Wires `StartPairing` to the own wire; without it the method returns
    /// an empty text, which the app reads as "no own wire".
    pub fn with_own_pairing(mut self, pairing: OwnPairing) -> Devices {
        self.pairing = pairing;
        self
    }

    /// Forwards a command to the device's link thread, if it is connected.
    /// A command for every connected device's queue, best effort.
    fn broadcast(&self, command: Command) {
        let senders: Vec<_> = self.commands.lock_ok().values().cloned().collect();
        for sender in senders {
            let _ = sender.try_send(command.clone());
        }
    }

    fn forward(&self, device_id: &str, command: Command) -> zbus::fdo::Result<()> {
        let sender = self
            .commands
            .lock_ok()
            .get(device_id)
            .cloned()
            .ok_or_else(|| zbus::fdo::Error::Failed("el dispositivo no está conectado".into()))?;
        sender.try_send(command).map_err(|error| {
            zbus::fdo::Error::Failed(match error {
                std::sync::mpsc::TrySendError::Full(_) => {
                    "la cola del dispositivo está ocupada; inténtalo de nuevo".to_owned()
                }
                std::sync::mpsc::TrySendError::Disconnected(_) => {
                    "el enlace se cerró antes de recibir la acción".to_owned()
                }
            })
        })
    }

    /// What a revocation needs, owned, so it can wait off the bus's executor.
    fn revoker(&self) -> Revoker {
        Revoker {
            registry: Arc::clone(&self.registry),
            trust: Arc::clone(&self.trust),
            revocations: Arc::clone(&self.revocations),
        }
    }

    /// `Forget` and `Unpair`: the trust write and the wait for the live
    /// session's acknowledgement (up to [`FORGET_ACK_TIMEOUT`]) run on a
    /// blocking thread, so every other `Devices1` and `Mirror1` call keeps
    /// being served meanwhile.
    async fn revoke(&self, device_id: String) -> zbus::fdo::Result<()> {
        let revoker = self.revoker();
        tokio::task::spawn_blocking(move || revoker.revoke(&device_id))
            .await
            .map_err(|e| zbus::fdo::Error::Failed(format!("the revocation did not finish: {e}")))?
    }
}

/// The registry, the pins and the barrier a revocation crosses.
struct Revoker {
    registry: Registry,
    trust: Arc<Mutex<TrustStore>>,
    revocations: Arc<Revocations>,
}

impl Revoker {
    /// Whether a device id is currently connected (has a live entry).
    fn is_connected(&self, device_id: &str) -> bool {
        self.registry
            .lock_ok()
            .get(device_id)
            .map(|entry| entry.connected)
            .unwrap_or(false)
    }

    /// Persist a local trust revocation, then wait until any live session has
    /// applied the same generation. The peer notification is best-effort; the
    /// durable local boundary does not depend on a healthy socket.
    fn revoke(&self, device_id: &str) -> zbus::fdo::Result<()> {
        let generation = self
            .revocations
            .request_if_and_apply(
                device_id,
                || self.is_connected(device_id) || self.trust.lock_ok().is_trusted(device_id),
                || self.trust.lock_ok().forget(device_id),
            )
            .map_err(|error| match error {
                RequestError::Generation(error) => {
                    zbus::fdo::Error::Failed(format!("no se pudo registrar la revocación: {error}"))
                }
                RequestError::Apply(error) => zbus::fdo::Error::IOError(error.to_string()),
            })?;
        let Some(generation) = generation else {
            return Ok(());
        };
        if !self.is_connected(device_id) {
            self.revocations
                .clear_if(device_id, || !self.is_connected(device_id));
            return Ok(());
        }
        if self
            .revocations
            .wait_applied(device_id, generation, FORGET_ACK_TIMEOUT)
        {
            return Ok(());
        }
        if !self.is_connected(device_id) {
            self.revocations
                .clear_if(device_id, || !self.is_connected(device_id));
            return Ok(());
        }
        Err(zbus::fdo::Error::Failed(
            "el enlace no aplicó Desvincular dentro del límite".to_owned(),
        ))
    }
}

#[zbus::interface(name = "org.celestina.Devices1")]
impl Devices {
    /// The connected devices, each a dict with keys `id`, `name`, `type`,
    /// `connected`, `mounted`, `paired`, `mountPath`, `battery`, `fingerprint`,
    /// `verificationKey`.
    fn list_devices(&self) -> Vec<HashMap<String, OwnedValue>> {
        self.registry
            .lock_ok()
            .values()
            .map(DeviceEntry::to_dict)
            .collect()
    }

    /// The recent connection log, oldest first — each a dict `device`, `message`,
    /// `failure`, `time`. Read on open; the `Event` signal marks new entries.
    fn recent_log(&self) -> Vec<HashMap<String, OwnedValue>> {
        self.log.lock_ok().iter().map(LogEntry::to_dict).collect()
    }

    /// Pairing on the own wire is by QR (`StartPairing`); this older entry
    /// point answers with that, so an app still offering it says why.
    fn request_pair(&self, device_id: String) -> zbus::fdo::Result<()> {
        Err(zbus::fdo::Error::NotSupported(format!(
            "{device_id}: pair by scanning the QR code from StartPairing"
        )))
    }

    /// Drop the pairing with the connected device (the app's "Desvincular").
    async fn unpair(&self, device_id: String) -> zbus::fdo::Result<()> {
        self.revoke(device_id).await
    }

    /// Ring the connected device (the app's "Sonar" — find-my-phone).
    fn ring(&self, device_id: String) -> zbus::fdo::Result<()> {
        self.forward(&device_id, Command::Ring)
    }

    /// Answer a phone notification inline, by the key the phone gave it.
    fn reply_notification(
        &self,
        device_id: String,
        key: String,
        text: String,
    ) -> zbus::fdo::Result<()> {
        self.forward(&device_id, Command::NotificationReply { key, text })
    }

    /// Press button `action` of a phone notification.
    fn notification_action(
        &self,
        device_id: String,
        key: String,
        action: u16,
    ) -> zbus::fdo::Result<()> {
        self.forward(&device_id, Command::NotificationAction { key, action })
    }

    /// Dismiss a phone notification on the phone.
    fn dismiss_notification(&self, device_id: String, key: String) -> zbus::fdo::Result<()> {
        self.forward(&device_id, Command::NotificationDismiss { key })
    }

    /// The phone's conversations as the daemon holds them, newest first,
    /// each `thread`, `label`, `addresses`, `snippet`, `timestamp`, `unread`.
    /// Only a read before the phone has sent any asks the phone for them
    /// (`Changed` follows); after that received messages keep the list
    /// current and `RefreshSms` asks again (MAG-12).
    fn sms_conversations(
        &self,
        device_id: String,
    ) -> zbus::fdo::Result<Vec<HashMap<String, OwnedValue>>> {
        let store = crate::link_wire::phone::store();
        if !store.with(&device_id, |book| book.conversations_held) {
            let _ = self.forward(&device_id, Command::SmsList);
        }
        Ok(store.conversations(&device_id))
    }

    /// Asks the phone for its conversation list again, as when the person
    /// opens the messages; the answer replaces the list and `Changed` follows.
    fn refresh_sms(&self, device_id: String) -> zbus::fdo::Result<()> {
        self.forward(&device_id, Command::SmsList)
    }

    /// One conversation's cached messages, oldest first, each `id`, `fromMe`,
    /// `address`, `name`, `body`, `timestamp`, `attachments`; asking fetches
    /// the newest page from the phone when none is held (`Changed` follows).
    fn sms_thread(
        &self,
        device_id: String,
        thread: u64,
    ) -> zbus::fdo::Result<Vec<HashMap<String, OwnedValue>>> {
        let held = crate::link_wire::phone::store().thread(&device_id, thread);
        if held.is_empty() {
            let _ = self.forward(
                &device_id,
                Command::SmsThread {
                    thread,
                    before_ms: None,
                },
            );
        }
        Ok(held)
    }

    /// Send `body` in conversation `thread` from the phone.
    fn sms_send(&self, device_id: String, thread: u64, body: String) -> zbus::fdo::Result<()> {
        if body.trim().is_empty() {
            return Err(zbus::fdo::Error::InvalidArgs(
                "el mensaje est\u{e1} vac\u{ed}o".into(),
            ));
        }
        self.forward(&device_id, Command::SmsSend { thread, body })
    }

    /// The phone's call log, newest first, each `number`, `name`, `kind`
    /// ("in", "out", "missed", "rejected"), `start` (ms), `duration` (s),
    /// `unseen`. A read before the phone has sent one asks for it (`Changed`
    /// follows); `RefreshCalls` asks again.
    fn call_log(&self, device_id: String) -> zbus::fdo::Result<Vec<HashMap<String, OwnedValue>>> {
        let store = crate::link_wire::phone::store();
        let ask = store.with(&device_id, |book| {
            !book.calls_held && !std::mem::replace(&mut book.calls_asked, true)
        });
        if ask {
            let _ = self.forward(&device_id, Command::CallLogRefresh);
        }
        Ok(store.call_log(&device_id))
    }

    /// Asks the phone for its call log again.
    fn refresh_calls(&self, device_id: String) -> zbus::fdo::Result<()> {
        self.forward(&device_id, Command::CallLogRefresh)
    }

    /// Dial `number` from the phone. A failure on the phone comes back as an
    /// `Event` whose message carries its reason.
    fn dial(&self, device_id: String, number: String) -> zbus::fdo::Result<()> {
        if !crate::link_wire::phone::valid_dial_number(&number) {
            return Err(zbus::fdo::Error::InvalidArgs("invalid number".into()));
        }
        self.forward(&device_id, Command::Dial(number.trim().to_owned()))
    }

    /// The person saw the missed calls: `missedCalls` goes to zero.
    fn mark_calls_seen(&self, device_id: String) {
        crate::link_wire::phone::store().with(&device_id, |book| book.mark_calls_seen());
        if let Some(entry) = self.registry.lock_ok().get_mut(&device_id) {
            entry.missed_calls = 0;
        }
        let _ = self.forward(&device_id, Command::CallsSeen);
    }

    /// The phone's contacts as the vCards it sent, bounded in number and size.
    fn contacts(&self, device_id: String) -> Vec<String> {
        crate::link_wire::phone::store().vcards(&device_id)
    }

    /// The registered commands: each `id`, `name`, `program`, `args`.
    fn list_commands(&self) -> Vec<HashMap<String, OwnedValue>> {
        crate::link_wire::commands::store()
            .list()
            .into_iter()
            .map(|r| {
                [
                    ("id", Value::from(r.id)),
                    ("name", Value::from(r.name)),
                    ("program", Value::from(r.program)),
                    ("args", Value::from(r.args)),
                ]
                .into_iter()
                .map(|(k, v)| {
                    (
                        k.to_owned(),
                        OwnedValue::try_from(v).expect("a basic value always converts"),
                    )
                })
                .collect()
            })
            .collect()
    }

    /// Adds (`id` 0) or replaces a registered command; returns its id and
    /// tells every phone.
    fn set_command(
        &self,
        id: u32,
        name: String,
        program: String,
        args: Vec<String>,
    ) -> zbus::fdo::Result<u32> {
        let id = crate::link_wire::commands::store()
            .set(id, &name, &program, args)
            .map_err(zbus::fdo::Error::InvalidArgs)?;
        self.broadcast(Command::CommandsChanged);
        Ok(id)
    }

    /// Removes a registered command and tells every phone.
    fn remove_command(&self, id: u32) -> zbus::fdo::Result<bool> {
        let removed = crate::link_wire::commands::store()
            .remove(id)
            .map_err(zbus::fdo::Error::Failed)?;
        self.broadcast(Command::CommandsChanged);
        Ok(removed)
    }

    /// "Mute", "Answer" or "HangUp" the phone's call.
    fn call_action(&self, device_id: String, action: String) -> zbus::fdo::Result<()> {
        let action = crate::link_wire::phone::call_action(&action)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("acci\u{f3}n desconocida".into()))?;
        self.forward(&device_id, Command::CallAction(action))
    }

    /// Send a local file to the connected device, named by a plain path.
    ///
    /// Kept for compatibility and unchanged: this is a published interface, and
    /// altering what its argument means would break any other caller. A `String`
    /// argument cannot carry a filename that is not valid UTF-8, so a caller
    /// that converted a path lossily names a file this daemon will not find.
    /// The byte-exact path is [`Self::send_file_uri`], and new callers use it.
    fn send_file(&self, device_id: String, path: String) -> zbus::fdo::Result<()> {
        self.forward(&device_id, Command::SendFile(PathBuf::from(path)))
    }

    /// Send a local file to the connected device, named by its percent-encoded
    /// `file://` URI — the byte-exact path, and the one a new caller uses.
    ///
    /// The spelling is the one the suite already speaks at every boundary where
    /// a path leaves a process: the document portal, the clipboard, and a drag
    /// payload. It is decoded by bytes, so a name that is not valid UTF-8
    /// arrives as the bytes on disk rather than with a U+FFFD where the byte
    /// was, which is a file that does not exist. `%23` and `%3F` are ordinary
    /// name characters here, not URI syntax, because the encoder that produced
    /// this escaped them for exactly that reason.
    ///
    /// A URI that is not a local `file://` one, or whose escapes are malformed,
    /// is refused with a typed reason rather than salvaged into some other
    /// path: a malformed URI did not come from a caller that knows this
    /// contract.
    fn send_file_uri(&self, device_id: String, uri: String) -> zbus::fdo::Result<()> {
        let path = path_for_file_uri(&uri)
            .map_err(|error| zbus::fdo::Error::InvalidArgs(error.to_string()))?;
        self.forward(&device_id, Command::SendFile(path))
    }

    /// Send `text` (an address, a snippet) to the connected device, which
    /// puts it on its clipboard. At most [`bound::MAX_TEXT`] bytes: the
    /// phone drops a longer one unread.
    fn send_text(&self, device_id: String, text: String) -> zbus::fdo::Result<()> {
        let command = text_command(text)?;
        self.forward(&device_id, command)
    }

    /// Drive the phone's media: `action` is "PlayPause", "Next" or "Previous"
    /// (the app's transport buttons on its now-playing card).
    fn media_action(&self, device_id: String, action: String) -> zbus::fdo::Result<()> {
        let action = MediaAction::parse(&action)
            .ok_or_else(|| zbus::fdo::Error::InvalidArgs("acción multimedia desconocida".into()))?;
        self.forward(&device_id, Command::Media(action))
    }

    /// The paired devices, each a dict `id`, `name`, `fingerprint`, `connected`
    /// — including devices remembered but not currently online. The Settings
    /// surface lists these so a pairing can be dropped even when the phone is off.
    fn list_paired(&self) -> Vec<HashMap<String, OwnedValue>> {
        let peers: Vec<_> = self.trust.lock_ok().peers().collect();
        peers
            .into_iter()
            .map(|peer| {
                let connected = self.revoker().is_connected(&peer.device_id);
                let fields = [
                    ("id", Value::from(peer.device_id)),
                    ("name", Value::from(peer.device_name)),
                    ("fingerprint", Value::from(peer.fingerprint)),
                    ("connected", Value::from(connected)),
                ];
                fields
                    .into_iter()
                    .map(|(key, value)| {
                        (
                            key.to_owned(),
                            OwnedValue::try_from(value).expect("a basic value always converts"),
                        )
                    })
                    .collect()
            })
            .collect()
    }

    /// Forget durably and wait for any live session to cross the same barrier.
    async fn forget(&self, device_id: String) -> zbus::fdo::Result<()> {
        self.revoke(device_id).await
    }

    /// Arms the own wire's pairing window and returns the text the QR must
    /// show; empty when the own wire is not running. One phone per call.
    fn start_pairing(&self) -> String {
        (self.pairing)()
    }

    /// The per-plugin toggles, as a `name → enabled` dict (the app's switches).
    fn plugin_settings(&self) -> HashMap<String, bool> {
        self.settings
            .lock_ok()
            .entries()
            .iter()
            .map(|(name, enabled)| ((*name).to_owned(), *enabled))
            .collect()
    }

    /// Enable or disable a plugin and persist. An unknown name is ignored.
    fn set_plugin(&self, plugin: String, enabled: bool) -> zbus::fdo::Result<()> {
        let mut settings = self.settings.lock_ok();
        match settings.update(&self.settings_path, &plugin, enabled) {
            Ok(true) => Ok(()),
            Ok(false) => Err(zbus::fdo::Error::InvalidArgs(format!(
                "unknown plugin {plugin}"
            ))),
            Err(error) => Err(zbus::fdo::Error::IOError(error.to_string())),
        }
    }
}

/// Start serving the daemon's two session-bus contracts under one name:
/// `org.celestina.Devices1`, the phone link, and `org.celestina.Mirror1`, the
/// wireless screen mirror. They are siblings rather than one interface because
/// mirroring rides on Android debugging, not KDE Connect, and the consumers of
/// the device contract have no use for it.
pub(crate) fn serve(
    devices: Devices,
    mirror: crate::mirror::Mirror,
) -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        // The daemon's own calls on this connection are the notification
        // server's (post, close, capabilities), made from the desktop
        // worker; a server that never answers must not hold that worker,
        // and with it the wire's stop: zbus sets no timeout of its own.
        .method_timeout(OUTGOING_CALL_TIMEOUT)
        .name(BUS_NAME)?
        .serve_at(
            crate::mirror::OBJECT_PATH,
            crate::mirror::MirrorInterface::new(mirror),
        )?
        .serve_at(OBJECT_PATH, devices)?
        .build()
}

#[cfg(test)]
mod tests {
    use super::{
        command_channel, path_for_file_uri, set_media, Command, DeviceEntry, FileUriError,
        Registry, COMMAND_QUEUE_CAPACITY,
    };
    use crate::lock::LockOk;
    use magnetita_core::PlayerState;
    use std::collections::BTreeMap;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;
    use std::sync::{Arc, Mutex};

    /// MAG-15: a `Forget` waiting for a session's acknowledgement does not
    /// hold the executor that serves every other call.
    #[test]
    fn forget_waits_without_holding_the_executor() {
        let registry = registry();
        let trust = Arc::new(Mutex::new(magnetita_net::TrustStore::in_memory()));
        let devices = super::Devices::new(
            Arc::clone(&registry),
            Arc::new(Mutex::new(Default::default())),
            Arc::new(Mutex::new(Default::default())),
            trust,
            Arc::new(crate::revocation::Revocations::new()),
            Arc::new(Mutex::new(crate::settings::Settings::default())),
            std::env::temp_dir().join("magnetita-forget-settings.json"),
        );
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        let started = std::time::Instant::now();
        let (forgot, other_call) = runtime.block_on(async {
            tokio::join!(
                async {
                    let result = devices.forget("phone".to_owned()).await;
                    (result, started.elapsed())
                },
                async {
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                    started.elapsed()
                }
            )
        });
        // Nobody acknowledges: the session stays connected in this test.
        assert!(forgot.0.is_err());
        assert!(forgot.1 >= super::FORGET_ACK_TIMEOUT);
        assert!(
            other_call < std::time::Duration::from_secs(1),
            "another call waited {other_call:?} behind the Forget"
        );
    }

    /// MAG-12: reading the conversations asks the phone only until it has
    /// sent its list; an explicit refresh asks again.
    #[test]
    fn only_the_first_read_or_a_refresh_asks_the_phone_for_its_conversations() {
        let commands: super::Commands = Arc::new(Mutex::new(Default::default()));
        let (sender, asked) = command_channel();
        let device = format!("sms-reader-{}", std::process::id());
        commands.lock_ok().insert(device.clone(), sender);
        let devices = super::Devices::new(
            registry(),
            Arc::new(Mutex::new(Default::default())),
            commands,
            Arc::new(Mutex::new(magnetita_net::TrustStore::in_memory())),
            Arc::new(crate::revocation::Revocations::new()),
            Arc::new(Mutex::new(crate::settings::Settings::default())),
            std::env::temp_dir().join("magnetita-sms-settings.json"),
        );
        let requests = || {
            std::iter::from_fn(|| asked.try_recv().ok())
                .filter(|c| matches!(c, Command::SmsList))
                .count()
        };
        devices.sms_conversations(device.clone()).unwrap();
        assert_eq!(requests(), 1, "nothing held: the phone is asked");
        crate::link_wire::phone::store().with(&device, |book| book.set_conversations(vec![]));
        for _ in 0..3 {
            devices.sms_conversations(device.clone()).unwrap();
        }
        assert_eq!(requests(), 0, "a held list is read, not fetched again");
        devices.refresh_sms(device.clone()).unwrap();
        assert_eq!(requests(), 1, "a refresh asks the phone");
        crate::link_wire::phone::store().forget_device(&device);
    }

    fn registry() -> Registry {
        let entry = DeviceEntry::connected(
            "phone".to_owned(),
            "Galaxy".to_owned(),
            "phone".to_owned(),
            "fingerprint".to_owned(),
        );
        Arc::new(Mutex::new(BTreeMap::from([("phone".to_owned(), entry)])))
    }

    fn state(artwork: &str) -> PlayerState {
        PlayerState {
            player: "YouTube".to_owned(),
            title: "Video".to_owned(),
            artist: "Canal".to_owned(),
            album: "Lista".to_owned(),
            album_art_url: artwork.to_owned(),
            is_playing: true,
            can_pause: true,
            can_play: true,
            can_seek: true,
            length: 120_000,
            pos: 30_000,
            ..PlayerState::default()
        }
    }

    /// The bytes a `SendFile` over a `String` cannot carry: the name the whole
    /// URI path exists for. A byte fixture, not text.
    fn non_utf8_path() -> PathBuf {
        PathBuf::from(OsStr::from_bytes(b"/home/u/na\xffme"))
    }

    #[test]
    fn a_file_uri_round_trips_to_the_bytes_on_disk() {
        // The spelling `celestina_core::percent::encode` produces, which is
        // what Siderita's `dbus::path_to_uri` hands over.
        assert_eq!(
            path_for_file_uri("file:///home/u/na%FFme"),
            Ok(non_utf8_path())
        );
        assert_eq!(
            path_for_file_uri("file:///home/u/mis%20fotos/a.txt"),
            Ok(PathBuf::from("/home/u/mis fotos/a.txt"))
        );
        // `#` and `?` are name characters here, not URI syntax: the encoder
        // escaped them precisely so the name would not be read as ending early.
        assert_eq!(
            path_for_file_uri("file:///home/u/informe%233.pdf"),
            Ok(PathBuf::from("/home/u/informe#3.pdf"))
        );
        // An empty authority and `localhost` both name this host.
        assert_eq!(
            path_for_file_uri("file://localhost/etc/hosts"),
            Ok(PathBuf::from("/etc/hosts"))
        );
    }

    #[test]
    fn a_uri_that_is_not_a_local_file_is_refused_with_its_reason() {
        assert_eq!(
            path_for_file_uri("http://example.com/x"),
            Err(FileUriError::NotFileScheme)
        );
        assert_eq!(
            path_for_file_uri("/home/u/plain"),
            Err(FileUriError::NotFileScheme)
        );
        assert_eq!(
            path_for_file_uri("file://otro-equipo/etc/hosts"),
            Err(FileUriError::NotLocal)
        );
        assert_eq!(
            path_for_file_uri("file://host"),
            Err(FileUriError::NotLocal)
        );
        // A malformed escape is refused rather than salvaged into some path.
        assert_eq!(
            path_for_file_uri("file:///home/u/bad%2"),
            Err(FileUriError::Malformed)
        );
        assert_eq!(
            path_for_file_uri("file:///home/u/bad%zz"),
            Err(FileUriError::Malformed)
        );
        assert_eq!(path_for_file_uri("file://"), Err(FileUriError::Malformed));
        assert_eq!(
            path_for_file_uri("file:///a%00b"),
            Err(FileUriError::Malformed)
        );
    }

    #[test]
    fn the_command_the_uri_becomes_carries_the_bytes_unaltered() {
        let path = path_for_file_uri("file:///home/u/na%FFme").expect("a local file URI");
        let command = Command::SendFile(path);
        let Command::SendFile(carried) = command else {
            unreachable!("the variant just constructed")
        };
        assert_eq!(carried, non_utf8_path());
        // What the old surface does with the same name, and why it is not the
        // byte-exact path: a `String` cannot hold the byte at all.
        assert_ne!(
            PathBuf::from(non_utf8_path().to_string_lossy().to_string()),
            non_utf8_path()
        );
    }

    #[test]
    fn media_snapshot_exposes_progress_and_backward_compatible_dict_keys() {
        let registry = registry();
        assert!(set_media(&registry, "phone", Some(&state("cover-a"))).is_none());
        let guard = registry.lock_ok();
        let entry = guard.get("phone").expect("fixture device exists");
        assert_eq!(entry.media_album, "Lista");
        assert_eq!(entry.media_length, 120_000);
        assert_eq!(entry.media_position, 30_000);
        assert!(entry.media_can_seek);
        assert!(entry.media_can_play);
        let dict = entry.to_dict();
        for key in [
            "mediaPlayer",
            "mediaArtworkUrl",
            "mediaLength",
            "mediaPosition",
            "mediaCanSeek",
            "mediaCanPlay",
            "mediaNowPlaying",
            "verificationKey",
        ] {
            assert!(dict.contains_key(key), "missing Devices1 key {key}");
        }
    }

    #[test]
    fn text_over_the_cap_is_refused() {
        let at_cap = "a".repeat(4096);
        assert!(matches!(
            super::text_command(at_cap.clone()),
            Ok(Command::SendText(text)) if text == at_cap
        ));
        assert!(matches!(
            super::text_command(at_cap + "a"),
            Err(zbus::fdo::Error::InvalidArgs(_))
        ));
        // The cap counts bytes, as the phone's decoder does.
        assert!(super::text_command("\u{f1}".repeat(2049)).is_err());
    }

    #[test]
    fn a_device_command_burst_has_a_hard_queue_bound() {
        let (commands, _receiver) = command_channel();
        for _ in 0..COMMAND_QUEUE_CAPACITY {
            commands.try_send(Command::Ring).unwrap();
        }
        assert!(matches!(
            commands.try_send(Command::Ring),
            Err(std::sync::mpsc::TrySendError::Full(_))
        ));
    }
}
