//! The application: one window, the side list, the top bar and the page of
//! the selected device.

use std::{
    collections::{BTreeMap, BTreeSet},
    io,
    sync::Arc,
    time::Duration,
};

use celestina_app::{
    controls::{segment_key, segmented, select},
    scroll_area,
    worker::{spawn_holding, Delivery, Posts},
    App, AppCx, MenuIcon, MenuItem, MenuItemKind, Notice, NoticeKind, ScrollState, Sender, TickCx,
    UiEvent, View, ViewCx, WindowOptions,
};
use celestina_app_pieces::{
    cancel_key, confirm, confirm_key, estimated_width, frame, Confirm, Frame,
};
use celestina_paint::IconThemes;
use celestina_ui::{view, Key};
use turmalina_client::contract::{PairingState, ProfileField};
use turmalina_core::{
    profile::{Field, Profile},
    Action, AppId, Capability, ControlId, Device, DeviceId, PlainAction, SetValue,
};

use crate::{
    action_menu::{self, Pick},
    colour::{self, ColourDialog},
    copy,
    dialogs::{self, Captured, ChordDialog, CommandDialog},
    look, page,
    page::{Shown, Tab},
    pages::{
        self, buttons, earbuds, empty, gamepad,
        parts::{part_of, segment_of, Node, Part, Slot},
        pointer,
    },
    pairing,
    profiles::{self, Profiles, Scope},
    side,
    source::{Link, Reading, Source},
};

/// The app id the compositor matches the desktop entry and window rules with.
pub const APP_ID: &str = celestina_core::activation::TURMALINA.0;

/// The size the window opens at (the preview's) and the smallest it takes.
/// Token candidates: no token names a window size.
const OPEN_SIZE: (u32, u32) = (1200, 740);
const MIN_SIZE: (u32, u32) = (960, 520);

/// The name of the threads that read the daemon.
const THREAD_NAME: &str = "turmalina-bus";

/// What the workers send to the loop.
#[derive(Debug)]
pub enum Message {
    /// The loop runs: the first read.
    Started,
    /// A read of every device finished.
    Devices(Reading),
    /// The daemon said this device changed.
    Changed(DeviceId),
    /// The read of one changed device finished; `None` when it is gone.
    One(DeviceId, Result<Option<Device>, String>),
    /// Cuprita was asked to open.
    CupritaOpened(Result<(), String>),
    /// A write finished; a refusal undoes what was shown ahead of it.
    /// The answer to a write; a lane is set for a write that may queue another.
    Written(DeviceId, Undo, Result<(), String>, Option<Lane>),
    /// The application profiles of a device were read.
    Profiles(DeviceId, Result<Vec<(AppId, Profile)>, String>),
    /// The open applications were listed, for "Nuevo perfil".
    OpenApps(Result<Vec<String>, String>),
    /// The pairing's state changed.
    Pairing(PairingState),
    /// The search the window started answered with its first state.
    PairStarted(Result<PairingState, String>),
    /// A call with no state to show finished; a refusal is a notice.
    Done(Result<(), String>),
}

/// One thing to write to the daemon.
#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    Set(SetValue),
    /// A control's binding; an empty `app` is the base.
    Binding {
        app: String,
        control: ControlId,
        action: Action,
    },
    Field {
        app: String,
        field: ProfileField,
    },
    AddProfile(AppId),
    RemoveProfile(AppId),
    /// Starts or stops "find my earbuds".
    Find(bool),
}

/// Writes of one field of one device, one at a time: a slider dragged
/// across sends its first value, keeps only the newest of the rest while
/// that one is on its way, then sends it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Lane(DeviceId, String);

impl Lane {
    /// The field `write` changes; `None` for writes that never queue.
    pub fn of(id: &DeviceId, write: &Write) -> Option<Lane> {
        let field = match write {
            Write::Set(value) => format!("set {:?}", std::mem::discriminant(value)),
            Write::Field { app, field } => {
                format!("field {app} {:?}", std::mem::discriminant(field))
            }
            _ => return None,
        };
        Some(Lane(id.clone(), field))
    }
}

/// The lanes with a write on its way, each with the newest one waiting.
#[derive(Debug, Default)]
pub struct Lanes(BTreeMap<Lane, Option<(Write, Undo)>>);

impl Lanes {
    /// `Some` to send now; `None` when it waits behind the one on its way.
    pub fn start(&mut self, lane: Lane, write: Write, undo: Undo) -> Option<(Write, Undo)> {
        match self.0.get_mut(&lane) {
            Some(waiting) => {
                *waiting = Some((write, undo));
                None
            }
            None => {
                self.0.insert(lane, None);
                Some((write, undo))
            }
        }
    }

    /// The lane's write was answered: the one waiting, to send next.
    pub fn finish(&mut self, lane: &Lane) -> Option<(Write, Undo)> {
        let next = self.0.get_mut(lane).and_then(Option::take);
        if next.is_none() {
            self.0.remove(lane);
        }
        next
    }
}

/// What a write changed on the screen ahead of the daemon's answer.
#[derive(Debug)]
pub enum Undo {
    Capabilities(Vec<Capability>),
    Profile { app: AppId, before: Option<Profile> },
}

/// What an edit of a row asks.
#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Action(Action),
    Level(u8),
    Toggle,
    Reset,
    /// The segment, menu entry or swatch at this place.
    Choose(usize),
    Colour(turmalina_core::Rgb),
}

/// What the open menu's items do.
enum OpenMenu {
    Action {
        part: Part,
        picks: Vec<Option<Pick>>,
    },
    Scope(Vec<Option<ScopePick>>),
    Apps(Vec<Option<AppId>>),
    /// The entries of a drop-down: entry `n` is `Edit::Choose(n)`.
    Choice(Part),
}

enum ScopePick {
    All,
    App(AppId),
    New,
    Remove(AppId),
}

enum DialogKind {
    Chord(ChordDialog),
    Command(CommandDialog),
    Colour(ColourDialog),
}

struct Editing {
    part: Part,
    kind: DialogKind,
}

/// How the window opens.
pub fn window_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: APP_ID,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: dialogs::shortcuts(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: None,
    }
}

/// The way the app reaches the daemon off the loop: the source and the
/// loop's door. Bus work never runs on the loop.
#[derive(Clone)]
pub struct Workers {
    posts: Posts<Message>,
    source: Arc<dyn Source>,
}

impl Workers {
    pub fn new(source: Arc<dyn Source>) -> Workers {
        Workers {
            posts: Posts::new(),
            source,
        }
    }

    /// Called once by the setup of `run`.
    pub fn connect(&self, sender: Sender<Message>) {
        self.posts.connect(sender);
    }

    /// [`Workers::connect`] over any way of posting; for the tests.
    pub fn connect_with(&self, factory: impl Fn() -> Delivery<Message> + 'static) {
        self.posts.connect_with(factory);
    }

    /// The source the pages read from.
    pub fn source(&self) -> &Arc<dyn Source> {
        &self.source
    }

    /// Starts `work` on a thread of its own and posts `wrap` of its result;
    /// false before the loop runs or when the thread was refused.
    pub fn spawn<T: Send + 'static>(
        &self,
        work: impl FnOnce(&dyn Source) -> T + Send + 'static,
        wrap: impl FnOnce(T) -> Message + Send + 'static,
    ) -> bool {
        let Some(delivery) = self.posts.delivery() else {
            return false;
        };
        let source = Arc::clone(&self.source);
        let started: io::Result<()> = spawn_holding(THREAD_NAME, (), delivery, move |post| {
            // A loop that is gone has nobody to tell.
            let _ = post(wrap(work(&*source)));
        });
        if let Err(error) = &started {
            eprintln!("turmalina: no thread for the daemon: {error}");
        }
        started.is_ok()
    }

    /// Starts the watchers of the daemon's signals: each changed device
    /// posts [`Message::Changed`], each pairing state [`Message::Pairing`].
    /// False before the loop runs.
    pub fn watch(&self) -> bool {
        let (Some(devices), Some(pairing)) = (self.posts.delivery(), self.posts.delivery()) else {
            return false;
        };
        let source = Arc::clone(&self.source);
        let started: io::Result<()> = spawn_holding(THREAD_NAME, (), devices, move |post| {
            let result = source.watch(Box::new(move |id| {
                // A loop that is gone has nobody to tell.
                let _ = post(Message::Changed(id));
            }));
            if let Err(error) = result {
                eprintln!("turmalina: the daemon's signals are not watched: {error}");
            }
        });
        let source = Arc::clone(&self.source);
        let second: io::Result<()> = spawn_holding(THREAD_NAME, (), pairing, move |post| {
            let result = source.watch_pairing(Box::new(move |state| {
                let _ = post(Message::Pairing(state));
            }));
            if let Err(error) = result {
                eprintln!("turmalina: the pairing signals are not watched: {error}");
            }
        });
        started.is_ok() && second.is_ok()
    }
}

/// The key prefix of the question before a profile is removed.
const REMOVE_PROFILE: &str = "remove-profile";

/// The one `App` value of the window.
pub struct Turmalina {
    link: Link,
    selected: Option<DeviceId>,
    /// The pairing modal is open: the foot row stays lit.
    adding: bool,
    /// The state the pairing modal shows; `Some` while it is open.
    pairing: Option<PairingState>,
    /// The key of the top row whose row is shown.
    top_key: usize,
    /// Text the colour dialog's slider put in its field.
    field_text: Option<(celestina_ui::FieldId, String)>,
    scroll: ScrollState,
    /// The newest read applied; an older one that arrives late is dropped.
    applied: u64,
    /// The number of the last read started.
    issued: u64,
    workers: Workers,
    tab: Tab,
    scope: Scope,
    profiles: BTreeMap<DeviceId, Profiles>,
    loaded: BTreeSet<DeviceId>,
    menu: Option<OpenMenu>,
    /// A menu the handler could not open itself: the event handler opens it.
    pending_menu: Option<(Key, Vec<MenuItem>)>,
    dialog: Option<Editing>,
    /// The profile whose removal waits for an answer.
    removing: Option<(DeviceId, AppId)>,
    /// A notice a handler without the window's context raised.
    pending_notice: Option<Notice>,
    lanes: Lanes,
}

impl Turmalina {
    pub fn new(workers: Workers) -> Turmalina {
        Turmalina {
            link: Link::Waiting,
            selected: None,
            adding: false,
            pairing: None,
            top_key: 0,
            field_text: None,
            scroll: ScrollState::new(),
            applied: 0,
            issued: 0,
            workers,
            tab: Tab::default(),
            scope: Scope::default(),
            profiles: BTreeMap::new(),
            loaded: BTreeSet::new(),
            menu: None,
            pending_menu: None,
            dialog: None,
            removing: None,
            pending_notice: None,
            lanes: Lanes::default(),
        }
    }

    /// What the window knows of the daemon.
    pub fn link(&self) -> &Link {
        &self.link
    }

    /// The device whose page is shown.
    pub fn selected(&self) -> Option<&DeviceId> {
        self.selected.as_ref()
    }

    /// The devices the daemon lists, none while it is away.
    pub fn devices(&self) -> &[Device] {
        match &self.link {
            Link::Up(devices) => devices,
            _ => &[],
        }
    }

    fn current(&self) -> Option<&Device> {
        let id = self.selected.as_ref()?;
        self.devices().iter().find(|device| &device.id == id)
    }

    /// Shows `id`'s page from its top.
    pub fn select(&mut self, id: DeviceId) -> bool {
        self.adding = false;
        if self.selected.as_ref() == Some(&id) {
            return false;
        }
        self.selected = Some(id);
        self.scroll = ScrollState::new();
        self.scope = Scope::All;
        self.top_key = 0;
        self.ensure_profiles();
        true
    }

    /// Starts the read of the selected device's profiles, once.
    fn ensure_profiles(&mut self) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        if self.loaded.contains(&id) {
            return;
        }
        let wanted = id.clone();
        let started = self.workers.spawn(move |source| source.profiles(&wanted), {
            let id = id.clone();
            move |read| Message::Profiles(id, read)
        });
        if started {
            self.loaded.insert(id);
        }
    }

    /// Keeps the selection on a device that is listed: the first of the list
    /// when there is none or it left.
    fn settle_selection(&mut self) {
        let listed = self.current().map(|device| device.id.clone());
        if listed.is_none() {
            self.selected = side::order(self.devices())
                .first()
                .map(|device| device.id.clone());
            self.scroll = ScrollState::new();
        }
    }

    /// Starts a read of every device.
    pub fn refresh(&mut self) {
        self.issued += 1;
        let seq = self.issued;
        let started = self.workers.spawn(
            |source| source.devices(),
            move |devices| Message::Devices(Reading { seq, devices }),
        );
        if !started {
            self.issued -= 1;
        }
    }

    /// Applies a finished read when it is newer than the last one applied;
    /// true when the window changed.
    pub fn apply(&mut self, reading: Reading) -> bool {
        if reading.seq <= self.applied {
            return false;
        }
        self.applied = reading.seq;
        let link = match reading.devices {
            Ok(devices) => Link::Up(devices),
            Err(error) => Link::Down(error),
        };
        if link == self.link {
            return false;
        }
        self.link = link;
        self.settle_selection();
        self.ensure_profiles();
        true
    }

    /// Puts one device as the daemon now holds it in the list, or takes it
    /// out when it is gone.
    pub fn apply_one(&mut self, id: &DeviceId, now: Option<Device>) -> bool {
        let Link::Up(devices) = &mut self.link else {
            return false;
        };
        let at = devices.iter().position(|device| &device.id == id);
        let changed = match (at, now) {
            (Some(at), Some(now)) if devices[at] != now => {
                devices[at] = now;
                true
            }
            (None, Some(now)) => {
                devices.push(now);
                true
            }
            (Some(at), None) => {
                devices.remove(at);
                true
            }
            _ => false,
        };
        if changed {
            self.settle_selection();
        }
        changed
    }

    /// What a worker or the daemon sent; the notice to show, if any.
    pub fn update(&mut self, msg: Message) -> (bool, Option<Notice>) {
        match msg {
            Message::Started => {
                self.refresh();
                (false, None)
            }
            Message::Devices(reading) => (self.apply(reading), None),
            Message::Changed(id) => {
                let wanted = id.clone();
                self.workers.spawn(
                    move |source| source.device(&wanted),
                    move |now| Message::One(id, now),
                );
                (false, None)
            }
            Message::One(id, Ok(now)) => (self.apply_one(&id, now), None),
            Message::One(_, Err(error)) => {
                eprintln!("turmalina: a device was not read: {error}");
                (false, None)
            }
            Message::Written(id, undo, result, Some(lane)) => {
                let failed = result.is_err();
                let answer = self.update(Message::Written(id, undo, result, None));
                match self.lanes.finish(&lane) {
                    // The failure re-reads the device; what waited goes.
                    Some(_) if failed => while self.lanes.finish(&lane).is_some() {},
                    Some((write, undo)) => self.send(lane.0.clone(), write, undo, Some(lane)),
                    None => {}
                }
                answer
            }
            Message::Written(_, _, Ok(()), None) => (false, None),
            Message::Written(id, undo, Err(error), None) => {
                eprintln!("turmalina: a write was refused: {error}");
                self.undo(&id, undo);
                let wanted = id.clone();
                self.workers.spawn(
                    move |source| source.device(&wanted),
                    move |now| Message::One(id, now),
                );
                (true, Some(set_failed()))
            }
            Message::Profiles(id, Ok(read)) => {
                let mut map = self.profiles.remove(&id).unwrap_or_default();
                map.extend(read);
                self.profiles.insert(id, map);
                (true, None)
            }
            Message::Profiles(_, Err(error)) => {
                eprintln!("turmalina: the profiles were not read: {error}");
                (false, None)
            }
            Message::OpenApps(Ok(apps)) => {
                self.open_apps_menu(&apps);
                (false, None)
            }
            Message::OpenApps(Err(error)) => {
                eprintln!("turmalina: the open applications were not listed: {error}");
                (false, Some(set_failed()))
            }
            Message::Pairing(state) => (self.paired(state), None),
            Message::PairStarted(Ok(state)) => (self.paired(state), None),
            Message::PairStarted(Err(error)) => {
                eprintln!("turmalina: the pairing did not start: {error}");
                (self.paired(PairingState::Failed { reason: error }), None)
            }
            Message::Done(Ok(())) => (false, None),
            Message::Done(Err(error)) => {
                eprintln!("turmalina: a call was refused: {error}");
                (false, Some(set_failed()))
            }
            Message::CupritaOpened(Ok(())) => (false, None),
            Message::CupritaOpened(Err(error)) => {
                eprintln!("turmalina: Cuprita did not open: {error}");
                (
                    false,
                    Some(Notice {
                        icon: "circle-alert",
                        text: copy::CUPRITA_FAILED.to_owned(),
                        kind: NoticeKind::Error,
                    }),
                )
            }
        }
    }

    /// What the window itself does with an event; true when it asks for a
    /// new frame.
    pub fn on_event(&mut self, ev: &UiEvent) -> bool {
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key),
            UiEvent::Scroll(_, _, dy) => self.scroll.wheel(*dy),
            UiEvent::SliderChanged(key, level) => self.slid(*key, *level),
            _ => false,
        }
    }

    fn pressed(&mut self, key: Key) -> bool {
        if self.pairing.is_some() {
            return self.pairing_pressed(key);
        }
        if self.dialog.is_some() {
            return self.dialog_pressed(key);
        }
        if self.removing.is_some() {
            return self.removal_pressed(key);
        }
        if let Some(device) = side::device_of(self.devices(), key) {
            let id = device.id.clone();
            return self.select(id);
        }
        if key == side::add_key() || key == empty::add_key() {
            return self.open_pairing();
        }
        if key == page::cuprita_key() {
            self.workers
                .spawn(|source| source.open_cuprita(), Message::CupritaOpened);
            return false;
        }
        if key == page::recheck_key() {
            self.workers.spawn(|source| source.recheck(), Message::Done);
            return false;
        }
        for (index, tab) in [Tab::Buttons, Tab::Pointer].into_iter().enumerate() {
            if key == segment_key(&page::tabs_key(), index) {
                let changed = self.tab != tab;
                self.tab = tab;
                return changed;
            }
        }
        let Some(device) = self.current().cloned() else {
            return false;
        };
        for slot in 0..8usize {
            if key == segment_key(&page::hosts_key(), slot) {
                return match u8::try_from(slot) {
                    Ok(slot) => self.edit(Part::Host(slot), Edit::Choose(usize::from(slot))),
                    Err(_) => false,
                };
            }
        }
        if key == page::scope_key() {
            self.open_scope_menu();
            return false;
        }
        if let Some((part, index)) = segment_of(&device, key) {
            return self.edit(part, Edit::Choose(index));
        }
        match part_of(&device, key) {
            Some((part, Node::Reset)) => self.edit(part, Edit::Reset),
            Some((part, Node::Main)) => self.pressed_part(&device, part),
            None => false,
        }
    }

    /// A press on the main node of `part`'s row.
    fn pressed_part(&mut self, device: &Device, part: Part) -> bool {
        match part {
            Part::Binding(..) | Part::ThumbAction => {
                self.open_action_menu(device, part);
                false
            }
            Part::Equaliser | Part::PlayerNumber => {
                self.open_choice_menu(device, part);
                false
            }
            Part::AutoSpin
            | Part::Smooth
            | Part::Natural
            | Part::ThumbInvert
            | Part::BacklightOn
            | Part::BacklightAuto
            | Part::FnInversion
            | Part::Conversation
            | Part::VolumeSwipe
            | Part::WearPause
            | Part::MicLight
            | Part::XboxMode
            | Part::Find => self.edit(part, Edit::Toggle),
            Part::XboxRetry => {
                self.workers.spawn(|source| source.recheck(), Message::Done);
                false
            }
            Part::Cap(at) => {
                let changed = self.top_key != usize::from(at);
                self.top_key = usize::from(at);
                changed
            }
            Part::Host(at) | Part::Swatch(at) => self.edit(part, Edit::Choose(usize::from(at))),
            Part::Custom => {
                let Some((rgb, _)) = gamepad::light(device) else {
                    return false;
                };
                self.field_text = Some((colour::HEX_FIELD, colour::hex_text(rgb)));
                self.dialog = Some(Editing {
                    part,
                    kind: DialogKind::Colour(ColourDialog::new(rgb)),
                });
                true
            }
            Part::Vibrate => {
                let id = device.id.clone();
                self.workers
                    .spawn(move |source| source.test_vibration(&id), Message::Done);
                false
            }
            Part::Speed
            | Part::Threshold
            | Part::ThumbSpeed
            | Part::BacklightLevel
            | Part::AmbientLevel
            | Part::Strength
            | Part::NoiseMode
            | Part::Brightness
            | Part::Trigger => false,
        }
    }

    /// An answer to the removal question; nothing is written before it.
    fn removal_pressed(&mut self, key: Key) -> bool {
        if key == confirm_key(REMOVE_PROFILE) {
            if let Some((id, app)) = self.removing.take() {
                self.commit(&id, Write::RemoveProfile(app));
            }
            return true;
        }
        key == cancel_key(REMOVE_PROFILE) && self.removing.take().is_some()
    }

    /// Opens the pairing modal and asks the daemon to start searching.
    fn open_pairing(&mut self) -> bool {
        if self.pairing.is_some() {
            return false;
        }
        self.pairing = Some(PairingState::Searching);
        self.adding = true;
        self.start_search();
        true
    }

    fn start_search(&self) {
        self.workers
            .spawn(|source| source.pair_start(), Message::PairStarted);
    }

    /// The daemon's pairing state `state`; true when the modal changed. An
    /// idle receiver after a search says nothing new.
    fn paired(&mut self, state: PairingState) -> bool {
        if self.pairing.is_none() || state == PairingState::Idle {
            return false;
        }
        self.pairing = Some(state);
        true
    }

    /// Closes the pairing modal, stopping a search that is still running.
    fn close_pairing(&mut self) -> bool {
        let open = self.pairing.as_ref().is_some_and(pairing::is_open);
        if open {
            self.workers
                .spawn(|source| source.pair_cancel(), Message::Done);
        }
        self.adding = false;
        self.pairing.take().is_some()
    }

    fn pairing_pressed(&mut self, key: Key) -> bool {
        if key == dialogs::cancel_key() {
            return self.close_pairing();
        }
        if key == pairing::retry_key() {
            self.pairing = Some(PairingState::Searching);
            self.start_search();
            return true;
        }
        if key == pairing::cuprita_key() {
            self.workers
                .spawn(|source| source.open_cuprita(), Message::CupritaOpened);
            return false;
        }
        if let Some(PairingState::Found { devices }) = &self.pairing {
            if let Some(found) = devices
                .iter()
                .enumerate()
                .find_map(|(at, found)| (pairing::candidate_key(at) == key).then_some(found))
            {
                let address = found.address.clone();
                self.workers
                    .spawn(move |source| source.pair_choose(&address), Message::Done);
            }
        }
        false
    }

    fn dialog_pressed(&mut self, key: Key) -> bool {
        if key == dialogs::cancel_key() {
            self.dialog = None;
            return true;
        }
        if key == dialogs::accept_key()
            || key == dialogs::command_field_key()
            || key == colour::hex_key()
        {
            return self.accept_dialog();
        }
        false
    }

    /// "Aceptar": applies what the dialog holds and closes it.
    fn accept_dialog(&mut self) -> bool {
        let Some(editing) = &self.dialog else {
            return false;
        };
        let edit = match &editing.kind {
            DialogKind::Chord(dialog) => dialog.chord().map(Action::Keys).map(Edit::Action),
            DialogKind::Command(dialog) => {
                dialog.argv().ok().map(Action::Command).map(Edit::Action)
            }
            DialogKind::Colour(dialog) => dialog.colour().map(Edit::Colour),
        };
        let Some(edit) = edit else {
            return false;
        };
        let part = editing.part;
        self.dialog = None;
        self.edit(part, edit);
        true
    }

    /// What a slider reports.
    fn slid(&mut self, key: Key, level: u8) -> bool {
        if let Some(Editing {
            kind: DialogKind::Colour(dialog),
            ..
        }) = &mut self.dialog
        {
            if key != colour::hue_key() {
                return false;
            }
            dialog.slid(level);
            self.field_text = Some((colour::HEX_FIELD, dialog.text.clone()));
            return true;
        }
        let Some(device) = self.current() else {
            return false;
        };
        match part_of(device, key) {
            Some((part, Node::Main)) => self.edit(part, Edit::Level(level)),
            _ => false,
        }
    }

    /// What the page shows beyond the device.
    pub fn shown(&self) -> Shown {
        let profiles = self
            .selected
            .as_ref()
            .and_then(|id| self.profiles.get(id))
            .cloned()
            .unwrap_or_default();
        Shown {
            tab: self.tab,
            scope: self.scope.clone(),
            profiles,
            top_key: self.top_key,
        }
    }

    /// The write `edit` of `part` means for `device` under what is shown.
    pub fn plan(device: &Device, shown: &Shown, part: Part, edit: Edit) -> Option<Write> {
        let app = shown.scope.app().to_owned();
        let in_app = matches!(shown.scope, Scope::App(_));
        match part {
            Part::Binding(control, slot) => {
                let base = buttons::base_binding(device, control);
                let now = buttons::binding(device, shown, control);
                let action = match (slot, edit) {
                    (Slot::Whole, Edit::Action(action)) => now.with_single(action),
                    (Slot::Whole, Edit::Reset) if in_app => base.clone(),
                    (Slot::Gesture(which), Edit::Action(action)) => {
                        let plain = action_menu::plain(&action)?;
                        let gestures = match now {
                            Action::Gestures(gestures) => gestures,
                            _ => Default::default(),
                        };
                        Action::Gestures(buttons::with_gesture(gestures, which, plain))
                    }
                    (Slot::Gesture(which), Edit::Reset) if in_app => {
                        let Action::Gestures(shown_gestures) = now else {
                            return None;
                        };
                        let base_gestures = match &base {
                            Action::Gestures(gestures) => gestures.clone(),
                            _ => Default::default(),
                        };
                        let plain = buttons::gesture(&base_gestures, which);
                        Action::Gestures(buttons::with_gesture(shown_gestures, which, plain))
                    }
                    (Slot::Double, Edit::Action(action)) => {
                        now.with_double(action_menu::plain(&action)?)?
                    }
                    (Slot::Double, Edit::Reset) if in_app => {
                        let base_double = base.double().cloned();
                        now.with_double(base_double.unwrap_or(PlainAction::Nothing))?
                    }
                    _ => return None,
                };
                if in_app && action == base {
                    return Some(Write::Field {
                        app,
                        field: ProfileField::Binding {
                            control,
                            action: None,
                        },
                    });
                }
                Some(Write::Binding {
                    app,
                    control,
                    action,
                })
            }
            Part::Speed => {
                let range = pointer::speed_range(device)?;
                let base = profiles::base_speed(device)?;
                let value = match edit {
                    Edit::Level(level) => pointer::speed_at(range, level),
                    Edit::Reset => base,
                    _ => return None,
                };
                if in_app {
                    let field = (value != base).then_some(value);
                    Some(Write::Field {
                        app,
                        field: ProfileField::PointerSpeed(field),
                    })
                } else {
                    Some(Write::Set(SetValue::PointerSpeed(value)))
                }
            }
            Part::AutoSpin | Part::Threshold | Part::Smooth | Part::Natural => {
                let base = profiles::base_wheel(device)?;
                let now = pointer::wheel(device, shown)?;
                let mut next = now.clone();
                match (part, edit) {
                    (Part::AutoSpin, Edit::Toggle) => next.auto_free_spin = !now.auto_free_spin,
                    (Part::AutoSpin, Edit::Reset) => next.auto_free_spin = base.auto_free_spin,
                    (Part::Threshold, Edit::Level(level)) => {
                        next.threshold = level.min(pointer::THRESHOLD_MAX);
                    }
                    (Part::Threshold, Edit::Reset) => next.threshold = base.threshold,
                    (Part::Smooth, Edit::Toggle) => next.smooth = !now.smooth,
                    (Part::Smooth, Edit::Reset) => next.smooth = base.smooth,
                    (Part::Natural, Edit::Toggle) => next.natural = !now.natural,
                    (Part::Natural, Edit::Reset) => next.natural = base.natural,
                    _ => return None,
                }
                if in_app {
                    let own = (next != base).then_some(next);
                    return Some(Write::Field {
                        app,
                        field: ProfileField::Wheel(own),
                    });
                }
                Some(Write::Set(match part {
                    Part::AutoSpin => SetValue::FreeSpinAuto(next.auto_free_spin),
                    Part::Threshold => SetValue::FreeSpinThreshold(next.threshold),
                    Part::Smooth => SetValue::SmoothScroll(next.smooth),
                    _ => SetValue::NaturalScroll(next.natural),
                }))
            }
            Part::ThumbAction | Part::ThumbSpeed | Part::ThumbInvert => {
                let base = profiles::base_thumb(device)?;
                let now = pointer::thumb(device, shown)?;
                let mut next = now.clone();
                match (part, edit) {
                    (Part::ThumbAction, Edit::Action(action)) => next.action = action,
                    (Part::ThumbAction, Edit::Reset) => next.action = base.action.clone(),
                    (Part::ThumbSpeed, Edit::Level(level)) => {
                        next.speed = level.clamp(1, pointer::THUMB_SPEED_MAX);
                    }
                    (Part::ThumbSpeed, Edit::Reset) => next.speed = base.speed,
                    (Part::ThumbInvert, Edit::Toggle) => next.inverted = !now.inverted,
                    (Part::ThumbInvert, Edit::Reset) => next.inverted = base.inverted,
                    _ => return None,
                }
                if in_app {
                    let own = (next != base).then_some(next);
                    return Some(Write::Field {
                        app,
                        field: ProfileField::ThumbWheel(own),
                    });
                }
                Some(Write::Set(match part {
                    Part::ThumbAction => SetValue::ThumbWheelAction(next.action),
                    Part::ThumbSpeed => SetValue::ThumbWheelSpeed(next.speed),
                    _ => SetValue::ThumbWheelInverted(next.inverted),
                }))
            }
            Part::Find => match edit {
                Edit::Toggle => Some(Write::Find(!earbuds::find_on(device)?)),
                _ => None,
            },
            other => pages::set_of(device, other, &edit).map(Write::Set),
        }
    }

    /// Edits `part` of the selected device; true when the window changed.
    pub fn edit(&mut self, part: Part, edit: Edit) -> bool {
        let Some(device) = self.current().cloned() else {
            return false;
        };
        let shown = self.shown();
        match Turmalina::plan(&device, &shown, part, edit) {
            Some(write) => {
                self.commit(&device.id, write);
                true
            }
            None => false,
        }
    }

    /// Shows `write` now and sends it from a worker; the answer undoes it
    /// when the daemon refuses.
    pub fn commit(&mut self, id: &DeviceId, write: Write) {
        let undo = self.begin(id, &write);
        match Lane::of(id, &write) {
            Some(lane) => {
                if let Some((write, undo)) = self.lanes.start(lane.clone(), write, undo) {
                    self.send(id.clone(), write, undo, Some(lane));
                }
            }
            None => self.send(id.clone(), write, undo, None),
        }
    }

    fn send(&mut self, device: DeviceId, write: Write, undo: Undo, lane: Option<Lane>) {
        let target = device.clone();
        let answer_lane = lane.clone();
        let started = self.workers.spawn(
            move |source| run(source, &target, &write),
            move |result| Message::Written(device, undo, result, answer_lane),
        );
        // Without a worker no answer comes back to free the lane.
        if let (false, Some(lane)) = (started, lane) {
            while self.lanes.finish(&lane).is_some() {}
        }
    }

    /// Applies `write` to what the window shows and keeps what it replaced.
    pub fn begin(&mut self, id: &DeviceId, write: &Write) -> Undo {
        match write {
            Write::Set(value) => self.apply_capabilities(id, |capability| {
                capability.apply(value);
            }),
            Write::Find(on) => self.apply_capabilities(id, |capability| {
                capability.apply(&SetValue::Find(*on));
            }),
            Write::Binding {
                app,
                control,
                action,
            } if app.is_empty() => {
                let value = SetValue::Binding {
                    control: *control,
                    action: action.clone(),
                };
                self.apply_capabilities(id, |capability| {
                    capability.apply(&value);
                })
            }
            Write::Binding {
                app,
                control,
                action,
            } => self.profile_edit(id, app, |profile| {
                profile.bindings.insert(*control, action.clone());
            }),
            Write::Field { app, field } => self.profile_edit(id, app, |profile| match field {
                ProfileField::PointerSpeed(value) => profile.pointer_speed = own(*value),
                ProfileField::Wheel(value) => profile.wheel = own(value.clone()),
                ProfileField::ThumbWheel(value) => profile.thumb_wheel = own(value.clone()),
                ProfileField::Binding { control, action } => match action {
                    Some(action) => {
                        profile.bindings.insert(*control, action.clone());
                    }
                    None => {
                        profile.bindings.remove(control);
                    }
                },
            }),
            Write::AddProfile(app) => self.profile_edit(id, app.as_str(), |_| {}),
            Write::RemoveProfile(app) => {
                let before = self
                    .profiles
                    .get_mut(id)
                    .and_then(|profiles| profiles.remove(app));
                if self.scope == Scope::App(app.clone()) {
                    self.scope = Scope::All;
                }
                Undo::Profile {
                    app: app.clone(),
                    before,
                }
            }
        }
    }

    fn apply_capabilities(&mut self, id: &DeviceId, change: impl Fn(&mut Capability)) -> Undo {
        let mut before = Vec::new();
        if let Link::Up(devices) = &mut self.link {
            if let Some(device) = devices.iter_mut().find(|device| &device.id == id) {
                before = device.capabilities.clone();
                device.capabilities.iter_mut().for_each(change);
            }
        }
        Undo::Capabilities(before)
    }

    fn profile_edit(
        &mut self,
        id: &DeviceId,
        app: &str,
        change: impl FnOnce(&mut Profile),
    ) -> Undo {
        let Ok(app) = AppId::new(app) else {
            return Undo::Capabilities(Vec::new());
        };
        let profiles = self.profiles.entry(id.clone()).or_default();
        let before = profiles.get(&app).cloned();
        change(profiles.entry(app.clone()).or_default());
        Undo::Profile { app, before }
    }

    /// Puts back what `undo` kept.
    pub fn undo(&mut self, id: &DeviceId, undo: Undo) {
        match undo {
            Undo::Capabilities(before) => {
                if before.is_empty() {
                    return;
                }
                if let Link::Up(devices) = &mut self.link {
                    if let Some(device) = devices.iter_mut().find(|device| &device.id == id) {
                        device.capabilities = before;
                    }
                }
            }
            Undo::Profile { app, before } => {
                let profiles = self.profiles.entry(id.clone()).or_default();
                match before {
                    Some(profile) => {
                        profiles.insert(app, profile);
                    }
                    None => {
                        profiles.remove(&app);
                    }
                }
            }
        }
    }

    fn open_action_menu(&mut self, device: &Device, part: Part) {
        let shown = self.shown();
        let (current, target) = match part {
            Part::Binding(control, slot) => {
                let now = buttons::binding(device, &shown, control);
                let gestures = buttons::controls(device)
                    .iter()
                    .any(|candidate| candidate.id == control && candidate.gestures);
                let current = match (slot, &now) {
                    (Slot::Gesture(which), Action::Gestures(set)) => {
                        Action::from(buttons::gesture(set, which))
                    }
                    (Slot::Double, now) => {
                        now.double().cloned().map_or(Action::Nothing, Action::from)
                    }
                    _ => now.single(),
                };
                (
                    current,
                    action_menu::Target {
                        natural: (slot != Slot::Double).then(|| copy::natural_action(control.0)),
                        gestures,
                    },
                )
            }
            _ => {
                let Some(thumb) = pointer::thumb(device, &shown) else {
                    return;
                };
                (
                    thumb.action,
                    action_menu::Target {
                        natural: Some(copy::THUMB_SCROLL_HORIZONTAL),
                        gestures: false,
                    },
                )
            }
        };
        let nested = matches!(part, Part::Binding(_, Slot::Gesture(_) | Slot::Double));
        let menu = action_menu::build(&current, target, nested);
        self.pending_menu = Some((part.key(Node::Main), menu.items));
        self.menu = Some(OpenMenu::Action {
            part,
            picks: menu.picks,
        });
    }

    /// The drop-down of the equaliser's presets or of the player number.
    fn open_choice_menu(&mut self, device: &Device, part: Part) {
        let entry = |label: &str, current: bool| MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Choice { current },
            icon: current.then_some(MenuIcon::Semantic("check")),
            ..MenuItem::default()
        };
        let items: Vec<MenuItem> = match part {
            Part::Equaliser => {
                let now = earbuds::preset(device);
                earbuds::presets(device)
                    .iter()
                    .map(|preset| entry(copy::eq_preset(*preset), Some(*preset) == now))
                    .collect()
            }
            _ => {
                let now = gamepad::player_number(device);
                (0..=gamepad::PLAYERS)
                    .map(|number| entry(&gamepad::player_name(number), Some(number) == now))
                    .collect()
            }
        };
        self.pending_menu = Some((part.key(Node::Main), items));
        self.menu = Some(OpenMenu::Choice(part));
    }

    fn open_scope_menu(&mut self) {
        let Some(id) = self.selected.clone() else {
            return;
        };
        let profiles = self.profiles.get(&id).cloned().unwrap_or_default();
        let mut items = Vec::new();
        let mut picks = Vec::new();
        let choice = |label: &str, current: bool, icon: &'static str| MenuItem {
            label: label.to_owned(),
            kind: MenuItemKind::Choice { current },
            icon: Some(MenuIcon::Semantic(if current { "check" } else { icon })),
            ..MenuItem::default()
        };
        items.push(choice(
            copy::ALL_APPS,
            self.scope == Scope::All,
            "view-grid",
        ));
        picks.push(Some(ScopePick::All));
        for app in profiles.keys() {
            items.push(choice(
                app.as_str(),
                self.scope == Scope::App(app.clone()),
                "app-window",
            ));
            picks.push(Some(ScopePick::App(app.clone())));
        }
        items.push(MenuItem::separator());
        picks.push(None);
        items.push(MenuItem {
            label: copy::NEW_PROFILE.to_owned(),
            icon: Some(MenuIcon::Semantic("plus")),
            ..MenuItem::default()
        });
        picks.push(Some(ScopePick::New));
        if let Scope::App(app) = &self.scope {
            items.push(MenuItem {
                label: copy::remove_profile(app.as_str()),
                kind: MenuItemKind::Destructive,
                icon: Some(MenuIcon::Semantic("x")),
                ..MenuItem::default()
            });
            picks.push(Some(ScopePick::Remove(app.clone())));
        }
        self.pending_menu = Some((page::scope_key(), items));
        self.menu = Some(OpenMenu::Scope(picks));
    }

    /// The menu of the applications that can get a profile.
    fn open_apps_menu(&mut self, apps: &[String]) {
        let taken = self
            .selected
            .as_ref()
            .and_then(|id| self.profiles.get(id))
            .cloned()
            .unwrap_or_default();
        let mut items = Vec::new();
        let mut picks = Vec::new();
        for app in apps {
            let Ok(app) = AppId::new(app) else { continue };
            if taken.contains_key(&app) {
                continue;
            }
            items.push(MenuItem {
                label: app.as_str().to_owned(),
                icon: Some(MenuIcon::Semantic("app-window")),
                ..MenuItem::default()
            });
            picks.push(Some(app));
        }
        if items.is_empty() {
            items.push(MenuItem {
                label: copy::NO_OPEN_APPS.to_owned(),
                enabled: false,
                ..MenuItem::default()
            });
            picks.push(None);
        }
        self.pending_menu = Some((page::scope_key(), items));
        self.menu = Some(OpenMenu::Apps(picks));
    }

    /// The menu to open now, with the node it hangs under.
    pub fn take_menu(&mut self) -> Option<(Key, Vec<MenuItem>)> {
        self.pending_menu.take()
    }

    /// A notice raised outside a handler that has the window's context.
    pub fn take_notice(&mut self) -> Option<Notice> {
        self.pending_notice.take()
    }

    /// Item `index` of the menu opened last was chosen.
    pub fn picked(&mut self, index: usize) -> bool {
        let Some(menu) = self.menu.take() else {
            return false;
        };
        match menu {
            OpenMenu::Action { part, picks } => match picks.into_iter().nth(index).flatten() {
                Some(Pick::Set(action)) => self.edit(part, Edit::Action(action)),
                Some(Pick::Chord) => {
                    self.dialog = Some(Editing {
                        part,
                        kind: DialogKind::Chord(ChordDialog::default()),
                    });
                    true
                }
                Some(Pick::Command) => {
                    self.dialog = Some(Editing {
                        part,
                        kind: DialogKind::Command(CommandDialog::default()),
                    });
                    true
                }
                None => false,
            },
            OpenMenu::Scope(picks) => match picks.into_iter().nth(index).flatten() {
                Some(ScopePick::All) => {
                    self.scope = Scope::All;
                    true
                }
                Some(ScopePick::App(app)) => {
                    self.scope = Scope::App(app);
                    true
                }
                Some(ScopePick::New) => {
                    self.workers
                        .spawn(|source| source.open_apps(), Message::OpenApps);
                    false
                }
                Some(ScopePick::Remove(app)) => {
                    self.removing = self.selected.clone().map(|id| (id, app));
                    true
                }
                None => false,
            },
            OpenMenu::Choice(part) => self.edit(part, Edit::Choose(index)),
            OpenMenu::Apps(picks) => match picks.into_iter().nth(index).flatten() {
                Some(app) => {
                    if let Some(id) = self.selected.clone() {
                        self.commit(&id, Write::AddProfile(app.clone()));
                        self.scope = Scope::App(app);
                    }
                    true
                }
                None => false,
            },
        }
    }

    /// The dialog to show over the window.
    pub fn dialog_view(&self, cx: &ViewCx<'_>) -> Option<View> {
        if let Some(state) = &self.pairing {
            return Some(pairing::view(state, cx));
        }
        if let Some((_, app)) = &self.removing {
            let spec = Confirm {
                title: &copy::remove_profile_title(app.as_str()),
                body: Some(copy::REMOVE_PROFILE_BODY),
                verb: copy::REMOVE,
                busy: false,
            };
            return Some(confirm(REMOVE_PROFILE, spec, cx));
        }
        self.dialog.as_ref().map(|editing| match &editing.kind {
            DialogKind::Chord(dialog) => dialogs::chord_view(dialog, cx),
            DialogKind::Command(dialog) => dialogs::command_view(dialog, cx),
            DialogKind::Colour(dialog) => colour::view(dialog, cx),
        })
    }

    /// Whether the chord dialog is waiting for keys.
    pub fn capturing(&self) -> bool {
        matches!(
            self.dialog,
            Some(Editing {
                kind: DialogKind::Chord(_),
                ..
            })
        )
    }

    /// A shortcut of the chord table fired: its keys go to the dialog.
    pub fn captured(&mut self, id: u16) -> bool {
        let Some(Editing {
            kind: DialogKind::Chord(dialog),
            ..
        }) = &mut self.dialog
        else {
            return false;
        };
        match dialogs::captured(id) {
            Some(Captured::Keys(keys)) => {
                dialog.press(&keys);
                true
            }
            Some(Captured::Unknown) => {
                self.pending_notice = Some(Notice {
                    icon: "circle-alert",
                    text: copy::CHORD_UNKNOWN_KEY.to_owned(),
                    kind: NoticeKind::Error,
                });
                false
            }
            None => false,
        }
    }

    /// The command field's text changed.
    pub fn typed(&mut self, text: &str) -> bool {
        match &mut self.dialog {
            Some(Editing {
                kind: DialogKind::Command(dialog),
                ..
            }) => {
                text.clone_into(&mut dialog.text);
                true
            }
            Some(Editing {
                kind: DialogKind::Colour(dialog),
                ..
            }) => {
                dialog.typed(text);
                true
            }
            _ => false,
        }
    }

    /// The hex field's own text typed while the colour dialog is open.
    pub fn take_field_text(&mut self) -> Option<(celestina_ui::FieldId, String)> {
        self.field_text.take()
    }

    /// The whole window for `cx`, in the suite's page frame.
    pub fn window(&self, cx: &ViewCx<'_>) -> View {
        let size = cx.size;
        let metrics = cx.theme.metrics;
        // What the frame leaves for the content, beside and under it.
        let main_width = celestina_app::page::content_width(cx.theme, size.0);
        let main_height = (size.1 - metrics.title_band - metrics.window_margin).max(0.0);
        // The start screen centres in the pane beside the list, not the window.
        let pane_cx = ViewCx {
            size: (main_width, main_height + metrics.title_band),
            ..*cx
        };
        let (title, content) = match (&self.link, self.current()) {
            (Link::Down(_), _) => (copy::SECTION, Some(empty::down(cx))),
            (Link::Up(devices), _) if devices.is_empty() => {
                (copy::SECTION, Some(empty::view(&pane_cx)))
            }
            (_, Some(device)) => (device.name.as_str(), None),
            _ => (copy::SECTION, None),
        };
        let pane = view::col(Key::named("turmalina-main")).size(main_width, main_height);
        let main = match (content, self.current()) {
            (Some(content), _) => pane.child(content),
            (None, Some(device)) => {
                let column = column(main_width, page::build_with(device, &self.shown(), cx));
                pane.child(scroll_area(scroll_key(), &self.scroll, main_height, column))
            }
            (None, None) => pane,
        };
        let selected = if self.adding {
            None
        } else {
            self.selected.as_ref()
        };
        let extras = self.bar_extras();
        let trailing_width = extras
            .as_ref()
            .map_or(0.0, |extras| bar_end_width(extras, cx));
        let spec = Frame {
            brand: Some(copy::APP_NAME),
            leading: None,
            title,
            search: None,
            search_open: false,
            trailing: extras.map(|extras| bar_end(extras, cx)),
            trailing_width,
            nav: Some(side::view(self.devices(), selected, size.0, cx)),
            content: main,
        };
        frame(side::PREFIX, spec, cx)
    }

    /// The tab and the profile the bar shows, for a device that has them.
    fn bar_extras(&self) -> Option<(Tab, String)> {
        let device = self.current().filter(|device| page::has_tabs(device))?;
        let scope = match &self.scope {
            Scope::App(app)
                if self
                    .profiles
                    .get(&device.id)
                    .is_some_and(|p| p.contains_key(app)) =>
            {
                app.as_str().to_owned()
            }
            _ => copy::ALL_APPS.to_owned(),
        };
        Some((self.tab, scope))
    }
}

/// The page, in a column that starts on the title's line.
fn column(main_width: f32, page: View) -> View {
    view::col(Key::named("turmalina-column"))
        .width(main_width)
        .child(page)
}

/// The key of the area the page scrolls in.
pub fn scroll_key() -> Key {
    Key::named("turmalina-scroll")
}

/// An upper bound of the width of what [`bar_end`] draws: both tabs, the
/// selector's words, its chevron and the gap between them.
fn bar_end_width((_, scope): &(Tab, String), cx: &ViewCx<'_>) -> f32 {
    let theme = cx.theme;
    let tab = |words: &str| estimated_width(words, theme.type_scale.body) + 2.0 * theme.spacing.md;
    let select = estimated_width(scope, theme.type_scale.row_secondary)
        + 2.0 * celestina_tokens::control::BUTTON_PADDING_HORIZONTAL
        + celestina_tokens::icon::SM
        + theme.spacing.sm;
    tab(copy::TAB_BUTTONS) + tab(copy::TAB_POINTER) + theme.spacing.sm + select
}

/// A mouse's tabs and profile selector, at the end of the title band.
fn bar_end((tab, scope): (Tab, String), cx: &ViewCx<'_>) -> View {
    let at = usize::from(tab == Tab::Pointer);
    look::at_end(look::middle(
        view::row(Key::named("turmalina-bar-end"))
            .gap(cx.theme.spacing.sm)
            .shrink(0.0)
            .child(segmented(
                page::tabs_key(),
                &[copy::TAB_BUTTONS, copy::TAB_POINTER],
                at,
                cx,
            ))
            .child(select(page::scope_key(), &scope, true, cx)),
    ))
}

fn set_failed() -> Notice {
    Notice {
        icon: "circle-alert",
        text: copy::SET_FAILED.to_owned(),
        kind: NoticeKind::Error,
    }
}

fn own<T>(value: Option<T>) -> Field<T> {
    match value {
        Some(value) => Field::Own(value),
        None => Field::Inherit,
    }
}

/// The work of a write, on a worker.
fn run(source: &dyn Source, id: &DeviceId, write: &Write) -> Result<(), String> {
    match write {
        Write::Set(value) => source.set(id, value),
        Write::Binding {
            app,
            control,
            action,
        } => source.set_binding(id, app, *control, action),
        Write::Field { app, field } => source.set_profile_field(id, app, field),
        Write::AddProfile(app) => source.add_profile(id, app.as_str()),
        Write::RemoveProfile(app) => source.remove_profile(id, app.as_str()),
        Write::Find(on) => source.find(id, *on),
    }
}

impl Turmalina {
    /// Hands the window what a handler left for it: a menu to open, a
    /// notice to show.
    fn flush(&mut self, cx: &mut AppCx<'_>) {
        if let Some((anchor, items)) = self.take_menu() {
            cx.open_menu(anchor, items);
        }
        if let Some(notice) = self.take_notice() {
            cx.show_notice(notice);
        }
        if let Some((field, text)) = self.take_field_text() {
            cx.set_field_text(field, &text);
        }
    }
}

impl App for Turmalina {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        self.window(cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        let mut changed = self.on_event(&ev);
        if let UiEvent::FieldChanged(field) = &ev {
            if *field == dialogs::COMMAND_FIELD || *field == colour::HEX_FIELD {
                let text = cx.field_text(*field).map(str::to_owned).unwrap_or_default();
                changed |= self.typed(&text);
            }
        }
        self.flush(cx);
        if changed {
            cx.redraw();
        }
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        let (changed, notice) = self.update(msg);
        if let Some(notice) = notice {
            cx.show_notice(notice);
        }
        self.flush(cx);
        if changed {
            cx.redraw();
        }
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.captured(id) {
            cx.redraw();
        }
        self.flush(cx);
    }

    fn shortcut_in_modal(&self, _id: u16) -> bool {
        self.capturing()
    }

    fn claims_shortcut(
        &self,
        _id: u16,
        _window: Option<celestina_app::WindowId>,
        _focused: Option<Key>,
        _text_focused: bool,
    ) -> bool {
        self.capturing()
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        if self.picked(index) {
            cx.redraw();
        }
        self.flush(cx);
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        self.dialog_view(cx)
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        self.close_pairing();
        self.dialog = None;
        self.removing = None;
        cx.redraw();
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(scroll_key(), cx);
    }
}
