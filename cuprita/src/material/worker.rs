//! The material's thread: it owns the way to the two files (or, in the fake
//! mode, a copy in memory), takes the section's changes in order, applies a
//! whole batch to one material and writes it once, then answers with a fresh read.

use std::sync::mpsc::Receiver;

use celestina_settings::{
    load_material, material::range, save_material, write_niri_material, Material, SettingsError,
};

use super::{keep_concentric, Failure, Group, Knob, Msg, Target, BLUR_STEPS};
use crate::fake::Mode as Backends;

/// One change of the material.
#[derive(Clone, Debug, PartialEq)]
pub enum Change {
    /// A slider moved to `value` (its own units); `linked` keeps the radii concentric.
    Knob {
        knob: Knob,
        value: f32,
        linked: bool,
        target: Target,
    },
    /// The liquid blur's step `step` (an index of `BLUR_STEPS`) for `target`.
    BlurStep {
        target: Target,
        step: usize,
    },
    Knee(Target, bool),
    Weight(u16),
    Accent([u8; 3]),
    DangerGlyph(bool),
    Reset(Group, Target),
    ResetAll,
}

impl Change {
    pub fn on_material(&self, material: &mut Material) {
        match self {
            Change::Knob {
                knob,
                value,
                linked,
                target,
            } => {
                knob.set(material, *value, *target);
                if *linked {
                    keep_concentric(material, *knob);
                }
            }
            Change::BlurStep { target, step } => {
                if let Some((passes, offset)) = BLUR_STEPS.get(*step) {
                    let liquid = target.liquid_mut(material);
                    *liquid.passes = range::PASSES.clamp(*passes);
                    *liquid.offset = range::OFFSET.clamp(*offset);
                }
            }
            Change::Knee(target, on) => target.liquid_mut(material).contrast.knee_enabled = *on,
            Change::Weight(weight) => material.text.weight = *weight,
            Change::Accent(rgb) => material.colors.accent = *rgb,
            Change::DangerGlyph(on) => material.colors.danger_glyph_only = *on,
            Change::Reset(group, target) => group.reset(material, *target),
            Change::ResetAll => material.reset_all(),
        }
    }
}

/// Where the material lives.
pub trait Backing: Send {
    fn read(&mut self) -> Material;

    /// # Errors
    ///
    /// The failure the page tells in a notice.
    fn write(&mut self, material: &Material) -> Result<(), Failure>;

    /// Brings the compositor's file in line with `material` after the first
    /// read, so it exists before niri reads its include. Nothing to do by
    /// default.
    fn sync_compositor(&mut self, _material: &Material) {}
}

/// The two files of the real session.
#[derive(Debug, Default)]
pub struct Disk;

pub fn save_failure(error: &SettingsError) -> Failure {
    eprintln!("cuprita: appearance.toml: {error}");
    match error {
        SettingsError::Read { .. }
        | SettingsError::NotText { .. }
        | SettingsError::Malformed { .. } => Failure::Unreadable,
        _ => Failure::Write,
    }
}

impl Backing for Disk {
    fn read(&mut self) -> Material {
        load_material()
    }

    fn sync_compositor(&mut self, material: &Material) {
        if let Err(error) = write_niri_material(material) {
            eprintln!("cuprita: celestina-material.kdl: {error}");
        }
    }

    fn write(&mut self, material: &Material) -> Result<(), Failure> {
        save_material(material).map_err(|error| save_failure(&error))?;
        write_niri_material(material).map_err(|error| {
            eprintln!("cuprita: celestina-material.kdl: {error}");
            Failure::Compositor
        })
    }
}

/// The fake mode's material: in memory, never a file.
#[derive(Debug, Default)]
pub struct Memory(Material);

impl Backing for Memory {
    fn read(&mut self) -> Material {
        self.0.clone()
    }

    fn write(&mut self, material: &Material) -> Result<(), Failure> {
        self.0 = material.clone().clamped();
        Ok(())
    }
}

/// The backing `mode` asks for.
pub fn backing(mode: Backends) -> Box<dyn Backing> {
    match mode {
        Backends::Fake => Box::new(Memory::default()),
        Backends::Real => Box::new(Disk),
    }
}

/// What the section asks of the worker.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    /// Read again.
    Refresh,
    /// A change; `seq` comes back in the answer.
    Change { seq: u64, change: Change },
    /// End the worker.
    Stop,
}

/// The worker's state: its backing.
pub struct Engine {
    backing: Box<dyn Backing>,
    epoch: u64,
    applied: u64,
    synced: bool,
}

impl Engine {
    pub fn new(backing: Box<dyn Backing>, epoch: u64) -> Engine {
        Engine {
            backing,
            epoch,
            applied: 0,
            synced: false,
        }
    }

    /// Runs one batch: every change lands on one material, written once; a
    /// `Failed` if the write is refused, then one `Loaded`.
    pub fn run(&mut self, batch: Vec<Command>) -> Vec<Msg> {
        let mut out = Vec::new();
        let mut done = false;
        let mut material: Option<Material> = None;
        if !self.synced {
            self.synced = true;
            let first = self.backing.read();
            self.backing.sync_compositor(&first);
        }
        for command in batch {
            if let Command::Change { seq, change } = command {
                self.applied = self.applied.max(seq);
                change.on_material(material.get_or_insert_with(|| self.backing.read()));
            }
        }
        if let Some(material) = material {
            match self.backing.write(&material.clamped()) {
                Ok(()) => done = true,
                Err(failure) => out.push(Msg::Failed {
                    epoch: self.epoch,
                    failure,
                }),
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

/// Takes commands until `Stop` (or every sender is gone) and posts the answers.
pub fn serve(engine: &mut Engine, commands: &Receiver<Command>, post: impl Fn(Msg)) {
    let mut watchdog = Watchdog {
        post: &post,
        epoch: engine.epoch,
        clean: false,
    };
    while let Ok(first) = commands.recv() {
        let mut batch = vec![first];
        batch.extend(commands.try_iter());
        if batch.contains(&Command::Stop) {
            break;
        }
        for msg in engine.run(batch) {
            post(msg);
        }
    }
    watchdog.clean = true;
}
