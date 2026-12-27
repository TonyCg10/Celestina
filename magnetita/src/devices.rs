//! Dispositivos: the call banner, a card per device, the mirror's menu and
//! pairing row, media, activity, the pairing dialog and file drops.

use std::{path::PathBuf, sync::Mutex, time::Duration};

use celestina_app::{
    controls::{segment_key, ImageHandle, ThumbState},
    pictures::Loader,
    ImageCx, MenuItem, MenuItemKind, UiEvent, View, ViewCx,
};
use celestina_app_pieces::{cancel_key, confirm, confirm_key, Confirm};
use celestina_ui::{Key, ListKey};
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

mod app_icons;
mod picker;
mod view;

pub use app_icons::Fetched;
pub use picker::{Apps, Picker, SEARCH_FIELD};
pub use view::clock;

/// How long a drop's outcome stays under the cards.
const NOTICE_FOR: Duration = Duration::from_secs(4);
/// How often the mirror is asked again while the page is open: the daemon
/// publishes no signal for it.
const MIRROR_POLL: Duration = Duration::from_secs(2);
/// How long the bell shakes after the ring button is pressed.
const RING_FOR: Duration = Duration::from_secs(4);
/// The loader's key for the media cover.
const COVER_KEY: u64 = 1;
/// The size the media cover is decoded to cover: the card's widest and its height.
const COVER_PX: (u32, u32) = (736, 224);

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
    /// The phone's apps for the picker numbered so, or the daemon's word.
    Apps(u64, Result<Vec<(String, String)>, String>),
    /// The icons the daemon had for the picker numbered so.
    Icons(u64, Result<Vec<Fetched>, String>),
    /// The start of the app chosen in the picker numbered so finished.
    Reflected(u64, Result<(), String>),
    /// A start of the whole screen finished.
    Started(Result<(), String>),
    /// The bell of the device keyed so stops shaking.
    RingDone(u64),
    /// The cover's decode finished: upload it on the next frame.
    CoverReady,
}

/// What a choice of the mirror's menus does.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    Ask(Action),
    /// `Elegir en el PC`: the app picker.
    Choose,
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

/// The keys of the dialog that asks before a phone is forgotten.
const ASK: &str = "magnetita-devices-ask";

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
    pub fn mirror_app(index: usize) -> Key {
        Key::indexed("magnetita-card-mirror-app", index as u64)
    }
    pub fn app_search() -> Key {
        Key::named("magnetita-app-search")
    }
    pub fn app_cancel() -> Key {
        Key::named("magnetita-app-cancel")
    }
    pub fn app_reflect() -> Key {
        Key::named("magnetita-app-reflect")
    }
    pub fn app_tile(index: usize) -> Key {
        Key::indexed("magnetita-app-tile", index as u64)
    }
    pub fn sound() -> Key {
        Key::named("magnetita-options-sound")
    }
    pub fn screen_off() -> Key {
        Key::named("magnetita-options-screen-off")
    }
    pub fn options_pair() -> Key {
        Key::named("magnetita-options-pair")
    }
    pub fn adb_pair(index: usize) -> Key {
        Key::indexed("magnetita-card-adb-pair", index as u64)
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

/// The media card's cover.
#[derive(Default)]
struct Cover {
    /// The url the shown or loading picture came from.
    url: String,
    loader: Option<Loader>,
    handle: Option<ImageHandle>,
    /// Textures to give back at the next frame.
    stale: Vec<ImageHandle>,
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
    /// The phone the dialog asks to forget: its id and name.
    forgetting: Option<(String, String)>,
    /// What the items of the open mirror menu do, by item index.
    menu: Vec<Option<Pick>>,
    /// The app picker, while it is open.
    picker: Option<Picker>,
    pickers: u64,
    /// Icon pictures of a closed picker, released on the next frame.
    icons_stale: Vec<ImageHandle>,
    /// The mirror's options panel is open.
    options: bool,
    /// The device whose bell shakes.
    ringing: Option<String>,
    rings: u64,
    /// The media cover: its url, its decode and its texture.
    cover: Cover,
    /// A mirror start is on its way to the daemon.
    starting: bool,
    /// `--pick-app`: the picker opens once it can, then this is cleared.
    pick_app: bool,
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
            forgetting: None,
            menu: Vec::new(),
            picker: None,
            pickers: 0,
            icons_stale: Vec::new(),
            options: false,
            ringing: None,
            rings: 0,
            cover: Cover::default(),
            starting: false,
            pick_app: false,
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

    /// The app picker, while it is open.
    pub fn picker(&self) -> Option<&Picker> {
        self.picker.as_ref()
    }

    /// The phone's adb answers, as the daemon last said.
    pub fn adb_ready(&self) -> bool {
        self.mirror.as_ref().is_some_and(|mirror| mirror.adb_ready)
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

    /// The confirmed value of the mirror option `key`, `fallback` before a read.
    fn option(&self, key: &str, fallback: &str) -> String {
        self.mirror
            .as_ref()
            .and_then(|mirror| mirror.options.get(key))
            .map_or(fallback, String::as_str)
            .to_owned()
    }

    /// Opens the wireless-mirror pairing dialog over the window.
    fn open_adb(&self) {
        let name = self
            .devices()
            .iter()
            .find(|device| device.connected)
            .map(|device| device.name.clone());
        self.workers.adb().open(&self.workers, name);
    }

    /// Asks for the media card's cover when the shown device's changed.
    fn follow_cover(&mut self) {
        let url = self
            .media_device()
            .map(|device| device.media_artwork_url.clone())
            .unwrap_or_default();
        if url == self.cover.url {
            return;
        }
        self.cover.url = url.clone();
        if let Some(old) = self.cover.handle.take() {
            self.cover.stale.push(old);
        }
        if let Some(loader) = &mut self.cover.loader {
            loader.cancel(COVER_KEY);
        }
        // Only a local file URL is read; anything else leaves the gradient.
        let Some(path) = magnetita_client::send::dropped([url.as_str()])
            .local
            .into_iter()
            .next()
        else {
            return;
        };
        if self.cover.loader.is_none() {
            let mut loader = Loader::new(1);
            if let Some(delivery) = self.workers.delivery() {
                let delivery = Mutex::new(delivery);
                loader.set_wake(move || {
                    if let Ok(post) = delivery.lock() {
                        let _ = post(wrap(Msg::CoverReady));
                    }
                });
            }
            self.cover.loader = Some(loader);
        }
        if let Some(loader) = &mut self.cover.loader {
            loader.request(COVER_KEY, path, COVER_PX);
        }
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

    /// The items of `Una app` and what each does.
    fn app_menu(&self) -> (Vec<MenuItem>, Vec<Option<Pick>>) {
        let item = |label: &str, enabled| MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Action,
            enabled,
            ..MenuItem::default()
        };
        (
            vec![
                item(copy::devices::MIRROR_FROM_PC, self.adb_ready()),
                item(copy::devices::MIRROR_FROM_PHONE, true),
            ],
            vec![
                Some(Pick::Choose),
                Some(Pick::Ask(Action::MirrorStartFrom {
                    source: "phone".to_owned(),
                    package: String::new(),
                })),
            ],
        )
    }

    fn start(&mut self, action: Action) {
        if std::mem::replace(&mut self.starting, true) {
            return;
        }
        self.workers.spawn(
            move |source| source.act(action),
            |done| wrap(Msg::Started(done)),
        );
    }

    /// An accepted app start ends the picker: closed once the link
    /// streams, its failure line when the link fails.
    fn settle_picker(&mut self, mirror: Option<&MirrorSnapshot>) -> bool {
        let (Some(picker), Some(mirror)) = (self.picker.as_mut(), mirror) else {
            return false;
        };
        if !picker.accepted {
            return false;
        }
        if mirror.state == "connecting" {
            return false;
        }
        // Streaming, or stopped from elsewhere with no failure: done.
        if mirror.state == "mirroring" || mirror.link_reason.is_empty() {
            self.close_picker();
            return true;
        }
        picker.accepted = false;
        picker.starting = false;
        picker.apps = Apps::Failed(copy::devices::app_failed(
            &picker.app.take().unwrap_or_default(),
            &mirror.link_reason,
        ));
        true
    }

    /// Closes the picker; true when one was open. Its icon pictures go back
    /// on the next frame.
    fn close_picker(&mut self) -> bool {
        let Some(mut picker) = self.picker.take() else {
            return false;
        };
        self.icons_stale.extend(picker.icons.take_handles());
        true
    }

    /// Asks the daemon for the icons the open picker lacks, on a worker; one
    /// read at a time, and a change that comes meanwhile reads once more.
    fn read_icons(&mut self) {
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        let Apps::Ready(entries) = &picker.apps else {
            return;
        };
        if picker.icons.reading {
            picker.icons.again = true;
            return;
        }
        let known = picker
            .icons
            .known(entries.iter().map(|entry| entry.package.as_str()));
        picker.icons.reading = true;
        let id = picker.id;
        let started = self.workers.spawn(
            move |source| (id, app_icons::fetch(source, &known)),
            |(id, icons)| wrap(Msg::Icons(id, icons)),
        );
        if !started {
            picker.icons.reading = false;
        }
    }

    /// Opens the picker `--pick-app` asked for, for the media card's phone,
    /// once that phone is listed connected and its adb answers; true when it
    /// opened.
    fn follow_pick_app(&mut self) -> bool {
        if !self.pick_app || self.pairing.is_some() || !self.adb_ready() {
            return false;
        }
        let Some(id) = self.media_device().map(|device| device.id.clone()) else {
            return false;
        };
        let Some(at) = self.devices().iter().position(|device| device.id == id) else {
            return false;
        };
        self.pick_app = false;
        self.open_picker(at);
        true
    }

    fn open_picker(&mut self, device: usize) {
        if self.pairing.is_some() {
            return;
        }
        let Some(name) = self.device(device).map(|d| d.name.clone()) else {
            return;
        };
        eprintln!("magnetita: app picker open");
        self.close_picker();
        self.pickers += 1;
        let id = self.pickers;
        self.picker = Some(Picker::new(id, &name));
        self.workers.spawn(
            move |source| (id, source.apps()),
            |(id, apps)| wrap(Msg::Apps(id, apps)),
        );
    }

    /// Starts the app at `index` of the open picker on a worker.
    fn reflect(&mut self, index: usize) -> bool {
        let Some(picker) = &mut self.picker else {
            return false;
        };
        let Apps::Ready(entries) = &picker.apps else {
            return false;
        };
        let Some(entry) = entries.get(index) else {
            return false;
        };
        if picker.starting {
            return false;
        }
        let package = entry.package.clone();
        let label = entry.label.clone();
        let id = picker.id;
        picker.selected = Some(index);
        picker.starting = true;
        picker.app = Some(label);
        self.workers.spawn(
            move |source| {
                let action = Action::MirrorStartFrom {
                    source: "adb-app".to_owned(),
                    package,
                };
                (id, source.act(action))
            },
            |(id, done)| wrap(Msg::Reflected(id, done)),
        );
        true
    }

    /// A click (`clicked`) or Enter on the picker's own nodes; none while
    /// it is closed or when the node is not its own.
    fn picker_pressed(&mut self, key: Key, clicked: bool, cx: &mut dyn Cx) -> Option<bool> {
        let picker = self.picker.as_ref()?;
        let selected = picker.selected;
        let enter_target = picker.enter_target();
        let picker_starting = picker.starting;
        let tile = match &picker.apps {
            Apps::Ready(entries) => (0..entries.len()).find(|at| keys::app_tile(*at) == key),
            _ => None,
        };
        if key == keys::app_cancel() {
            self.close_picker();
        } else if key == keys::app_reflect() {
            if let Some(at) = selected {
                self.reflect(at);
            }
        } else if key == keys::app_search() {
            // Enter in the filter takes the app it leaves.
            if let (false, Some(at)) = (clicked, enter_target) {
                self.reflect(at);
            }
        } else {
            let at = tile?;
            if picker_starting {
                return Some(true);
            }
            if let Some(picker) = &mut self.picker {
                picker.select(at);
            }
            cx.focus(key);
            // Enter on a tile starts it; a click only chooses.
            if !clicked {
                self.reflect(at);
            }
        }
        Some(true)
    }

    /// An arrow or Home/End over the picker moves its choice.
    fn picker_key(&mut self, key: Key, list_key: ListKey, cx: &mut dyn Cx) -> bool {
        let from_field = key == keys::app_search();
        let in_grid = matches!(&self.picker, Some(Picker { apps: Apps::Ready(entries), .. })
            if (0..entries.len()).any(|at| keys::app_tile(at) == key));
        if !from_field && !in_grid {
            return false;
        }
        // In the filter only Down and Up enter the grid; the rest edit text.
        if from_field && !matches!(list_key, ListKey::Down | ListKey::Up) {
            return false;
        }
        let Some(at) = self
            .picker
            .as_mut()
            .and_then(|picker| picker.step(list_key))
        else {
            return false;
        };
        cx.focus(keys::app_tile(at));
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
            UiEvent::FieldChanged(id) if *id == SEARCH_FIELD => {
                let typed = cx.field_text(SEARCH_FIELD).unwrap_or_default();
                self.picker
                    .as_mut()
                    .is_some_and(|picker| picker.set_query(&typed))
            }
            UiEvent::Key(key, list_key, _) if self.picker.is_some() => {
                self.picker_key(*key, *list_key, cx)
            }
            UiEvent::Scroll(_, _, dy) => self
                .picker
                .as_mut()
                .is_some_and(|picker| picker.scroll(*dy)),
            UiEvent::Click(key) => self
                .picker_pressed(*key, true, cx)
                .unwrap_or_else(|| self.pressed(*key, cx)),
            UiEvent::Activate(key) => self
                .picker_pressed(*key, false, cx)
                .unwrap_or_else(|| self.pressed(*key, cx)),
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
                    .map_err(|error| eprintln!("magnetita: mirror unavailable: {error}"))
                    .ok();
                let settled = self.settle_picker(read.as_ref());
                let changed = std::mem::replace(&mut self.mirror, read) != self.mirror;
                self.follow_pick_app() || changed || settled
            }
            Msg::Log(read) => {
                let read = read
                    .map_err(|error| eprintln!("magnetita: log unavailable: {error}"))
                    .ok();
                std::mem::replace(&mut self.log, read) != self.log
            }
            Msg::Acted(done) => {
                if let Err(error) = done {
                    eprintln!("magnetita: the daemon refused: {error}");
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
                    eprintln!("magnetita: pairing window unavailable: {error}");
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
            // A late answer for a picker that was closed or replaced is dropped.
            Msg::Apps(id, answer) => match &mut self.picker {
                Some(picker) if picker.id == id => {
                    let listed = answer.is_ok();
                    picker.set_apps(answer);
                    if listed {
                        self.read_icons();
                    }
                    true
                }
                _ => false,
            },
            Msg::Icons(id, answer) => {
                let Some(picker) = self.picker.as_mut().filter(|picker| picker.id == id) else {
                    return false;
                };
                let again = std::mem::take(&mut picker.icons.again);
                let shown = match answer {
                    Ok(fetched) => picker.icons.arrive(fetched),
                    Err(error) => {
                        picker.icons.reading = false;
                        eprintln!("magnetita: app icons unavailable: {error}");
                        false
                    }
                };
                if again {
                    self.read_icons();
                }
                shown
            }
            Msg::Reflected(id, done) => {
                let Some(picker) = self.picker.as_mut().filter(|picker| picker.id == id) else {
                    return false;
                };
                match done {
                    // The daemon took the start; the picker waits for the
                    // link to stream or fail, since the server's own
                    // failures come only then.
                    Ok(()) => {
                        picker.accepted = true;
                        self.read_mirror();
                    }
                    Err(word) => {
                        let app = picker.app.take();
                        picker.starting = false;
                        picker.apps = Apps::Failed(copy::devices::app_failed(
                            &app.unwrap_or_default(),
                            &word,
                        ));
                    }
                }
                true
            }
            Msg::RingDone(number) => {
                if self.rings == number && self.ringing.take().is_some() {
                    return true;
                }
                false
            }
            Msg::CoverReady => true,
            Msg::Started(done) => {
                self.starting = false;
                if let Err(word) = done {
                    eprintln!("magnetita: the mirror did not start: {word}");
                    self.say(copy::mirror::failed(&word));
                }
                self.read_mirror();
                true
            }
        }
    }

    fn link(&mut self, link: &Link, _cx: &mut dyn Cx) -> bool {
        self.link = link.clone();
        self.follow_cover();
        if let (Some(pairing), Link::Up(devices)) = (&mut self.pairing, link) {
            pairing.devices_changed(devices);
        }
        self.follow_pick_app();
        true
    }

    fn pick_app(&mut self) {
        self.pick_app = true;
    }

    fn daemon_changed(&mut self, _cx: &mut dyn Cx) {
        self.read_log();
        // Icons reach the daemon after the list, a batch at a time.
        self.read_icons();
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
        self.forgetting = None;
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if let Some((_, name)) = &self.forgetting {
            let spec = Confirm {
                title: &copy::ask::forget_title(name),
                body: Some(copy::ask::FORGET_BODY),
                verb: copy::ask::FORGET,
                busy: false,
            };
            return Some(confirm(ASK, spec, cx));
        }
        match &self.picker {
            Some(picker) => Some(picker::dialog(picker, cx)),
            None if self.options => Some(view::options_panel(self, cx)),
            None => view::pairing_dialog(self, cx),
        }
    }

    fn modal_dismissed(&mut self, _cx: &mut dyn Cx) -> bool {
        self.forgetting.take().is_some()
            || self.close_picker()
            || std::mem::take(&mut self.options)
            || self.pairing.take().is_some()
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        for stale in self.icons_stale.drain(..) {
            cx.release(stale);
        }
        if let Some(picker) = &mut self.picker {
            picker.icons.upload(cx);
        }
        for stale in self.cover.stale.drain(..) {
            cx.release(stale);
        }
        let Some(loader) = &mut self.cover.loader else {
            return;
        };
        for (key, state) in loader.poll(cx) {
            if key != COVER_KEY {
                continue;
            }
            if let Some(old) = self.cover.handle.take() {
                cx.release(old);
            }
            if let ThumbState::Ready(handle) = state {
                self.cover.handle = Some(handle);
            }
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize, _cx: &mut dyn Cx) -> bool {
        match self.menu.get(index).cloned() {
            Some(Some(Pick::Ask(action @ Action::MirrorStartFrom { .. }))) => {
                self.start(action);
                false
            }
            Some(Some(Pick::Ask(action))) => {
                self.act(action);
                false
            }
            Some(Some(Pick::Choose)) => {
                match (0..self.devices().len()).find(|at| keys::mirror_app(*at) == anchor) {
                    Some(device) => {
                        self.open_picker(device);
                        true
                    }
                    None => false,
                }
            }
            _ => false,
        }
    }

    fn holds_wheel(&self) -> bool {
        self.picker.is_some()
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
        if key == cancel_key(ASK) {
            return self.forgetting.take().is_some();
        }
        if key == confirm_key(ASK) {
            let Some((id, _)) = self.forgetting.take() else {
                return false;
            };
            self.act(Action::Unpair(id));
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
        if key == keys::screen_off() {
            let on = self.option("screenOff", "false") == "true";
            self.act(Action::MirrorOption(
                "screenOff".to_owned(),
                (!on).to_string(),
            ));
            return true;
        }
        if key == keys::options_pair() {
            self.options = false;
            self.open_adb();
            return true;
        }
        if let Some(index) = (0..2).find(|at| segment_key(&keys::sound(), *at) == key) {
            let value = ["phone", "desktop"][index];
            self.act(Action::MirrorOption("audio".to_owned(), value.to_owned()));
            return true;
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
            let name = device.name.clone();
            let mount = device.mount_path.clone();
            if key == keys::files(index) {
                self.act(Action::OpenMount(mount));
            } else if key == keys::pair_device(index) {
                self.act(Action::Pair(id));
            } else if key == keys::ring(index) {
                self.rings += 1;
                let number = self.rings;
                self.ringing = Some(id.clone());
                self.workers
                    .after(RING_FOR, move || wrap(Msg::RingDone(number)));
                self.act(Action::Ring(id));
            } else if key == keys::unpair(index) {
                self.forgetting = Some((id, name));
            } else if key == keys::mirror(index) {
                if self.mirror_active() {
                    self.act(Action::MirrorStop);
                } else {
                    // The daemon's StartLink picks adb when it answers.
                    self.start(Action::MirrorStart);
                }
            } else if key == keys::mirror_app(index) {
                let (items, actions) = self.app_menu();
                self.menu = actions;
                cx.open_menu(key, items);
            } else if key == keys::mirror_menu(index) {
                self.options = true;
            } else if key == keys::adb_pair(index) {
                self.open_adb();
            } else {
                continue;
            }
            return true;
        }
        false
    }
}
