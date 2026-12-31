//! Adding a program: the choice of file and home, a loose program's new
//! prefix, what an installer left (`pirita_io::shortcuts`) and the modal of each
//! stage.

use celestina_app::controls::RowState;
use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use celestina_app::{
    controls::{button, row, segmented, tall_row, ButtonKind},
    modal::{sized, DialogSize},
    scroll_area, ScrollState, ViewCx,
};
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::icon;
use celestina_ui::{view, Justify, Key, View};
use pirita_core::{BottleFile, BottleSlug, Home, Program, ProgramId, ProgramSettings};

use super::{
    state::{MANIFEST, PREFIX},
    ui,
};
use crate::copy;
use pirita_io::library::{runner_layout, unique_dir, Entry, Library, RunnerInfo, StateError};
pub use pirita_io::shortcuts::{list_lnks, new_candidates, Candidate};
use pirita_io::{native::FileKind, paths::Dirs, prefix, sandbox};

/// A random UUID from the kernel; falls back to the clock and the process id.
pub fn new_program_id() -> ProgramId {
    let mut text = String::new();
    if let Ok(file) = File::open("/proc/sys/kernel/random/uuid") {
        let _ = file.take(64).read_to_string(&mut text);
    }
    let text = text.trim();
    if text.len() == 36 {
        return ProgramId(text.to_owned());
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    ProgramId(format!("{nanos:032x}-{}", std::process::id()))
}

/// A program for `exe` named after its file, at home in `home`.
pub fn new_program(id: ProgramId, name: &str, exe: PathBuf, home: Home) -> Program {
    Program {
        id,
        name: name.to_owned(),
        exe,
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home,
        settings: ProgramSettings::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

/// The name of a program from its executable's file: `"Factorio"` from `factorio.exe`.
pub fn name_of(exe: &Path) -> String {
    exe.file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
}

/// Where a program goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dest {
    Bottle(BottleSlug),
    Loose,
}

/// The first stage of the flow: the file chosen and where to put it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub exe: PathBuf,
    pub installer: bool,
    pub dest: Dest,
    /// Set for a Linux program: it is loose, and there is nothing to choose.
    pub native: Option<FileKind>,
}

impl Choice {
    /// A file picked from a bottle's page: there is nothing left to ask. A
    /// Linux program uses no bottle and stays loose.
    pub fn here(exe: PathBuf, kind: FileKind, bottle: BottleSlug, installer: bool) -> Choice {
        if kind.is_native() {
            return Choice::native(exe, kind);
        }
        Choice {
            exe,
            installer,
            dest: Dest::Bottle(bottle),
            native: None,
        }
    }

    /// A chosen file goes into the first bottle, or loose when there is none.
    pub fn new(exe: PathBuf, library: &Library) -> Choice {
        let dest = library.bottles().first().map_or(Dest::Loose, |bottle| {
            Dest::Bottle(bottle.file.bottle.slug.clone())
        });
        let installer = exe
            .file_name()
            .map(|name| name.to_string_lossy().to_lowercase())
            .is_some_and(|name| {
                name.contains("setup") || name.contains("install") || name.ends_with(".msi")
            });
        Choice {
            exe,
            installer,
            dest,
            native: None,
        }
    }

    /// A native program of `kind`.
    pub fn native(exe: PathBuf, kind: FileKind) -> Choice {
        Choice {
            exe,
            installer: false,
            dest: Dest::Loose,
            native: Some(kind),
        }
    }

    /// The program this choice makes: an installer is named for its file.
    pub fn program(&self, id: ProgramId, home: Home) -> Program {
        let name = name_of(&self.exe);
        let name = if self.installer {
            copy::installer_name(&name)
        } else {
            name
        };
        new_program(id, &name, self.exe.clone(), home)
    }
}

/// Makes a loose program's folder: a fresh prefix with `runner`, nothing else,
/// and the manifest that holds `program`. A failure removes the folder.
///
/// # Errors
///
/// [`StateError`] for a prefix that cannot be made or a manifest that cannot be saved.
pub fn create_loose(
    dirs: &Dirs,
    program: &Program,
    runner: &RunnerInfo,
    host_env: &[(String, String)],
) -> Result<Entry, StateError> {
    let slug = BottleSlug::from_name(&program.name);
    fs::create_dir_all(&dirs.loose).map_err(|source| StateError::Io {
        path: dirs.loose.clone(),
        source,
    })?;
    let dir = unique_dir(&dirs.loose, slug.as_str());
    fs::create_dir(&dir).map_err(|source| StateError::Io {
        path: dir.clone(),
        source,
    })?;
    let layout = runner_layout(runner);
    let prefix_dir = dir.join(PREFIX);
    let effective = pirita_core::resolve(&pirita_core::BaseSettings::default(), &program.settings);
    let place = sandbox::Place {
        runner: Some(&layout.dist),
        prefix: &prefix_dir,
        exe: None,
        cwd: &prefix_dir,
    };
    let made = sandbox::from_env(
        dirs,
        host_env.to_vec(),
        &effective,
        place,
        sandbox::Run::Tool,
    )
    .map_err(|error| StateError::Prefix(error.to_string()))
    .and_then(|sandbox| {
        prefix::create(&sandbox, &layout, host_env, &prefix_dir)
            .map_err(|error| StateError::Prefix(error.to_string()))
    })
    .and_then(|()| {
        let mut bottle = pirita_core::Bottle::new(&program.name);
        bottle.base.runner = runner.id.clone();
        let mut file = BottleFile::new(bottle);
        file.loose = true;
        let mut moved = program.clone();
        moved.home = Home::Loose;
        file.programs = vec![moved];
        pirita_core::save(&dir.join(MANIFEST), &file)?;
        Ok(Entry {
            dir: dir.clone(),
            file,
        })
    });
    if made.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    made
}

pub fn pick_key(index: usize) -> Key {
    Key::indexed("pirita-add-pick", index as u64)
}

pub fn kind_key() -> Key {
    Key::named("pirita-add-kind")
}

pub fn confirm_key() -> Key {
    Key::named("pirita-add-confirm")
}

pub fn cancel_key() -> Key {
    Key::named("pirita-add-cancel")
}

pub fn done_key() -> Key {
    Key::named("pirita-add-done")
}

pub fn keep_key() -> Key {
    Key::named("pirita-add-keep")
}

/// The destinations the modal lists, in order: each bottle, then loose.
pub fn dests(library: &Library) -> Vec<(Dest, String)> {
    let mut dests: Vec<(Dest, String)> = library
        .bottles()
        .into_iter()
        .map(|b| {
            (
                Dest::Bottle(b.file.bottle.slug.clone()),
                b.name().to_owned(),
            )
        })
        .collect();
    dests.push((Dest::Loose, copy::ADD_NEW_LOOSE.to_owned()));
    dests
}

fn heading(words: &str, cx: &ViewCx<'_>) -> View {
    ui::text(
        Key::named("pirita-add-title"),
        words,
        cx.theme.type_scale.title,
        Weight::Semibold,
        Role::TextHi,
    )
    .wrap()
}

/// What the add dialog calls a native file.
fn native_words(exe: &Path, kind: FileKind) -> &'static str {
    let appimage = exe
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("appimage"));
    match kind {
        FileKind::Shebang | FileKind::Script => copy::NATIVE_SCRIPT,
        _ if appimage => copy::NATIVE_APPIMAGE,
        _ => copy::NATIVE_BINARY,
    }
}

/// Where a Windows program goes: installer or not, and its home.
fn windows_choices(cx: &ViewCx<'_>, choice: &Choice, library: &Library) -> Vec<View> {
    let rows: Vec<View> = dests(library)
        .into_iter()
        .enumerate()
        .map(|(index, (dest, name))| {
            let mut children = vec![ui::title_over_detail(
                "pirita-add-dest",
                index as u64,
                &name,
                "",
                cx,
            )];
            if dest == choice.dest {
                children.push(
                    view::icon(
                        Key::indexed("pirita-add-dest-check", index as u64),
                        "check",
                        icon::SM,
                    )
                    .tint(Role::AccentLink),
                );
            }
            row(pick_key(index), children, RowState::Control, cx)
        })
        .collect();
    vec![
        segmented(
            kind_key(),
            &[copy::ADD_INSTALLER, copy::ADD_INSTALLED],
            usize::from(!choice.installer),
            cx,
        ),
        ui::text(
            Key::named("pirita-add-where"),
            copy::ADD_WHERE,
            cx.theme.type_scale.mini,
            Weight::Semibold,
            Role::TextFaint,
        ),
        view::col(Key::named("pirita-add-dests")).children(rows),
    ]
}

/// The first stage: the file and, for a Windows one, its kind and destination.
pub fn choose_modal(cx: &ViewCx<'_>, choice: &Choice, library: &Library) -> View {
    let scale = &cx.theme.type_scale;
    let choices = match choice.native {
        Some(kind) => vec![tall_row(
            Key::named("pirita-add-native"),
            vec![
                view::icon(Key::named("pirita-add-native-icon"), "terminal", icon::MD)
                    .tint(Role::TextLo),
                ui::title_over_detail(
                    "pirita-add-native-words",
                    0,
                    native_words(&choice.exe, kind),
                    copy::NATIVE_HOW,
                    cx,
                ),
            ],
            RowState::Static,
            cx,
        )],
        None => windows_choices(cx, choice, library),
    };
    let body = view::col(Key::named("pirita-add-body"))
        .gap(cx.theme.spacing.md)
        .child(heading(copy::ADD_PROGRAM, cx))
        .child(
            ui::text(
                Key::named("pirita-add-file"),
                &choice.exe.display().to_string(),
                scale.row_secondary,
                Weight::Mono,
                Role::TextLo,
            )
            .elide_middle(),
        )
        .children(choices)
        .child(
            view::row(Key::named("pirita-add-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    confirm_key(),
                    copy::ADD_CONFIRM,
                    ButtonKind::Main,
                    true,
                    cx,
                )),
        );
    sized(DialogSize::Base, body)
}

/// The installer is running in the prefix.
pub fn installing_modal(cx: &ViewCx<'_>) -> View {
    let body = view::col(Key::named("pirita-add-body"))
        .gap(cx.theme.spacing.md)
        .child(heading(copy::ADD_INSTALLER_RUNNING, cx))
        .child(ui::text(
            Key::named("pirita-add-hint"),
            copy::ADD_INSTALLER_HINT,
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ))
        .child(
            view::row(Key::named("pirita-add-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    cancel_key(),
                    copy::CANCEL,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    done_key(),
                    copy::ADD_INSTALLER_DONE,
                    ButtonKind::Main,
                    true,
                    cx,
                )),
        );
    sized(DialogSize::Base, body)
}

/// The shortcuts the installer left, to take one as the program's executable.
/// The key of the proposals' scrolling list.
pub fn list_key() -> Key {
    Key::named("pirita-add-list")
}

/// The list's viewport: its rows, fewer in a window too low for them and the
/// rest of the dialog.
fn list_height(cx: &ViewCx<'_>, rows: usize) -> f32 {
    let row = ui::tall_row_height(cx);
    let around =
        cx.theme.metrics.button + 2.0 * cx.theme.type_scale.title * 1.4 + 8.0 * cx.theme.spacing.lg;
    (rows as f32 * row).min(cx.size.1 - around).max(row)
}

pub fn propose_modal(cx: &ViewCx<'_>, candidates: &[Candidate], scroll: &ScrollState) -> View {
    let mut body = view::col(Key::named("pirita-add-body"))
        .gap(cx.theme.spacing.md)
        .child(heading(copy::ADD_PROPOSE, cx));
    if candidates.is_empty() {
        body = body.child(ui::text(
            Key::named("pirita-add-none"),
            copy::ADD_NO_SHORTCUTS,
            cx.theme.type_scale.row_secondary,
            Weight::Regular,
            Role::TextLo,
        ));
    }
    let rows: Vec<View> = candidates
        .iter()
        .enumerate()
        .map(|(index, c)| {
            tall_row(
                pick_key(index),
                vec![ui::title_over_detail(
                    "pirita-add-cand",
                    index as u64,
                    &c.name,
                    &c.windows,
                    cx,
                )],
                RowState::Control,
                cx,
            )
        })
        .collect();
    body = body
        .child(scroll_area(
            list_key(),
            scroll,
            list_height(cx, candidates.len()),
            view::col(Key::named("pirita-add-cands")).children(rows),
        ))
        .child(
            view::row(Key::named("pirita-add-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    keep_key(),
                    copy::ADD_KEEP_INSTALLER,
                    ButtonKind::Cancel,
                    true,
                    cx,
                )),
        );
    sized(DialogSize::Base, body)
}
