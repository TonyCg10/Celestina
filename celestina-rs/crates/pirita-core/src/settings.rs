//! Per-bottle base settings, per-program overrides (inherit or own) and their resolution.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::runner::RunnerId;
use crate::sandbox::{merge_folders, Folder};

/// A component version such as `dxvk-3.1.1`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Version(pub String);

/// Wine synchronisation primitive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sync {
    #[default]
    Wine,
    Esync,
    Fsync,
    Ntsync,
}

/// What Turmalina's Xbox mode does while a program runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ControllerMode {
    /// Turmalina's own setting: nothing changes.
    #[default]
    Turmalina,
    Xbox,
    DualSense,
}

/// Gamescope wrapper options; sizes are `(width, height)`, `0` lets gamescope choose.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gamescope {
    pub on: bool,
    pub game: (u16, u16),
    pub window: (u16, u16),
    pub fps: u16,
    pub fps_unfocused: u16,
    pub integer_scaling: bool,
    pub borderless: bool,
    pub fullscreen: bool,
    /// Raw extra arguments appended to the gamescope command.
    pub extra: String,
}

/// A program's value for one setting: take the bottle's, or its own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Setting<T> {
    #[default]
    Inherit,
    Own(T),
}

impl<T> Setting<T> {
    pub fn is_inherit(&self) -> bool {
        matches!(self, Setting::Inherit)
    }

    pub fn is_own(&self) -> bool {
        !self.is_inherit()
    }

    fn pick<'a>(&'a self, base: &'a T) -> &'a T {
        match self {
            Setting::Own(v) => v,
            Setting::Inherit => base,
        }
    }
}

// `Inherit` is a missing key (see `skip_serializing_if`); `Own(v)` is the bare value.
impl<T: Serialize> Serialize for Setting<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Setting::Own(v) => v.serialize(s),
            Setting::Inherit => s.serialize_unit(),
        }
    }
}

impl<'de, T: Deserialize<'de>> Deserialize<'de> for Setting<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        T::deserialize(d).map(Setting::Own)
    }
}

/// TOML has no null: an `Option<T>` is a list of zero or one element.
mod opt_seq {
    use super::*;

    pub fn serialize<T: Serialize, S: Serializer>(v: &Option<T>, s: S) -> Result<S::Ok, S::Error> {
        v.as_slice_ref().serialize(s)
    }

    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Option<T>, D::Error> {
        let mut items = Vec::<T>::deserialize(d)?;
        if items.len() > 1 {
            return Err(serde::de::Error::custom("expected at most one element"));
        }
        Ok(items.pop())
    }

    trait AsSliceRef<T> {
        fn as_slice_ref(&self) -> &[T];
    }

    impl<T> AsSliceRef<T> for Option<T> {
        fn as_slice_ref(&self) -> &[T] {
            match self {
                Some(v) => std::slice::from_ref(v),
                None => &[],
            }
        }
    }
}

/// `opt_seq` over a `Setting<Option<T>>`.
mod setting_opt_seq {
    use super::*;

    pub fn serialize<T: Serialize, S: Serializer>(
        v: &Setting<Option<T>>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        match v {
            Setting::Own(o) => opt_seq::serialize(o, s),
            Setting::Inherit => s.serialize_unit(),
        }
    }

    pub fn deserialize<'de, T: Deserialize<'de>, D: Deserializer<'de>>(
        d: D,
    ) -> Result<Setting<Option<T>>, D::Error> {
        opt_seq::deserialize(d).map(Setting::Own)
    }
}

/// A bottle's settings: every program without its own value runs with these.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct BaseSettings {
    pub runner: RunnerId,
    pub wayland: bool,
    /// The connector (`DP-1`) the game's windows are sent to; `None`: they
    /// stay on the focused monitor.
    #[serde(with = "opt_seq")]
    pub output: Option<String>,
    #[serde(with = "opt_seq")]
    pub dxvk: Option<Version>,
    #[serde(with = "opt_seq")]
    pub vkd3d: Option<Version>,
    pub nvapi: bool,
    pub latencyflex: bool,
    pub fsr: bool,
    /// 0–20; clamped by `resolve`.
    pub fsr_sharpness: u8,
    /// Frames per second cap, 0 = none.
    pub frame_rate_limit: u16,
    pub discrete_gpu: bool,
    pub sync: Sync,
    pub gamemode: bool,
    pub mangohud: bool,
    pub mangohud_on_start: bool,
    pub gamescope: Gamescope,
    #[serde(with = "opt_seq")]
    pub virtual_desktop: Option<(u16, u16)>,
    /// Run inside the bwrap sandbox.
    pub isolate: bool,
    /// Reach the network from the sandbox.
    pub network: bool,
    pub controller: ControllerMode,
    /// Run before the game, outside the sandbox.
    #[serde(with = "opt_seq")]
    pub pre_script: Option<PathBuf>,
    /// Run once the game has ended, outside the sandbox.
    #[serde(with = "opt_seq")]
    pub post_script: Option<PathBuf>,
    /// Folders the sandbox shares, besides the prefix.
    pub folders: Vec<Folder>,
    pub env: BTreeMap<String, String>,
    pub dll_overrides: BTreeMap<String, String>,
    /// Imported keys Pirita does not understand: kept, shown read-only, no effect.
    pub unmapped: BTreeMap<String, String>,
}

impl Default for BaseSettings {
    fn default() -> Self {
        Self {
            runner: RunnerId::default(),
            wayland: false,
            output: None,
            dxvk: None,
            vkd3d: None,
            nvapi: false,
            latencyflex: false,
            fsr: false,
            fsr_sharpness: 0,
            frame_rate_limit: 0,
            discrete_gpu: false,
            sync: Sync::default(),
            gamemode: false,
            mangohud: false,
            mangohud_on_start: false,
            gamescope: Gamescope::default(),
            virtual_desktop: None,
            isolate: true,
            network: true,
            controller: ControllerMode::default(),
            pre_script: None,
            post_script: None,
            folders: Vec::new(),
            env: BTreeMap::new(),
            dll_overrides: BTreeMap::new(),
            unmapped: BTreeMap::new(),
        }
    }
}

/// What a program actually runs with.
pub type Effective = BaseSettings;

const SHARPNESS_MAX: u8 = 20;

macro_rules! program_settings {
    ($( $field:ident : $ty:ty => $variant:ident $(, with = $with:literal)? ;)*) => {
        /// A program's overrides. `env` and `dll_overrides` are its own entries and merge by key.
        #[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(default)]
        pub struct ProgramSettings {
            $(
                #[serde(skip_serializing_if = "Setting::is_inherit" $(, with = $with)?)]
                pub $field: Setting<$ty>,
            )*
            /// Folders added to the bottle's; the same path takes this mode.
            #[serde(skip_serializing_if = "Vec::is_empty")]
            pub folders: Vec<Folder>,
            #[serde(skip_serializing_if = "BTreeMap::is_empty")]
            pub env: BTreeMap<String, String>,
            #[serde(skip_serializing_if = "BTreeMap::is_empty")]
            pub dll_overrides: BTreeMap<String, String>,
            #[serde(skip_serializing_if = "BTreeMap::is_empty")]
            pub unmapped: BTreeMap<String, String>,
        }

        /// One overridable setting, for "is it own?" and "back to inherited".
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Field { $($variant,)* }

        impl Field {
            /// Every overridable field, in declaration order.
            pub const ALL: &'static [Field] = &[$(Field::$variant,)*];
        }

        impl ProgramSettings {
            pub fn is_own(&self, field: Field) -> bool {
                match field { $(Field::$variant => self.$field.is_own(),)* }
            }

            /// Makes the field inherit the bottle's value again.
            pub fn reset(&mut self, field: Field) {
                match field { $(Field::$variant => self.$field = Setting::Inherit,)* }
            }
        }
    };
}

program_settings! {
    runner: RunnerId => Runner;
    wayland: bool => Wayland;
    output: Option<String> => Output, with = "setting_opt_seq";
    dxvk: Option<Version> => Dxvk, with = "setting_opt_seq";
    vkd3d: Option<Version> => Vkd3d, with = "setting_opt_seq";
    nvapi: bool => Nvapi;
    latencyflex: bool => Latencyflex;
    fsr: bool => Fsr;
    fsr_sharpness: u8 => FsrSharpness;
    frame_rate_limit: u16 => FrameRateLimit;
    discrete_gpu: bool => DiscreteGpu;
    sync: Sync => Sync;
    gamemode: bool => Gamemode;
    mangohud: bool => Mangohud;
    mangohud_on_start: bool => MangohudOnStart;
    gamescope: Gamescope => Gamescope;
    virtual_desktop: Option<(u16, u16)> => VirtualDesktop, with = "setting_opt_seq";
    isolate: bool => Isolate;
    network: bool => Network;
    controller: ControllerMode => Controller;
    pre_script: Option<PathBuf> => PreScript, with = "setting_opt_seq";
    post_script: Option<PathBuf> => PostScript, with = "setting_opt_seq";
}

/// Whether `name` can be an output's connector name (`DP-1`): short, printable.
pub fn output_name_ok(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_OUTPUT_NAME && name.chars().all(|c| c.is_ascii_graphic())
}

/// The longest connector name taken, in bytes.
pub const MAX_OUTPUT_NAME: usize = 64;

/// Most entries of a variables or overrides table.
pub const MAX_ENTRIES_IN_TABLE: usize = 64;
/// Most bytes of one entry, name and value together.
pub const MAX_ENTRY_BYTES: usize = 4096;

/// Why a typed `NAME=value` is not taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryError {
    NoEquals,
    NoName,
    BadCharacter,
    TooLong,
    TooMany,
}

/// Reads `text` as a `NAME=value` to put into `table` (the value may hold `=`).
///
/// # Errors
///
/// [`EntryError`].
pub fn parse_entry(
    table: &BTreeMap<String, String>,
    text: &str,
) -> Result<(String, String), EntryError> {
    let (name, value) = text.split_once('=').ok_or(EntryError::NoEquals)?;
    let name = name.trim();
    if name.is_empty() {
        return Err(EntryError::NoName);
    }
    if text.contains('\0') {
        return Err(EntryError::BadCharacter);
    }
    if name.len() + value.len() > MAX_ENTRY_BYTES {
        return Err(EntryError::TooLong);
    }
    if table.len() >= MAX_ENTRIES_IN_TABLE && !table.contains_key(name) {
        return Err(EntryError::TooMany);
    }
    Ok((name.to_owned(), value.to_owned()))
}

/// Program values over bottle values; maps merge by key with the program winning.
pub fn resolve(base: &BaseSettings, own: &ProgramSettings) -> Effective {
    let merge = |a: &BTreeMap<String, String>, b: &BTreeMap<String, String>| {
        let mut m = a.clone();
        m.extend(b.iter().map(|(k, v)| (k.clone(), v.clone())));
        m
    };
    BaseSettings {
        runner: own.runner.pick(&base.runner).clone(),
        wayland: *own.wayland.pick(&base.wayland),
        output: own
            .output
            .pick(&base.output)
            .clone()
            .filter(|name| output_name_ok(name)),
        dxvk: own.dxvk.pick(&base.dxvk).clone(),
        vkd3d: own.vkd3d.pick(&base.vkd3d).clone(),
        nvapi: *own.nvapi.pick(&base.nvapi),
        latencyflex: *own.latencyflex.pick(&base.latencyflex),
        fsr: *own.fsr.pick(&base.fsr),
        fsr_sharpness: (*own.fsr_sharpness.pick(&base.fsr_sharpness)).min(SHARPNESS_MAX),
        frame_rate_limit: *own.frame_rate_limit.pick(&base.frame_rate_limit),
        discrete_gpu: *own.discrete_gpu.pick(&base.discrete_gpu),
        sync: *own.sync.pick(&base.sync),
        gamemode: *own.gamemode.pick(&base.gamemode),
        mangohud: *own.mangohud.pick(&base.mangohud),
        mangohud_on_start: *own.mangohud_on_start.pick(&base.mangohud_on_start),
        gamescope: own.gamescope.pick(&base.gamescope).clone(),
        virtual_desktop: *own.virtual_desktop.pick(&base.virtual_desktop),
        isolate: *own.isolate.pick(&base.isolate),
        network: *own.network.pick(&base.network),
        controller: *own.controller.pick(&base.controller),
        pre_script: own.pre_script.pick(&base.pre_script).clone(),
        post_script: own.post_script.pick(&base.post_script).clone(),
        folders: merge_folders(&base.folders, &own.folders),
        env: merge(&base.env, &own.env),
        dll_overrides: merge(&base.dll_overrides, &own.dll_overrides),
        unmapped: merge(&base.unmapped, &own.unmapped),
    }
}
