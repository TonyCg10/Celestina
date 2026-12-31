//! A program's page: its rows (each says "Como el entorno" or carries
//! "Propio"), the runner choice with its downgrade warning, and the view.

use celestina_app::controls::RowState;
use celestina_app::{
    controls::{
        button, button_with_icon, check_capsule_mark, icon_button, select, tall_row, text_field,
        ButtonKind, Label,
    },
    modal::{sized, DialogSize},
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{border, control, icon};
use celestina_ui::{view, FieldId, Justify, Key, View};
use pirita_core::Edit;
use pirita_core::{
    downgrade, resolve, BaseSettings, ControllerMode, Field, Program, RunnerId, ScriptMoment,
    Setting, Sync, Version, WineVersion,
};
use pirita_io::library::ProgramRef;
use pirita_io::watch::place::Screen;
use std::path::PathBuf;
use taffy::LengthPercentageAuto;

use super::screens;
use super::{covers::Covers, state::closable, state::Activity, ui};
use crate::copy;

/// The plates of the page; the last is folded until asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Section {
    Launch,
    Scripts,
    Isolation,
    Performance,
    Advanced,
}

/// One row of the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RowId {
    Runner,
    Output,
    Wayland,
    Exe,
    Args,
    PreScript,
    PostScript,
    Controller,
    Gamescope,
    Mangohud,
    Gamemode,
    FrameLimit,
    Gpu,
    Dxvk,
    Vkd3d,
    Nvapi,
    Fsr,
    Latencyflex,
    Sync,
    VirtualDesktop,
    Env,
    Dll,
    Isolate,
    Network,
    Folders,
    /// Only a bottle's page has these two.
    FsrSharpness,
    MangohudOnStart,
}

impl RowId {
    pub const ALL: [RowId; 27] = [
        RowId::Runner,
        RowId::Output,
        RowId::Wayland,
        RowId::Exe,
        RowId::Args,
        RowId::PreScript,
        RowId::PostScript,
        RowId::Controller,
        RowId::Gamescope,
        RowId::Mangohud,
        RowId::Gamemode,
        RowId::FrameLimit,
        RowId::Gpu,
        RowId::Dxvk,
        RowId::Vkd3d,
        RowId::Nvapi,
        RowId::Fsr,
        RowId::Latencyflex,
        RowId::Sync,
        RowId::VirtualDesktop,
        RowId::Env,
        RowId::Dll,
        RowId::Isolate,
        RowId::Network,
        RowId::Folders,
        RowId::FsrSharpness,
        RowId::MangohudOnStart,
    ];

    fn index(self) -> u64 {
        RowId::ALL.iter().position(|id| *id == self).unwrap_or(0) as u64
    }

    pub fn key(self) -> Key {
        Key::indexed("pirita-row", self.index())
    }

    /// The glyph before the title; only the isolation block has them.
    pub fn glyph(self) -> Option<&'static str> {
        match self {
            RowId::Isolate => Some("shield"),
            RowId::Network => Some("globe"),
            RowId::Folders => Some("folder"),
            _ => None,
        }
    }

    /// The focusable menu control of a `Menu` row.
    pub fn select_key(self) -> Key {
        Key::indexed("pirita-row-select", self.index())
    }

    /// The focusable button of an `Action` row.
    pub fn action_key(self) -> Key {
        Key::indexed("pirita-row-action", self.index())
    }

    /// The "Quitar" button of a file row.
    pub fn remove_key(self) -> Key {
        Key::indexed("pirita-row-remove", self.index())
    }

    /// The row whose "Quitar" button is `key`.
    pub fn removed_by(key: Key) -> Option<RowId> {
        RowId::ALL.into_iter().find(|id| id.remove_key() == key)
    }

    /// The script a script row names.
    pub fn script(self) -> Option<ScriptMoment> {
        match self {
            RowId::PreScript => Some(ScriptMoment::Before),
            RowId::PostScript => Some(ScriptMoment::After),
            _ => None,
        }
    }

    pub fn reset_key(self) -> Key {
        Key::indexed("pirita-row-reset", self.index())
    }

    /// The row a click on `key` is in, and whether it was its reset button.
    pub fn of_key(key: Key) -> Option<(RowId, bool)> {
        RowId::ALL.into_iter().find_map(|id| {
            if id.key() == key || id.select_key() == key || id.action_key() == key {
                Some((id, false))
            } else if id.reset_key() == key {
                Some((id, true))
            } else {
                None
            }
        })
    }

    /// What the reset button of this row asks; `None` for a row that is never own.
    pub fn reset_edit(self) -> Option<Edit> {
        let field = match self {
            RowId::Runner => Field::Runner,
            RowId::Output => Field::Output,
            RowId::Wayland => Field::Wayland,
            RowId::Gamescope => Field::Gamescope,
            RowId::Mangohud => Field::Mangohud,
            RowId::Gamemode => Field::Gamemode,
            RowId::FrameLimit => Field::FrameRateLimit,
            RowId::Gpu => Field::DiscreteGpu,
            RowId::Dxvk => Field::Dxvk,
            RowId::Vkd3d => Field::Vkd3d,
            RowId::Nvapi => Field::Nvapi,
            RowId::Fsr => Field::Fsr,
            RowId::Latencyflex => Field::Latencyflex,
            RowId::Sync => Field::Sync,
            RowId::Controller => Field::Controller,
            RowId::VirtualDesktop => Field::VirtualDesktop,
            RowId::Isolate => Field::Isolate,
            RowId::Network => Field::Network,
            RowId::FsrSharpness => Field::FsrSharpness,
            RowId::MangohudOnStart => Field::MangohudOnStart,
            RowId::PreScript => Field::PreScript,
            RowId::PostScript => Field::PostScript,
            RowId::Folders => return Some(Edit::Folders(Vec::new())),
            RowId::Env => return Some(Edit::ClearEnv),
            RowId::Dll => return Some(Edit::ClearDllOverrides),
            RowId::Exe | RowId::Args => return None,
        };
        Some(Edit::Reset(field))
    }
}

/// What a row holds at its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Control {
    Switch(bool),
    /// A drop-down: the click opens a menu.
    Menu(String),
    /// A value shown and not changed here.
    Shown(String),
    /// An icon button (`Cambiar ejecutable`).
    Action(&'static str, &'static str),
    /// A text button (`Cambiar`).
    Button(&'static str),
    /// "Elegir archivo", with "Quitar" before it when there is a file.
    File(bool),
    None,
}

/// A row of the page, ready to draw.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingRow {
    pub id: RowId,
    pub title: &'static str,
    pub detail: String,
    pub own: bool,
    pub control: Control,
}

fn on_off(own: bool, base_value: bool, inherits: bool) -> String {
    match (inherits, own) {
        (false, _) => String::new(),
        (true, false) => copy::LIKE_BOTTLE.to_owned(),
        (true, true) => copy::own_but_bottle(base_value).to_owned(),
    }
}

fn plain(own: bool, inherits: bool, suffix: &str) -> String {
    let lead = match (inherits, own) {
        (false, _) => return suffix.to_owned(),
        (true, false) => copy::LIKE_BOTTLE,
        (true, true) => copy::OWN,
    };
    if suffix.is_empty() {
        lead.to_owned()
    } else {
        format!("{lead} · {suffix}")
    }
}

fn version_text(version: &Option<Version>) -> String {
    version
        .as_ref()
        .map_or_else(|| copy::COMPONENT_OFF.to_owned(), |v| v.0.clone())
}

/// Most bytes of a program's arguments the window saves.
pub const MAX_ARGS_BYTES: usize = 4096;

/// `text` as the program's arguments: trimmed, cut at [`MAX_ARGS_BYTES`] on a
/// character boundary; empty means none.
pub fn clamp_args(text: &str) -> String {
    let text = text.trim();
    let mut end = text.len().min(MAX_ARGS_BYTES);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].trim_end().to_owned()
}

/// A choice of the DXVK or VKD3D menu.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ComponentChoice {
    LikeBottle,
    Off,
    Version(Version),
}

impl ComponentChoice {
    /// The edit this choice asks for `row` (`Dxvk` or `Vkd3d`).
    pub fn edit(&self, row: RowId) -> Option<Edit> {
        let field = match row {
            RowId::Dxvk => Field::Dxvk,
            RowId::Vkd3d => Field::Vkd3d,
            _ => return None,
        };
        let version = match self {
            ComponentChoice::LikeBottle => return Some(Edit::Reset(field)),
            ComponentChoice::Off => None,
            ComponentChoice::Version(v) => Some(v.clone()),
        };
        Some(if row == RowId::Dxvk {
            Edit::Dxvk(version)
        } else {
            Edit::Vkd3d(version)
        })
    }
}

/// The entries of the DXVK or VKD3D menu: inherit for a program in
/// a bottle, "Apagado", then each installed version.
pub fn component_entries(shared: bool, installed: &[String]) -> Vec<(String, ComponentChoice)> {
    let mut out = Vec::new();
    if shared {
        out.push((copy::LIKE_BOTTLE.to_owned(), ComponentChoice::LikeBottle));
    }
    out.push((copy::COMPONENT_OFF.to_owned(), ComponentChoice::Off));
    out.extend(
        installed
            .iter()
            .map(|tag| (tag.clone(), ComponentChoice::Version(Version(tag.clone())))),
    );
    out
}

/// An action of the more-actions menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum More {
    /// Opens the cover dialog.
    ChangeCover,
    OpenPrefix,
    MakeLoose,
    InstallDeps,
    Rename,
    DeleteBottle,
    FromBottles,
    /// The bottle's prefix and programs, copied.
    Duplicate,
    /// The program leaves the library; its files stay.
    Remove,
    /// Out of the lists, and back in them.
    Hide,
    Show,
}

impl More {
    pub fn label(self) -> &'static str {
        match self {
            More::ChangeCover => copy::CHANGE_COVER,
            More::OpenPrefix => copy::OPEN_PREFIX,
            More::MakeLoose => copy::MAKE_LOOSE,
            More::InstallDeps => copy::INSTALL_DEPS,
            More::Rename => copy::RENAME,
            More::FromBottles => copy::BRING_FROM_BOTTLES,
            More::DeleteBottle => copy::DELETE,
            More::Duplicate => copy::DUPLICATE,
            More::Remove => copy::REMOVE_PROGRAM,
            More::Hide => copy::HIDE,
            More::Show => copy::SHOW,
        }
    }
}

/// The menu of a program's page; only a program in a bottle can be made loose.
pub fn more_of_program(shared: bool, native: bool, hidden: bool) -> Vec<More> {
    let mut out = vec![More::ChangeCover];
    if !native {
        out.push(More::OpenPrefix);
    }
    if shared {
        out.push(More::MakeLoose);
    }
    out.push(if hidden { More::Show } else { More::Hide });
    out.push(More::Remove);
    out
}

/// The menu of a bottle's page.
pub fn more_of_bottle() -> Vec<More> {
    vec![
        More::OpenPrefix,
        More::InstallDeps,
        More::FromBottles,
        More::Rename,
        More::Duplicate,
        More::DeleteBottle,
    ]
}

fn sync_name(sync: Sync) -> &'static str {
    match sync {
        Sync::Wine => "wine",
        Sync::Esync => "esync",
        Sync::Fsync => "fsync",
        Sync::Ntsync => "ntsync",
    }
}

/// The names the sync menu lists, in menu order.
pub const SYNCS: [Sync; 4] = [Sync::Wine, Sync::Esync, Sync::Fsync, Sync::Ntsync];

/// The limits the frame-limit menu lists; 0 is off.
pub const FRAME_LIMITS: [u16; 7] = [0, 30, 60, 90, 120, 144, 165];

pub fn sync_label(sync: Sync) -> &'static str {
    sync_name(sync)
}

pub fn frame_limit_label(limit: u16) -> String {
    if limit == 0 {
        copy::FRAME_LIMIT_OFF.to_owned()
    } else {
        limit.to_string()
    }
}

pub fn controller_label(mode: ControllerMode) -> &'static str {
    match mode {
        ControllerMode::Turmalina => copy::CONTROLLER_TURMALINA,
        ControllerMode::Xbox => copy::CONTROLLER_XBOX,
        ControllerMode::DualSense => copy::CONTROLLER_DUALSENSE,
    }
}

/// An entry of the "Mando" menu; `choice` `None` is "Como el entorno".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ControllerEntry {
    pub label: &'static str,
    pub detail: String,
    pub choice: Option<ControllerMode>,
    pub current: bool,
}

/// The "Mando" menu over `base`, with `own` the program's value (`None` while
/// it inherits). `shared` adds "Como el entorno"; without it `own` is the
/// value that shows.
pub fn controller_entries(
    shared: bool,
    base: ControllerMode,
    own: Option<ControllerMode>,
) -> Vec<ControllerEntry> {
    let mut out = Vec::new();
    if shared {
        out.push(ControllerEntry {
            label: copy::LIKE_BOTTLE,
            detail: copy::controller_inherited(controller_label(base)),
            choice: None,
            current: own.is_none(),
        });
    }
    let shown = if shared { own } else { own.or(Some(base)) };
    for (mode, detail) in [
        (ControllerMode::Turmalina, copy::CONTROLLER_TURMALINA_DETAIL),
        (ControllerMode::Xbox, copy::CONTROLLER_XBOX_DETAIL),
        (ControllerMode::DualSense, copy::CONTROLLER_DUALSENSE_DETAIL),
    ] {
        out.push(ControllerEntry {
            label: controller_label(mode),
            detail: detail.to_owned(),
            choice: Some(mode),
            current: shown == Some(mode),
        });
    }
    out
}

/// Says on the "Mando" row that its mode cannot apply now. `ready` `None`
/// means not known yet.
pub fn mark_unavailable(rows: &mut [SettingRow], ready: Option<bool>) {
    if ready != Some(false) {
        return;
    }
    let unchanged = Control::Menu(copy::CONTROLLER_TURMALINA.to_owned());
    for row in rows {
        if row.id == RowId::Controller && row.control != unchanged {
            row.detail = copy::CONTROLLER_UNAVAILABLE.to_owned();
        }
    }
}

/// The folders a row names: their paths up to three, else their count.
pub fn folders_summary(folders: &[pirita_core::Folder]) -> String {
    match folders.len() {
        0 => copy::NO_FOLDERS.to_owned(),
        1..=3 => folders
            .iter()
            .map(|f| f.path.display().to_string())
            .collect::<Vec<_>>()
            .join(" · "),
        n => copy::folders_count(n),
    }
}

/// The rows of `section` for `program` in a home whose base settings are
/// `base`; `inherits` is false for a loose program, which has no bottle to
/// say "como" about.
pub fn rows(
    section: Section,
    base: &BaseSettings,
    program: &Program,
    inherits: bool,
) -> Vec<SettingRow> {
    let mut rows = all_rows(section, base, program, inherits && !program.native);
    if program.native {
        keep_native(&mut rows, resolve(base, &program.settings));
    }
    rows
}

/// A native program keeps only what a Linux process can use, and nothing of
/// Wine's; the network and the folders only matter when it is isolated.
fn keep_native(rows: &mut Vec<SettingRow>, now: pirita_core::Effective) {
    rows.retain(|row| match row.id {
        RowId::Output
        | RowId::Exe
        | RowId::Args
        | RowId::Controller
        | RowId::Gamescope
        | RowId::Mangohud => true,
        RowId::Gamemode | RowId::Gpu | RowId::Isolate => true,
        RowId::PreScript | RowId::PostScript => true,
        RowId::Network | RowId::Folders => now.isolate,
        _ => false,
    });
    // Two of the shared rows speak of a prefix and a runner.
    for row in rows {
        if row.id == RowId::Isolate && now.isolate {
            row.detail = copy::ISOLATE_ON_NATIVE_DETAIL.to_owned();
        } else if row.id == RowId::Folders && now.folders.is_empty() {
            row.detail = copy::NO_FOLDERS_NATIVE.to_owned();
        }
    }
}

fn all_rows(
    section: Section,
    base: &BaseSettings,
    program: &Program,
    inherits: bool,
) -> Vec<SettingRow> {
    let own = &program.settings;
    let now = resolve(base, own);
    let owned = |field: Field| inherits && own.is_own(field);
    let switch = |id, title, field: Field, value: bool, base_value: bool| SettingRow {
        id,
        title,
        detail: on_off(owned(field), base_value, inherits),
        own: owned(field),
        control: Control::Switch(value),
    };
    let script = |id, title, field: Field, file: &Option<PathBuf>| {
        let value = file
            .as_ref()
            .map_or_else(|| copy::NONE.to_owned(), |path| path.display().to_string());
        SettingRow {
            id,
            title,
            detail: plain(owned(field), inherits, &value),
            own: owned(field),
            control: Control::File(file.is_some()),
        }
    };
    match section {
        Section::Scripts => vec![
            script(
                RowId::PreScript,
                copy::ROW_PRE_SCRIPT,
                Field::PreScript,
                &now.pre_script,
            ),
            script(
                RowId::PostScript,
                copy::ROW_POST_SCRIPT,
                Field::PostScript,
                &now.post_script,
            ),
        ],
        Section::Launch => vec![
            SettingRow {
                id: RowId::Runner,
                title: copy::ROW_RUNNER,
                detail: if owned(Field::Runner) {
                    copy::bottle_uses(&base.runner.0)
                } else {
                    plain(false, inherits, "")
                },
                own: owned(Field::Runner),
                control: Control::Menu(now.runner.0.clone()),
            },
            SettingRow {
                id: RowId::Output,
                title: copy::ROW_OUTPUT,
                detail: if !inherits && now.output.is_none() {
                    copy::OUTPUT_FOCUSED_DETAIL.to_owned()
                } else {
                    plain(owned(Field::Output), inherits, "")
                },
                own: owned(Field::Output),
                control: Control::Menu(
                    now.output
                        .clone()
                        .unwrap_or_else(|| copy::OUTPUT_FOCUSED.to_owned()),
                ),
            },
            switch(
                RowId::Wayland,
                copy::ROW_WAYLAND,
                Field::Wayland,
                now.wayland,
                base.wayland,
            ),
            SettingRow {
                id: RowId::Exe,
                title: copy::ROW_EXE,
                detail: program.exe.display().to_string(),
                own: false,
                control: Control::Action("folder-open", copy::CHANGE_EXE),
            },
            SettingRow {
                id: RowId::Args,
                title: copy::ROW_ARGS,
                detail: if program.args.is_empty() {
                    copy::NONE.to_owned()
                } else {
                    program.args.clone()
                },
                own: false,
                control: Control::Action("pencil", copy::EDIT_ARGS),
            },
            SettingRow {
                id: RowId::Controller,
                title: copy::ROW_CONTROLLER,
                detail: if owned(Field::Controller) && now.controller != ControllerMode::Turmalina {
                    copy::CONTROLLER_OWN_DETAIL.to_owned()
                } else {
                    plain(owned(Field::Controller), inherits, "")
                },
                own: owned(Field::Controller),
                control: Control::Menu(controller_label(now.controller).to_owned()),
            },
        ],
        Section::Isolation => {
            let detail = if now.isolate {
                if owned(Field::Isolate) {
                    on_off(true, base.isolate, inherits)
                } else {
                    plain(false, inherits, copy::ISOLATE_ON_DETAIL)
                }
            } else {
                copy::ISOLATE_OFF_DETAIL.to_owned()
            };
            let network_detail = match (inherits, owned(Field::Network)) {
                (true, true) => copy::own_network_but_bottle(base.network).to_owned(),
                _ => plain(false, inherits, ""),
            };
            let own_folders = inherits && !own.folders.is_empty();
            vec![
                SettingRow {
                    id: RowId::Isolate,
                    title: copy::ROW_ISOLATE_PROGRAM,
                    detail,
                    own: owned(Field::Isolate),
                    control: Control::Switch(now.isolate),
                },
                SettingRow {
                    id: RowId::Network,
                    title: copy::ROW_NETWORK,
                    detail: network_detail,
                    own: owned(Field::Network),
                    control: Control::Switch(now.network),
                },
                SettingRow {
                    id: RowId::Folders,
                    title: copy::ROW_FOLDERS_PROGRAM,
                    detail: plain(own_folders, inherits, &folders_summary(&now.folders)),
                    own: own_folders,
                    control: Control::Button(copy::CHANGE),
                },
            ]
        }
        Section::Performance => vec![
            switch(
                RowId::Gamescope,
                copy::ROW_GAMESCOPE,
                Field::Gamescope,
                now.gamescope.on,
                base.gamescope.on,
            ),
            switch(
                RowId::Mangohud,
                copy::ROW_MANGOHUD,
                Field::Mangohud,
                now.mangohud,
                base.mangohud,
            ),
            switch(
                RowId::Gamemode,
                copy::ROW_GAMEMODE,
                Field::Gamemode,
                now.gamemode,
                base.gamemode,
            ),
            SettingRow {
                id: RowId::FrameLimit,
                title: copy::ROW_FRAME_LIMIT,
                detail: plain(owned(Field::FrameRateLimit), inherits, ""),
                own: owned(Field::FrameRateLimit),
                control: Control::Menu(frame_limit_label(now.frame_rate_limit)),
            },
            switch(
                RowId::Gpu,
                copy::ROW_GPU,
                Field::DiscreteGpu,
                now.discrete_gpu,
                base.discrete_gpu,
            ),
        ],
        Section::Advanced => {
            let menu = |id, title, field: Field, value: String| SettingRow {
                id,
                title,
                detail: plain(owned(field), inherits, ""),
                own: owned(field),
                control: Control::Menu(value),
            };
            let env_own: Vec<String> = own.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let from_bottle = base
                .env
                .keys()
                .filter(|k| !own.env.contains_key(*k))
                .count();
            let dll_own = own.dll_overrides.len();
            vec![
                menu(
                    RowId::Dxvk,
                    copy::ROW_DXVK,
                    Field::Dxvk,
                    version_text(&now.dxvk),
                ),
                menu(
                    RowId::Vkd3d,
                    copy::ROW_VKD3D,
                    Field::Vkd3d,
                    version_text(&now.vkd3d),
                ),
                switch(
                    RowId::Nvapi,
                    copy::ROW_NVAPI,
                    Field::Nvapi,
                    now.nvapi,
                    base.nvapi,
                ),
                SettingRow {
                    id: RowId::Fsr,
                    title: copy::ROW_FSR,
                    detail: plain(
                        owned(Field::Fsr),
                        inherits,
                        &format!("nitidez {}", now.fsr_sharpness),
                    ),
                    own: owned(Field::Fsr),
                    control: Control::Switch(now.fsr),
                },
                switch(
                    RowId::Latencyflex,
                    copy::ROW_LATENCYFLEX,
                    Field::Latencyflex,
                    now.latencyflex,
                    base.latencyflex,
                ),
                SettingRow {
                    id: RowId::Sync,
                    title: copy::ROW_SYNC,
                    detail: plain(owned(Field::Sync), inherits, ""),
                    own: owned(Field::Sync),
                    control: Control::Menu(sync_name(now.sync).to_owned()),
                },
                SettingRow {
                    id: RowId::VirtualDesktop,
                    title: copy::ROW_VIRTUAL_DESKTOP,
                    detail: plain(
                        owned(Field::VirtualDesktop),
                        inherits,
                        &now.virtual_desktop
                            .map_or_else(String::new, |(w, h)| format!("{w}×{h}")),
                    ),
                    own: owned(Field::VirtualDesktop),
                    control: Control::Switch(now.virtual_desktop.is_some()),
                },
                SettingRow {
                    id: RowId::Env,
                    title: copy::ROW_ENV,
                    detail: copy::env_detail(from_bottle, &env_own),
                    own: inherits && !own.env.is_empty(),
                    control: Control::Button(copy::CHANGE),
                },
                SettingRow {
                    id: RowId::Dll,
                    title: copy::ROW_DLL,
                    detail: if dll_own == 0 {
                        copy::NONE.to_owned()
                    } else {
                        own.dll_overrides
                            .iter()
                            .map(|(k, v)| format!("{k}={v}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    },
                    own: inherits && dll_own > 0,
                    control: Control::Button(copy::CHANGE),
                },
            ]
        }
    }
}

/// The edit a click on a switch row asks: the opposite of what shows now.
pub fn toggle_edit(id: RowId, current: bool) -> Option<Edit> {
    let value = !current;
    Some(match id {
        RowId::Wayland => Edit::Toggle(Field::Wayland, value),
        RowId::Gamescope => Edit::Gamescope(value),
        RowId::Mangohud => Edit::Toggle(Field::Mangohud, value),
        RowId::Gamemode => Edit::Toggle(Field::Gamemode, value),
        RowId::Gpu => Edit::Toggle(Field::DiscreteGpu, value),
        RowId::Nvapi => Edit::Toggle(Field::Nvapi, value),
        RowId::Fsr => Edit::Toggle(Field::Fsr, value),
        RowId::Latencyflex => Edit::Toggle(Field::Latencyflex, value),
        RowId::VirtualDesktop => Edit::VirtualDesktop(value),
        RowId::Isolate => Edit::Toggle(Field::Isolate, value),
        RowId::Network => Edit::Toggle(Field::Network, value),
        RowId::MangohudOnStart => Edit::Toggle(Field::MangohudOnStart, value),
        _ => return None,
    })
}

/// A runner whose Wine is older than the one that last touched the prefix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Downgrade {
    pub chosen: RunnerId,
    pub chosen_wine: WineVersion,
    pub last_wine: WineVersion,
}

/// What choosing a runner does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RunnerChoice {
    Apply,
    Warn(Downgrade),
}

/// A shared prefix whose last Wine is newer than `chosen_wine` asks first;
/// a loose program's own prefix does not.
pub fn runner_choice(
    prefix_last: Option<&WineVersion>,
    chosen: &RunnerId,
    chosen_wine: &WineVersion,
    shared: bool,
) -> RunnerChoice {
    match prefix_last {
        Some(last) if shared && downgrade(last, chosen_wine) => RunnerChoice::Warn(Downgrade {
            chosen: chosen.clone(),
            chosen_wine: chosen_wine.clone(),
            last_wine: last.clone(),
        }),
        _ => RunnerChoice::Apply,
    }
}

/// What the page needs to draw itself.
pub struct PageData<'a> {
    /// The name is a field with its save and cancel buttons.
    pub renaming: bool,
    pub program: ProgramRef<'a>,
    pub activity: &'a Activity,
    pub now: u64,
    pub advanced_open: bool,
    pub warning: Option<&'a Downgrade>,
    /// The programs the bottle holds besides this one.
    pub others: usize,
    pub covers: &'a Covers,
    /// The room right of the page's left edge, for [`celestina_app::page::cards`].
    pub content_width: f32,
    /// Whether there is a gamepad to lease; `None` until asked.
    pub pad_ready: Option<bool>,
    /// The connected monitors; `None` until asked or without niri.
    pub screens: Option<&'a [Screen]>,
}

pub fn cancel_start_key() -> Key {
    Key::named("pirita-program-cancel-start")
}

/// "Cerrar el juego", beside the state of a game that is up.
pub fn close_game_key() -> Key {
    Key::named("pirita-program-close-game")
}

pub fn play_key() -> Key {
    Key::named("pirita-program-play")
}

pub fn folder_key() -> Key {
    Key::named("pirita-program-folder")
}

pub fn more_key() -> Key {
    Key::named("pirita-program-more")
}

/// The page's cover, which opens the cover dialog.
pub fn cover_key() -> Key {
    Key::named("pirita-program-cover-open")
}

/// "Dar permiso y jugar" on the card of a file without execute permission.
pub fn permit_key() -> Key {
    Key::named("pirita-permit")
}

/// "Reintentar" on the plate of a program whose sandbox did not start.
pub fn retry_key() -> Key {
    Key::named("pirita-sandbox-retry")
}

/// The warning plate's "Volver a aislarlo".
pub fn isolate_back_key() -> Key {
    Key::named("pirita-isolate-back")
}

pub fn args_cancel_key() -> Key {
    Key::named("pirita-args-cancel")
}

pub fn args_save_key() -> Key {
    Key::named("pirita-args-save")
}

pub fn args_field_key() -> Key {
    Key::named("pirita-args-field")
}

/// The arguments field's id: one modal at a time.
pub const ARGS_FIELD: FieldId = FieldId(0x5049_5203);

/// The dialog that edits a program's arguments.
pub fn args_modal(cx: &ViewCx<'_>) -> View {
    let body = view::col(Key::named("pirita-args-body"))
        .gap(cx.theme.spacing.md)
        .child(
            ui::text(
                Key::named("pirita-args-title"),
                copy::ARGS_TITLE,
                cx.theme.type_scale.title,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        )
        .child(text_field(
            args_field_key(),
            ARGS_FIELD,
            copy::ARGS_PLACEHOLDER,
            None,
            true,
            cx,
        ))
        .child(
            view::row(Key::named("pirita-args-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    args_cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    args_save_key(),
                    copy::SAVE,
                    ButtonKind::Main,
                    true,
                    cx,
                )),
        );
    sized(DialogSize::Base, body)
}

pub fn advanced_key() -> Key {
    Key::named("pirita-program-advanced")
}

pub fn warn_cancel_key() -> Key {
    Key::named("pirita-warn-cancel")
}

pub fn warn_loose_key() -> Key {
    Key::named("pirita-warn-loose")
}

/// The cover's size on the page. Token candidate.
pub const COVER_SIZE: (f32, f32) = (160.0, 240.0);

pub const RENAME_FIELD: FieldId = FieldId(0x5049_5206);
/// The widest the name's field grows. Token candidate.
const NAME_FIELD_WIDTH: f32 = 360.0;

/// The pencil beside the name.
pub fn rename_key() -> Key {
    Key::named("pirita-program-rename")
}

pub fn rename_field_key() -> Key {
    Key::named("pirita-program-rename-field")
}

pub fn rename_save_key() -> Key {
    Key::named("pirita-program-rename-save")
}

pub fn rename_cancel_key() -> Key {
    Key::named("pirita-program-rename-cancel")
}

/// The program's name with its pencil, or, while renaming, the field with
/// its save and cancel buttons.
fn name_line(cx: &ViewCx<'_>, name: &str, renaming: bool) -> View {
    let mut line = view::row(Key::named("pirita-program-name-line")).gap(cx.theme.spacing.sm);
    line = if renaming {
        let mut field = text_field(rename_field_key(), RENAME_FIELD, copy::NAME, None, true, cx)
            .grow()
            .min_width(0.0);
        field.style.max_size.width = LengthPercentageAuto::length(NAME_FIELD_WIDTH);
        line.child(field)
            .child(
                icon_button(rename_save_key(), "check", Label::new(copy::SAVE), true, cx)
                    .shrink(0.0),
            )
            .child(
                icon_button(rename_cancel_key(), "x", Label::new(copy::CANCEL), true, cx)
                    .shrink(0.0),
            )
    } else {
        line.child(
            ui::text(
                Key::named("pirita-program-name"),
                name,
                cx.theme.type_scale.header_collapsed,
                Weight::Semibold,
                Role::TextHi,
            )
            .elide()
            .min_width(0.0),
        )
        .child(
            icon_button(
                rename_key(),
                "pencil",
                Label::new(copy::RENAME_PROGRAM),
                true,
                cx,
            )
            .shrink(0.0),
        )
    };
    ui::middle(line)
}

pub(super) fn setting_row(cx: &ViewCx<'_>, row_data: &SettingRow, warns: bool) -> View {
    let index = row_data.id.index();
    let key = row_data.id.key();
    let interactive = matches!(
        row_data.control,
        Control::Switch(_) | Control::Menu(_) | Control::Action(..) | Control::Button(_)
    );
    // A native program is not isolated unless the person says so.
    let warn = warns && row_data.id == RowId::Isolate && row_data.control == Control::Switch(false);
    let mut children = Vec::new();
    if let Some(glyph) = row_data.id.glyph() {
        let tint = if warn { Role::Warning } else { Role::TextLo };
        children
            .push(view::icon(Key::indexed("pirita-row-glyph", index), glyph, icon::MD).tint(tint));
    }
    let mut words = ui::title_over_detail_in(
        "pirita-row",
        index,
        row_data.title,
        &row_data.detail,
        if warn { Role::Warning } else { Role::TextLo },
        cx,
    );
    if row_data.own {
        // Under the title, so it lines up whatever the control takes.
        words = words.child(
            view::row(Key::indexed("pirita-row-own", index)).child(ui::pill(
                Key::indexed("pirita-row-pill", index),
                copy::OWN,
                cx,
            )),
        );
    }
    children.push(words);
    if row_data.own {
        children.push(icon_button(
            row_data.id.reset_key(),
            "rotate-ccw",
            Label::new(copy::RESET_TO_BOTTLE),
            true,
            cx,
        ));
    }
    match &row_data.control {
        Control::Switch(on) => children.push(check_capsule_mark(
            key,
            Key::indexed("pirita-row-check", index),
            *on,
            true,
            cx,
        )),
        Control::Menu(value) => children.push(select(
            Key::indexed("pirita-row-select", index),
            value,
            true,
            cx,
        )),
        Control::Shown(value) => children.push(ui::text(
            Key::indexed("pirita-row-value", index),
            value,
            cx.theme.type_scale.body,
            Weight::Regular,
            Role::TextLo,
        )),
        Control::Button(label) => children.push(button(
            row_data.id.action_key(),
            label,
            ButtonKind::Normal,
            true,
            cx,
        )),
        Control::Action(glyph, label) => children.push(icon_button(
            Key::indexed("pirita-row-action", index),
            glyph,
            Label::new(label),
            true,
            cx,
        )),
        Control::File(has) => {
            if *has {
                children.push(button_with_icon(
                    row_data.id.remove_key(),
                    "x",
                    copy::REMOVE_SCRIPT,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ));
            }
            children.push(button_with_icon(
                row_data.id.action_key(),
                "folder-open",
                copy::CHOOSE_FILE,
                ButtonKind::Normal,
                true,
                cx,
            ));
        }
        Control::None => {}
    }
    let state = if interactive {
        RowState::Control
    } else {
        RowState::Static
    };
    tall_row(key, children, state, cx)
}

fn plate(key: &str, label: &str, rows: Vec<View>, cx: &ViewCx<'_>) -> View {
    celestina_app::controls::section(
        Key::named(&format!("{key}-plate")),
        label,
        celestina_app::controls::card(Key::named(&format!("{key}-card")), rows, cx),
        cx,
    )
}

fn header(cx: &ViewCx<'_>, data: &PageData<'_>) -> View {
    let program = data.program.program;
    let place = if program.native {
        copy::NATIVE_PROGRAM.to_owned()
    } else if data.program.entry.is_loose() {
        copy::HOME_LOOSE.to_owned()
    } else {
        copy::home_bottle(data.program.entry.name())
    };
    let totals = data.activity.totals_of(&program.id);
    let played = (totals.total_secs > 0).then(|| {
        (
            totals.total_secs,
            super::state::when(data.now, totals.last_unix).unwrap_or_default(),
        )
    });
    let line = copy::program_line(&place, played.as_ref().map(|(s, w)| (*s, w.as_str())));
    let scale = &cx.theme.type_scale;
    let live = data.activity.live_of(&program.id);
    let play_label = live.map_or(copy::PLAY, pirita_console::live_words);
    let starting = live == Some(super::state::Live::Starting);
    let mut play = button_with_icon(
        play_key(),
        "media-play-fill",
        play_label,
        ButtonKind::Main,
        true,
        cx,
    );
    if starting {
        if let Some(mark) = play.children.first_mut() {
            *mark = pirita_console::ui::busy_ring(
                Key::named("pirita-program-opening-ring"),
                cx,
                icon::SM,
                border::FOCUS,
                Role::AccentInk,
            );
        }
    }
    let mut actions = view::row(Key::named("pirita-program-actions"))
        .gap(cx.theme.spacing.sm)
        .padding_xy(0.0, cx.theme.spacing.sm)
        .child(play);
    if closable(data.activity, &program.id) {
        actions = actions.child(button_with_icon(
            close_game_key(),
            "power",
            copy::CENTRE_CLOSE_GAME,
            ButtonKind::Destructive,
            true,
            cx,
        ));
    }
    if starting {
        actions = actions.child(button_with_icon(
            cancel_start_key(),
            "x",
            copy::CANCEL,
            ButtonKind::Normal,
            true,
            cx,
        ));
    }
    let actions = actions
        .child(button_with_icon(
            folder_key(),
            "folder-open",
            copy::OPEN_FOLDER,
            ButtonKind::Normal,
            true,
            cx,
        ))
        .child(icon_button(
            more_key(),
            "settings",
            Label::new(copy::MORE_ACTIONS),
            true,
            cx,
        ));
    let info = view::col(Key::named("pirita-program-info"))
        .grow()
        .gap(cx.theme.spacing.xs)
        .child(name_line(cx, &program.name, data.renaming))
        .child(ui::text(
            Key::named("pirita-program-line"),
            &line,
            scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ))
        .child(actions);
    view::row(Key::named("pirita-program-header"))
        .gap(cx.theme.spacing.lg)
        .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.sm)
        .child(
            view::col(cover_key())
                .radius(cx.theme.metrics.radius.md)
                .ring_outside(border::FOCUS)
                .label(copy::CHANGE_COVER)
                .interactive()
                .focusable()
                .child(ui::cover(
                    Key::named("pirita-program-cover"),
                    COVER_SIZE,
                    cx.theme.metrics.radius.md,
                    cx.scale,
                    data.covers.of(program, COVER_SIZE, cx.scale),
                )),
        )
        .child(info)
}

/// The warning before an older runner touches the prefix of `place`, which
/// holds `others` programs besides; `second` is what to do instead of leaving it.
pub(super) fn warning_plate(
    cx: &ViewCx<'_>,
    warning: &Downgrade,
    place: &str,
    others: usize,
    second: View,
) -> View {
    let title = copy::downgrade_title(warning.chosen_wine.text());
    let body = copy::downgrade_body(warning.last_wine.text(), place, others);
    let actions = view::row(Key::named("pirita-warn-actions"))
        .gap(cx.theme.spacing.sm)
        .child(celestina_app::controls::button(
            warn_cancel_key(),
            copy::DOWNGRADE_CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ))
        .child(second);
    let scale = &cx.theme.type_scale;
    let text = view::col(Key::named("pirita-warn-text"))
        .gap(cx.theme.spacing.xs)
        .child(
            ui::text(
                Key::named("pirita-warn-title"),
                &title,
                scale.body,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        )
        .child(
            ui::text(
                Key::named("pirita-warn-body"),
                &body,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )
            .wrap(),
        );
    view::row(Key::named("pirita-warn"))
        .fill(Role::DangerFill)
        .radius(cx.theme.metrics.radius.lg)
        .padding(cx.theme.spacing.md)
        .gap(cx.theme.spacing.md)
        .child(
            view::icon(Key::named("pirita-warn-icon"), "circle-alert", icon::MD)
                .tint(Role::Warning),
        )
        .child(text.grow())
        .child(actions)
}

/// "Jugar sin el script", on the plate of a before script that failed.
pub fn skip_script_key() -> Key {
    Key::named("pirita-skip-script")
}

/// The file name of the script of `moment`, as a failure names it.
fn script_file(effective: &pirita_core::Effective, moment: ScriptMoment) -> String {
    let path = match moment {
        ScriptMoment::Before => &effective.pre_script,
        ScriptMoment::After => &effective.post_script,
    };
    path.as_deref()
        .and_then(std::path::Path::file_name)
        .map_or_else(
            || copy::THE_SCRIPT.to_owned(),
            |name| name.to_string_lossy().into_owned(),
        )
}

/// The plate over the page while the program did not start, which offers only
/// a retry (never an unisolated run) or, for its before script, a start
/// without it; and the notice of an after script that failed, with nothing to
/// press: the game did open.
fn failure_plate(
    cx: &ViewCx<'_>,
    name: &str,
    effective: &pirita_core::Effective,
    failure: crate::run::state::Failure,
) -> View {
    use crate::run::state::Failure;
    let body = match failure {
        Failure::Script(moment, _) => {
            copy::script_failure_words(&script_file(effective, moment), failure)
        }
        _ => copy::failure_words(failure),
    };
    let action = match failure {
        Failure::Script(ScriptMoment::Before, _) => {
            Some((skip_script_key(), copy::PLAY_WITHOUT_SCRIPT))
        }
        Failure::Script(ScriptMoment::After, _) => None,
        _ => Some((retry_key(), copy::RETRY)),
    };
    let scale = &cx.theme.type_scale;
    let text = view::col(Key::named("pirita-sandbox-failed-text"))
        .gap(cx.theme.spacing.xs)
        .child(
            ui::text(
                Key::named("pirita-sandbox-failed-title"),
                &copy::failure_title(name, failure),
                scale.body,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        )
        .child(
            ui::text(
                Key::named("pirita-sandbox-failed-body"),
                &body,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )
            .wrap(),
        );
    let mut plate = view::row(Key::named("pirita-sandbox-failed"))
        .fill(Role::DangerFill)
        .radius(cx.theme.metrics.radius.lg)
        .padding(cx.theme.spacing.md)
        .gap(cx.theme.spacing.md)
        .child(
            view::icon(
                Key::named("pirita-sandbox-failed-icon"),
                "circle-alert",
                icon::MD,
            )
            .tint(Role::Warning),
        )
        .child(text.grow());
    if let Some((key, label)) = action {
        plate = plate.child(button(key, label, ButtonKind::Normal, true, cx));
    }
    ui::middle(plate)
}

/// The card of a native file without execute permission: the button gives it
/// and starts the program.
fn permission_card(cx: &ViewCx<'_>, exe: &std::path::Path) -> View {
    let file = exe
        .file_name()
        .map_or_else(String::new, |name| name.to_string_lossy().into_owned());
    let words = ui::title_over_detail(
        "pirita-permission",
        0,
        copy::NOT_EXECUTABLE,
        &copy::not_executable_words(&file),
        cx,
    );
    let row = tall_row(
        Key::named("pirita-permission-row"),
        vec![
            view::icon(
                Key::named("pirita-permission-icon"),
                "circle-alert",
                icon::MD,
            )
            .tint(Role::Warning),
            words,
            button(
                permit_key(),
                copy::GIVE_PERMISSION_AND_PLAY,
                ButtonKind::Normal,
                true,
                cx,
            ),
        ],
        RowState::Static,
        cx,
    );
    celestina_app::controls::card(Key::named("pirita-permission-card"), vec![row], cx)
}

/// The fixed plate under the isolation block while the program runs unisolated.
fn isolation_plate(cx: &ViewCx<'_>, name: &str) -> View {
    let scale = &cx.theme.type_scale;
    let text = view::col(Key::named("pirita-isolation-warn-text"))
        .gap(cx.theme.spacing.xs)
        .child(
            ui::text(
                Key::named("pirita-isolation-warn-title"),
                &copy::isolation_off_title(name),
                scale.body,
                Weight::Semibold,
                Role::TextHi,
            )
            .wrap(),
        )
        .child(
            ui::text(
                Key::named("pirita-isolation-warn-body"),
                copy::ISOLATE_WARNING_BODY,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )
            .wrap(),
        );
    ui::middle(
        view::row(Key::named("pirita-isolation-warn"))
            .fill(Role::DangerFill)
            .radius(cx.theme.metrics.radius.lg)
            .padding(cx.theme.spacing.md)
            .gap(cx.theme.spacing.md)
            .child(
                view::icon(
                    Key::named("pirita-isolation-warn-icon"),
                    "circle-alert",
                    icon::MD,
                )
                .tint(Role::Warning),
            )
            .child(text.grow())
            .child(button(
                isolate_back_key(),
                copy::ISOLATE_AGAIN,
                ButtonKind::Normal,
                true,
                cx,
            )),
    )
}

/// The whole page of one program.
pub fn page(cx: &ViewCx<'_>, data: &PageData<'_>) -> View {
    let program = data.program.program;
    let shared = !data.program.entry.is_loose();
    let base = &data.program.entry.file.bottle.base;
    let draw = |section: Section| -> Vec<View> {
        let mut rows = rows(section, base, program, shared);
        mark_unavailable(&mut rows, data.pad_ready);
        let chosen = resolve(base, &program.settings).output;
        screens::mark(&mut rows, data.screens, base, chosen.as_deref(), false);
        rows.iter()
            .map(|r| setting_row(cx, r, !program.native))
            .collect()
    };
    let mut sections: Vec<(View, usize)> = Vec::new();
    if let Some(failure) = data.activity.failure_of(&program.id) {
        let card = match failure {
            crate::run::state::Failure::NotExecutable => permission_card(cx, &program.exe),
            _ => failure_plate(
                cx,
                &program.name,
                &resolve(base, &program.settings),
                failure,
            ),
        };
        sections.push((card, 1));
    }
    let counted = |section: Section, key: &str, label: &str, sections: &mut Vec<(View, usize)>| {
        let rows = draw(section);
        let count = rows.len();
        sections.push((plate(key, label, rows, cx), count));
    };
    counted(
        Section::Launch,
        "pirita-launch",
        copy::LAUNCH,
        &mut sections,
    );
    counted(
        Section::Scripts,
        "pirita-scripts",
        copy::SCRIPTS_CARD,
        &mut sections,
    );
    // A native program has no Advanced block, and performance comes before
    // the isolation it starts without.
    if program.native {
        counted(
            Section::Performance,
            "pirita-performance",
            copy::PERFORMANCE,
            &mut sections,
        );
    }
    counted(
        Section::Isolation,
        "pirita-isolation",
        copy::ISOLATION,
        &mut sections,
    );
    if !program.native {
        if !resolve(base, &program.settings).isolate {
            sections.push((isolation_plate(cx, &program.name), 1));
        }
        counted(
            Section::Performance,
            "pirita-performance",
            copy::PERFORMANCE,
            &mut sections,
        );
    }
    if !program.native {
        let chevron = if data.advanced_open {
            "chevron-up"
        } else {
            "chevron-down"
        };
        let fold = tall_row(
            advanced_key(),
            vec![
                ui::title_over_detail(
                    "pirita-advanced",
                    0,
                    copy::ADVANCED,
                    if data.advanced_open {
                        ""
                    } else {
                        copy::ADVANCED_DETAIL
                    },
                    cx,
                ),
                view::icon(Key::named("pirita-advanced-chevron"), chevron, icon::SM)
                    .tint(Role::TextLo),
            ],
            RowState::Control,
            cx,
        );
        let mut advanced_rows = vec![fold];
        if data.advanced_open {
            advanced_rows.extend(draw(Section::Advanced));
        }
        let advanced_count = advanced_rows.len();
        sections.push((
            celestina_app::controls::card(Key::named("pirita-advanced-card"), advanced_rows, cx),
            advanced_count,
        ));
    }
    if let Some(warning) = data.warning {
        let second = button(
            warn_loose_key(),
            copy::DOWNGRADE_MAKE_LOOSE,
            ButtonKind::Normal,
            true,
            cx,
        );
        let name = data.program.entry.name();
        sections.push((warning_plate(cx, warning, name, data.others, second), 1));
    }
    let mut header = celestina_app::page::band(
        "pirita-program-header",
        data.content_width,
        header(cx, data),
    );
    header.style.margin.bottom = taffy::LengthPercentageAuto::length(control::SECTION_GAP);
    view::col(Key::named("pirita-program-page"))
        .child(header)
        .child(celestina_app::page::cards(
            "pirita-program",
            data.content_width,
            sections,
        ))
}

/// The name a bottle page's summary gives an own setting.
fn field_title(field: Field, own: &pirita_core::ProgramSettings) -> String {
    match field {
        Field::Runner => match &own.runner {
            Setting::Own(runner) => format!("runner {}", runner.0),
            Setting::Inherit => copy::ROW_RUNNER.to_owned(),
        },
        Field::Wayland => copy::ROW_WAYLAND.to_owned(),
        Field::Output => copy::ROW_OUTPUT.to_owned(),
        Field::Dxvk => copy::ROW_DXVK.to_owned(),
        Field::Vkd3d => copy::ROW_VKD3D.to_owned(),
        Field::Nvapi => copy::ROW_NVAPI.to_owned(),
        Field::Latencyflex => copy::ROW_LATENCYFLEX.to_owned(),
        Field::Fsr | Field::FsrSharpness => copy::ROW_FSR.to_owned(),
        Field::FrameRateLimit => copy::ROW_FRAME_LIMIT.to_owned(),
        Field::DiscreteGpu => copy::ROW_GPU.to_owned(),
        Field::Sync => copy::ROW_SYNC.to_owned(),
        Field::Gamemode => copy::ROW_GAMEMODE.to_owned(),
        Field::Mangohud | Field::MangohudOnStart => copy::ROW_MANGOHUD.to_owned(),
        Field::Gamescope => copy::ROW_GAMESCOPE.to_owned(),
        Field::VirtualDesktop => copy::ROW_VIRTUAL_DESKTOP.to_owned(),
        Field::Isolate => copy::ROW_ISOLATE_PROGRAM.to_owned(),
        Field::Network => copy::ROW_NETWORK.to_owned(),
        Field::Controller => copy::ROW_CONTROLLER.to_owned(),
        Field::PreScript => copy::ROW_PRE_SCRIPT.to_owned(),
        Field::PostScript => copy::ROW_POST_SCRIPT.to_owned(),
    }
}

/// What a bottle page's row says of `program`: "Hereda todo" or what is own.
pub fn bottle_summary(program: &Program) -> String {
    let own = &program.settings;
    let mut parts: Vec<String> = Vec::new();
    for field in Field::ALL {
        if own.is_own(*field) {
            let title = field_title(*field, own);
            if !parts.contains(&title) {
                parts.push(title);
            }
        }
    }
    if !own.folders.is_empty() {
        parts.push(copy::ROW_FOLDERS_PROGRAM.to_owned());
    }
    if !own.env.is_empty() {
        parts.push(copy::ROW_ENV.to_owned());
    }
    if !own.dll_overrides.is_empty() {
        parts.push(copy::ROW_DLL.to_owned());
    }
    if parts.is_empty() {
        copy::INHERITS_ALL.to_owned()
    } else {
        copy::own_summary(&parts)
    }
}
