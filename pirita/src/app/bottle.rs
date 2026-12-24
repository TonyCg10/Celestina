//! A bottle's page: its programs with what each changes, its runner and
//! Wayland rows, its dependencies and the progress of an install.

use std::path::PathBuf;

use celestina_app::{
    controls::{
        button, button_with_icon, card, check_capsule_mark, icon_button, row, section_label,
        select, ButtonKind, Label,
    },
    ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{icon, spacing};
use celestina_ui::{view, Key, View};

use super::{
    covers::Covers,
    deps::verb_of_bottles_name,
    program::{self, bottle_summary, COLUMN_WIDTH},
    state::{Entry, ProgramRef},
    ui,
};
use crate::copy;

/// Programs the page lists before the "and N more" line. Token candidate.
pub const MAX_LISTED: usize = 6;
/// A program's thumbnail in a row. Token candidate.
pub const THUMB: (f32, f32) = (26.0, 36.0);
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

pub fn runner_select_key() -> Key {
    Key::named("pirita-bottle-runner-select")
}

pub fn runner_key() -> Key {
    Key::named("pirita-bottle-runner")
}

pub fn wayland_key() -> Key {
    Key::named("pirita-bottle-wayland")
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

pub fn deps_button_key() -> Key {
    Key::named("pirita-bottle-deps")
}

pub fn more_key() -> Key {
    Key::named("pirita-bottle-more")
}

pub fn add_key() -> Key {
    Key::named("pirita-bottle-add")
}

pub fn cancel_install_key() -> Key {
    Key::named("pirita-bottle-cancel-install")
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

fn program_row(cx: &ViewCx<'_>, index: usize, program: &ProgramRef<'_>, covers: &Covers) -> View {
    row(
        program_row_key(index),
        vec![
            ui::cover(
                Key::indexed("pirita-bottle-thumb", index as u64),
                &program.program.name,
                THUMB,
                ui::COVER_CORNER,
                false,
                covers.of(program.program, THUMB, cx.scale),
                cx,
            ),
            ui::title_over_detail(
                "pirita-bottle-prog",
                index as u64,
                &program.program.name,
                &bottle_summary(program.program),
                cx,
            ),
            icon_button(
                program_play_key(index),
                "media-play-fill",
                Label::new(copy::PLAY),
                true,
                cx,
            ),
        ],
        true,
        cx,
    )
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
    row(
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
        pressable,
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

/// What the bottle page draws.
pub struct BottleData<'a> {
    pub entry: &'a Entry,
    pub programs: &'a [ProgramRef<'a>],
    pub install: Option<&'a InstallProgress>,
    pub tools_ready: bool,
    /// A dependency install runs in some bottle.
    pub installing: bool,
    pub covers: &'a Covers,
}

/// The page of one bottle.
pub fn page(cx: &ViewCx<'_>, data: &BottleData<'_>) -> View {
    let base = &data.entry.file.bottle.base;
    let mut programs: Vec<View> = data
        .programs
        .iter()
        .take(MAX_LISTED)
        .enumerate()
        .map(|(index, program)| program_row(cx, index, program, data.covers))
        .collect();
    if data.programs.len() > MAX_LISTED {
        programs.push(
            ui::middle(
                view::row(Key::named("pirita-bottle-more"))
                    .height(spacing::ROW_HEIGHT)
                    .padding_xy(spacing::SM, 0.0),
            )
            .child(ui::text(
                Key::named("pirita-bottle-more-text"),
                &copy::and_more(data.programs.len() - MAX_LISTED),
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )),
        );
    }
    let launch = vec![
        row(
            runner_key(),
            vec![
                ui::title_over_detail("pirita-bottle-runner", 0, copy::ROW_RUNNER, "", cx),
                select(runner_select_key(), &base.runner.0, true, cx),
            ],
            true,
            cx,
        ),
        row(
            wayland_key(),
            vec![
                ui::title_over_detail("pirita-bottle-wayland", 0, copy::ROW_WAYLAND, "", cx),
                check_capsule_mark(
                    wayland_key(),
                    Key::named("pirita-bottle-wayland-check"),
                    base.wayland,
                    true,
                    cx,
                ),
            ],
            true,
            cx,
        ),
    ];
    let titles = installed_titles(data.entry);
    let mut deps = Vec::new();
    if let Some(install) = data.install {
        let title = install.current().map_or_else(String::new, |verb| {
            copy::verb_title(verb).unwrap_or(verb).to_owned()
        });
        deps.push(ui::middle(
            view::row(Key::named("pirita-bottle-install"))
                .padding_xy(spacing::SM, 0.0)
                .gap(spacing::MD)
                .height(spacing::ROW_HEIGHT)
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
    if titles.is_empty() {
        deps.push(
            ui::middle(
                view::row(Key::named("pirita-bottle-nodeps"))
                    .height(spacing::ROW_HEIGHT)
                    .padding_xy(spacing::SM, 0.0),
            )
            .child(ui::text(
                Key::named("pirita-bottle-nodeps-text"),
                copy::NO_DEPS,
                cx.theme.type_scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )),
        );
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
        deps.push(ui::middle(
            view::row(Key::named("pirita-bottle-installed"))
                .padding_xy(spacing::SM, 0.0)
                .gap(spacing::MD)
                .height(spacing::ROW_HEIGHT)
                .child(ui::title_over_detail(
                    "pirita-bottle-installed",
                    0,
                    &shown,
                    &copy::installed_count(titles.len()),
                    cx,
                )),
        ));
    }
    view::col(Key::named("pirita-bottle-column"))
        .width(COLUMN_WIDTH)
        .gap(spacing::MD)
        .child(
            view::col(Key::named("pirita-bottle-programs-plate"))
                .gap(spacing::XS)
                .child(section_label(
                    Key::named("pirita-bottle-programs-label"),
                    copy::PROGRAMS,
                    cx,
                ))
                .child(card(
                    Key::named("pirita-bottle-programs-card"),
                    programs,
                    cx,
                )),
        )
        .child(
            view::col(Key::named("pirita-bottle-launch-plate"))
                .gap(spacing::XS)
                .child(section_label(
                    Key::named("pirita-bottle-launch-label"),
                    &copy::LAUNCH.to_uppercase(),
                    cx,
                ))
                .child(card(Key::named("pirita-bottle-launch-card"), launch, cx)),
        )
        .child(
            view::col(Key::named("pirita-bottle-isolation-plate"))
                .gap(spacing::XS)
                .child(section_label(
                    Key::named("pirita-bottle-isolation-label"),
                    copy::ISOLATION,
                    cx,
                ))
                .child(card(
                    Key::named("pirita-bottle-isolation-card"),
                    isolation_rows(cx, data.entry),
                    cx,
                )),
        )
        .child(
            view::col(Key::named("pirita-bottle-deps-plate"))
                .gap(spacing::XS)
                .child(
                    ui::middle(view::row(Key::named("pirita-bottle-deps-head")))
                        .child(section_label(
                            Key::named("pirita-bottle-deps-label"),
                            copy::DEPENDENCIES,
                            cx,
                        ))
                        .child(view::row(Key::named("pirita-bottle-deps-gap")).grow())
                        .child(button_with_icon(
                            deps_button_key(),
                            "package",
                            copy::INSTALL_DEPS,
                            ButtonKind::Normal,
                            data.tools_ready && !data.installing,
                            cx,
                        )),
                )
                .child(card(Key::named("pirita-bottle-deps-card"), deps, cx)),
        )
}
