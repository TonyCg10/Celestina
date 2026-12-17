//! The scripted phone `MAGNETITA_FAKE=1` shows: one connected phone with a
//! call ringing and media playing, three conversations, two paired devices
//! and two commands. It never touches the bus; every ask is recorded and
//! changes only the script's own state, which a later read confirms.

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, PoisonError,
    },
    time::Duration,
};

use magnetita_client::{
    controller::PLUGINS,
    devices::{
        Conversation, Device, LogEntry, Message, MirrorSnapshot, Paired, RegisteredCommand,
        SettingsSnapshot,
    },
    lifecycle::Guard,
};

use crate::{
    copy,
    inbox::Clock,
    source::{Action, Source},
};

/// The environment variable that selects the fakes (only `1` does).
pub const VARIABLE: &str = "MAGNETITA_FAKE";

/// `2` connects the tablet too (the send chooser's case); for nests.
pub const DEVICES_VARIABLE: &str = "MAGNETITA_FAKE_DEVICES";
/// `0` makes the scripted phone's adb unavailable; for nests.
pub const ADB_VARIABLE: &str = "MAGNETITA_FAKE_ADB";
/// Set: every send fails with its value; for nests.
pub const REFUSE_VARIABLE: &str = "MAGNETITA_FAKE_REFUSE_SENDS";

/// The phone's id in the script.
pub const PHONE_ID: &str = "fake-phone";

/// What the pairing window's QR carries in the script.
pub const PAIRING_URI: &str = "magnetita://pair?v=1&id=fake&fp=00&secret=11&addr=10.0.0.1:1760";

/// The one connected phone, paired, with a call ringing and music playing.
pub fn phone() -> Device {
    Device {
        id: PHONE_ID.to_owned(),
        name: copy::fake::PHONE.to_owned(),
        device_type: "phone".to_owned(),
        connected: true,
        paired: true,
        battery: 72,
        call_state: "ringing".to_owned(),
        call_name: copy::fake::CALLER.to_owned(),
        media_player: "Music".to_owned(),
        media_title: copy::fake::MEDIA_TITLE.to_owned(),
        media_artist: copy::fake::MEDIA_ARTIST.to_owned(),
        media_album: copy::fake::MEDIA_ALBUM.to_owned(),
        media_playing: true,
        media_can_pause: true,
        media_can_next: true,
        media_can_previous: true,
        media_can_seek: true,
        media_length: 215_000,
        media_position: 64_000,
        ..Device::default()
    }
}

/// The ten conversations of the approved board, stamped relative to now so
/// each lands under its day.
pub fn conversations() -> Vec<Conversation> {
    conversations_at(Clock::system())
}

/// [`conversations`] against `clock`.
pub fn conversations_at(clock: Clock) -> Vec<Conversation> {
    let row = |thread: u64, label: &str, address: &str, snippet: &str, when: u64, unread: u32| {
        Conversation {
            thread,
            label: label.to_owned(),
            addresses: vec![address.to_owned()],
            snippet: snippet.to_owned(),
            timestamp: when,
            unread,
        }
    };
    vec![
        row(
            1,
            copy::fake::MARTA,
            "+34600111222",
            copy::fake::DINNER,
            clock.local_time(0, 10, 44),
            2,
        ),
        row(
            2,
            copy::fake::GROUP,
            "+34600222333",
            copy::fake::GROUP_TEXT,
            clock.local_time(1, 21, 5),
            0,
        ),
        row(
            3,
            copy::fake::DAD,
            "+34600333444",
            copy::fake::DAD_TEXT,
            clock.local_time(2, 18, 20),
            0,
        ),
        row(
            4,
            copy::fake::NUMBER,
            "+34612483107",
            copy::fake::NUMBER_TEXT,
            clock.local_time(3, 12, 0),
            0,
        ),
        row(
            5,
            copy::fake::JAVIER,
            "+34600444555",
            copy::fake::JAVIER_TEXT,
            clock.local_time(10, 17, 30),
            0,
        ),
        row(
            6,
            "BBVA",
            "BBVA",
            copy::fake::BBVA_TEXT,
            clock.local_time(0, 10, 12),
            1,
        ),
        row(
            7,
            "Correos",
            "Correos",
            copy::fake::CORREOS_TEXT,
            clock.local_time(0, 9, 30),
            0,
        ),
        row(
            8,
            "Vodafone",
            "Vodafone",
            copy::fake::VODAFONE_TEXT,
            clock.local_time(1, 11, 0),
            0,
        ),
        row(
            9,
            "22374",
            "22374",
            copy::fake::CODE_TEXT,
            clock.local_time(4, 16, 45),
            0,
        ),
        row(
            10,
            "CitaPrevia",
            "CitaPrevia",
            copy::fake::APPOINTMENT_TEXT,
            clock.local_time(6, 9, 15),
            0,
        ),
    ]
}

/// The tablet, connected: only [`DEVICES_VARIABLE`] lists it.
pub fn tablet() -> Device {
    Device {
        id: "fake-tablet".to_owned(),
        name: copy::fake::TABLET.to_owned(),
        device_type: "tablet".to_owned(),
        connected: true,
        paired: true,
        ..Device::default()
    }
}

/// Two paired devices, the phone and one that is away.
pub fn paired() -> Vec<Paired> {
    vec![
        Paired {
            id: PHONE_ID.to_owned(),
            name: copy::fake::PHONE.to_owned(),
            fingerprint: "3A:7F:C2:91:0B:D4".to_owned(),
            connected: true,
        },
        Paired {
            id: "fake-tablet".to_owned(),
            name: copy::fake::TABLET.to_owned(),
            fingerprint: String::new(),
            connected: false,
        },
    ]
}

/// Two commands the phone may run.
pub fn commands() -> Vec<RegisteredCommand> {
    vec![
        RegisteredCommand {
            id: 1,
            name: copy::fake::LOCK.to_owned(),
            program: "loginctl".to_owned(),
            args: vec!["lock-session".to_owned()],
        },
        RegisteredCommand {
            id: 2,
            name: copy::fake::MUTE.to_owned(),
            program: "wpctl".to_owned(),
            args: vec![
                "set-mute".to_owned(),
                "@DEFAULT_AUDIO_SINK@".to_owned(),
                "1".to_owned(),
            ],
        },
    ]
}

/// The mirror before anyone starts it.
pub fn mirror_idle() -> MirrorSnapshot {
    MirrorSnapshot {
        state: "available".to_owned(),
        can_pair: false,
        reason: String::new(),
        options: HashMap::from([
            ("audio".to_owned(), "phone".to_owned()),
            ("screenOff".to_owned(), "false".to_owned()),
        ]),
        adb_ready: true,
        link_reason: String::new(),
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

type Wake = Box<dyn Fn() + Send>;

/// The scripted daemon. Its state starts as the script above; an ask changes
/// it as the real daemon would, and a read shows the change.
#[derive(Default)]
pub struct FakeSource {
    devices: Mutex<Vec<Device>>,
    paired: Mutex<Vec<Paired>>,
    commands: Mutex<Vec<RegisteredCommand>>,
    plugins: Mutex<HashMap<String, bool>>,
    mirror: Mutex<MirrorSnapshot>,
    sent: Mutex<Vec<(u64, String)>>,
    calls: Mutex<Vec<Action>>,
    down: AtomicBool,
    /// The phone's adb does not answer while set.
    no_adb: AtomicBool,
    /// The app list fails with this word while set.
    apps_error: Mutex<Option<String>>,
    /// Every mirror start from a source fails with this word while set.
    start_error: Mutex<Option<String>>,
    /// Starts from a source are accepted, then the link fails with this word.
    link_error: Mutex<Option<String>>,
    /// Sends fail with this answer while set.
    refuse_sends: Mutex<Option<String>>,
    wake: Mutex<Option<Wake>>,
}

impl FakeSource {
    pub fn new() -> FakeSource {
        FakeSource {
            devices: Mutex::new(vec![phone()]),
            paired: Mutex::new(paired()),
            commands: Mutex::new(commands()),
            plugins: Mutex::new(
                PLUGINS
                    .iter()
                    .map(|(key, _)| ((*key).to_owned(), true))
                    .collect(),
            ),
            mirror: Mutex::new(mirror_idle()),
            ..FakeSource::default()
        }
    }

    /// [`FakeSource::new`] as [`DEVICES_VARIABLE`] and [`REFUSE_VARIABLE`]
    /// change it.
    pub fn from_env() -> FakeSource {
        let fake = FakeSource::new();
        if std::env::var(DEVICES_VARIABLE).as_deref() == Ok("2") {
            fake.set_devices(vec![phone(), tablet()]);
        }
        if std::env::var(ADB_VARIABLE).as_deref() == Ok("0") {
            fake.set_adb(false);
        }
        if let Ok(reason) = std::env::var(REFUSE_VARIABLE) {
            fake.refuse_sends(Some(&reason));
        }
        fake
    }

    /// Every ask so far, in order.
    pub fn calls(&self) -> Vec<Action> {
        lock(&self.calls).clone()
    }

    /// The service goes away (every read fails) or comes back; the watcher
    /// says so, as the daemon's name leaving the bus would.
    pub fn set_down(&self, down: bool) {
        self.down.store(down, Ordering::Release);
        if let Some(wake) = lock(&self.wake).as_ref() {
            wake();
        }
    }

    /// Replaces the devices the daemon reports.
    pub fn set_devices(&self, devices: Vec<Device>) {
        *lock(&self.devices) = devices;
    }

    /// The phone's adb answers or not.
    pub fn set_adb(&self, ready: bool) {
        self.no_adb.store(!ready, Ordering::Release);
    }

    /// The app list fails with `word` from now on, or works again with none.
    pub fn fail_apps(&self, word: Option<&str>) {
        *lock(&self.apps_error) = word.map(str::to_owned);
    }

    /// Starting a mirror from a source fails with `word`, or works with none.
    pub fn fail_starts(&self, word: Option<&str>) {
        *lock(&self.start_error) = word.map(str::to_owned);
    }

    /// Starts from a source are accepted and the link then fails with
    /// `word`, as the daemon's adb server does; none to stream again.
    pub fn fail_links(&self, word: Option<&str>) {
        *lock(&self.link_error) = word.map(str::to_owned);
    }

    /// Sends fail with `reason` from now on, or work again with none.
    pub fn refuse_sends(&self, reason: Option<&str>) {
        *lock(&self.refuse_sends) = reason.map(str::to_owned);
    }

    fn up<T>(&self, value: impl FnOnce() -> T) -> Result<T, String> {
        if self.down.load(Ordering::Acquire) {
            Err("service down".to_owned())
        } else {
            Ok(value())
        }
    }
}

impl Source for FakeSource {
    fn devices(&self) -> Result<Vec<Device>, String> {
        self.up(|| lock(&self.devices).clone())
    }

    fn log(&self) -> Result<Vec<LogEntry>, String> {
        self.up(|| {
            vec![
                LogEntry {
                    device: copy::fake::PHONE.to_owned(),
                    message: copy::fake::CONNECTED.to_owned(),
                    failure: false,
                    time_ms: Clock::system().local_time(0, 9, 41) as i64,
                },
                LogEntry {
                    device: copy::fake::PHONE.to_owned(),
                    message: copy::fake::SEND_FAILED.to_owned(),
                    failure: true,
                    time_ms: Clock::system().local_time(0, 9, 43) as i64,
                },
            ]
        })
    }

    fn settings(&self) -> Result<SettingsSnapshot, String> {
        self.up(|| SettingsSnapshot {
            paired: lock(&self.paired).clone(),
            plugins: lock(&self.plugins).clone(),
        })
    }

    fn commands(&self) -> Result<Vec<RegisteredCommand>, String> {
        self.up(|| lock(&self.commands).clone())
    }

    fn conversations(&self, _device: &str) -> Result<Vec<Conversation>, String> {
        self.up(conversations)
    }

    fn thread(&self, _device: &str, thread: u64) -> Result<Vec<Message>, String> {
        self.up(|| {
            let mut messages = vec![
                Message {
                    from_me: false,
                    name: copy::fake::MARTA.to_owned(),
                    body: copy::fake::DINNER.to_owned(),
                    timestamp: 1_765_000_000_000,
                },
                Message {
                    from_me: true,
                    name: String::new(),
                    body: copy::fake::REPLY.to_owned(),
                    timestamp: 1_765_000_030_000,
                },
            ];
            messages.extend(
                lock(&self.sent)
                    .iter()
                    .filter(|(sent_to, _)| *sent_to == thread)
                    .map(|(_, body)| Message {
                        from_me: true,
                        name: String::new(),
                        body: body.clone(),
                        timestamp: 1_765_000_090_000,
                    }),
            );
            messages
        })
    }

    fn mirror(&self) -> Result<MirrorSnapshot, String> {
        self.up(|| MirrorSnapshot {
            adb_ready: !self.no_adb.load(Ordering::Acquire),
            ..lock(&self.mirror).clone()
        })
    }

    fn apps(&self) -> Result<Vec<(String, String)>, String> {
        self.up(|| ())?;
        if let Some(word) = lock(&self.apps_error).clone() {
            return Err(word);
        }
        Ok(copy::fake::APPS
            .iter()
            .map(|(label, package)| ((*label).to_owned(), (*package).to_owned()))
            .collect())
    }

    fn start_pairing(&self) -> Result<String, String> {
        self.up(|| PAIRING_URI.to_owned())
    }

    fn act(&self, action: Action) -> Result<(), String> {
        lock(&self.calls).push(action.clone());
        if matches!(action, Action::SendFiles { .. }) {
            if let Some(reason) = lock(&self.refuse_sends).clone() {
                return Err(reason);
            }
        }
        if matches!(action, Action::MirrorStartFrom { .. }) {
            if let Some(word) = lock(&self.start_error).clone() {
                return Err(word);
            }
        }
        match action {
            Action::Unpair(id) => {
                for device in lock(&self.devices).iter_mut().filter(|d| d.id == id) {
                    device.paired = false;
                }
            }
            Action::Forget(id) => lock(&self.paired).retain(|paired| paired.id != id),
            Action::SetPlugin(plugin, on) => {
                lock(&self.plugins).insert(plugin, on);
            }
            Action::MirrorStartFrom { .. } if lock(&self.link_error).is_some() => {
                let word = lock(&self.link_error).clone().unwrap_or_default();
                let mut mirror = lock(&self.mirror);
                mirror.state = "available".to_owned();
                mirror.link_reason = word;
            }
            Action::MirrorStart | Action::MirrorStartFrom { .. } => {
                let mut mirror = lock(&self.mirror);
                mirror.state = "mirroring".to_owned();
                mirror.link_reason.clear();
            }
            Action::MirrorStop => lock(&self.mirror).state = "available".to_owned(),
            Action::MirrorOption(key, value) => {
                lock(&self.mirror).options.insert(key, value);
            }
            Action::SmsSend { thread, body, .. } => lock(&self.sent).push((thread, body)),
            Action::SetCommand {
                id,
                name,
                program,
                args,
            } => {
                let mut commands = lock(&self.commands);
                let entry = RegisteredCommand {
                    id: if id == 0 {
                        commands.iter().map(|c| c.id).max().unwrap_or(0) + 1
                    } else {
                        id
                    },
                    name,
                    program,
                    args,
                };
                match commands.iter_mut().find(|c| c.id == entry.id) {
                    Some(held) => *held = entry,
                    None => commands.push(entry),
                }
            }
            Action::RemoveCommand(id) => lock(&self.commands).retain(|c| c.id != id),
            _ => {}
        }
        Ok(())
    }

    fn watch(&self, guard: Guard, on_change: Box<dyn Fn() + Send>) -> Result<(), String> {
        *lock(&self.wake) = Some(on_change);
        while guard.open() {
            std::thread::sleep(Duration::from_millis(50));
        }
        *lock(&self.wake) = None;
        Ok(())
    }
}
