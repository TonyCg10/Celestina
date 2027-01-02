//! The Apariencia section (plan CUP-4, unit R5): the wallpaper (the folder
//! as a typed path with its grid of thumbnails, an image per output, the fit),
//! density, roundness, the text size and reduced motion.
//!
//! Two files hold what it shows. `appearance.toml` is Cuprita's alone to edit
//! and `shell.json` is the shell's, written by both: the section reaches each
//! only through the suite's writers (`worker`), on its own thread. The folder's
//! pictures are decoded by the toolkit's bounded loader (`wallpaper`: four at
//! once), and never on the loop. In the fake mode the settings live in memory and no
//! file is written.
//!
//! Between a change and the answer that includes it the section shows its own
//! edit (`State::pending`), so a choice shows at once and an older read never
//! takes it back.

use std::{
    path::PathBuf,
    sync::{
        mpsc::{channel, Sender},
        Arc,
    },
    time::{Duration, Instant},
};

use celestina_app::{
    controls::segment_key, FieldId, ImageCx, Key, Notice, NoticeKind, UiEvent, View, ViewCx,
};
use celestina_settings::{
    shell_file::{Mode, WallpaperSettings, BRIGHTNESS_MAX, BRIGHTNESS_MIN, BRIGHTNESS_STEP},
    AnimationSpeed, Appearance, ContentChange, CornerRadius, Density, EdgeHeight, Feel, Roundness,
    ScrollEdgeMode, ShadeStrength, TextScale,
};

use crate::{
    app::Message,
    copy,
    fake::Mode as Backends,
    section::{Fields, Reaction, SectionMessage, SectionView},
    worker::{Start, Workers},
};

pub mod outputs;
mod view;
pub mod wallpaper;
pub mod worker;

#[cfg(test)]
mod tests;

use wallpaper::{FolderError, Grid, Listing, Shown};
use worker::{Backing, Engine};
pub use worker::{Change, Command, Read};

/// The four text sizes, in the order of the segmented control.
pub const SCALES: [TextScale; 4] = [
    TextScale::Compact,
    TextScale::Normal,
    TextScale::Large,
    TextScale::Larger,
];

/// The densities, in the order of the segmented control.
pub const DENSITIES: [Density; 3] = [Density::Compact, Density::Normal, Density::Roomy];

/// The roundnesses, in the order of the segmented control.
pub const ROUNDNESSES: [Roundness; 3] = [Roundness::Straight, Roundness::Soft, Roundness::Current];

/// The four fits, in the order of the segmented control.
pub const FITS: [Mode; 4] = [Mode::Fill, Mode::Fit, Mode::Stretch, Mode::Center];

/// The folder's text field. Field ids are the window's to keep unique; the
/// sections take a range each (this one 0x5000).
pub const FOLDER_FIELD: FieldId = FieldId(0x5001);

/// The slider level of a scroll edge's height, and back.
pub fn height_level(height: EdgeHeight) -> u8 {
    level(height.get(), EdgeHeight::MIN, EdgeHeight::STEP)
}

pub fn height_at(level: u8) -> EdgeHeight {
    EdgeHeight::new(EdgeHeight::MIN + u16::from(level) * EdgeHeight::STEP)
}

/// The slider level of a shade's strength, and back.
pub fn shade_level(shade: ShadeStrength) -> u8 {
    level(shade.get(), ShadeStrength::MIN, ShadeStrength::STEP)
}

pub fn shade_at(level: u8) -> ShadeStrength {
    ShadeStrength::new(ShadeStrength::MIN + u16::from(level) * ShadeStrength::STEP)
}

/// The level of `value` on a slider from `min` in steps of `step`.
pub fn level(value: u16, min: u16, step: u16) -> u8 {
    u8::try_from(value.saturating_sub(min) / step.max(1)).unwrap_or(u8::MAX)
}

pub fn scale_key() -> Key {
    Key::named("cuprita-appearance-scale")
}

pub fn density_key() -> Key {
    Key::named("cuprita-appearance-density")
}

pub fn roundness_key() -> Key {
    Key::named("cuprita-appearance-roundness")
}

pub fn fit_key() -> Key {
    Key::named("cuprita-appearance-fit")
}

pub fn speed_key() -> Key {
    Key::named("cuprita-appearance-speed")
}

pub fn content_change_key() -> Key {
    Key::named("cuprita-appearance-content-change")
}

pub fn press_key() -> Key {
    Key::named("cuprita-appearance-press")
}

pub fn bounce_key() -> Key {
    Key::named("cuprita-appearance-bounce")
}

pub fn edge_key() -> Key {
    Key::named("cuprita-appearance-edge")
}

pub fn edge_height_key() -> Key {
    Key::named("cuprita-appearance-edge-height")
}

pub fn shade_key() -> Key {
    Key::named("cuprita-appearance-shade")
}

pub fn brightness_key() -> Key {
    Key::named("cuprita-appearance-brightness")
}

/// The top level of the brightness slider.
pub fn brightness_steps() -> u8 {
    brightness_level(BRIGHTNESS_MAX)
}

/// The slider level of a wallpaper's brightness, and back.
pub fn brightness_level(percent: u8) -> u8 {
    percent.saturating_sub(BRIGHTNESS_MIN) / BRIGHTNESS_STEP
}

pub fn brightness_at(level: u8) -> u8 {
    BRIGHTNESS_MIN + level.min(brightness_steps()) * BRIGHTNESS_STEP
}

/// The slider level of the corners' radius, and back.
pub fn corner_level(radius: CornerRadius) -> u8 {
    level(radius.get(), CornerRadius::MIN, CornerRadius::STEP)
}

pub fn corner_at(level: u8) -> CornerRadius {
    CornerRadius::new(CornerRadius::MIN + u16::from(level) * CornerRadius::STEP)
}

pub fn corner_radius_key() -> Key {
    Key::named("cuprita-appearance-corner-radius")
}

pub fn corners_fullscreen_key() -> Key {
    Key::named("cuprita-appearance-corners-fullscreen")
}

pub fn motion_key() -> Key {
    Key::named("cuprita-appearance-motion")
}

pub fn folder_key() -> Key {
    Key::named("cuprita-appearance-folder")
}

/// The retry button of the error state.
pub fn retry_key() -> Key {
    Key::named("cuprita-appearance-retry")
}

/// The retry button of the grid's error state.
pub fn grid_retry_key() -> Key {
    Key::named("cuprita-appearance-grid-retry")
}

/// The output `index` of the board.
pub fn output_key(index: usize) -> Key {
    Key::indexed("cuprita-appearance-output", index as u64)
}

/// The tile `index` of the grid.
pub fn tile_key(index: usize) -> Key {
    Key::indexed("cuprita-appearance-tile", index as u64)
}

/// How long the first read may take before the section gives up and offers
/// to try again.
pub const FIRST_READ_DEADLINE: Duration = Duration::from_secs(10);

/// Why something the section did or showed did not work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// `appearance.toml` could not be written.
    AppearanceWrite,
    /// The roundness is saved but niri's material file is not written.
    Compositor,
    /// `appearance.toml` is not a file the reader accepts (damaged, not
    /// UTF-8, unreadable), so a change is refused instead of rewriting it.
    AppearanceUnreadable,
    /// `shell.json` cannot be read as the shell's, so it is not touched.
    ShellUnreadable,
    /// Another writer held `shell.json`'s lock for the whole wait.
    ShellBusy,
    /// The change would make `shell.json` larger than the shell reads.
    ShellTooLarge,
    /// `shell.json` could not be written; it is unchanged.
    ShellWrite,
    /// The folder is not a directory that can be listed.
    FolderUnreadable,
    /// A picture could not be decoded.
    PictureUnreadable,
    /// niri did not say which outputs there are.
    OutputsUnavailable,
    /// Every worker place the window has is taken.
    Busy,
    /// A thread did not start or ended without finishing.
    Worker,
}

/// What the section's threads tell it.
#[derive(Debug)]
pub enum Msg {
    /// The settings after a batch: every change up to `applied` has been
    /// tried. `epoch` tells which worker answers.
    Loaded {
        epoch: u64,
        applied: u64,
        /// A change of the batch was saved: the failures said so far are
        /// said again if they come back.
        done: bool,
        read: Box<Read>,
    },
    /// A change the files refused; the section says so in a notice. The
    /// `Loaded` that follows shows what is really so.
    Failed { epoch: u64, failure: Failure },
    /// The settings thread ended without being stopped (it panicked).
    Lost { epoch: u64 },
    /// The folder's pictures, or why it cannot be listed.
    Listed {
        scan: u64,
        result: Result<Listing, Failure>,
    },
    /// A decoder finished a tile: only a reason for a frame, whose start
    /// uploads it.
    Decoded,
    /// The scan's thread ended without finishing.
    ScanLost { scan: u64 },
}

/// An edit the worker has not answered yet.
#[derive(Debug)]
struct Pending {
    seq: u64,
    change: Change,
}

/// What the section shows of the files: the last good read with its own edits
/// laid over it, or the error that replaced it.
#[derive(Debug, Default)]
pub struct State {
    read: Option<Read>,
    error: Option<Failure>,
    /// Which worker the section listens to; an answer of another is stale.
    epoch: u64,
    next_seq: u64,
    pending: Vec<Pending>,
    /// Since when nothing has been read (the first frame that saw it).
    waiting_since: Option<Instant>,
    /// The last failure said in a notice, so a burst says it once.
    last_notice: Option<Failure>,
}

impl State {
    pub fn new() -> State {
        State::default()
    }

    /// Nothing has been read yet.
    pub fn loading(&self) -> bool {
        self.read.is_none() && self.error.is_none()
    }

    /// The failure that replaces the section, if any.
    pub fn error(&self) -> Option<&Failure> {
        self.error.as_ref()
    }

    /// Back to nothing read; the error and the wait start over.
    fn wait(&mut self) {
        self.error = None;
        self.read = None;
        self.pending.clear();
        self.waiting_since = None;
    }

    /// A worker starts: its answers are the only ones that count from now.
    fn restart(&mut self) -> u64 {
        self.epoch += 1;
        self.wait();
        self.last_notice = None;
        self.epoch
    }

    /// The section cannot reach its worker.
    fn fail(&mut self, failure: Failure) {
        self.error = Some(failure);
        self.read = None;
        self.pending.clear();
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
            self.fail(Failure::Worker);
            return false;
        }
        true
    }

    /// Takes a worker's message about the settings; the failure of a change,
    /// which the section says in a notice, comes back (once per failure
    /// until a read succeeds). The scan's messages are the grid's.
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
            Msg::Listed { .. } | Msg::Decoded | Msg::ScanLost { .. } => None,
        }
    }

    /// The number of the next change the section sends, remembered as shown
    /// until an answer includes it.
    fn note(&mut self, change: Change) -> u64 {
        self.next_seq += 1;
        self.pending.push(Pending {
            seq: self.next_seq,
            change,
        });
        self.next_seq
    }

    /// `appearance.toml` as shown: what was read with the section's
    /// unanswered edits.
    pub fn appearance(&self) -> Option<Appearance> {
        let mut appearance = self.read.as_ref()?.appearance;
        for pending in &self.pending {
            pending.change.on_appearance(&mut appearance);
        }
        Some(appearance)
    }

    /// The environment forces reduced motion: the file cannot turn it off.
    pub fn forced(&self) -> bool {
        self.read.as_ref().is_some_and(|read| read.forced)
    }

    /// The wallpaper settings as shown, or why `shell.json` cannot be read.
    pub fn wallpaper(&self) -> Option<Result<WallpaperSettings, Failure>> {
        let read = self.read.as_ref()?;
        Some(read.wallpaper.clone().map(|mut wallpaper| {
            for pending in &self.pending {
                pending.change.on_wallpaper(&mut wallpaper);
            }
            wallpaper
        }))
    }

    /// The folder the wallpaper is taken from, as shown.
    pub fn folder(&self) -> Option<PathBuf> {
        self.wallpaper()?.ok()?.folder
    }

    /// The outputs the pictures are chosen for: those niri has enabled, else
    /// (outside niri) those the file already has a choice for.
    pub fn outputs(&self) -> Vec<String> {
        let Some(read) = &self.read else {
            return Vec::new();
        };
        match &read.outputs {
            Ok(names) => names.clone(),
            Err(_) => self
                .wallpaper()
                .and_then(Result::ok)
                .map(|wallpaper| wallpaper.outputs.into_keys().collect())
                .unwrap_or_default(),
        }
    }

    /// What status the top bar shows.
    pub fn status(&self) -> Option<String> {
        self.error
            .as_ref()
            .map(|_| copy::APPEARANCE_UNAVAILABLE_STATUS.to_owned())
    }
}

/// The way to the settings thread. Dropping it stops the thread.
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

/// The folder's text field and what the section knows about it.
#[derive(Debug, Default)]
struct FolderField {
    /// What the field is to hold: the stored folder or what the person
    /// typed. The field's node is lost with the page's (another section, a
    /// card that changes column) and a new one is empty, so this is the copy
    /// that counts.
    text: Option<String>,
    /// The person edited the field since the page last read it: only then is
    /// a text that differs theirs.
    edited: bool,
    /// The stored folder the field is in step with.
    baseline: Option<String>,
    /// Why the last Enter was refused; cleared by the next edit.
    error: Option<FolderError>,
}

impl FolderField {
    /// The field holds nothing the person typed that is not the stored folder.
    fn pristine(&self) -> bool {
        self.text
            .as_deref()
            .is_none_or(|text| text.is_empty() || Some(text) == self.baseline.as_deref())
    }

    /// The stored folder is now `stored`: the field follows it unless the
    /// person has typed something else (a transient refusal, which brings the
    /// old folder back, must not erase it).
    fn follow(&mut self, stored: String) {
        if self.pristine() && self.baseline.as_deref() != Some(&stored) {
            self.text = Some(stored.clone());
        }
        self.baseline = Some(stored);
    }
}

/// The Apariencia page of the window.
pub struct Page {
    /// Makes the settings thread's backing, on that thread.
    backing: Arc<dyn Fn() -> Box<dyn Backing> + Send + Sync>,
    state: State,
    grid: Grid,
    workers: Workers,
    link: Option<Link>,
    /// The output whose picture the grid chooses.
    output: Option<String>,
    next_scan: u64,
    field: FolderField,
}

impl Page {
    /// A page that starts its worker the first time it is shown.
    pub fn new(mode: Backends, workers: Workers) -> Page {
        Page::with_backing(mode, workers, Arc::new(move || worker::backing(mode)))
    }

    /// [`Page::new`] over any backing (the tests'); `mode` still tells how the
    /// folder's scans run.
    pub fn with_backing(
        mode: Backends,
        workers: Workers,
        backing: Arc<dyn Fn() -> Box<dyn Backing> + Send + Sync>,
    ) -> Page {
        Page {
            backing,
            state: State::new(),
            grid: Grid::with_loader(wallpaper::loader(worker::tile_pause(mode))),
            workers,
            link: None,
            output: None,
            next_scan: 0,
            field: FolderField::default(),
        }
    }

    /// A page over a worker the caller runs (the tests'): `link` is its
    /// command channel and `epoch` the worker's, as `Engine::new` was given.
    pub fn linked(link: Link, epoch: u64, workers: Workers) -> Page {
        let mut page = Page::new(Backends::Fake, workers);
        page.state.epoch = epoch;
        page.link = Some(link);
        page
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn grid(&self) -> &Grid {
        &self.grid
    }

    /// Starts the settings worker; the page shows its error if it cannot.
    fn start(&mut self) {
        let (commands, inbox) = channel();
        let epoch = self.state.restart();
        let backing = Arc::clone(&self.backing);
        let started = self.workers.serve(move |post| {
            let mut engine = Engine::new(backing(), epoch);
            worker::serve(&mut engine, &inbox, |msg| {
                post(Message::Section(SectionMessage::Appearance(msg)));
            });
        });
        match started {
            Ok(Start::Running) => {
                self.link = Some(Link::new(commands));
                self.send(Command::Refresh);
            }
            Ok(Start::Full) => self.state.fail(Failure::Busy),
            Ok(Start::NoLoop) => {
                eprintln!("cuprita: appearance worker: the loop does not run");
                self.state.fail(Failure::Worker);
            }
            Err(error) => {
                eprintln!("cuprita: appearance worker: {error}");
                self.state.fail(Failure::Worker);
            }
        }
    }

    /// Sends `command`; a worker that is gone turns the section to its error.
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
        self.sync_grid(false);
    }

    /// The error state's button: a new thread reads again. The old one, if it
    /// is stuck, is told to stop and its answers no longer count.
    fn retry(&mut self) {
        self.link = None;
        self.start();
    }

    /// Makes the grid show the folder the settings name: a scan starts when
    /// it is another folder, or when `force` asks (a retry, the section shown
    /// again); the pictures already in the grid are kept.
    fn sync_grid(&mut self, force: bool) {
        let Some(folder) = self.state.folder() else {
            if self.grid.folder().is_some() {
                self.grid.clear();
            }
            return;
        };
        if force || self.grid.folder() != Some(folder.as_path()) {
            self.scan(folder);
        }
    }

    fn scan(&mut self, folder: PathBuf) {
        self.next_scan += 1;
        let begin = self.grid.begin(folder, self.next_scan);
        // A tile decoded wakes the loop, whose next frame uploads it.
        if let Some(wake) = self
            .workers
            .waker(|| Message::Section(SectionMessage::Appearance(Msg::Decoded)))
        {
            self.grid.set_wake(wake);
        }
        let started = self.workers.serve(move |post| {
            wallpaper::scan(&begin.folder, begin.scan, |msg| {
                post(Message::Section(SectionMessage::Appearance(msg)));
            });
        });
        match started {
            Ok(Start::Running) => {}
            Ok(Start::Full) => self.grid.fail(Failure::Busy),
            Ok(Start::NoLoop) => {
                eprintln!("cuprita: wallpaper scan: the loop does not run");
                self.grid.fail(Failure::Worker);
            }
            Err(error) => {
                eprintln!("cuprita: wallpaper scan: {error}");
                self.grid.fail(Failure::Worker);
            }
        }
    }

    /// The output the grid chooses for: the one picked on the board, else
    /// the first.
    pub fn current_output(&self) -> Option<String> {
        let outputs = self.state.outputs();
        self.output
            .clone()
            .filter(|name| outputs.contains(name))
            .or_else(|| outputs.into_iter().next())
    }

    /// The picture of `output`, as the settings (and the section's edits)
    /// have it.
    pub fn picture_of(&self, output: &str) -> Option<String> {
        self.state.wallpaper()?.ok()?.outputs.get(output).cloned()
    }

    /// The brightness `output`'s picture is shown at, percent.
    pub fn brightness_of(&self, output: &str) -> u8 {
        self.state
            .wallpaper()
            .and_then(Result::ok)
            .map_or(BRIGHTNESS_MAX, |wallpaper| wallpaper.brightness_of(output))
    }

    /// Enter in the folder's field: the typed path becomes the folder when
    /// the shell would keep it.
    fn commit_folder(&mut self) -> Reaction {
        let typed = self.field.text.clone().unwrap_or_default();
        match wallpaper::validate_folder(&typed) {
            Err(error) => {
                self.field.error = Some(error);
                Reaction::Notice(Notice {
                    icon: "circle-alert",
                    text: copy::folder_error(error).to_owned(),
                    kind: NoticeKind::Error,
                })
            }
            Ok(folder) => {
                self.field.error = None;
                if self.state.folder().as_ref() != Some(&folder) {
                    self.change(Change::Folder(folder));
                }
                Reaction::Yes
            }
        }
    }

    /// A click, an activation or a choice on the page.
    pub fn handle(&mut self, ev: &UiEvent) -> Reaction {
        match ev {
            UiEvent::Activate(key) if *key == folder_key() => self.commit_folder(),
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(*key),
            UiEvent::SliderChanged(key, level) => self.slid(*key, *level),
            UiEvent::FieldChanged(id) if *id == FOLDER_FIELD => {
                self.field.edited = true;
                Reaction::No
            }
            _ => Reaction::No,
        }
    }

    fn slid(&mut self, key: Key, level: u8) -> Reaction {
        if self.state.appearance().is_none() {
            return Reaction::No;
        }
        if key == edge_height_key() {
            self.change(Change::EdgeHeight(height_at(level)));
        } else if key == shade_key() {
            self.change(Change::ShadeStrength(shade_at(level)));
        } else if key == corner_radius_key() {
            self.change(Change::CornerRadius(corner_at(level)));
        } else if key == brightness_key() {
            let Some(output) = self.current_output() else {
                return Reaction::No;
            };
            self.change(Change::Brightness {
                output,
                percent: brightness_at(level),
            });
        } else {
            return Reaction::No;
        }
        Reaction::Yes
    }

    fn pressed(&mut self, key: Key) -> Reaction {
        if key == retry_key() {
            self.retry();
            return Reaction::Yes;
        }
        let Some(appearance) = self.state.appearance() else {
            return Reaction::No;
        };
        if key == grid_retry_key() {
            self.sync_grid(true);
            return Reaction::Yes;
        }
        if key == motion_key() {
            // The environment decides while it forces: the control is
            // disabled, and nothing is saved.
            if !self.state.forced() {
                self.change(Change::ReducedMotion(!appearance.reduced_motion));
            }
            return Reaction::Yes;
        }
        if key == corners_fullscreen_key() {
            // Disabled while the corners are straight: there is no curve to
            // keep over anything.
            if appearance.corners.radius.get() > 0 {
                let on = !appearance.corners.over_fullscreen;
                self.change(Change::CornersOverFullscreen(on));
            }
            return Reaction::Yes;
        }
        if let Some(scale) = chosen_segment(key, &scale_key(), &SCALES) {
            self.change(Change::TextScale(scale));
            return Reaction::Yes;
        }
        if let Some(density) = chosen_segment(key, &density_key(), &DENSITIES) {
            self.change(Change::Density(density));
            return Reaction::Yes;
        }
        if let Some(roundness) = chosen_segment(key, &roundness_key(), &ROUNDNESSES) {
            self.change(Change::Roundness(roundness));
            return Reaction::Yes;
        }
        if let Some(speed) = chosen_segment(key, &speed_key(), AnimationSpeed::ALL) {
            self.change(Change::AnimationSpeed(speed));
            return Reaction::Yes;
        }
        if let Some(feel) = chosen_segment(key, &press_key(), Feel::ALL) {
            self.change(Change::Press(feel));
            return Reaction::Yes;
        }
        if let Some(feel) = chosen_segment(key, &bounce_key(), Feel::ALL) {
            self.change(Change::Bounce(feel));
            return Reaction::Yes;
        }
        if let Some(how) = chosen_segment(key, &content_change_key(), ContentChange::ALL) {
            self.change(Change::ContentChange(how));
            return Reaction::Yes;
        }
        if let Some(mode) = chosen_segment(key, &edge_key(), ScrollEdgeMode::ALL) {
            self.change(Change::ScrollEdge(mode));
            return Reaction::Yes;
        }
        if let Some(mode) = chosen_segment(key, &fit_key(), &FITS) {
            self.change(Change::Mode(mode));
            return Reaction::Yes;
        }
        let outputs = self.state.outputs();
        if let Some(name) = outputs
            .iter()
            .enumerate()
            .find(|(index, _)| key == output_key(*index))
            .map(|(_, name)| name.clone())
        {
            self.output = Some(name);
            return Reaction::Yes;
        }
        self.pick_tile(key)
    }

    /// A tile of the grid was chosen: the picture of the current output.
    fn pick_tile(&mut self, key: Key) -> Reaction {
        let Shown::Ready { entries, .. } = self.grid.view() else {
            return Reaction::No;
        };
        let Some(entry) = entries
            .iter()
            .enumerate()
            .find(|(index, _)| key == tile_key(*index))
            .map(|(_, entry)| entry)
        else {
            return Reaction::No;
        };
        // An unreadable or loading tile cannot be chosen.
        if !matches!(entry.slot, wallpaper::Slot::Ready(_)) {
            return Reaction::Yes;
        }
        let file = entry.name.clone();
        let Some(output) = self.current_output() else {
            return Reaction::Yes;
        };
        self.change(Change::Image { output, file });
        Reaction::Yes
    }

    /// What follows a read: the field follows the stored folder, the grid
    /// the folder, the board an output that exists.
    fn after_read(&mut self) {
        if let Some(Ok(wallpaper)) = self.state.wallpaper() {
            let stored = wallpaper
                .folder
                .map(|folder| folder.to_string_lossy().into_owned())
                .unwrap_or_default();
            self.field.follow(stored);
        }
        self.sync_grid(false);
    }
}

/// The option of the segmented control `control` that `key` is, if any.
fn chosen_segment<T: Copy>(key: Key, control: &Key, options: &[T]) -> Option<T> {
    options
        .iter()
        .enumerate()
        .find(|(index, _)| key == segment_key(control, *index))
        .map(|(_, option)| *option)
}

impl SectionView for Page {
    fn view(&self, cx: &ViewCx<'_>) -> View {
        view::page(self, cx)
    }

    fn event(&mut self, ev: UiEvent) -> Reaction {
        self.handle(&ev)
    }

    fn message(&mut self, msg: SectionMessage) -> Option<Notice> {
        let SectionMessage::Appearance(msg) = msg else {
            return None;
        };
        match msg {
            Msg::Listed { .. } | Msg::Decoded | Msg::ScanLost { .. } => {
                self.grid.apply(msg);
                None
            }
            msg @ (Msg::Loaded { .. } | Msg::Failed { .. } | Msg::Lost { .. }) => {
                let loaded = matches!(msg, Msg::Loaded { .. });
                let failure = self.state.apply(msg);
                if loaded {
                    self.after_read();
                }
                failure.map(|failure| Notice {
                    icon: "circle-alert",
                    text: copy::appearance_failure(&failure).to_owned(),
                    kind: NoticeKind::Error,
                })
            }
        }
    }

    fn shown(&mut self) {
        if self.link.is_some() {
            self.send(Command::Refresh);
            self.sync_grid(true);
        } else {
            self.start();
        }
    }

    fn tick(&mut self, now: Instant) -> bool {
        let reading = self.state.expire(now);
        let listing = self.grid.expire(now);
        reading || listing
    }

    fn status(&self) -> Option<String> {
        self.state.status()
    }

    fn fields(&mut self, fields: &mut dyn Fields) -> bool {
        let shown = fields.text(FOLDER_FIELD);
        if std::mem::take(&mut self.field.edited) && shown.is_some() {
            // The cursor alone may have moved.
            if self.field.text == shown {
                return false;
            }
            self.field.text = shown;
            return self.field.error.take().is_some();
        }
        let Some(text) = self.field.text.as_deref() else {
            return false;
        };
        if shown.as_deref() == Some(text) {
            return false;
        }
        // While no frame shows the field, the window keeps the text for the
        // one that does.
        if !fields.set_text(FOLDER_FIELD, text) {
            return false;
        }
        // As the field took it: it drops control characters and has a cap.
        self.field.text = fields.text(FOLDER_FIELD);
        true
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        self.grid.images(cx);
    }
}
