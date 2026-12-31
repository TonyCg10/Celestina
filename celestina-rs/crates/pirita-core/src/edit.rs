//! The changes a program page or a bottle page asks of a manifest (`Edit`,
//! `BottleEdit`) and how they apply.

use std::path::PathBuf;

use crate::{
    output_name_ok, resolve, BaseSettings, BottleFile, ControllerMode, CoverOrigin, Dependency,
    DependencySource, Field, Folder, ListSection, ProgramId, ProgramSettings, RunnerId, Setting,
    Sync, Version,
};

/// The size a virtual desktop takes when neither the program nor its bottle has one.
pub const DEFAULT_VIRTUAL_DESKTOP: (u16, u16) = (1280, 720);

/// The longest name a person can give a program, in characters.
pub const PROGRAM_NAME_MAX: usize = 120;

/// The two `NAME=value` tables of a settings block.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Table {
    Env,
    Dll,
}

impl Table {
    /// The one of the two this names.
    pub fn of<T>(self, env: T, dll: T) -> T {
        match self {
            Table::Env => env,
            Table::Dll => dll,
        }
    }
}

/// One change a program page asks of a manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    /// The program takes the bottle's value again.
    Reset(Field),
    /// The program's own value of an on/off field.
    Toggle(Field, bool),
    Runner(RunnerId),
    /// The connector the game opens on (`None`: the focused monitor), as an
    /// own value; a name no connector can have changes nothing.
    Output(Option<String>),
    FrameLimit(u16),
    /// 0–20, the program's or the bottle's own FSR sharpness.
    FsrSharpness(u8),
    Sync(Sync),
    Controller(ControllerMode),
    /// The script run before playing (`None`: no script), as an own value.
    PreScript(Option<PathBuf>),
    /// The script run after closing, likewise.
    PostScript(Option<PathBuf>),
    Gamescope(bool),
    Exe(PathBuf),
    Args(String),
    /// The name a person reads: trimmed and cut to [`PROGRAM_NAME_MAX`]; an
    /// empty one changes nothing. The id and folders stay.
    Rename(String),
    /// Out of one section's lists (`true`), or back in them.
    Hidden(ListSection, bool),
    /// DXVK off (`None`) or a version, as the program's own value.
    Dxvk(Option<Version>),
    Vkd3d(Option<Version>),
    /// A virtual desktop on (the bottle's size, else the default) or off.
    VirtualDesktop(bool),
    /// One variable or override added or replaced.
    SetEntry(Table, String, String),
    RemoveEntry(Table, String),
    /// The program's own variables are dropped; the bottle's stay.
    ClearEnv,
    ClearDllOverrides,
    /// Isolation on again: inherits when the bottle isolates, else the program's own `true`.
    BackToIsolated,
    /// The program's own folders, replacing the ones it had (empty drops them).
    Folders(Vec<Folder>),
    /// The cover picture (or none) and who set it.
    Cover(Option<PathBuf>, CoverOrigin),
}

/// `typed` as a program's name, or `None` when nothing is left of it.
pub fn program_name(typed: &str) -> Option<String> {
    let cut: String = typed.trim().chars().take(PROGRAM_NAME_MAX).collect();
    let cut = cut.trim_end();
    (!cut.is_empty()).then(|| cut.to_owned())
}

/// Applies `edit` to program `id` of `file`; whether the program was there.
pub fn apply_edit(file: &mut BottleFile, id: &ProgramId, edit: Edit) -> bool {
    let base = file.bottle.base.clone();
    let Some(program) = file.programs.iter_mut().find(|p| &p.id == id) else {
        return false;
    };
    let own = &mut program.settings;
    match edit {
        Edit::Reset(field) => own.reset(field),
        Edit::Toggle(field, value) => set_bool(own, field, value),
        Edit::Runner(runner) => own.runner = Setting::Own(runner),
        Edit::Output(name) => {
            if name.as_deref().is_none_or(output_name_ok) {
                own.output = Setting::Own(name);
            }
        }
        Edit::FrameLimit(limit) => own.frame_rate_limit = Setting::Own(limit),
        Edit::Sync(sync) => own.sync = Setting::Own(sync),
        Edit::Controller(mode) => own.controller = Setting::Own(mode),
        Edit::PreScript(script) => own.pre_script = Setting::Own(script),
        Edit::PostScript(script) => own.post_script = Setting::Own(script),
        Edit::FsrSharpness(value) => own.fsr_sharpness = Setting::Own(value),
        Edit::Gamescope(on) => {
            let mut gamescope = resolve(&base, own).gamescope;
            gamescope.on = on;
            own.gamescope = Setting::Own(gamescope);
        }
        Edit::Exe(exe) => {
            program.cwd = None;
            program.exe = exe;
            program.broken = false;
        }
        Edit::Args(args) => program.args = args,
        Edit::Rename(name) => {
            if let Some(name) = program_name(&name) {
                program.name = name;
            }
        }
        Edit::Hidden(section, true) => {
            program.hidden_in.insert(section);
        }
        Edit::Hidden(section, false) => {
            program.hidden_in.remove(&section);
        }
        Edit::Dxvk(version) => own.dxvk = Setting::Own(version),
        Edit::Vkd3d(version) => own.vkd3d = Setting::Own(version),
        Edit::VirtualDesktop(on) => {
            own.virtual_desktop =
                Setting::Own(on.then(|| base.virtual_desktop.unwrap_or(DEFAULT_VIRTUAL_DESKTOP)));
        }
        Edit::SetEntry(table, name, value) => {
            table
                .of(&mut own.env, &mut own.dll_overrides)
                .insert(name, value);
        }
        Edit::RemoveEntry(table, name) => {
            table.of(&mut own.env, &mut own.dll_overrides).remove(&name);
        }
        Edit::ClearEnv => own.env.clear(),
        Edit::ClearDllOverrides => own.dll_overrides.clear(),
        Edit::BackToIsolated => {
            own.isolate = if base.isolate {
                Setting::Inherit
            } else {
                Setting::Own(true)
            };
        }
        Edit::Folders(folders) => own.folders = folders,
        Edit::Cover(path, origin) => {
            program.cover = path;
            program.cover_origin = Some(origin);
        }
    }
    true
}

/// One change a bottle page asks of its manifest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BottleEdit {
    Runner(RunnerId),
    Wayland(bool),
    Isolate(bool),
    Network(bool),
    /// The bottle's folders; they no longer come only from Bottles.
    Folders(Vec<Folder>),
    /// The name a person reads; the folder and slug stay.
    Rename(String),
    /// The program leaves the bottle; its files stay.
    RemoveProgram(ProgramId),
    /// A winetricks verb the bottle now has.
    Installed(String),
    /// Any other setting, as a program's page asks it; what only a program
    /// has (executable, arguments, cover, inherit) does nothing.
    Set(Edit),
}

/// Applies `edit` to the bottle of `file`.
pub fn apply_bottle_edit(file: &mut BottleFile, edit: BottleEdit) {
    match edit {
        BottleEdit::Runner(runner) => file.bottle.base.runner = runner,
        BottleEdit::Wayland(on) => file.bottle.base.wayland = on,
        BottleEdit::Isolate(on) => file.bottle.base.isolate = on,
        BottleEdit::Network(on) => file.bottle.base.network = on,
        BottleEdit::Folders(folders) => {
            if file.bottle.base.folders != folders {
                file.bottle.folders_from_bottles = false;
            }
            file.bottle.base.folders = folders;
        }
        BottleEdit::Set(edit) => set_base(&mut file.bottle.base, edit),
        BottleEdit::Rename(name) => file.bottle.name = name,
        BottleEdit::RemoveProgram(id) => file.programs.retain(|p| p.id != id),
        BottleEdit::Installed(verb) => {
            let known = file.bottle.dependencies.iter().any(|d| d.name == verb);
            if !known {
                file.bottle.dependencies.push(Dependency {
                    name: verb,
                    source: DependencySource::Winetricks,
                });
            }
        }
    }
}

fn set_base(base: &mut BaseSettings, edit: Edit) {
    match edit {
        Edit::Toggle(field, value) => {
            let slot = match field {
                Field::Wayland => &mut base.wayland,
                Field::Nvapi => &mut base.nvapi,
                Field::Latencyflex => &mut base.latencyflex,
                Field::Fsr => &mut base.fsr,
                Field::DiscreteGpu => &mut base.discrete_gpu,
                Field::Gamemode => &mut base.gamemode,
                Field::Mangohud => &mut base.mangohud,
                Field::MangohudOnStart => &mut base.mangohud_on_start,
                Field::Isolate => &mut base.isolate,
                Field::Network => &mut base.network,
                _ => return,
            };
            *slot = value;
        }
        Edit::Runner(runner) => base.runner = runner,
        Edit::Output(name) => {
            if name.as_deref().is_none_or(output_name_ok) {
                base.output = name;
            }
        }
        Edit::FrameLimit(limit) => base.frame_rate_limit = limit,
        Edit::FsrSharpness(value) => base.fsr_sharpness = value,
        Edit::Sync(sync) => base.sync = sync,
        Edit::Controller(mode) => base.controller = mode,
        Edit::PreScript(script) => base.pre_script = script,
        Edit::PostScript(script) => base.post_script = script,
        Edit::Gamescope(on) => base.gamescope.on = on,
        Edit::Dxvk(version) => base.dxvk = version,
        Edit::Vkd3d(version) => base.vkd3d = version,
        Edit::VirtualDesktop(on) => {
            base.virtual_desktop =
                on.then(|| base.virtual_desktop.unwrap_or(DEFAULT_VIRTUAL_DESKTOP));
        }
        Edit::SetEntry(table, name, value) => {
            table
                .of(&mut base.env, &mut base.dll_overrides)
                .insert(name, value);
        }
        Edit::RemoveEntry(table, name) => {
            table
                .of(&mut base.env, &mut base.dll_overrides)
                .remove(&name);
        }
        Edit::ClearEnv => base.env.clear(),
        Edit::ClearDllOverrides => base.dll_overrides.clear(),
        Edit::Folders(folders) => base.folders = folders,
        Edit::Reset(_)
        | Edit::Exe(_)
        | Edit::Args(_)
        | Edit::Rename(_)
        | Edit::Hidden(..)
        | Edit::BackToIsolated
        | Edit::Cover(..) => {}
    }
}

fn set_bool(own: &mut ProgramSettings, field: Field, value: bool) {
    let slot = match field {
        Field::Wayland => &mut own.wayland,
        Field::Nvapi => &mut own.nvapi,
        Field::Latencyflex => &mut own.latencyflex,
        Field::Fsr => &mut own.fsr,
        Field::DiscreteGpu => &mut own.discrete_gpu,
        Field::Gamemode => &mut own.gamemode,
        Field::Mangohud => &mut own.mangohud,
        Field::MangohudOnStart => &mut own.mangohud_on_start,
        Field::Isolate => &mut own.isolate,
        Field::Network => &mut own.network,
        _ => return,
    };
    *slot = Setting::Own(value);
}
