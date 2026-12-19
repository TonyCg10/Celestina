//! The Audio section (plan CUP-4, unit R2): the default output and input with
//! their volume and mute, one row per application with its own volume and
//! mute, and the card profile. The domain is `cuprita-core`'s `Audio` trait;
//! its calls run on the section's own worker (`worker`), which answers each
//! batch of commands with a fresh read.
//!
//! Between a change and the answer that includes it the section shows its own
//! edit (`State::pending`), so a drag follows the pointer and an older read
//! never pulls the slider back.

use std::{
    sync::mpsc::{channel, Sender},
    time::{Duration, Instant},
};

use celestina_app::{Key, MenuItem, MenuItemKind, Notice, NoticeKind, UiEvent, View, ViewCx};
use cuprita_core::{
    error::AudioError,
    model::{AudioEndpoint, AudioSnapshot, AudioStream, CardProfile, EndpointKind},
    volume::clamp_volume,
};

use crate::{
    app::Message,
    copy,
    fake::Mode,
    section::{Reaction, SectionMessage, SectionView},
    worker::{Start, Workers},
};

mod view;
pub mod worker;

#[cfg(test)]
mod tests;

pub use view::Slot;
pub use worker::Msg;
use worker::{Change, Command, Engine};

/// The key of the control that opens the menu of the endpoints of `kind`.
pub fn select_key(kind: EndpointKind) -> Key {
    match kind {
        EndpointKind::Sink => Key::named("cuprita-audio-sink-select"),
        EndpointKind::Source => Key::named("cuprita-audio-source-select"),
    }
}

/// The key of the control that opens the profiles of card `card`.
pub fn profile_key(card: u32) -> Key {
    Key::indexed("cuprita-audio-profile-select", u64::from(card))
}

/// The key of the retry button of the error state.
pub fn retry_key() -> Key {
    Key::named("cuprita-audio-retry")
}

/// How long the first read may take before the section gives up and offers
/// to try again.
pub const FIRST_READ_DEADLINE: Duration = Duration::from_secs(10);

/// What the section shows: the last good read with its own edits laid over
/// it, or the error that replaced it.
#[derive(Debug, Default)]
pub struct State {
    snapshot: Option<AudioSnapshot>,
    error: Option<AudioError>,
    /// Which worker the section listens to; an answer of another is stale.
    epoch: u64,
    next_seq: u64,
    pending: Vec<Pending>,
    /// Since when nothing has been read (the first frame that saw it).
    waiting_since: Option<Instant>,
    /// Why the connection is not watched, if it is not.
    watch: Option<AudioError>,
    /// The last failure said in a notice, so a burst says it once.
    last_notice: Option<AudioError>,
}

/// An edit the worker has not answered yet.
#[derive(Debug)]
struct Pending {
    id: u32,
    seq: u64,
    volume: Option<f32>,
    muted: Option<bool>,
}

impl State {
    pub fn new() -> State {
        State::default()
    }

    /// Nothing has been read yet.
    pub fn loading(&self) -> bool {
        self.snapshot.is_none() && self.error.is_none()
    }

    /// The failure that replaces the section, if any.
    pub fn error(&self) -> Option<&AudioError> {
        self.error.as_ref()
    }

    /// Back to nothing read; the error and the wait start over.
    fn wait(&mut self) {
        self.error = None;
        self.snapshot = None;
        self.pending.clear();
        self.waiting_since = None;
        self.watch = None;
    }

    /// A worker starts: its answers are the only ones that count from now.
    fn restart(&mut self) -> u64 {
        self.epoch += 1;
        self.wait();
        self.last_notice = None;
        self.epoch
    }

    /// The section cannot reach its worker or the backend.
    fn fail(&mut self, error: AudioError) {
        self.error = Some(error);
        self.snapshot = None;
        self.pending.clear();
    }

    /// Why the connection is not watched, if it is not.
    pub fn watch_error(&self) -> Option<&AudioError> {
        self.watch.as_ref()
    }

    /// A frame at `now`: gives up when the first read takes longer than
    /// [`FIRST_READ_DEADLINE`]. True while it is still waiting.
    pub fn expire(&mut self, now: Instant) -> bool {
        if !self.loading() {
            self.waiting_since = None;
            return false;
        }
        let since = *self.waiting_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= FIRST_READ_DEADLINE {
            self.fail(AudioError::Unavailable);
            return false;
        }
        true
    }

    /// Takes a worker's message; the failure of a change, which the section
    /// says in a notice, comes back (once per failure until a read succeeds).
    pub fn apply(&mut self, msg: Msg) -> Option<AudioError> {
        match msg {
            Msg::Loaded {
                epoch,
                applied,
                result,
                watch,
            } => {
                if epoch != self.epoch {
                    return None;
                }
                self.watch = watch;
                match result {
                    Ok(snapshot) => {
                        self.pending.retain(|p| p.seq > applied);
                        self.snapshot = Some(snapshot);
                        self.error = None;
                        self.last_notice = None;
                    }
                    Err(error) => self.fail(error),
                }
                None
            }
            Msg::Failed { epoch, error } => {
                if epoch != self.epoch || self.last_notice.as_ref() == Some(&error) {
                    return None;
                }
                self.last_notice = Some(error.clone());
                Some(error)
            }
            Msg::Lost { epoch } => {
                if epoch == self.epoch {
                    self.fail(AudioError::Unavailable);
                }
                None
            }
        }
    }

    /// The number of the next change the section sends.
    fn issue(&mut self) -> u64 {
        self.next_seq += 1;
        self.next_seq
    }

    /// Remembers an edit until an answer includes it.
    fn note(&mut self, id: u32, volume: Option<f32>, muted: Option<bool>) -> u64 {
        let seq = self.issue();
        match self.pending.iter_mut().find(|p| p.id == id) {
            Some(p) => {
                p.seq = seq;
                p.volume = volume.or(p.volume);
                p.muted = muted.or(p.muted);
            }
            None => self.pending.push(Pending {
                id,
                seq,
                volume,
                muted,
            }),
        }
        seq
    }

    fn pending_of(&self, id: u32) -> Option<&Pending> {
        self.pending.iter().find(|p| p.id == id)
    }

    /// The endpoints of `kind` as shown: the backend's, with the section's
    /// unanswered edits.
    pub fn endpoints(&self, kind: EndpointKind) -> Vec<AudioEndpoint> {
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };
        snapshot
            .endpoints
            .iter()
            .filter(|e| e.kind == kind)
            .cloned()
            .map(|mut e| {
                if let Some(p) = self.pending_of(e.id) {
                    e.volume = p.volume.unwrap_or(e.volume);
                    e.muted = p.muted.unwrap_or(e.muted);
                }
                e
            })
            .collect()
    }

    /// The default endpoint of `kind`.
    pub fn default_of(&self, kind: EndpointKind) -> Option<AudioEndpoint> {
        self.endpoints(kind).into_iter().find(|e| e.default)
    }

    /// The applications that play or record, as shown.
    pub fn streams(&self) -> Vec<AudioStream> {
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };
        snapshot
            .streams
            .iter()
            .cloned()
            .map(|mut s| {
                if let Some(p) = self.pending_of(s.id) {
                    s.volume = p.volume.unwrap_or(s.volume);
                    s.muted = p.muted.unwrap_or(s.muted);
                }
                s
            })
            .collect()
    }

    /// The profiles worth a choice: those of the cards that have more than
    /// one, grouped by card.
    pub fn profile_groups(&self) -> Vec<(u32, Vec<CardProfile>)> {
        let Some(snapshot) = &self.snapshot else {
            return Vec::new();
        };
        let mut groups: Vec<(u32, Vec<CardProfile>)> = Vec::new();
        for profile in &snapshot.profiles {
            match groups.iter_mut().find(|(card, _)| *card == profile.card_id) {
                Some((_, profiles)) => profiles.push(profile.clone()),
                None => groups.push((profile.card_id, vec![profile.clone()])),
            }
        }
        groups.retain(|(_, profiles)| profiles.len() > 1);
        groups
    }

    /// What the top bar says after the title.
    pub fn status(&self) -> Option<String> {
        if self.error.is_some() {
            return Some(copy::AUDIO_UNAVAILABLE_STATUS.to_owned());
        }
        self.snapshot.as_ref()?;
        Some(
            self.default_of(EndpointKind::Sink)
                .map_or_else(|| copy::NONE.to_owned(), |e| endpoint_label(&e)),
        )
    }
}

/// What an endpoint is called: its description, or its node name.
pub fn endpoint_label(endpoint: &AudioEndpoint) -> String {
    if endpoint.description.is_empty() {
        endpoint.name.clone()
    } else {
        endpoint.description.clone()
    }
}

/// A choice the open menu offers.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pick {
    Default(u32),
    Profile(u32, String),
}

#[derive(Debug)]
struct OpenMenu {
    anchor: Key,
    picks: Vec<Pick>,
}

/// The way to the section's worker. Dropping it stops the worker.
#[derive(Debug)]
pub struct Link {
    commands: Sender<Command>,
}

impl Link {
    pub fn new(commands: Sender<Command>) -> Link {
        Link { commands }
    }

    fn send(&self, command: Command) -> bool {
        self.commands.send(command).is_ok()
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // A worker that is gone has nobody to stop.
        let _ = self.commands.send(Command::Stop);
    }
}

/// The Audio page of the window.
pub struct Page {
    state: State,
    mode: Mode,
    workers: Workers,
    link: Option<Link>,
    menu: Option<OpenMenu>,
}

impl Page {
    /// A page that starts its worker the first time it is shown.
    pub fn new(mode: Mode, workers: Workers) -> Page {
        Page {
            state: State::new(),
            mode,
            workers,
            link: None,
            menu: None,
        }
    }

    /// A page over a worker the caller runs (the tests'): `link` is its
    /// command channel and `epoch` the worker's, as `Engine::new` was given.
    pub fn linked(link: Link, epoch: u64) -> Page {
        let mut page = Page::new(Mode::Fake, Workers::new());
        page.state.epoch = epoch;
        page.link = Some(link);
        page
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    /// Starts the worker; the page shows its error if it cannot.
    fn start(&mut self) {
        let (commands, inbox) = channel();
        let epoch = self.state.restart();
        let connect = worker::connector(self.mode);
        let wake = commands.clone();
        let started = self.workers.serve(move |post| {
            let mut engine = Engine::new(connect, wake, epoch);
            worker::serve(&mut engine, &inbox, |msg| {
                post(Message::Section(SectionMessage::Audio(msg)));
            });
        });
        match started {
            Ok(Start::Running) => {
                self.link = Some(Link::new(commands));
                self.send(Command::Refresh);
            }
            Ok(Start::Full) => self.state.fail(AudioError::Busy),
            Ok(Start::NoLoop) => {
                eprintln!("cuprita: audio worker: the loop does not run");
                self.state.fail(AudioError::service_failed());
            }
            Err(error) => {
                eprintln!("cuprita: audio worker: {error}");
                self.state.fail(AudioError::service_failed());
            }
        }
    }

    /// Sends `command`; a worker that is gone turns the section to its error.
    fn send(&mut self, command: Command) {
        let sent = self.link.as_ref().is_some_and(|link| link.send(command));
        if !sent {
            self.link = None;
            self.state.fail(AudioError::Unavailable);
        }
    }

    fn change(
        &mut self,
        id: Option<u32>,
        volume: Option<f32>,
        muted: Option<bool>,
        change: Change,
    ) {
        let seq = match id {
            Some(id) => self.state.note(id, volume, muted),
            None => self.state.issue(),
        };
        self.send(Command::Change { seq, change });
    }

    /// The error state's button: connect again and read.
    fn retry(&mut self) {
        self.state.wait();
        if self
            .link
            .as_ref()
            .is_some_and(|link| link.send(Command::Reconnect))
        {
            return;
        }
        self.start();
    }

    /// Every volume control of the page.
    fn slots(&self) -> Vec<Slot> {
        let mut slots = vec![Slot::Sink, Slot::Source];
        slots.extend(self.state.streams().into_iter().map(|s| Slot::Stream(s.id)));
        slots
    }

    /// The endpoint or stream `slot` controls, as shown: its id, volume and
    /// mute.
    fn target(&self, slot: Slot) -> Option<(u32, f32, bool)> {
        match slot {
            Slot::Sink => self
                .state
                .default_of(EndpointKind::Sink)
                .map(|e| (e.id, e.volume, e.muted)),
            Slot::Source => self
                .state
                .default_of(EndpointKind::Source)
                .map(|e| (e.id, e.volume, e.muted)),
            Slot::Stream(id) => self
                .state
                .streams()
                .into_iter()
                .find(|s| s.id == id)
                .map(|s| (s.id, s.volume, s.muted)),
        }
    }

    fn set_volume(&mut self, slot: Slot, percent: u8) {
        let Some((id, shown, _)) = self.target(slot) else {
            return;
        };
        let volume = clamp_volume(f32::from(percent) / 100.0);
        if (volume - shown).abs() < f32::EPSILON {
            return;
        }
        self.change(Some(id), Some(volume), None, Change::Volume(id, volume));
    }

    fn toggle_mute(&mut self, slot: Slot) {
        if let Some((id, _, muted)) = self.target(slot) {
            self.change(Some(id), None, Some(!muted), Change::Muted(id, !muted));
        }
    }

    fn open_endpoints(&mut self, kind: EndpointKind) -> Reaction {
        let endpoints = self.state.endpoints(kind);
        let items = endpoints
            .iter()
            .map(|e| choice(endpoint_label(e), e.default))
            .collect();
        let picks = endpoints.iter().map(|e| Pick::Default(e.id)).collect();
        self.open(select_key(kind), items, picks)
    }

    fn open_profiles(&mut self, card: u32) -> Reaction {
        let groups = self.state.profile_groups();
        let Some((_, profiles)) = groups.into_iter().find(|(id, _)| *id == card) else {
            return Reaction::Yes;
        };
        let items = profiles
            .iter()
            .map(|p| choice(p.description.clone(), p.active))
            .collect();
        let picks = profiles
            .iter()
            .map(|p| Pick::Profile(card, p.id.clone()))
            .collect();
        self.open(profile_key(card), items, picks)
    }

    fn open(&mut self, anchor: Key, items: Vec<MenuItem>, picks: Vec<Pick>) -> Reaction {
        if items.is_empty() {
            return Reaction::Yes;
        }
        self.menu = Some(OpenMenu { anchor, picks });
        Reaction::Menu(anchor, items)
    }

    /// A click, an activation or a slider change on the page.
    pub fn handle(&mut self, ev: &UiEvent) -> Reaction {
        match ev {
            UiEvent::SliderChanged(key, level) => {
                match self.slots().into_iter().find(|slot| slot.key() == *key) {
                    Some(slot) => {
                        self.set_volume(slot, *level);
                        Reaction::Yes
                    }
                    None => Reaction::No,
                }
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key),
            _ => Reaction::No,
        }
    }

    fn pressed(&mut self, key: Key) -> Reaction {
        if let Some(slot) = self.slots().into_iter().find(|slot| slot.mute_key() == key) {
            self.toggle_mute(slot);
            return Reaction::Yes;
        }
        if key == retry_key() {
            self.retry();
            return Reaction::Yes;
        }
        for kind in [EndpointKind::Sink, EndpointKind::Source] {
            if key == select_key(kind) {
                return self.open_endpoints(kind);
            }
        }
        let card = self
            .state
            .profile_groups()
            .into_iter()
            .map(|(card, _)| card)
            .find(|card| profile_key(*card) == key);
        match card {
            Some(card) => self.open_profiles(card),
            None => Reaction::No,
        }
    }

    /// Item `index` of the menu on `anchor` was chosen.
    pub fn picked(&mut self, anchor: Key, index: usize) {
        let Some(menu) = self.menu.take_if(|menu| menu.anchor == anchor) else {
            return;
        };
        match menu.picks.get(index).cloned() {
            Some(Pick::Default(id)) => self.change(None, None, None, Change::Default(id)),
            Some(Pick::Profile(card, profile)) => {
                self.change(None, None, None, Change::Profile(card, profile));
            }
            None => {}
        }
    }
}

fn choice(label: String, current: bool) -> MenuItem {
    MenuItem {
        label,
        kind: MenuItemKind::Choice { current },
        enabled: true,
        ..MenuItem::default()
    }
}

impl SectionView for Page {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::page(&self.state, cx)
    }

    fn event(&mut self, ev: UiEvent) -> Reaction {
        self.handle(&ev)
    }

    fn message(&mut self, msg: SectionMessage) -> Option<Notice> {
        let SectionMessage::Audio(msg) = msg else {
            return None;
        };
        let watching = self.state.watch.clone();
        let error = self.state.apply(msg);
        if self.state.watch != watching {
            if let Some(why) = &self.state.watch {
                eprintln!("cuprita: audio is not watched: {why:?}");
            }
        }
        error.map(|error| Notice {
            icon: "circle-alert",
            text: error.message_es(),
            kind: NoticeKind::Error,
        })
    }

    fn shown(&mut self) {
        if self.link.is_some() {
            self.send(Command::Refresh);
        } else {
            self.start();
        }
    }

    fn menu_picked(&mut self, anchor: Key, index: usize) {
        self.picked(anchor, index);
    }

    fn tick(&mut self, now: Instant) -> bool {
        self.state.expire(now)
    }

    fn status(&self) -> Option<String> {
        self.state.status()
    }
}
