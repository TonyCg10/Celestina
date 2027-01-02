//! The settings' thread: it owns the way to the two files (or, in the fake
//! mode, a copy in memory), takes the section's changes in order and answers
//! each batch with a fresh read.
//!
//! The one writer of `appearance.toml` is `celestina_settings::save`, which
//! the change reads the file as stored for (so a text-size change while the
//! environment forces reduced motion never writes the forced value). The one
//! writer of `shell.json` is `shell_file::update`: under the lock the shell
//! takes too, over the file as it is now, changing only the key moved.

use std::{
    error::Error,
    fs,
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender},
    time::{Duration, Instant},
};

use celestina_core::{atomic_file, xdg};
use celestina_settings::{
    env_forces_reduced_motion, load_stored, load_stored_strict, save,
    shell_file::{self, Mode, Settings, UpdateError, WallpaperSettings},
    AnimationSpeed, Appearance, ContentChange, CornerRadius, Density, EdgeHeight, Feel, Roundness,
    ScrollEdgeMode, SettingsError, ShadeStrength, TextScale,
};

use super::{outputs, Failure, Msg};
use crate::{
    compositor,
    fake::{self, Mode as Backends},
};

/// One change of the settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Change {
    TextScale(TextScale),
    ReducedMotion(bool),
    Density(Density),
    /// Also the compositor's file, which holds the window radius.
    Roundness(Roundness),
    AnimationSpeed(AnimationSpeed),
    /// Also the compositor's file, which holds the screen corners.
    CornerRadius(CornerRadius),
    /// Also the compositor's file, as [`Change::CornerRadius`].
    CornersOverFullscreen(bool),
    ContentChange(ContentChange),
    Press(Feel),
    Bounce(Feel),
    ScrollEdge(ScrollEdgeMode),
    EdgeHeight(EdgeHeight),
    ShadeStrength(ShadeStrength),
    /// How the pictures are laid onto the outputs.
    Mode(Mode),
    /// The folder the pictures are taken from (absolute).
    Folder(PathBuf),
    /// The picture of one output, by file name inside the folder.
    Image {
        output: String,
        file: String,
    },
    /// The brightness of one output's picture, percent.
    Brightness {
        output: String,
        percent: u8,
    },
}

impl Change {
    /// Applies the change to `appearance` when it is one of `appearance.toml`'s.
    pub fn on_appearance(&self, appearance: &mut Appearance) -> bool {
        match self {
            Change::TextScale(scale) => appearance.text_scale = *scale,
            Change::ReducedMotion(on) => appearance.reduced_motion = *on,
            Change::Density(density) => appearance.density = *density,
            Change::Roundness(roundness) => appearance.roundness = *roundness,
            Change::AnimationSpeed(speed) => appearance.animation_speed = *speed,
            Change::ContentChange(how) => appearance.content_change = *how,
            Change::Press(feel) => appearance.press = *feel,
            Change::Bounce(feel) => appearance.bounce = *feel,
            Change::ScrollEdge(mode) => appearance.scroll_edge = *mode,
            Change::EdgeHeight(height) => appearance.scroll_edge_height = *height,
            Change::ShadeStrength(shade) => appearance.scroll_shade = *shade,
            Change::CornerRadius(radius) => appearance.corners.radius = *radius,
            Change::CornersOverFullscreen(on) => appearance.corners.over_fullscreen = *on,
            _ => return false,
        }
        true
    }

    /// Applies the change to `wallpaper` when it is one of `shell.json`'s.
    pub fn on_wallpaper(&self, wallpaper: &mut WallpaperSettings) -> bool {
        match self {
            Change::Mode(mode) => wallpaper.mode = *mode,
            Change::Folder(folder) => wallpaper.folder = Some(folder.clone()),
            Change::Image { output, file } => {
                wallpaper.outputs.insert(output.clone(), file.clone());
            }
            Change::Brightness { output, percent } => {
                wallpaper.set_brightness(output, *percent);
            }
            _ => return false,
        }
        true
    }
}

/// What the page shows, as the files hold it.
#[derive(Clone, Debug)]
pub struct Read {
    /// `appearance.toml` as stored (the defaults for a missing or malformed
    /// file); the environment's override is not in it.
    pub appearance: Appearance,
    /// `CELESTINA_REDUCED_MOTION` is set: reduced motion is on, whatever the
    /// file says.
    pub forced: bool,
    /// The wallpaper part of `shell.json`; an error when the file cannot be
    /// read and so cannot be changed either.
    pub wallpaper: Result<WallpaperSettings, Failure>,
    /// The enabled outputs, left to right.
    pub outputs: Result<Vec<String>, Failure>,
}

/// Where the settings live.
pub trait Backing: Send {
    fn read(&mut self) -> Read;

    /// # Errors
    ///
    /// The failure the page tells in a notice; nothing was changed.
    fn apply(&mut self, change: &Change) -> Result<(), Failure>;
}

/// How long a read of the outputs is reused: every batch reads the settings,
/// and a niri that is slow must not slow every confirmation.
const OUTPUTS_TTL: Duration = Duration::from_secs(5);
/// How long a failure to read the outputs is reused.
const OUTPUTS_FAILED_TTL: Duration = Duration::from_secs(30);

/// The two files of the real session, and the last read of niri's outputs.
#[derive(Debug)]
pub struct Disk {
    outputs: Option<(Instant, Result<Vec<String>, Failure>)>,
    /// The whole time one query of niri may take.
    niri_total: Duration,
}

impl Default for Disk {
    fn default() -> Self {
        Disk {
            outputs: None,
            niri_total: outputs::TIMEOUT,
        }
    }
}

impl Disk {
    /// A disk whose niri queries give up after `total` (the tests').
    pub fn with_niri_total(total: Duration) -> Disk {
        Disk {
            niri_total: total,
            ..Disk::default()
        }
    }

    fn outputs(&mut self) -> Result<Vec<String>, Failure> {
        if let Some((at, result)) = &self.outputs {
            let ttl = if result.is_ok() {
                OUTPUTS_TTL
            } else {
                OUTPUTS_FAILED_TTL
            };
            if at.elapsed() < ttl {
                return result.clone();
            }
        }
        let result = match std::env::var_os("NIRI_SOCKET").filter(|path| !path.is_empty()) {
            Some(socket) => outputs::read_from(Path::new(&socket), self.niri_total),
            None => Err(Failure::OutputsUnavailable),
        };
        self.outputs = Some((Instant::now(), result.clone()));
        result
    }
}

fn chain(error: &dyn Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

fn shell_path() -> Result<PathBuf, Failure> {
    xdg::config_home()
        .map(|home| shell_file::path_in(&home))
        .ok_or(Failure::ShellUnreadable)
}

/// The wallpaper section of `shell.json`: the defaults when the file is
/// missing, an error when it is not one the shell reads.
fn read_wallpaper(path: &Path) -> Result<WallpaperSettings, Failure> {
    let limit = u64::try_from(shell_file::MAX_FILE_BYTES).unwrap_or(u64::MAX);
    match atomic_file::read_bounded(path, limit) {
        Ok(None) => Ok(Settings::default().wallpaper),
        Ok(Some(bytes)) => Settings::from_bytes(&bytes)
            .map(|settings| settings.wallpaper)
            .ok_or(Failure::ShellUnreadable),
        Err(error) => {
            eprintln!("cuprita: shell.json: {}", chain(&error));
            Err(Failure::ShellUnreadable)
        }
    }
}

fn shell_failure(error: &UpdateError) -> Failure {
    eprintln!("cuprita: shell.json: {}", chain(error));
    match error {
        UpdateError::Lock(_) => Failure::ShellBusy,
        UpdateError::Read(_) | UpdateError::Unreadable { .. } => Failure::ShellUnreadable,
        UpdateError::TooLarge { .. } => Failure::ShellTooLarge,
        UpdateError::Encode(_) | UpdateError::Write(_) => Failure::ShellWrite,
    }
}

impl Backing for Disk {
    fn read(&mut self) -> Read {
        Read {
            appearance: load_stored(),
            forced: env_forces_reduced_motion(),
            wallpaper: shell_path().and_then(|path| read_wallpaper(&path)),
            outputs: self.outputs(),
        }
    }

    fn apply(&mut self, change: &Change) -> Result<(), Failure> {
        // The file as stored, or no change at all: a file the reader does not
        // accept is not rewritten with defaults in place of what it holds.
        let mut stored = None;
        if matches!(
            change,
            Change::TextScale(_)
                | Change::ReducedMotion(_)
                | Change::Density(_)
                | Change::Roundness(_)
                | Change::AnimationSpeed(_)
                | Change::ContentChange(_)
                | Change::Press(_)
                | Change::Bounce(_)
                | Change::ScrollEdge(_)
                | Change::EdgeHeight(_)
                | Change::ShadeStrength(_)
                | Change::CornerRadius(_)
                | Change::CornersOverFullscreen(_)
        ) {
            stored = Some(load_stored_strict().map_err(|error| {
                eprintln!("cuprita: appearance.toml: {}", chain(&error));
                match error {
                    SettingsError::NoConfigHome => Failure::AppearanceWrite,
                    _ => Failure::AppearanceUnreadable,
                }
            })?);
        }
        if let Some(mut appearance) = stored {
            change.on_appearance(&mut appearance);
            save(&appearance).map_err(|error| {
                eprintln!("cuprita: appearance.toml: {}", chain(&error));
                Failure::AppearanceWrite
            })?;
            if matches!(
                change,
                Change::Roundness(_) | Change::CornerRadius(_) | Change::CornersOverFullscreen(_)
            ) {
                compositor::write().map_err(|error| {
                    eprintln!("cuprita: celestina-material.kdl: {}", chain(&error));
                    Failure::Compositor
                })?;
            }
            return Ok(());
        }
        if let Change::Folder(folder) = change {
            check_folder(folder)?;
        }
        let path = shell_path()?;
        let change = change.clone();
        shell_file::update(&path, &Settings::default(), &move |settings| {
            change.on_wallpaper(&mut settings.wallpaper);
        })
        .map(drop)
        .map_err(|error| shell_failure(&error))
    }
}

/// The folder the shell would be given has to be a directory that can be
/// listed.
fn check_folder(folder: &Path) -> Result<(), Failure> {
    let listable =
        fs::metadata(folder).is_ok_and(|meta| meta.is_dir()) && fs::read_dir(folder).is_ok();
    if listable {
        Ok(())
    } else {
        Err(Failure::FolderUnreadable)
    }
}

/// The fake mode's settings: in memory, never a file.
#[derive(Debug)]
pub struct Memory {
    appearance: Appearance,
    wallpaper: WallpaperSettings,
    outputs: Vec<String>,
    forced: bool,
}

impl Memory {
    /// The scripted session: the defaults, the fixture folder and two
    /// outputs, the first with the first fixture picture; `forced` is what the
    /// environment says about reduced motion.
    pub fn scripted(forced: bool) -> Memory {
        let folder = fake::wallpaper_folder();
        let mut wallpaper = WallpaperSettings {
            folder: Some(folder.clone()),
            ..WallpaperSettings::default()
        };
        if let Some(first) = super::wallpaper::list(&folder).ok().and_then(|listing| {
            listing
                .names
                .into_iter()
                .find(|name| name.starts_with("picture-"))
        }) {
            wallpaper.outputs.insert(fake::OUTPUTS[0].to_owned(), first);
        }
        Memory {
            appearance: Appearance::default(),
            wallpaper,
            outputs: fake::OUTPUTS
                .iter()
                .map(|name| (*name).to_owned())
                .collect(),
            forced,
        }
    }
}

impl Backing for Memory {
    fn read(&mut self) -> Read {
        Read {
            appearance: self.appearance,
            forced: self.forced,
            wallpaper: Ok(self.wallpaper.clone()),
            outputs: Ok(self.outputs.clone()),
        }
    }

    fn apply(&mut self, change: &Change) -> Result<(), Failure> {
        if let Change::Folder(folder) = change {
            check_folder(folder)?;
        }
        if !change.on_appearance(&mut self.appearance) {
            change.on_wallpaper(&mut self.wallpaper);
        }
        Ok(())
    }
}

/// The settings of the backends `mode` asks for.
pub fn backing(mode: Backends) -> Box<dyn Backing> {
    match mode {
        Backends::Fake => Box::new(Memory::scripted(env_forces_reduced_motion())),
        Backends::Real => Box::new(Disk::default()),
    }
}

/// How long each tile of the folder waits before it decodes: in the fake mode
/// `CUPRITA_FAKE_TILE_DELAY_MS` slows each decode so the loading tiles can be
/// looked at.
pub fn tile_pause(mode: Backends) -> Duration {
    if mode == Backends::Fake {
        return std::env::var(fake::TILE_DELAY_VARIABLE)
            .ok()
            .and_then(|text| text.parse::<u64>().ok())
            .map_or(Duration::ZERO, Duration::from_millis);
    }
    Duration::ZERO
}

/// What the section asks of the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Read again (the section was shown, or the first read is retried).
    Refresh,
    /// A change; `seq` grows with every change the section makes and comes
    /// back in the answer, so the section knows which of its own edits the
    /// answer already includes.
    Change { seq: u64, change: Change },
    /// End the worker.
    Stop,
}

/// The worker's state: its backing.
pub struct Engine {
    backing: Box<dyn Backing>,
    epoch: u64,
    applied: u64,
}

impl Engine {
    pub fn new(backing: Box<dyn Backing>, epoch: u64) -> Engine {
        Engine {
            backing,
            epoch,
            applied: 0,
        }
    }

    /// Runs one batch and returns what to tell the section: a `Failed` for
    /// each change refused, then one `Loaded`.
    pub fn run(&mut self, batch: Vec<Command>) -> Vec<Msg> {
        let mut out = Vec::new();
        let mut done = false;
        for command in batch {
            if let Command::Change { seq, change } = command {
                // Tried, even if refused: the read below tells the truth.
                self.applied = self.applied.max(seq);
                match self.backing.apply(&change) {
                    Ok(()) => done = true,
                    Err(failure) => out.push(Msg::Failed {
                        epoch: self.epoch,
                        failure,
                    }),
                }
            }
        }
        out.push(Msg::Loaded {
            epoch: self.epoch,
            applied: self.applied,
            done,
            read: Box::new(self.backing.read()),
        });
        out
    }
}

/// Tells the section the thread ended without `Stop` (it unwound).
struct Watchdog<'a, F: Fn(Msg)> {
    post: &'a F,
    epoch: u64,
    clean: bool,
}

impl<F: Fn(Msg)> Drop for Watchdog<'_, F> {
    fn drop(&mut self) {
        if !self.clean {
            (self.post)(Msg::Lost { epoch: self.epoch });
        }
    }
}

/// Takes commands until `Stop` (or every sender is gone) and posts the
/// answers. A panic posts `Lost`.
pub fn serve(engine: &mut Engine, commands: &Receiver<Command>, post: impl Fn(Msg)) {
    let mut watchdog = Watchdog {
        post: &post,
        epoch: engine.epoch,
        clean: false,
    };
    while let Ok(first) = commands.recv() {
        let mut batch = vec![first];
        batch.extend(commands.try_iter());
        // The section is gone: nobody is left to read the answers.
        if batch.contains(&Command::Stop) {
            break;
        }
        for msg in engine.run(batch) {
            post(msg);
        }
    }
    watchdog.clean = true;
}

/// The command channel's sending end, for the page.
pub type Commands = Sender<Command>;
