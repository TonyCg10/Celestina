//! The Material section: the liquid glass material's settings (glass,
//! refraction, contrast, plates, text, shapes, colours), each applied live.
//!
//! Two files hold them, both written only through `celestina-settings` on the
//! section's worker (`worker`): `appearance.toml`'s `[material]` table and niri's
//! `celestina-material.kdl`. A drag's burst of changes becomes one write.
//! Every limit comes from `celestina_settings::material::range`; the pure
//! mappings (strength sliders, concentric radii) live here.

use std::{
    sync::{
        mpsc::{channel, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

use celestina_app::{controls::segment_key, Key, Notice, NoticeKind, UiEvent, View, ViewCx};
use celestina_settings::material::{range, Glass, Material, Range, Text};
use celestina_tokens::material as token;

use crate::{
    app::Message,
    copy,
    fake::Mode as Backends,
    section::{Reaction, SectionMessage, SectionView},
    worker::{Start, Workers},
};

mod view;
pub mod worker;

#[cfg(test)]
mod tests;

use worker::{Backing, Engine};
pub use worker::{Change, Command};

/// How long the first read may take before the section offers to try again.
pub const FIRST_READ_DEADLINE: Duration = Duration::from_secs(10);

/// The seven cards, in page order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Glass,
    Refraction,
    Contrast,
    Plates,
    Text,
    Shapes,
    Colors,
}

impl Group {
    pub const ALL: [Group; 7] = [
        Group::Glass,
        Group::Refraction,
        Group::Contrast,
        Group::Plates,
        Group::Text,
        Group::Shapes,
        Group::Colors,
    ];

    pub fn index(self) -> u64 {
        self as u64
    }

    /// Puts the group's values back to the token defaults.
    pub fn reset(self, material: &mut Material) {
        match self {
            Group::Glass => material.reset_glass(),
            Group::Refraction => material.reset_refraction(),
            Group::Contrast => material.reset_contrast(),
            Group::Plates => material.reset_plates(),
            Group::Text => material.reset_text(),
            Group::Shapes => material.reset_shapes(),
            Group::Colors => material.reset_colors(),
        }
    }
}

/// How a slider's value is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Px,
    Percent,
    Times,
    Plain,
}

/// The percent a strength slider reaches at most (1.0 = the defaults).
const STRENGTH_MAX: f32 = 150.0;
const STRENGTH_STEP: f32 = 5.0;

/// A slider of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Blur,
    Saturation,
    Brightness,
    Rim,
    Reach,
    Band,
    Thin,
    KneeStart,
    KneeCeiling,
    PlateBlur,
    PlateSaturation,
    PlateBrightness,
    PlateRadius,
    Ink,
    WindowRadius,
    Inset,
    PlatePadding,
    RowRadius,
    Selected,
    Hover,
}

/// What a slider spans: its values run from `min` in steps of `step`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scale {
    pub min: f32,
    pub max: f32,
    pub step: f32,
}

impl Knob {
    pub const ALL: [Knob; 20] = [
        Knob::Blur,
        Knob::Saturation,
        Knob::Brightness,
        Knob::Rim,
        Knob::Reach,
        Knob::Band,
        Knob::Thin,
        Knob::KneeStart,
        Knob::KneeCeiling,
        Knob::PlateBlur,
        Knob::PlateSaturation,
        Knob::PlateBrightness,
        Knob::PlateRadius,
        Knob::Ink,
        Knob::WindowRadius,
        Knob::Inset,
        Knob::PlatePadding,
        Knob::RowRadius,
        Knob::Selected,
        Knob::Hover,
    ];

    pub fn key(self) -> Key {
        let at = Knob::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Key::indexed("cuprita-material-knob", at as u64)
    }

    pub fn unit(self) -> Unit {
        match self {
            Knob::Blur | Knob::Rim | Knob::PlateBlur | Knob::Ink | Knob::Selected | Knob::Hover => {
                Unit::Percent
            }
            Knob::Reach
            | Knob::Band
            | Knob::PlateRadius
            | Knob::WindowRadius
            | Knob::Inset
            | Knob::PlatePadding
            | Knob::RowRadius => Unit::Px,
            Knob::Saturation | Knob::Thin | Knob::PlateSaturation => Unit::Times,
            Knob::Brightness | Knob::KneeStart | Knob::KneeCeiling | Knob::PlateBrightness => {
                Unit::Plain
            }
        }
    }

    pub fn scale(self) -> Scale {
        let of = |r: Range, step: f32| Scale {
            min: r.min,
            max: r.max,
            step,
        };
        let strength = Scale {
            min: 0.0,
            max: STRENGTH_MAX,
            step: STRENGTH_STEP,
        };
        match self {
            Knob::Blur | Knob::Rim | Knob::PlateBlur | Knob::Ink => strength,
            Knob::Saturation | Knob::PlateSaturation => of(range::SATURATION, 0.05),
            Knob::Brightness => of(range::BRIGHTNESS, 0.01),
            Knob::Reach => of(range::REACH, 1.0),
            Knob::Band => of(range::BAND, 1.0),
            Knob::Thin => of(range::THIN_FACTOR, 0.05),
            Knob::KneeStart => of(range::KNEE_START, 0.01),
            Knob::KneeCeiling => of(range::KNEE_CEILING, 0.01),
            Knob::PlateBrightness => of(range::PLATE_BRIGHTNESS, 0.01),
            Knob::PlateRadius | Knob::WindowRadius | Knob::RowRadius => of(range::RADIUS, 1.0),
            Knob::Inset | Knob::PlatePadding => of(range::SPACE, 1.0),
            Knob::Selected | Knob::Hover => Scale {
                min: range::STRENGTH.min * 100.0,
                max: range::STRENGTH.max * 100.0,
                step: 1.0,
            },
        }
    }

    /// How many steps the slider has above its minimum.
    pub fn levels(self) -> u8 {
        let scale = self.scale();
        let steps = ((scale.max - scale.min) / scale.step).round();
        u8::try_from(steps as u32).unwrap_or(u8::MAX)
    }

    /// The value at slider `level`, in the units the slider shows.
    pub fn value_at(self, level: u8) -> f32 {
        let scale = self.scale();
        let at = f32::from(level.min(self.levels()));
        round3((scale.min + at * scale.step).min(scale.max))
    }

    /// The slider level nearest `value`.
    pub fn level_of(self, value: f32) -> u8 {
        let scale = self.scale();
        let steps = ((value - scale.min) / scale.step).round();
        steps.clamp(0.0, f32::from(self.levels())) as u8
    }

    /// The value the material holds, in the slider's units.
    pub fn get(self, m: &Material) -> f32 {
        let defaults = Material::default();
        match self {
            Knob::Blur => percent_of_default(&[defaults.glass.offset], &[m.glass.offset]),
            Knob::Saturation => m.glass.saturation,
            Knob::Brightness => m.glass.brightness,
            Knob::Rim => percent_of_default(&rim_alphas(&defaults.glass), &rim_alphas(&m.glass)),
            Knob::Reach => m.refraction.reach,
            Knob::Band => m.refraction.band,
            Knob::Thin => m.refraction.thin_factor,
            Knob::KneeStart => m.contrast.knee_start,
            Knob::KneeCeiling => m.contrast.knee_ceiling,
            Knob::PlateBlur => percent_of_default(&[defaults.plates.offset], &[m.plates.offset]),
            Knob::PlateSaturation => m.plates.saturation,
            Knob::PlateBrightness => m.plates.brightness,
            Knob::PlateRadius => m.plates.radius,
            Knob::Ink => percent_of_default(&ink_alphas(&defaults.text), &ink_alphas(&m.text)),
            Knob::WindowRadius => m.shapes.window_radius,
            Knob::Inset => m.shapes.inset,
            Knob::PlatePadding => m.shapes.plate_padding,
            Knob::RowRadius => m.shapes.row_radius,
            Knob::Selected => m.colors.selected_strength * 100.0,
            Knob::Hover => m.colors.hover_strength * 100.0,
        }
    }

    /// Puts `value` (in the slider's units) in the material, clamped.
    pub fn set(self, m: &mut Material, value: f32) {
        let defaults = Material::default();
        match self {
            Knob::Blur => {
                m.glass.offset = range::OFFSET.clamp(scaled(&[defaults.glass.offset], value)[0]);
            }
            Knob::Saturation => m.glass.saturation = range::SATURATION.clamp(value),
            Knob::Brightness => m.glass.brightness = range::BRIGHTNESS.clamp(value),
            Knob::Rim => set_rim(&mut m.glass, value),
            Knob::Reach => m.refraction.reach = range::REACH.clamp(value),
            Knob::Band => m.refraction.band = range::BAND.clamp(value),
            Knob::Thin => m.refraction.thin_factor = range::THIN_FACTOR.clamp(value),
            Knob::KneeStart => m.contrast.knee_start = range::KNEE_START.clamp(value),
            Knob::KneeCeiling => m.contrast.knee_ceiling = range::KNEE_CEILING.clamp(value),
            Knob::PlateBlur => {
                m.plates.offset = range::OFFSET.clamp(scaled(&[defaults.plates.offset], value)[0]);
            }
            Knob::PlateSaturation => m.plates.saturation = range::SATURATION.clamp(value),
            Knob::PlateBrightness => {
                m.plates.brightness = range::PLATE_BRIGHTNESS.clamp(value);
            }
            Knob::PlateRadius => m.plates.radius = range::RADIUS.clamp(value),
            Knob::Ink => set_ink(&mut m.text, value),
            Knob::WindowRadius => m.shapes.window_radius = range::RADIUS.clamp(value),
            Knob::Inset => m.shapes.inset = range::SPACE.clamp(value),
            Knob::PlatePadding => m.shapes.plate_padding = range::SPACE.clamp(value),
            Knob::RowRadius => m.shapes.row_radius = range::RADIUS.clamp(value),
            Knob::Selected => m.colors.selected_strength = range::STRENGTH.clamp(value / 100.0),
            Knob::Hover => m.colors.hover_strength = range::STRENGTH.clamp(value / 100.0),
        }
    }
}

fn round3(value: f32) -> f32 {
    (value * 1000.0).round() / 1000.0
}

/// `values` as a percent of `defaults` taken together (100 = the defaults); a
/// group whose defaults are all zero has nothing to scale and reads 100.
pub fn percent_of_default(defaults: &[f32], values: &[f32]) -> f32 {
    let base: f32 = defaults.iter().sum();
    if base <= 0.0 {
        return 100.0;
    }
    round3(values.iter().sum::<f32>() / base * 100.0)
}

/// Each of `defaults` times `percent` / 100: one slider driving a group
/// proportionally from its defaults.
pub fn scaled(defaults: &[f32], percent: f32) -> Vec<f32> {
    defaults
        .iter()
        .map(|default| round3(default * percent / 100.0))
        .collect()
}

fn rim_alphas(glass: &Glass) -> [f32; 4] {
    [
        glass.rim_inset_alpha,
        glass.rim_lit_alpha,
        glass.rim_shade_alpha,
        glass.rim_glow_alpha,
    ]
}

fn ink_alphas(text: &Text) -> [f32; 2] {
    [text.ink_soft_alpha, text.ink_tight_alpha]
}

/// The four rim alphas at `percent` of their defaults.
pub fn set_rim(glass: &mut Glass, percent: f32) {
    let defaults = rim_alphas(&Glass::default());
    let alphas = scaled(&defaults, percent);
    glass.rim_inset_alpha = range::ALPHA.clamp(alphas[0]);
    glass.rim_lit_alpha = range::ALPHA.clamp(alphas[1]);
    glass.rim_shade_alpha = range::ALPHA.clamp(alphas[2]);
    glass.rim_glow_alpha = range::ALPHA.clamp(alphas[3]);
}

/// The two ink alphas at `percent` of their defaults.
pub fn set_ink(text: &mut Text, percent: f32) {
    let defaults = ink_alphas(&Text::default());
    let alphas = scaled(&defaults, percent);
    text.ink_soft_alpha = range::ALPHA.clamp(alphas[0]);
    text.ink_tight_alpha = range::ALPHA.clamp(alphas[1]);
}

/// After `edited` changed, the radii that follow it (inner = outer - gap):
/// window radius, inset and plate padding move the plate radius; the plate
/// radius moves the row radius.
pub fn keep_concentric(m: &mut Material, edited: Knob) {
    if matches!(
        edited,
        Knob::WindowRadius | Knob::Inset | Knob::PlatePadding
    ) {
        m.plates.radius = range::RADIUS.clamp(m.shapes.window_radius - m.shapes.inset);
    }
    if matches!(
        edited,
        Knob::WindowRadius | Knob::Inset | Knob::PlatePadding | Knob::PlateRadius
    ) {
        m.shapes.row_radius = range::RADIUS.clamp(m.plates.radius - m.shapes.plate_padding);
    }
}

/// The six accent swatches, in the order the card shows them.
pub fn swatches() -> [[u8; 3]; 6] {
    use token::colors::{
        SWATCH_AMBER, SWATCH_BLUE, SWATCH_GREEN, SWATCH_PINK, SWATCH_VIOLET, SWATCH_WHITE,
    };
    [
        SWATCH_BLUE,
        SWATCH_VIOLET,
        SWATCH_GREEN,
        SWATCH_AMBER,
        SWATCH_PINK,
        SWATCH_WHITE,
    ]
    .map(|c| [c.r, c.g, c.b])
}

pub fn reset_key(group: Group) -> Key {
    Key::indexed("cuprita-material-reset", group.index())
}

pub fn reset_all_key() -> Key {
    Key::named("cuprita-material-reset-all")
}

pub fn knee_key() -> Key {
    Key::named("cuprita-material-knee")
}

pub fn weight_key() -> Key {
    Key::named("cuprita-material-weight")
}

pub fn swatch_key(index: usize) -> Key {
    Key::indexed("cuprita-material-swatch", index as u64)
}

pub fn danger_key() -> Key {
    Key::named("cuprita-material-danger")
}

pub fn link_key() -> Key {
    Key::named("cuprita-material-link")
}

pub fn retry_key() -> Key {
    Key::named("cuprita-material-retry")
}

/// Why something the section did did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `appearance.toml` could not be written.
    Write,
    /// `appearance.toml` is not a file the reader accepts, so it is not rewritten.
    Unreadable,
    /// niri's `celestina-material.kdl` could not be written (no `~/.config/niri`).
    Compositor,
    /// Every worker place the window has is taken.
    Busy,
    /// A thread did not start or ended without finishing.
    Worker,
}

/// What the section's thread tells it.
#[derive(Debug)]
pub enum Msg {
    /// The material after a batch: every change up to `applied` was tried.
    Loaded {
        epoch: u64,
        applied: u64,
        done: bool,
        read: Box<Material>,
    },
    /// A write the files refused; the `Loaded` that follows shows what holds.
    Failed { epoch: u64, failure: Failure },
    /// The thread ended without being stopped.
    Lost { epoch: u64 },
}

#[derive(Debug)]
struct Pending {
    seq: u64,
    change: Change,
}

/// What the section shows: the last good read with its own edits over it.
#[derive(Debug, Default)]
pub struct State {
    read: Option<Material>,
    error: Option<Failure>,
    epoch: u64,
    next_seq: u64,
    pending: Vec<Pending>,
    waiting_since: Option<Instant>,
    last_notice: Option<Failure>,
}

impl State {
    pub fn new() -> State {
        State::default()
    }

    pub fn loading(&self) -> bool {
        self.read.is_none() && self.error.is_none()
    }

    pub fn error(&self) -> Option<&Failure> {
        self.error.as_ref()
    }

    fn restart(&mut self) -> u64 {
        self.epoch += 1;
        self.error = None;
        self.read = None;
        self.pending.clear();
        self.waiting_since = None;
        self.last_notice = None;
        self.epoch
    }

    fn fail(&mut self, failure: Failure) {
        self.error = Some(failure);
        self.read = None;
        self.pending.clear();
    }

    /// A frame at `now`: gives up when the first read takes too long. True
    /// while still waiting.
    pub fn expire(&mut self, now: Instant) -> bool {
        if !self.loading() {
            self.waiting_since = None;
            return false;
        }
        let since = *self.waiting_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= FIRST_READ_DEADLINE {
            self.fail(Failure::Worker);
            return false;
        }
        true
    }

    /// Takes a worker's message; a failure to say in a notice comes back once
    /// per failure until a write succeeds.
    pub fn apply(&mut self, msg: Msg) -> Option<Failure> {
        match msg {
            Msg::Loaded {
                epoch,
                applied,
                done,
                read,
            } => {
                if epoch == self.epoch {
                    self.pending.retain(|p| p.seq > applied);
                    self.read = Some(*read);
                    self.error = None;
                    if done {
                        self.last_notice = None;
                    }
                }
                None
            }
            Msg::Failed { epoch, failure } => {
                if epoch != self.epoch || self.last_notice == Some(failure) {
                    return None;
                }
                self.last_notice = Some(failure);
                Some(failure)
            }
            Msg::Lost { epoch } => {
                if epoch == self.epoch {
                    self.fail(Failure::Worker);
                }
                None
            }
        }
    }

    fn note(&mut self, change: Change) -> u64 {
        self.next_seq += 1;
        self.pending.push(Pending {
            seq: self.next_seq,
            change,
        });
        self.next_seq
    }

    /// The material as shown: what was read with the unanswered edits.
    pub fn material(&self) -> Option<Material> {
        let mut material = self.read.clone()?;
        for pending in &self.pending {
            pending.change.on_material(&mut material);
        }
        Some(material.clamped())
    }

    pub fn status(&self) -> Option<String> {
        self.error
            .as_ref()
            .map(|_| copy::MATERIAL_UNAVAILABLE_STATUS.to_owned())
    }
}

/// The way to the worker thread. Dropping it stops the thread.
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
        // A thread that is gone has nobody to stop.
        let _ = self.commands.send(Command::Stop);
    }
}

/// The Material page of the window.
pub struct Page {
    backing: Arc<dyn Fn() -> Box<dyn Backing> + Send + Sync>,
    state: State,
    workers: Workers,
    link: Option<Link>,
    /// The radii follow each other (inner = outer - gap) until unlinked.
    linked: bool,
}

impl Page {
    pub fn new(mode: Backends, workers: Workers) -> Page {
        Page::with_backing(workers, Arc::new(move || worker::backing(mode)))
    }

    pub fn with_backing(
        workers: Workers,
        backing: Arc<dyn Fn() -> Box<dyn Backing> + Send + Sync>,
    ) -> Page {
        Page {
            backing,
            state: State::new(),
            workers,
            link: None,
            linked: true,
        }
    }

    /// A page over a worker the caller runs (the tests'): `link` is its
    /// command channel and `epoch` the worker's.
    pub fn linked_to(link: Link, epoch: u64, workers: Workers) -> Page {
        let mut page = Page::new(Backends::Fake, workers);
        page.state.epoch = epoch;
        page.link = Some(link);
        page
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn is_linked(&self) -> bool {
        self.linked
    }

    fn start(&mut self) {
        let (commands, inbox) = channel();
        let epoch = self.state.restart();
        let backing = Arc::clone(&self.backing);
        let started = self.workers.serve(move |post| {
            let mut engine = Engine::new(backing(), epoch);
            worker::serve(&mut engine, &inbox, |msg| {
                post(Message::Section(SectionMessage::Material(msg)));
            });
        });
        match started {
            Ok(Start::Running) => {
                self.link = Some(Link::new(commands));
                self.send(Command::Refresh);
            }
            Ok(Start::Full) => self.state.fail(Failure::Busy),
            Ok(Start::NoLoop) => {
                eprintln!("cuprita: material worker: the loop does not run");
                self.state.fail(Failure::Worker);
            }
            Err(error) => {
                eprintln!("cuprita: material worker: {error}");
                self.state.fail(Failure::Worker);
            }
        }
    }

    fn send(&mut self, command: Command) {
        let sent = self.link.as_ref().is_some_and(|link| link.send(command));
        if !sent {
            self.link = None;
            self.state.fail(Failure::Worker);
        }
    }

    fn change(&mut self, change: Change) {
        let seq = self.state.note(change.clone());
        self.send(Command::Change { seq, change });
    }

    fn retry(&mut self) {
        self.link = None;
        self.start();
    }

    /// A click, an activation or a slider change on the page.
    pub fn handle(&mut self, ev: &UiEvent) -> Reaction {
        match ev {
            UiEvent::SliderChanged(key, level) => {
                let Some(knob) = Knob::ALL.into_iter().find(|k| k.key() == *key) else {
                    return Reaction::No;
                };
                if self.state.material().is_none() {
                    return Reaction::No;
                }
                self.change(Change::Knob {
                    knob,
                    value: knob.value_at(*level),
                    linked: self.linked,
                });
                Reaction::Yes
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key),
            _ => Reaction::No,
        }
    }

    fn pressed(&mut self, key: Key) -> Reaction {
        if key == retry_key() {
            self.retry();
            return Reaction::Yes;
        }
        let Some(material) = self.state.material() else {
            return Reaction::No;
        };
        if key == link_key() {
            self.linked = !self.linked;
            return Reaction::Yes;
        }
        if key == reset_all_key() {
            self.change(Change::ResetAll);
            return Reaction::Yes;
        }
        if let Some(group) = Group::ALL.into_iter().find(|g| reset_key(*g) == key) {
            self.change(Change::Reset(group));
            return Reaction::Yes;
        }
        if key == knee_key() {
            self.change(Change::Knee(!material.contrast.knee_enabled));
            return Reaction::Yes;
        }
        if key == danger_key() {
            self.change(Change::DangerGlyph(!material.colors.danger_glyph_only));
            return Reaction::Yes;
        }
        if let Some(weight) = range::WEIGHTS
            .iter()
            .enumerate()
            .find(|(index, _)| key == segment_key(&weight_key(), *index))
            .map(|(_, weight)| *weight)
        {
            self.change(Change::Weight(weight));
            return Reaction::Yes;
        }
        if let Some(rgb) = swatches()
            .into_iter()
            .enumerate()
            .find(|(index, _)| key == swatch_key(*index))
            .map(|(_, rgb)| rgb)
        {
            self.change(Change::Accent(rgb));
            return Reaction::Yes;
        }
        Reaction::No
    }
}

impl SectionView for Page {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::page(self, cx)
    }

    fn event(&mut self, ev: UiEvent) -> Reaction {
        self.handle(&ev)
    }

    fn message(&mut self, msg: SectionMessage) -> Option<Notice> {
        let SectionMessage::Material(msg) = msg else {
            return None;
        };
        self.state.apply(msg).map(|failure| Notice {
            icon: "circle-alert",
            text: copy::material_failure(&failure).to_owned(),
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

    fn tick(&mut self, now: Instant) -> bool {
        self.state.expire(now)
    }

    fn status(&self) -> Option<String> {
        self.state.status()
    }
}
