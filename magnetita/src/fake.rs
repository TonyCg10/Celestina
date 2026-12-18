//! The scripted phone `MAGNETITA_FAKE=1` shows: one connected phone with a
//! call ringing and media playing, twelve conversations, contacts and a call history, two paired devices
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
        CallKind, CallLogEntry, Conversation, Device, LogEntry, Message, MirrorSnapshot, Paired,
        RegisteredCommand, SettingsSnapshot,
    },
    lifecycle::Guard,
    messages::ContactIndex,
};

use crate::{
    copy,
    inbox::Clock,
    source::{Action, Source},
};

mod icons;

/// The `versionCode` the script reports for every app icon.
pub const ICON_VERSION: u64 = icons::VERSION;

/// The environment variable that selects the fakes (only `1` does).
pub const VARIABLE: &str = "MAGNETITA_FAKE";

/// `2` connects the tablet too (the send chooser's case); for nests.
pub const DEVICES_VARIABLE: &str = "MAGNETITA_FAKE_DEVICES";
/// `0` makes the scripted phone's adb unavailable; for nests.
pub const ADB_VARIABLE: &str = "MAGNETITA_FAKE_ADB";
/// A pair state word (`waiting`, `found`, `pairing`, `done`, `failed:<reason>`):
/// the adb pairing stays there instead of advancing; for nests.
pub const PAIR_VARIABLE: &str = "MAGNETITA_FAKE_PAIR";
/// Set: every send fails with its value; for nests.
pub const REFUSE_VARIABLE: &str = "MAGNETITA_FAKE_REFUSE_SENDS";

/// The phone's id in the script.
pub const PHONE_ID: &str = "fake-phone";

/// What the pairing window's QR carries in the script.
pub const PAIRING_URI: &str = "magnetita://pair?v=1&id=fake&fp=00&secret=11&addr=10.0.0.1:1760";

/// What the adb pairing's QR carries in the script.
pub const ADB_QR: &str = "WIFI:T:ADB;S:studio-fake;P:fakepass;;";

/// A number the scripted phone refuses to dial: the daemon takes the ask and
/// the log says why the phone did not.
pub const REFUSED_NUMBER: &str = "+34 900 000 000";

/// What `Dial` answers when the digits are too few, as the daemon does.
const INVALID_NUMBER: &str = "invalid number";

/// The daemon's log line when the phone refuses a dial, with its reason word.
const REFUSAL_LINE: &str = "dial-refused";

/// Small JPEGs of the board's three photo faces: gradients, 48 px.
const JAVI_PHOTO: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDABQODxIPDRQSEBIXFRQYHjIhHhwcHj0sLiQySUBMS0dARkVQWnNiUFVtVkVGZIhlbXd7gYKBTmCNl4x9lnN+gXz/2wBDARUXFx4aHjshITt8U0ZTfHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHz/wAARCAAwADADASIAAhEBAxEB/8QAGAABAQEBAQAAAAAAAAAAAAAAAAECAwT/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFwEBAQEBAAAAAAAAAAAAAAAAAgMEBf/EABURAQEAAAAAAAAAAAAAAAAAAAEA/9oADAMBAAIRAxEAPwD3II5YW8IgigSCIMmEguqCAEQiDJhIIgigSuqDKYRCIIoEoghhIL//2Q==";
const MATT_PHOTO: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDABQODxIPDRQSEBIXFRQYHjIhHhwcHj0sLiQySUBMS0dARkVQWnNiUFVtVkVGZIhlbXd7gYKBTmCNl4x9lnN+gXz/2wBDARUXFx4aHjshITt8U0ZTfHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHz/wAARCAAwADADASIAAhEBAxEB/8QAFwABAQEBAAAAAAAAAAAAAAAAAAECBP/EABQQAQAAAAAAAAAAAAAAAAAAAAD/xAAYAQEBAAMAAAAAAAAAAAAAAAACAAEEBf/EABURAQEAAAAAAAAAAAAAAAAAAAAB/9oADAMBAAIRAxEAPwDpQRuyOWAhyMiAUiaBBkQgFIhBDkTaAEiEEORAIcif/9k=";
const ANTONIO_PHOTO: &str = "/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDABQODxIPDRQSEBIXFRQYHjIhHhwcHj0sLiQySUBMS0dARkVQWnNiUFVtVkVGZIhlbXd7gYKBTmCNl4x9lnN+gXz/2wBDARUXFx4aHjshITt8U0ZTfHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHx8fHz/wAARCAAwADADASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAH/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/8QAFgEBAQEAAAAAAAAAAAAAAAAAAgMF/8QAFREBAQAAAAAAAAAAAAAAAAAAAQD/2gAMAwEAAhEDEQA/AIA01rRABYwAFitUA1lAAWKwEFY1AJZLAQVjAAWN/9k=";

/// The one connected phone, paired, with a call ringing and music playing.
pub fn phone() -> Device {
    Device {
        id: PHONE_ID.to_owned(),
        name: copy::fake::PHONE.to_owned(),
        device_type: "phone".to_owned(),
        connected: true,
        paired: true,
        battery: 69,
        address: copy::fake::ADDRESS.to_owned(),
        call_state: "ringing".to_owned(),
        call_name: copy::fake::CALLER.to_owned(),
        missed_calls: 1,
        media_player: copy::fake::PLAYER.to_owned(),
        media_title: copy::fake::MEDIA_TITLE.to_owned(),
        media_artist: copy::fake::MEDIA_ARTIST.to_owned(),
        media_album: copy::fake::MEDIA_ALBUM.to_owned(),
        media_playing: true,
        media_can_pause: true,
        media_can_next: true,
        media_can_previous: true,
        media_can_seek: true,
        media_length: 17_207_000,
        media_position: 16_277_000,
        ..Device::default()
    }
}

/// The twelve conversations of the approved board `Mensajes-2`, stamped
/// relative to now so each lands under its day: five of contacts, four codes
/// and three others.
pub fn conversations() -> Vec<Conversation> {
    conversations_at(Clock::system())
}

/// [`conversations`] against `clock`.
pub fn conversations_at(clock: Clock) -> Vec<Conversation> {
    let row =
        |thread: u64, label: &str, addresses: &[&str], snippet: &str, when: u64, unread: u32| {
            Conversation {
                thread,
                label: label.to_owned(),
                addresses: addresses.iter().map(|a| (*a).to_owned()).collect(),
                snippet: snippet.to_owned(),
                timestamp: when,
                unread,
            }
        };
    let group = format!("{}, {}", copy::fake::TIM, copy::fake::MATT);
    vec![
        row(
            1,
            copy::fake::JAVI,
            &["+14165550101"],
            copy::fake::JAVI_TEXT,
            clock.local_time(2, 18, 40),
            1,
        ),
        row(
            2,
            copy::fake::MATT,
            &["+14165550102"],
            copy::fake::MATT_TEXT,
            clock.local_time(2, 10, 30),
            1,
        ),
        row(
            3,
            &group,
            &["+14165550103", "+14165550102"],
            copy::fake::GROUP_TEXT,
            clock.local_time(20, 17, 5),
            0,
        ),
        row(
            4,
            copy::fake::ANTONIO,
            &["+14165550104"],
            copy::fake::ANTONIO_TEXT,
            clock.local_time(84, 12, 0),
            0,
        ),
        row(
            5,
            copy::fake::TIM,
            &["+14165550103"],
            copy::fake::TIM_TEXT,
            clock.local_time(86, 9, 30),
            0,
        ),
        row(
            6,
            copy::fake::MICHIGAN,
            &["+17345550142"],
            copy::fake::MICHIGAN_CODE_TEXT,
            clock.local_time(0, 10, 12),
            1,
        ),
        row(
            7,
            "Yahoo",
            &["Yahoo"],
            copy::fake::YAHOO_TEXT,
            clock.local_time(3, 9, 15),
            0,
        ),
        row(
            8,
            "Gusto",
            &["Gusto"],
            copy::fake::GUSTO_TEXT,
            clock.local_time(10, 8, 0),
            0,
        ),
        row(
            9,
            "Amazon",
            &["Amazon"],
            copy::fake::AMAZON_TEXT,
            clock.local_time(24, 20, 20),
            0,
        ),
        row(
            10,
            "+17345550199",
            &["+17345550199"],
            copy::fake::YELP_TEXT,
            clock.local_time(2, 14, 0),
            0,
        ),
        row(
            11,
            "+14378984557",
            &["+14378984557"],
            copy::fake::DISCUSS_TEXT,
            clock.local_time(133, 11, 0),
            0,
        ),
        row(
            12,
            "+33674725390",
            &["+33674725390"],
            copy::fake::FRENCH_TEXT,
            clock.local_time(162, 19, 0),
            0,
        ),
    ]
}

/// The phone's contacts as vCards: three with a photo, two without.
pub fn vcards() -> Vec<String> {
    let card = |name: &str, number: &str, photo: Option<&str>| {
        let photo = photo.map_or_else(String::new, |data| {
            format!("PHOTO;ENCODING=b;TYPE=JPEG:{data}\n")
        });
        format!("BEGIN:VCARD\nVERSION:3.0\nFN:{name}\nTEL;TYPE=CELL:{number}\n{photo}END:VCARD")
    };
    vec![
        card(copy::fake::JAVI, "+1 416 555 0101", Some(JAVI_PHOTO)),
        card(copy::fake::MATT, "+1 416 555 0102", Some(MATT_PHOTO)),
        card(copy::fake::TIM, "+1 416 555 0103", None),
        card(copy::fake::ANTONIO, "+1 416 555 0104", Some(ANTONIO_PHOTO)),
        card(copy::fake::MICHIGAN, "+1 734 555 0142", None),
    ]
}

/// The call history of the board `Llamadas`, newest first: a missed call,
/// two answered, one outgoing and a call to someone no contact.
pub fn call_log(clock: Clock) -> Vec<CallLogEntry> {
    let entry =
        |number: &str, name: &str, kind: CallKind, when: u64, duration: u32, unseen: bool| {
            CallLogEntry {
                number: number.to_owned(),
                name: name.to_owned(),
                kind,
                start: when,
                duration,
                unseen,
            }
        };
    vec![
        entry(
            "+14165550102",
            copy::fake::MATT,
            CallKind::Missed,
            clock.local_time(0, 15, 20),
            0,
            true,
        ),
        entry(
            "+14165550101",
            copy::fake::JAVI,
            CallKind::In,
            clock.local_time(0, 12, 4),
            240,
            false,
        ),
        entry(
            "+14378984557",
            "",
            CallKind::In,
            clock.local_time(1, 19, 41),
            80,
            false,
        ),
        entry(
            "+14165550104",
            copy::fake::ANTONIO,
            CallKind::Out,
            clock.local_time(1, 11, 2),
            720,
            false,
        ),
        entry(
            "+14165550103",
            copy::fake::TIM,
            CallKind::Out,
            clock.local_time(2, 14, 0),
            130,
            false,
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
        pair_state: "idle".to_owned(),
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
    /// Calls the person placed from the window, newest first.
    placed: Mutex<Vec<CallLogEntry>>,
    /// Log lines the script adds (a refused dial).
    extra_log: Mutex<Vec<LogEntry>>,
    /// The missed calls were marked seen.
    calls_seen: AtomicBool,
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
    /// The adb pairing's state word and how many reads showed it.
    pair: Mutex<(String, u32)>,
    /// The adb pairing stays at this state while set.
    pair_hold: Mutex<Option<String>>,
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
        if let Ok(state) = std::env::var(PAIR_VARIABLE) {
            fake.hold_pair(Some(&state));
        }
        if let Ok(reason) = std::env::var(REFUSE_VARIABLE) {
            fake.refuse_sends(Some(&reason));
        }
        fake
    }

    /// The adb pairing stays at `state` (or advances by itself again).
    pub fn hold_pair(&self, state: Option<&str>) {
        *lock(&self.pair_hold) = state.map(str::to_owned);
        if let Some(state) = state {
            *lock(&self.pair) = (state.to_owned(), 0);
        }
    }

    /// The adb pairing's state as a read shows it; unheld, `waiting` becomes
    /// `found`, then `pairing`, then `done` two reads apart.
    fn pair_state(&self) -> String {
        let mut pair = lock(&self.pair);
        if pair.0.is_empty() {
            pair.0 = "idle".to_owned();
        }
        let next = match pair.0.as_str() {
            "waiting" => "found",
            "found" => "pairing",
            "pairing" => "done",
            _ => return pair.0.clone(),
        };
        if lock(&self.pair_hold).is_none() {
            pair.1 += 1;
            if pair.1 >= 2 {
                *pair = (next.to_owned(), 0);
            }
        }
        pair.0.clone()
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
        self.up(|| {
            let mut devices = lock(&self.devices).clone();
            if self.calls_seen.load(Ordering::Acquire) {
                for device in &mut devices {
                    device.missed_calls = 0;
                }
            }
            devices
        })
    }

    fn log(&self) -> Result<Vec<LogEntry>, String> {
        self.up(|| {
            let mut log = vec![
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
            ];
            log.extend(lock(&self.extra_log).iter().cloned());
            log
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

    fn calls(&self, _device: &str) -> Result<Vec<CallLogEntry>, String> {
        self.up(|| {
            let seen = self.calls_seen.load(Ordering::Acquire);
            let mut calls = lock(&self.placed).clone();
            calls.extend(call_log(Clock::system()));
            for call in &mut calls {
                call.unseen &= !seen;
            }
            calls.sort_by_key(|call| std::cmp::Reverse(call.start));
            calls
        })
    }

    fn contacts(&self, _device: &str) -> Result<ContactIndex, String> {
        self.up(|| ContactIndex::from_vcards(&vcards()))
    }

    fn thread(&self, _device: &str, thread: u64) -> Result<Vec<Message>, String> {
        self.up(|| {
            let opening = conversations().into_iter().find(|c| c.thread == thread);
            let mut messages = vec![
                Message {
                    from_me: false,
                    name: opening
                        .as_ref()
                        .map(|c| c.label.clone())
                        .unwrap_or_default(),
                    body: opening.map(|c| c.snippet).unwrap_or_default(),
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
            pair_state: self.pair_state(),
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

    fn app_icons(
        &self,
        known: &HashMap<String, u64>,
    ) -> Result<Vec<magnetita_client::devices::AppIconBytes>, String> {
        self.up(|| ())?;
        Ok(known
            .iter()
            .filter(|(_, version)| **version != icons::VERSION)
            .filter_map(|(package, _)| {
                Some((package.clone(), icons::VERSION, icons::png_of(package)?))
            })
            .collect())
    }

    fn start_pairing(&self) -> Result<String, String> {
        self.up(|| PAIRING_URI.to_owned())
    }

    fn mirror_pair_qr(&self) -> Result<String, String> {
        self.up(|| {
            if lock(&self.pair_hold).is_none() {
                *lock(&self.pair) = ("waiting".to_owned(), 0);
            }
            ADB_QR.to_owned()
        })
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
            Action::MirrorPair(code) if lock(&self.pair_hold).is_none() => {
                let state = if code == "000000" {
                    "failed:pair-rejected"
                } else {
                    "done"
                };
                *lock(&self.pair) = (state.to_owned(), 0);
            }
            Action::MirrorPairQrCancel if lock(&self.pair_hold).is_none() => {
                *lock(&self.pair) = ("idle".to_owned(), 0);
            }
            Action::MirrorOption(key, value) => {
                lock(&self.mirror).options.insert(key, value);
            }
            Action::SmsSend { thread, body, .. } => lock(&self.sent).push((thread, body)),
            // The daemon emits `Changed` when the count drops; so does the fake.
            Action::MarkCallsSeen(_) => {
                self.calls_seen.store(true, Ordering::Release);
                if let Some(wake) = lock(&self.wake).as_ref() {
                    wake();
                }
            }
            Action::Dial { number, .. } => {
                let digits: String = number.chars().filter(char::is_ascii_digit).collect();
                if digits.len() < 3 {
                    return Err(INVALID_NUMBER.to_owned());
                }
                let refused: String = REFUSED_NUMBER
                    .chars()
                    .filter(char::is_ascii_digit)
                    .collect();
                if digits == refused {
                    lock(&self.extra_log).push(LogEntry {
                        device: copy::fake::PHONE.to_owned(),
                        message: format!("{}{REFUSAL_LINE}", copy::calls::DIAL_LOG_PREFIX),
                        failure: true,
                        time_ms: chrono::Utc::now().timestamp_millis(),
                    });
                }
            }
            Action::Call(_, verb) if verb == "HangUp" => {
                lock(&self.placed).insert(
                    0,
                    CallLogEntry {
                        number: String::new(),
                        name: String::new(),
                        kind: CallKind::Out,
                        start: u64::try_from(chrono::Utc::now().timestamp_millis()).unwrap_or(0),
                        duration: 0,
                        unseen: false,
                    },
                );
            }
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
