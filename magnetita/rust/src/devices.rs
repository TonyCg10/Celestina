//! Dispositivos: the call banner, a card per device, the mirror's menu and
//! pairing row, media, activity, the pairing dialog and file drops.

use std::{path::PathBuf, time::Duration};

use celestina_app::{MenuItem, MenuItemKind, UiEvent, View, ViewCx};
use celestina_ui::{FieldId, Key};
use magnetita_client::{
    devices::{Device, LogEntry, MirrorSnapshot},
    pairing as qr_text, projection,
    send::{self, Dropped},
};
use magnetita_core::MediaAction;

use crate::{
    app::{Message, Workers},
    copy,
    pairing::Pairing,
    section::{Cx, Page, PageMessage},
    source::{Action, Link},
};

mod view;

pub use view::clock;

/// How long a drop's outcome stays under the cards.
const NOTICE_FOR: Duration = Duration::from_secs(4);
/// How often the mirror is asked again while the page is open: the daemon
/// publishes no signal for it.
const MIRROR_POLL: Duration = Duration::from_secs(2);
/// The pairing code is six digits.
const CODE_DIGITS: usize = 6;
/// The field of the Wi-Fi mirror's pairing code.
pub const CODE_FIELD: FieldId = FieldId(0x7001);

/// What a worker of this page answers.
#[derive(Debug)]
pub enum Msg {
    Mirror(Result<MirrorSnapshot, String>),
    Log(Result<Vec<LogEntry>, String>),
    /// An ask finished: read what it changed.
    Acted(Result<(), String>),
    /// The pairing window opened with this URI, or could not.
    Pairing(Result<String, String>),
    /// One second of the pairing window numbered so passed.
    Second(u64),
    /// A drop's send finished.
    Dropped(DropDone),
    /// The drop notice numbered so ran out.
    NoticeExpired(u64),
    /// Time to ask the mirror again.
    Poll,
}

/// What a drop's send came to.
#[derive(Debug, PartialEq, Eq)]
pub struct DropDone {
    pub error: Option<String>,
    pub ignored: usize,
}

fn wrap(msg: Msg) -> Message {
    Message::Page(PageMessage::Devices(msg))
}

/// The keys of the page's nodes.
pub mod keys {
    use celestina_ui::Key;

    pub fn pair_phone() -> Key {
        Key::named("magnetita-pair-phone")
    }
    pub fn pair_phone_empty() -> Key {
        Key::named("magnetita-pair-phone-empty")
    }
    pub fn call_mute() -> Key {
        Key::named("magnetita-call-mute")
    }
    pub fn call_answer() -> Key {
        Key::named("magnetita-call-answer")
    }
    pub fn call_hang_up() -> Key {
        Key::named("magnetita-call-hang-up")
    }
    pub fn card(index: usize) -> Key {
        Key::indexed("magnetita-card", index as u64)
    }
    pub fn files(index: usize) -> Key {
        Key::indexed("magnetita-card-files", index as u64)
    }
    pub fn pair_device(index: usize) -> Key {
        Key::indexed("magnetita-card-key", index as u64)
    }
    pub fn ring(index: usize) -> Key {
        Key::indexed("magnetita-card-ring", index as u64)
    }
    pub fn unpair(index: usize) -> Key {
        Key::indexed("magnetita-card-unpair", index as u64)
    }
    pub fn mirror(index: usize) -> Key {
        Key::indexed("magnetita-card-mirror", index as u64)
    }
    pub fn mirror_menu(index: usize) -> Key {
        Key::indexed("magnetita-card-mirror-menu", index as u64)
    }
    pub fn code() -> Key {
        Key::named("magnetita-mirror-code")
    }
    pub fn code_pair() -> Key {
        Key::named("magnetita-mirror-code-pair")
    }
    pub fn previous() -> Key {
        Key::named("magnetita-media-previous")
    }
    pub fn play_pause() -> Key {
        Key::named("magnetita-media-play-pause")
    }
    pub fn next() -> Key {
        Key::named("magnetita-media-next")
    }
    pub fn pairing_close() -> Key {
        Key::named("magnetita-pairing-close")
    }
    pub fn pairing_again() -> Key {
        Key::named("magnetita-pairing-again")
    }
    pub fn notice() -> Key {
        Key::named("magnetita-drop-notice")
    }
}

/// The page of Dispositivos.
pub struct DevicesPage {
    workers: Workers,
    link: Link,
    /// The mirror as the daemon last said; none while it cannot be read.
    mirror: Option<MirrorSnapshot>,
    /// The connection log; none while it cannot be read.
    log: Option<Vec<LogEntry>>,
    pairing: Option<Pairing>,
    /// The actions of the open mirror menu, by item index.
    menu: Vec<Option<Action>>,
    /// A drop is being sent.
    sending: bool,
    /// The card a file drag is over.
    hover: Option<usize>,
    notice: Option<(u64, String)>,
    notices: u64,
    mirror_open: Option<String>,
    /// The page is in front: the mirror is polled only then.
    visible: bool,
    /// A poll is scheduled.
    polling: bool,
    /// The number of the last pairing window opened; ticks of older ones
    /// are dropped.
    windows: u64,
}

impl DevicesPage {
    pub fn new(workers: Workers) -> DevicesPage {
        DevicesPage {
            workers,
            link: Link::Waiting,
            mirror: None,
            log: None,
            pairing: None,
            menu: Vec::new(),
            sending: false,
            hover: None,
            notice: None,
            notices: 0,
            mirror_open: None,
            visible: false,
            polling: false,
            windows: 0,
        }
    }

    /// The devices the daemon reported.
    pub fn devices(&self) -> &[Device] {
        match &self.link {
            Link::Up(devices) => devices,
            _ => &[],
        }
    }

    /// The pairing dialog, while it is open.
    pub fn pairing(&self) -> Option<&Pairing> {
        self.pairing.as_ref()
    }

    /// The line under the cards, if any.
    pub fn notice(&self) -> Option<&str> {
        match &self.notice {
            Some((_, text)) => Some(text),
            None if self.sending => Some(copy::devices::SENDING),
            None => None,
        }
    }

    /// The mirror runs, by the daemon's word or because its window is open.
    pub fn mirror_active(&self) -> bool {
        self.mirror_open.is_some()
            || self
                .mirror
                .as_ref()
                .is_some_and(|mirror| projection::mirror_is_active(&mirror.state))
    }

    /// The device a card is for.
    fn device(&self, index: usize) -> Option<&Device> {
        self.devices().get(index)
    }

    /// The card whose key is `key`.
    pub fn card_at(&self, key: Key) -> Option<usize> {
        (0..self.devices().len()).find(|index| keys::card(*index) == key)
    }

    fn read_mirror(&self) {
        self.workers
            .spawn(|source| source.mirror(), |read| wrap(Msg::Mirror(read)));
    }

    fn read_log(&self) {
        self.workers
            .spawn(|source| source.log(), |read| wrap(Msg::Log(read)));
    }

    fn act(&self, action: Action) {
        self.workers.act(action, |done| wrap(Msg::Acted(done)));
    }

    fn open_pairing_window(&self) {
        self.workers.spawn(
            |source| source.start_pairing().and_then(|uri| qr_text::matrix(&uri)),
            |read| wrap(Msg::Pairing(read)),
        );
    }

    fn say(&mut self, text: String) {
        self.notices += 1;
        let number = self.notices;
        self.notice = Some((number, text));
        self.workers
            .after(NOTICE_FOR, move || wrap(Msg::NoticeExpired(number)));
    }

    /// A drop of `bytes` (a `text/uri-list`) on the card keyed `key`.
    fn dropped(&mut self, key: Key, bytes: &[u8]) -> bool {
        let Some(device) = self.card_at(key).and_then(|index| self.device(index)) else {
            return false;
        };
        // One drop at a time: a second would overwrite the first's outcome.
        if self.sending {
            self.say(copy::devices::SEND_BUSY.to_owned());
            return true;
        }
        let device = device.id.clone();
        let drop = send::dropped(uri_list(bytes));
        self.sending = true;
        self.notice = None;
        let started = self.workers.spawn(
            move |source| run_drop(source, &device, &drop),
            |done| wrap(Msg::Dropped(done)),
        );
        if !started {
            self.sending = false;
        }
        true
    }

    fn call(&self, verb: &str) {
        if let Some(device) = self.devices().iter().find(|d| !d.call_state.is_empty()) {
            self.act(Action::Call(device.id.clone(), verb.to_owned()));
        }
    }

    fn media(&self, action: MediaAction) {
        if let Some(device) = self.media_device() {
            self.act(Action::Media(device.id.clone(), action));
        }
    }

    /// The device the media card controls.
    pub fn media_device(&self) -> Option<&Device> {
        let devices = self.devices();
        devices
            .iter()
            .find(|device| device.connected && !device.media_player.is_empty())
            .or_else(|| devices.iter().find(|device| device.connected))
    }

    /// The items of the mirror's menu and what each does.
    pub fn mirror_menu(&self) -> (Vec<MenuItem>, Vec<Option<Action>>) {
        let item = |label: &str, kind, enabled| MenuItem {
            label: label.to_owned(),
            kind,
            enabled,
        };
        let options = self.mirror.as_ref().map(|m| &m.options);
        let option = |key: &str, fallback: &str| {
            options
                .and_then(|options| options.get(key))
                .map_or(fallback, String::as_str)
                .to_owned()
        };
        let audio = option("audio", "phone");
        let screen_off = option("screenOff", "false") == "true";
        let mut items = Vec::new();
        let mut actions = Vec::new();
        let label = self
            .mirror
            .as_ref()
            .filter(|m| m.state != "available")
            .map(|m| projection::mirror_label(&m.state, &m.reason))
            .filter(|label| !label.is_empty());
        if let Some(label) = label {
            items.push(item(&label, MenuItemKind::Action, false));
            actions.push(None);
        }
        items.push(item(copy::devices::SOUND, MenuItemKind::Action, false));
        actions.push(None);
        for (label, value) in [
            (copy::devices::SOUND_PHONE, "phone"),
            (copy::devices::SOUND_PC, "desktop"),
        ] {
            items.push(item(
                label,
                MenuItemKind::Choice {
                    current: audio == value,
                },
                true,
            ));
            actions.push(Some(Action::MirrorOption(
                "audio".to_owned(),
                value.to_owned(),
            )));
        }
        items.push(item(
            copy::devices::SCREEN_OFF,
            MenuItemKind::Choice {
                current: screen_off,
            },
            true,
        ));
        actions.push(Some(Action::MirrorOption(
            "screenOff".to_owned(),
            (!screen_off).to_string(),
        )));
        if self.mirror_active() {
            items.push(item(
                copy::devices::MIRROR_OPEN,
                MenuItemKind::Action,
                false,
            ));
            actions.push(None);
        }
        (items, actions)
    }

    fn pair_code(&mut self, cx: &mut dyn Cx) -> bool {
        let code = cx.field_text(CODE_FIELD).unwrap_or_default();
        if code.chars().count() != CODE_DIGITS {
            return false;
        }
        cx.set_field_text(CODE_FIELD, "");
        self.act(Action::MirrorPair(code));
        true
    }
}

/// The URIs a `text/uri-list` holds: one per line, comments and blank lines
/// skipped. A line that is not UTF-8 stays as an empty URI, which no reading
/// accepts, so it is counted among the ignored and never sent.
pub fn uri_list(bytes: &[u8]) -> Vec<String> {
    bytes
        .split(|byte| *byte == b'\n')
        .map(|line| line.strip_suffix(b"\r").unwrap_or(line))
        .filter(|line| !line.is_empty() && !line.starts_with(b"#"))
        .map(|line| String::from_utf8(line.to_vec()).unwrap_or_default())
        .collect()
}

/// Sends what a drop names to `device`, on a worker.
fn run_drop(source: &dyn crate::source::Source, device: &str, drop: &Dropped) -> DropDone {
    let error = send::send_dropped(drop, |paths: &[PathBuf]| {
        source.act(Action::SendFiles {
            device: device.to_owned(),
            paths: paths.to_vec(),
        })
    })
    .err();
    DropDone {
        error,
        ignored: drop.ignored,
    }
}

impl Page for DevicesPage {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::page(self, cx)
    }

    fn trailing(&self, cx: &ViewCx<'_>) -> Option<View> {
        view::pair_button(self, cx)
    }

    fn event(&mut self, ev: &UiEvent, cx: &mut dyn Cx) -> bool {
        match ev {
            UiEvent::DropHover { key } => {
                let hover = key.and_then(|key| self.card_at(key));
                std::mem::replace(&mut self.hover, hover) != hover
            }
            UiEvent::Dropped { key, bytes } => {
                self.hover = None;
                self.dropped(*key, bytes) || true
            }
            UiEvent::FieldChanged(id) if *id == CODE_FIELD => {
                let typed = cx.field_text(CODE_FIELD).unwrap_or_default();
                let digits: String = typed
                    .chars()
                    .filter(char::is_ascii_digit)
                    .take(CODE_DIGITS)
                    .collect();
                if digits != typed {
                    cx.set_field_text(CODE_FIELD, &digits);
                }
                true
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key, cx),
            _ => false,
        }
    }

    fn message(&mut self, msg: PageMessage, _cx: &mut dyn Cx) -> bool {
        let PageMessage::Devices(msg) = msg else {
            return false;
        };
        match msg {
            Msg::Mirror(read) => {
                let read = read
                    .map_err(|error| eprintln!("magnetita-rust: mirror unavailable: {error}"))
                    .ok();
                std::mem::replace(&mut self.mirror, read) != self.mirror
            }
            Msg::Log(read) => {
                let read = read
                    .map_err(|error| eprintln!("magnetita-rust: log unavailable: {error}"))
                    .ok();
                std::mem::replace(&mut self.log, read) != self.log
            }
            Msg::Acted(done) => {
                if let Err(error) = done {
                    eprintln!("magnetita-rust: the daemon refused: {error}");
                }
                self.read_mirror();
                self.read_log();
                false
            }
            Msg::Pairing(read) => match read {
                Ok(matrix) => {
                    match &mut self.pairing {
                        Some(pairing) => pairing.renew(&matrix),
                        None => {
                            self.pairing = Some(Pairing::open(
                                &matrix,
                                self.devices()
                                    .iter()
                                    .filter(|device| device.paired)
                                    .map(|device| device.id.as_str()),
                            ));
                        }
                    }
                    self.windows += 1;
                    let window = self.windows;
                    self.workers.every(
                        Duration::from_secs(1),
                        qr_text::WINDOW_SECONDS as u32,
                        move || wrap(Msg::Second(window)),
                    );
                    true
                }
                Err(error) => {
                    eprintln!("magnetita-rust: pairing window unavailable: {error}");
                    false
                }
            },
            Msg::Second(window) if window == self.windows => {
                self.pairing.as_mut().is_some_and(|pairing| {
                    pairing.tick();
                    true
                })
            }
            Msg::Second(_) => false,
            Msg::Dropped(done) => {
                self.sending = false;
                let mut parts = Vec::new();
                if let Some(error) = &done.error {
                    parts.push(copy::devices::send_failed(error));
                }
                if done.ignored > 0 {
                    parts.push(copy::devices::ignored(done.ignored));
                }
                self.notice = None;
                if !parts.is_empty() {
                    self.say(parts.join("\n"));
                }
                true
            }
            Msg::NoticeExpired(number) => {
                if self
                    .notice
                    .as_ref()
                    .is_some_and(|(held, _)| *held == number)
                {
                    self.notice = None;
                    true
                } else {
                    false
                }
            }
            Msg::Poll if self.visible => {
                self.read_mirror();
                self.workers.after(MIRROR_POLL, || wrap(Msg::Poll));
                false
            }
            Msg::Poll => {
                self.polling = false;
                false
            }
        }
    }

    fn link(&mut self, link: &Link, _cx: &mut dyn Cx) -> bool {
        self.link = link.clone();
        if let (Some(pairing), Link::Up(devices)) = (&mut self.pairing, link) {
            pairing.devices_changed(devices);
        }
        true
    }

    fn daemon_changed(&mut self, _cx: &mut dyn Cx) {
        self.read_log();
    }

    fn shown(&mut self, _cx: &mut dyn Cx) {
        self.visible = true;
        self.read_mirror();
        self.read_log();
        if !std::mem::replace(&mut self.polling, true) {
            self.workers.after(MIRROR_POLL, || wrap(Msg::Poll));
        }
    }

    fn hidden(&mut self) {
        self.visible = false;
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        view::pairing_dialog(self, cx)
    }

    fn modal_dismissed(&mut self, _cx: &mut dyn Cx) -> bool {
        self.pairing.take().is_some()
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, _cx: &mut dyn Cx) -> bool {
        if let Some(Some(action)) = self.menu.get(index).cloned() {
            self.act(action);
        }
        false
    }

    fn accepts_drop(&self, key: Key) -> bool {
        self.card_at(key).is_some()
    }

    fn mirror_open(&mut self, device: Option<String>) {
        self.mirror_open = device;
    }
}

impl DevicesPage {
    /// A click or Enter on the node keyed `key`; true when it was ours.
    fn pressed(&mut self, key: Key, cx: &mut dyn Cx) -> bool {
        if key == keys::pair_phone() || key == keys::pair_phone_empty() {
            self.open_pairing_window();
            return true;
        }
        if key == keys::pairing_close() {
            self.pairing = None;
            return true;
        }
        if key == keys::pairing_again() {
            self.open_pairing_window();
            return true;
        }
        if key == keys::call_mute() {
            self.call("Mute");
            return true;
        }
        if key == keys::call_answer() {
            self.call("Answer");
            return true;
        }
        if key == keys::call_hang_up() {
            self.call("HangUp");
            return true;
        }
        if key == keys::code() || key == keys::code_pair() {
            return self.pair_code(cx);
        }
        if key == keys::previous() {
            self.media(MediaAction::Previous);
            return true;
        }
        if key == keys::next() {
            self.media(MediaAction::Next);
            return true;
        }
        if key == keys::play_pause() {
            self.media(MediaAction::PlayPause);
            return true;
        }
        for index in 0..self.devices().len() {
            let Some(device) = self.device(index) else {
                continue;
            };
            let id = device.id.clone();
            let mount = device.mount_path.clone();
            if key == keys::files(index) {
                self.act(Action::OpenMount(mount));
            } else if key == keys::pair_device(index) {
                self.act(Action::Pair(id));
            } else if key == keys::ring(index) {
                self.act(Action::Ring(id));
            } else if key == keys::unpair(index) {
                self.act(Action::Unpair(id));
            } else if key == keys::mirror(index) {
                self.act(if self.mirror_active() {
                    Action::MirrorStop
                } else {
                    Action::MirrorStart
                });
            } else if key == keys::mirror_menu(index) {
                let (items, actions) = self.mirror_menu();
                self.menu = actions;
                cx.open_menu(key, items);
            } else {
                continue;
            }
            return true;
        }
        false
    }
}
