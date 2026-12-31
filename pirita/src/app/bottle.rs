//! A bottle's page: its programs with what each changes, its runner and
//! Wayland rows, its dependencies and the progress of an install.

use celestina_app::controls::RowState;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

use celestina_app::{
    controls::{
        button, card, check_capsule_mark, first_section, icon_button, row, section, tall_row,
        tool_button, ButtonKind, Label,
    },
    ViewCx,
};
use celestina_paint::Role;
use celestina_tokens::generated::icon;
use celestina_ui::{view, Key, ShadeAxis, View};
use pirita_core::{Activity, BaseSettings, Home, ListSection, Program, ProgramId, ProgramSettings};
use pirita_io::library::{Entry, ProgramRef};
use pirita_io::prefix_tool::Tool;
use pirita_io::watch::place::Screen;
use taffy::{Dimension, JustifyContent, LengthPercentageAuto, Position};

use super::{
    covers::Covers,
    deps::verb_of_bottles_name,
    program::{self, bottle_summary, Control, Downgrade, RowId, Section, SettingRow},
    screens,
    state::closable,
    ui,
};
use crate::copy;

/// A program's row: its icon, its height, and the blurred cover behind it (its
/// blur, how far it reaches past the row and the size it is decoded at).
/// Token candidates.
pub const ICON_SIDE: f32 = 48.0;
pub const ROW_HEIGHT: f32 = 64.0;
const ROW_PADDING: f32 = (ROW_HEIGHT - ICON_SIDE) / 2.0;
const ART_BLUR: f32 = 22.0;
pub const ART_BLEED: f32 = 32.0;
const ART_DECODE: (f32, f32) = (48.0, 72.0);
/// The progress bar's width. Token candidate.
const BAR_WIDTH: f32 = 160.0;
const BAR_HEIGHT: f32 = 4.0;

/// An install of winetricks verbs in progress in a bottle.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallProgress {
    pub dir: PathBuf,
    pub queue: Vec<String>,
    pub done: usize,
}

impl InstallProgress {
    pub fn current(&self) -> Option<&str> {
        self.queue.get(self.done).map(String::as_str)
    }

    pub fn fraction(&self) -> f32 {
        if self.queue.is_empty() {
            1.0
        } else {
            self.done as f32 / self.queue.len() as f32
        }
    }
}

pub fn program_row_key(index: usize) -> Key {
    Key::indexed("pirita-bottle-program", index as u64)
}

pub fn program_play_key(index: usize) -> Key {
    Key::indexed("pirita-bottle-play", index as u64)
}

/// "Cambiar de todos modos" of the downgrade warning.
pub fn warn_apply_key() -> Key {
    Key::named("pirita-bottle-warn-apply")
}

pub fn isolate_key() -> Key {
    Key::named("pirita-bottle-isolate")
}

pub fn network_key() -> Key {
    Key::named("pirita-bottle-network")
}

/// The "Cambiar" button of the folders row.
pub fn folders_key() -> Key {
    Key::named("pirita-bottle-folders")
}

pub fn tool_key(index: usize) -> Key {
    Key::indexed("pirita-bottle-tool", index as u64)
}

pub fn deps_button_key() -> Key {
    Key::named("pirita-bottle-deps")
}

pub fn more_key() -> Key {
    Key::named("pirita-bottle-more")
}

pub fn add_key() -> Key {
    Key::named("pirita-bottle-add")
}

/// The "Instalar" button of the header: an installer run in this bottle.
pub fn install_program_key() -> Key {
    Key::named("pirita-bottle-install-program")
}

pub fn cancel_install_key() -> Key {
    Key::named("pirita-bottle-cancel-install")
}

/// The row's "Cerrar el juego": its own key, so a press that arrives after the
/// game ended can never read as "Jugar".
pub fn program_close_key(index: usize) -> Key {
    Key::indexed("pirita-bottle-close", index as u64)
}

/// The program whose close button `key` is.
pub fn close_of(key: Key, listed: &[pirita_core::ProgramId]) -> Option<pirita_core::ProgramId> {
    let at = (0..listed.len()).find(|index| program_close_key(*index) == key)?;
    listed.get(at).cloned()
}

/// What a click on `key` asks of the programs list: the program and whether it was Jugar.
pub fn program_of(
    key: Key,
    listed: &[pirita_core::ProgramId],
) -> Option<(pirita_core::ProgramId, bool)> {
    listed.iter().enumerate().find_map(|(index, id)| {
        if program_row_key(index) == key {
            Some((id.clone(), false))
        } else if program_play_key(index) == key {
            Some((id.clone(), true))
        } else {
            None
        }
    })
}

/// The "HERRAMIENTAS" rows: each tool with its "Abrir", off while another
/// tool is open or something installs.
fn tool_rows(cx: &ViewCx<'_>, data: &BottleData<'_>) -> Vec<View> {
    let free = data.open_tool.is_none() && !data.installing;
    let open = data.open_tool.filter(|(dir, _)| *dir == data.entry.dir);
    Tool::ALL
        .into_iter()
        .enumerate()
        .map(|(index, tool)| {
            let detail = if open.is_some_and(|(_, t)| t == tool) {
                copy::TOOL_OPEN
            } else {
                copy::tool_detail(tool.program())
            };
            tall_row(
                Key::indexed("pirita-bottle-tool-row", index as u64),
                vec![
                    ui::title_over_detail(
                        "pirita-bottle-tool",
                        index as u64,
                        tool.program(),
                        detail,
                        cx,
                    ),
                    button(
                        tool_key(index),
                        copy::OPEN_TOOL,
                        ButtonKind::Normal,
                        free,
                        cx,
                    ),
                ],
                RowState::Static,
                cx,
            )
        })
        .collect()
}

/// The names of the installed dependencies as a person reads them.
pub fn installed_titles(entry: &Entry) -> Vec<String> {
    entry
        .file
        .bottle
        .dependencies
        .iter()
        .map(|dependency| {
            let verb = verb_of_bottles_name(&dependency.name);
            copy::verb_title(verb).map_or_else(|| dependency.name.clone(), str::to_owned)
        })
        .collect()
}

/// A program's row: its own icon, and its cover, when it has one, blurred
/// behind the whole row.
fn program_row(
    cx: &ViewCx<'_>,
    index: usize,
    program: &ProgramRef<'_>,
    activity: &Activity,
    covers: &Covers,
) -> View {
    let key = program_row_key(index);
    let play = program_play_key(index);
    let mut children = row_art(cx, key, play, index, program.program, covers);
    let hidden = program.program.hidden_in.contains(&ListSection::Own);
    children.extend([
        ui::dimmed(
            ui::program_icon(
                Key::indexed("pirita-bottle-thumb", index as u64),
                ICON_SIDE,
                cx.theme.metrics.radius.md,
                cx.scale,
                covers.icon_of(program.program, (ICON_SIDE, ICON_SIDE), cx.scale),
            ),
            hidden,
        )
        .shrink(0.0),
        ui::title_over_detail(
            "pirita-bottle-prog",
            index as u64,
            &program.program.name,
            &bottle_summary(program.program),
            cx,
        ),
        if closable(activity, &program.program.id) {
            ui::close_button(
                program_close_key(index),
                cx.theme.control.capsule_height,
                icon::SM,
                cx,
            )
        } else {
            tool_button(
                play,
                "media-play-fill",
                Label::new(copy::PLAY),
                true,
                true,
                cx,
            )
        }
        .shrink(0.0),
    ]);
    let mut node = row(key, children, RowState::Control, cx)
        .padding_xy(cx.theme.spacing.sm, ROW_PADDING)
        .clip();
    node.style.min_size.height = LengthPercentageAuto::length(ROW_HEIGHT);
    // The backdrop's and the veils' insets are measured from the row.
    node.style.position = Position::Relative;
    node
}

pub fn program_art_key(index: usize) -> Key {
    Key::indexed("pirita-bottle-art", index as u64)
}

pub fn program_art_picture_key(index: usize) -> Key {
    Key::indexed("pirita-bottle-art-picture", index as u64)
}

/// `picture` as wide as its holder and as tall as its shape asks, centred on
/// the holder's middle: the painter alone would show the cover's top.
fn centred_cover(index: usize, size: (u32, u32), mut picture: View) -> View {
    picture.style.size.width = Dimension::percent(1.0);
    picture.style.aspect_ratio = (size.1 > 0).then(|| size.0 as f32 / size.1 as f32);
    picture.style.flex_shrink = 0.0;
    let mut holder = view::col(Key::indexed("pirita-bottle-art-holder", index as u64));
    holder.style.justify_content = JustifyContent::CENTER;
    holder.style.min_size.height = LengthPercentageAuto::length(0.0);
    holder.child(picture)
}

/// What lies behind a row with a cover: the picture blurred, the veil that
/// keeps the words readable and, while the row is under the pointer or the
/// focus, a wash, since the picture hides the row's own highlight. Empty
/// without a cover, and until it is decoded.
fn row_art(
    cx: &ViewCx<'_>,
    row: Key,
    play: Key,
    index: usize,
    program: &Program,
    covers: &Covers,
) -> Vec<View> {
    let Some(picture) = program
        .cover
        .as_deref()
        .and_then(|path| covers.show(&program.id, path, ART_DECODE, cx.scale))
    else {
        return Vec::new();
    };
    let art = view::picture(
        program_art_picture_key(index),
        picture.id,
        picture.size,
        0.0,
    )
    .at_once();
    let art = centred_cover(index, picture.size, art);
    let shade = |key: &str, stops: Vec<(f32, Role, f32)>| {
        let mut node = view::shade(
            Key::indexed(key, index as u64),
            ShadeAxis::Right,
            stops,
            0.0,
        )
        .absolute(0.0, 0.0);
        node.style.inset.right = LengthPercentageAuto::length(0.0);
        node.style.inset.bottom = LengthPercentageAuto::length(0.0);
        node
    };
    let mut backdrop = ui::backdrop(program_art_key(index), ART_BLEED, ART_BLUR, art);
    // A hidden program's picture dims; the veil and the hover do not.
    if program.hidden_in.contains(&ListSection::Own) {
        backdrop = backdrop.opacity_now(ui::HIDDEN_OPACITY);
    }
    let mut layers = vec![
        backdrop,
        shade(
            "pirita-bottle-veil",
            vec![
                (0.0, Role::Canvas, 0.82),
                (0.55, Role::Canvas, 0.58),
                (1.0, Role::Canvas, 0.34),
            ],
        ),
    ];
    let (lit, button) = (cx.lit(row), cx.lit(play));
    if lit.hovered || lit.focused || button.hovered || button.focused {
        layers.push(shade(
            "pirita-bottle-wash",
            vec![(0.0, Role::TextHi, 0.07), (1.0, Role::TextHi, 0.07)],
        ));
    }
    layers
}

/// A row of the isolation block: glyph, title over detail, then `end`.
fn isolation_row(
    cx: &ViewCx<'_>,
    key: Key,
    index: u64,
    (glyph, warn): (&'static str, bool),
    (title, detail): (&str, &str),
    end: View,
    pressable: bool,
) -> View {
    let role = if warn { Role::Warning } else { Role::TextLo };
    tall_row(
        key,
        vec![
            view::icon(
                Key::indexed("pirita-bottle-iso-glyph", index),
                glyph,
                icon::MD,
            )
            .tint(role),
            ui::title_over_detail_in("pirita-bottle-iso", index, title, detail, role, cx),
            end,
        ],
        if pressable {
            RowState::Control
        } else {
            RowState::Static
        },
        cx,
    )
}

/// The "AISLAMIENTO" rows of a bottle: isolate, network and folders.
pub fn isolation_rows(cx: &ViewCx<'_>, entry: &Entry) -> Vec<View> {
    let bottle = &entry.file.bottle;
    let base = &bottle.base;
    let isolate_detail = if base.isolate {
        copy::ISOLATE_ON_BOTTLE_DETAIL
    } else {
        copy::ISOLATE_OFF_BOTTLE_DETAIL
    };
    vec![
        isolation_row(
            cx,
            isolate_key(),
            0,
            ("shield", !base.isolate),
            (copy::ROW_ISOLATE_BOTTLE, isolate_detail),
            check_capsule_mark(
                isolate_key(),
                Key::named("pirita-bottle-isolate-check"),
                base.isolate,
                true,
                cx,
            ),
            true,
        ),
        isolation_row(
            cx,
            network_key(),
            1,
            ("globe", false),
            (copy::ROW_NETWORK, copy::NETWORK_BOTTLE_DETAIL),
            check_capsule_mark(
                network_key(),
                Key::named("pirita-bottle-network-check"),
                base.network,
                true,
                cx,
            ),
            true,
        ),
        isolation_row(
            cx,
            Key::named("pirita-bottle-folders-row"),
            2,
            ("folder", false),
            (copy::ROW_FOLDERS_BOTTLE, &folders_detail(bottle)),
            button(folders_key(), copy::CHANGE, ButtonKind::Normal, true, cx),
            // Only its "Cambiar" button acts: the row itself is no second control.
            false,
        ),
    ]
}

/// The folders row's second line: the paths, then where they came from.
pub fn folders_detail(bottle: &pirita_core::Bottle) -> String {
    let summary = if bottle.base.folders.is_empty() {
        copy::NO_FOLDERS_BOTTLE.to_owned()
    } else {
        program::folders_summary(&bottle.base.folders)
    };
    if bottle.folders_from_bottles {
        format!("{summary} · {}", copy::FROM_BOTTLES_NOTE)
    } else {
        summary
    }
}

fn progress_bar(index: u64, fraction: f32) -> View {
    view::row(Key::indexed("pirita-bottle-bar", index))
        .size(BAR_WIDTH, BAR_HEIGHT)
        .radius(BAR_HEIGHT / 2.0)
        .fill(Role::ControlFill)
        .child(
            view::col(Key::indexed("pirita-bottle-bar-fill", index))
                .size(BAR_WIDTH * fraction.clamp(0.0, 1.0), BAR_HEIGHT)
                .radius(BAR_HEIGHT / 2.0)
                .fill(Role::Accent),
        )
}

/// The setting cards of a bottle: the program page's rows with the bottle's
/// own values, so nothing is inherited, plus the two only a bottle has.
pub fn setting_rows(section: Section, base: &BaseSettings) -> Vec<SettingRow> {
    let mut rows = program::rows(section, base, &blank_program(), false);
    rows.retain(|row| !matches!(row.id, RowId::Exe | RowId::Args));
    let after = |rows: &mut Vec<SettingRow>, id: RowId, new: SettingRow| {
        if let Some(at) = rows.iter().position(|row| row.id == id) {
            rows.insert(at + 1, new);
        }
    };
    match section {
        Section::Performance => after(
            &mut rows,
            RowId::Mangohud,
            SettingRow {
                id: RowId::MangohudOnStart,
                title: copy::ROW_MANGOHUD_ON_START,
                detail: String::new(),
                own: false,
                control: Control::Switch(base.mangohud_on_start),
            },
        ),
        Section::Advanced => {
            after(
                &mut rows,
                RowId::Fsr,
                SettingRow {
                    id: RowId::FsrSharpness,
                    title: copy::ROW_FSR_SHARPNESS,
                    detail: String::new(),
                    own: false,
                    control: Control::Menu(base.fsr_sharpness.to_string()),
                },
            );
            for row in &mut rows {
                match row.id {
                    RowId::Env => row.detail = entries_text(&base.env),
                    RowId::Dll => row.detail = entries_text(&base.dll_overrides),
                    _ => {}
                }
            }
        }
        Section::Launch | Section::Scripts | Section::Isolation => {}
    }
    rows
}

fn entries_text(entries: &BTreeMap<String, String>) -> String {
    if entries.is_empty() {
        return copy::NONE.to_owned();
    }
    let pairs: Vec<String> = entries.iter().map(|(k, v)| format!("{k}={v}")).collect();
    pairs.join(", ")
}

/// A program with no setting of its own, for reading a bottle's rows.
fn blank_program() -> Program {
    Program {
        id: ProgramId(String::new()),
        name: String::new(),
        exe: PathBuf::new(),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: Home::Loose,
        settings: ProgramSettings::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

/// What the bottle page draws.
pub struct BottleData<'a> {
    pub entry: &'a Entry,
    pub programs: &'a [ProgramRef<'a>],
    /// Which of them are up.
    pub activity: &'a Activity,
    /// What the programs card says when `programs` is empty.
    pub empty: super::library::Empty,
    pub can_add: bool,
    pub install: Option<&'a InstallProgress>,
    pub tools_ready: bool,
    /// A dependency install runs in some bottle.
    pub installing: bool,
    pub covers: &'a Covers,
    /// The room right of the page's left edge, for [`celestina_app::page::cards`].
    pub content_width: f32,
    /// The tool open in some bottle, by its folder.
    pub open_tool: Option<(&'a Path, Tool)>,
    /// The older runner asked for, while the page warns about it.
    pub warning: Option<&'a Downgrade>,
    /// Whether there is a gamepad to lease; `None` until asked.
    pub pad_ready: Option<bool>,
    /// The connected monitors; `None` until asked or without niri.
    pub screens: Option<&'a [Screen]>,
}

/// The page of one bottle.
pub fn page(cx: &ViewCx<'_>, data: &BottleData<'_>) -> View {
    let base = &data.entry.file.bottle.base;
    let mut programs: Vec<View> = data
        .programs
        .iter()
        .enumerate()
        .map(|(index, program)| {
            let row = program_row(cx, index, program, data.activity, data.covers);
            ui::context(ui::menu_key("program", index), row)
        })
        .collect();
    if programs.is_empty() {
        programs.push(super::library::empty_state(
            cx,
            "pirita-bottle-empty",
            data.empty,
            true,
            data.can_add,
        ));
    }
    let drawn = |section: Section| -> Vec<View> {
        let mut rows = setting_rows(section, base);
        program::mark_unavailable(&mut rows, data.pad_ready);
        screens::mark(&mut rows, data.screens, base, base.output.as_deref(), true);
        rows.iter()
            .map(|r| program::setting_row(cx, r, true))
            .collect()
    };
    let launch = drawn(Section::Launch);
    let scripts = drawn(Section::Scripts);
    let advanced = drawn(Section::Advanced);
    let performance = drawn(Section::Performance);
    let titles = installed_titles(data.entry);
    let mut deps = Vec::new();
    if let Some(install) = data.install {
        let title = install.current().map_or_else(String::new, |verb| {
            copy::verb_title(verb).unwrap_or(verb).to_owned()
        });
        deps.push(ui::middle(
            view::row(Key::named("pirita-bottle-install"))
                .padding_xy(cx.theme.spacing.sm, 0.0)
                .gap(cx.theme.spacing.md)
                .height(cx.theme.metrics.window_row)
                .child(ui::title_over_detail(
                    "pirita-bottle-install",
                    0,
                    &copy::installing(&title),
                    &copy::step_of(install.done + 1, install.queue.len()),
                    cx,
                ))
                .child(progress_bar(0, install.fraction()))
                .child(icon_button(
                    cancel_install_key(),
                    "x",
                    Label::new(copy::CANCEL),
                    true,
                    cx,
                )),
        ));
    }
    deps.push(deps_row(cx, data, &titles));
    let plate = |key: &str, label: &str, rows: Vec<View>| {
        let count = rows.len();
        let card = card(Key::named(&format!("{key}-card")), rows, cx);
        (section(Key::named(key), label, card, cx), count)
    };
    let programs_rows = programs.len();
    let mut sections = vec![
        (
            first_section(
                Key::named("pirita-bottle-programs"),
                copy::PROGRAMS,
                card(Key::named("pirita-bottle-programs-card"), programs, cx),
                cx,
            ),
            programs_rows,
        ),
        plate("pirita-bottle-advanced", copy::ADVANCED_CARD, advanced),
        plate(
            "pirita-bottle-isolation",
            copy::ISOLATION,
            isolation_rows(cx, data.entry),
        ),
        plate("pirita-bottle-deps", copy::DEPENDENCIES, deps),
        plate("pirita-bottle-tools", copy::TOOLS_CARD, tool_rows(cx, data)),
        plate("pirita-bottle-launch", copy::LAUNCH, launch),
        plate("pirita-bottle-scripts", copy::SCRIPTS_CARD, scripts),
        plate("pirita-bottle-performance", copy::PERFORMANCE, performance),
    ];
    if let Some(warning) = data.warning {
        let apply = button(
            warn_apply_key(),
            copy::DOWNGRADE_APPLY,
            ButtonKind::Normal,
            true,
            cx,
        );
        let plate = program::warning_plate(
            cx,
            warning,
            data.entry.name(),
            data.entry.file.programs.len(),
            apply,
        );
        sections.push((plate, 1));
    }
    celestina_app::page::cards("pirita", data.content_width, sections)
}

/// The summary of the dependencies, with the install button at its end. The
/// second line says why the button is off when it is.
fn deps_row(cx: &ViewCx<'_>, data: &BottleData<'_>, titles: &[String]) -> View {
    let (title, detail) = if titles.is_empty() {
        (copy::NO_DEPS.to_owned(), String::new())
    } else {
        let shown = titles
            .iter()
            .take(6)
            .cloned()
            .collect::<Vec<_>>()
            .join(", ");
        let shown = if titles.len() > 6 {
            format!("{shown}…")
        } else {
            shown
        };
        (shown, copy::installed_count(titles.len()))
    };
    let why = deps_reason(data.tools_ready, data.installing);
    let detail = why.map_or(detail, str::to_owned);
    tall_row(
        Key::named("pirita-bottle-installed"),
        vec![
            ui::title_over_detail("pirita-bottle-installed", 0, &title, &detail, cx),
            button(
                deps_button_key(),
                copy::INSTALL,
                ButtonKind::Normal,
                why.is_none(),
                cx,
            ),
        ],
        RowState::Static,
        cx,
    )
}

/// Why dependencies cannot be installed now: what `tools_ready` and
/// `installing` stand for in the window, as words.
pub fn deps_reason(tools_ready: bool, installing: bool) -> Option<&'static str> {
    if !tools_ready {
        Some(copy::DEPS_NEED_TOOLS)
    } else if installing {
        Some(copy::DEPS_BUSY)
    } else {
        None
    }
}
