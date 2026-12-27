//! Importing Bottles' bottles: finding them, copying each prefix (by reflink,
//! or for real after the person agrees), their runner and DXVK/VKD3D folders
//! and covers, and the page that asks.

use celestina_app::controls::RowState;
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use celestina_app::{
    controls::{button, card, check_capsule_mark, first_section, row, section, ButtonKind},
    AppCx, ViewCx,
};
use celestina_core::CancellationToken;
use celestina_paint::{Role, Weight};
use celestina_tokens::generated::{control, icon};
use celestina_ui::{view, Justify, Key, View};
use pirita_core::{
    import::{
        group_launchers, read_bottle, read_library, read_library_icons, ImportedBottle,
        MAX_YAML_BYTES,
    },
    store, BottleFile, BottleSlug, Home, ProgramId,
};

use super::{first_start::Probe, nav::Page, ui, Message, Pirita};
use crate::copy;
use pirita_io::{
    bottles_override,
    copy::{free_space, real_tree, reflink_tree, tree_size, CopyError},
    paths::Dirs,
};

/// Top-level entries of a bottle that are not copied into the prefix.
pub const EXCLUDE: [&str; 4] = ["bottle.yml*", "grids", "icons", "cache"];
/// Bottles read from one Bottles folder.
pub const MAX_BOTTLES: usize = 64;
/// The largest cover copied.
const MAX_COVER_BYTES: u64 = 16 << 20;
/// The marker file that says who put a runner or component there.
pub const SOURCE_FILE: &str = "source";

/// A bottle Bottles has, read and sized.
#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    /// Its folder in Bottles.
    pub dir: PathBuf,
    pub imported: ImportedBottle,
    pub runner_dir: Option<PathBuf>,
    pub dxvk_dir: Option<PathBuf>,
    pub vkd3d_dir: Option<PathBuf>,
    pub covers: Vec<(ProgramId, PathBuf)>,
    /// The programs' executable icons, drawn where a cover is missing.
    pub icons: Vec<(ProgramId, PathBuf)>,
    pub size: u64,
    /// A bottle of Pirita already has this slug: it is skipped.
    pub exists: bool,
}

impl Candidate {
    pub fn slug(&self) -> &str {
        self.imported.bottle.slug.as_str()
    }

    pub fn name(&self) -> &str {
        &self.imported.bottle.name
    }
}

/// A bottle folder Bottles has that could not be read, and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unreadable {
    pub name: String,
    pub error: String,
}

/// What one look at Bottles' folder found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Scan {
    pub candidates: Vec<Candidate>,
    pub unreadable: Vec<Unreadable>,
}

fn read_bounded(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_YAML_BYTES as u64 + 1)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

fn folder(root: &Path, kind: &str, name: &str) -> Option<PathBuf> {
    let safe = !name.is_empty() && !name.contains(['/', '\\']) && !name.starts_with('.');
    let dir = root.join(kind).join(name);
    (safe && dir.is_dir()).then_some(dir)
}

/// The bottles of the Bottles folder `root`, whose slug is `exists` already
/// when `bottles_dir` has a folder of that name. Blocking.
pub fn scan(root: &Path, bottles_dir: &Path) -> Scan {
    let Ok(read) = fs::read_dir(root.join("bottles")) else {
        return Scan::default();
    };
    let mut dirs: Vec<PathBuf> = read
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("bottle.yml").is_file())
        .collect();
    dirs.sort();
    dirs.truncate(MAX_BOTTLES);
    let library = read_bounded(&root.join("library.yml")).unwrap_or_default();
    let covers = read_library(&library, root);
    let icons = read_library_icons(&library, root);
    let mut unreadable = Vec::new();
    let mut candidates: Vec<Candidate> = Vec::new();
    for dir in dirs {
        let name = dir
            .file_name()
            .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
        let Some(text) = read_bounded(&dir.join("bottle.yml")) else {
            unreadable.push(Unreadable {
                name,
                error: copy::BOTTLE_YML_UNREADABLE.to_owned(),
            });
            continue;
        };
        let mut imported = match read_bottle(&text, &dir) {
            Ok(imported) => imported,
            Err(error) => {
                unreadable.push(Unreadable {
                    name,
                    error: error.to_string(),
                });
                continue;
            }
        };
        group_launchers(&mut imported.programs);
        // Two bottles can clean to one slug; the second must not vanish.
        let base = imported.bottle.slug.to_string();
        let mut n = 1;
        while candidates
            .iter()
            .any(|c| c.slug() == imported.bottle.slug.as_str())
        {
            n += 1;
            match BottleSlug::parse(&format!("{base}-{n}")) {
                Ok(slug) => imported.bottle.slug = slug,
                Err(_) => break,
            }
        }
        for program in &mut imported.programs {
            program.home = Home::Bottle(imported.bottle.slug.clone());
        }
        let runner = imported.runner_name.clone();
        let dxvk = imported.dxvk.clone().unwrap_or_default();
        let vkd3d = imported.vkd3d.clone().unwrap_or_default();
        let ids: Vec<&ProgramId> = imported.programs.iter().map(|p| &p.id).collect();
        let of_these = |art: &[(ProgramId, PathBuf)]| -> Vec<(ProgramId, PathBuf)> {
            art.iter()
                .filter(|(id, _)| ids.contains(&id))
                .cloned()
                .collect()
        };
        let (covers, icons) = (of_these(&covers), of_these(&icons));
        let exists = bottles_dir.join(imported.bottle.slug.as_str()).exists();
        candidates.push(Candidate {
            runner_dir: folder(root, "runners", &runner),
            dxvk_dir: folder(root, "dxvk", &dxvk),
            vkd3d_dir: folder(root, "vkd3d", &vkd3d),
            size: tree_size(&dir).unwrap_or(0),
            covers,
            icons,
            exists,
            imported,
            dir,
        });
    }
    Scan {
        candidates,
        unreadable,
    }
}

/// How a copy goes: by reflink only, or byte by byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Reflink,
    Real,
}

/// What stops an import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// The folders do not share extents: ask before copying for real.
    NeedsRealCopy(Ask),
    Cancelled,
    Other(String),
}

/// The question a copy without reflinks asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ask {
    pub name: String,
    pub size: u64,
    pub free: u64,
}

fn other(error: impl std::fmt::Display) -> Failure {
    Failure::Other(error.to_string())
}

fn copy_folder(
    src: &Path,
    dst: &Path,
    exclude: &[&str],
    name: &str,
    mode: Mode,
    progress: &mut dyn FnMut(u64),
    cancel: &CancellationToken,
) -> Result<(), Failure> {
    let result = match mode {
        Mode::Reflink => reflink_tree(src, dst, exclude).map(|_| ()),
        Mode::Real => real_tree(src, dst, exclude, progress, cancel).map(|_| ()),
    };
    result.map_err(|error| match error {
        CopyError::NotReflinkable { .. } => Failure::NeedsRealCopy(Ask {
            name: name.to_owned(),
            size: tree_size(src).unwrap_or(0),
            free: dst.parent().and_then(|p| free_space(p).ok()).unwrap_or(0),
        }),
        CopyError::Cancelled => Failure::Cancelled,
        other_error => other(other_error),
    })
}

fn cover_name(id: &ProgramId, from: &Path, icon: bool) -> Option<String> {
    let ext = from
        .extension()
        .and_then(|e| e.to_str())
        .filter(|e| !e.is_empty() && e.len() <= 5 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or("png");
    // A program id holds no `.`, so `<id>.icon` never names another's cover.
    let mark = if icon { ".icon" } else { "" };
    id.is_file_name().then(|| format!("{}{mark}.{ext}", id.0))
}

/// Bottles' override text and the home its folders are checked against.
#[derive(Clone, Copy)]
pub struct Override<'a> {
    pub text: Option<&'a str>,
    pub home: Option<&'a Path>,
}

/// Imports one bottle: the prefix, then (with `components`) its runner and
/// DXVK/VKD3D folders, then covers, then the manifest; the bottle appears
/// only when all is done. A failure removes everything it made.
///
/// # Errors
///
/// [`Failure`]: `NeedsRealCopy` when `mode` is `Reflink` and the folders
/// cannot share extents.
pub fn import_one(
    dirs: &Dirs,
    cand: &Candidate,
    components: bool,
    mode: Mode,
    bottles: Override<'_>,
    progress: &mut dyn FnMut(u64),
    cancel: &CancellationToken,
) -> Result<(), Failure> {
    let slug = cand.slug().to_owned();
    let dest = dirs.bottles.join(&slug);
    if dest.exists() {
        return Ok(());
    }
    fs::create_dir_all(&dirs.bottles).map_err(other)?;
    let stage = dirs.bottles.join(format!("{slug}.importing"));
    let _ = fs::remove_dir_all(&stage);
    fs::create_dir(&stage).map_err(other)?;
    let mut made: Vec<PathBuf> = Vec::new();
    let result = (|| {
        copy_folder(
            &cand.dir,
            &stage.join(super::state::PREFIX),
            &EXCLUDE,
            cand.name(),
            mode,
            progress,
            cancel,
        )?;
        if components {
            let wanted = [
                (&cand.runner_dir, dirs.runners.clone()),
                (&cand.dxvk_dir, dirs.components.join("dxvk")),
                (&cand.vkd3d_dir, dirs.components.join("vkd3d")),
            ];
            for (from, root) in wanted {
                let Some(from) = from else { continue };
                let Some(name) = from.file_name() else {
                    continue;
                };
                let to = root.join(name);
                if to.exists() {
                    continue;
                }
                fs::create_dir_all(&root).map_err(other)?;
                copy_folder(from, &to, &[], cand.name(), mode, progress, cancel)?;
                made.push(to.clone());
                fs::write(to.join(SOURCE_FILE), "Bottles\n").map_err(other)?;
            }
        }
        let mut file = BottleFile::new(cand.imported.bottle.clone());
        file.programs = cand.imported.programs.clone();
        bottles_override::apply(&mut file, bottles.text, bottles.home, &dirs.data());
        fs::create_dir_all(&dirs.art).map_err(other)?;
        let arts = cand.covers.iter().map(|art| (art, false));
        for ((id, from), icon) in arts.chain(cand.icons.iter().map(|art| (art, true))) {
            // Not through a link: a picture of Bottles' folder, never a file it points at.
            let small =
                fs::symlink_metadata(from).is_ok_and(|m| m.is_file() && m.len() <= MAX_COVER_BYTES);
            let Some(name) = cover_name(id, from, icon).filter(|_| small) else {
                continue;
            };
            let to = dirs.art.join(name);
            if fs::copy(from, &to).is_ok() {
                if let Some(program) = file.programs.iter_mut().find(|p| &p.id == id) {
                    let slot = if icon {
                        &mut program.icon
                    } else {
                        &mut program.cover
                    };
                    *slot = Some(to);
                }
            }
        }
        store::save(&stage.join(super::state::MANIFEST), &file).map_err(other)?;
        fs::rename(&stage, &dest).map_err(other)
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&stage);
        for dir in made {
            let _ = fs::remove_dir_all(dir);
        }
    }
    result
}

/// What the import worker tells the loop.
#[derive(Debug)]
pub enum Msg {
    Scanned(Scan),
    Ask(Ask),
    Progress(u64),
    Done(Result<usize, String>),
}

/// Imports `chosen` in order, skipping what exists. Stops at the first copy
/// that needs the person's word. Blocking: a worker runs it.
pub fn run(
    dirs: &Dirs,
    home: Option<&Path>,
    chosen: &[Candidate],
    components: bool,
    mode: Mode,
    cancel: &CancellationToken,
    post: &dyn Fn(Msg) -> bool,
) {
    let mut done = 0;
    let bottles_override = home.and_then(bottles_override::read);
    for cand in chosen {
        let mut seen = 0u64;
        let result = import_one(
            dirs,
            cand,
            components,
            mode,
            Override {
                text: bottles_override.as_deref(),
                home,
            },
            &mut |bytes| {
                if bytes > seen + (4 << 20) {
                    seen = bytes;
                    let _ = post(Msg::Progress(bytes));
                }
            },
            cancel,
        );
        match result {
            Ok(()) => done += 1,
            Err(Failure::NeedsRealCopy(ask)) => {
                let _ = post(Msg::Ask(ask));
                return;
            }
            Err(Failure::Cancelled) => {
                let _ = post(Msg::Done(Ok(done)));
                return;
            }
            Err(Failure::Other(text)) => {
                let _ = post(Msg::Done(Err(text)));
                return;
            }
        }
    }
    let _ = post(Msg::Done(Ok(done)));
}

/// The import page's state.
#[derive(Debug, Default)]
pub struct ImportState {
    pub candidates: Vec<Candidate>,
    pub unreadable: Vec<Unreadable>,
    pub chosen: Vec<bool>,
    pub components: bool,
    pub scanned: bool,
    pub running: bool,
    pub ask: Option<Ask>,
    pub progress: u64,
    pub cancel: Option<CancellationToken>,
}

impl ImportState {
    /// The candidates the person ticked that are not in Pirita yet.
    pub fn selection(&self) -> Vec<Candidate> {
        self.candidates
            .iter()
            .zip(&self.chosen)
            .filter(|(cand, on)| **on && !cand.exists)
            .map(|(cand, _)| cand.clone())
            .collect()
    }

    pub fn load(&mut self, candidates: Vec<Candidate>) {
        self.chosen = candidates.iter().map(|c| !c.exists).collect();
        self.candidates = candidates;
        self.components = true;
        self.scanned = true;
    }
}

pub fn pick_key(index: usize) -> Key {
    Key::indexed("pirita-import-pick", index as u64)
}

pub fn components_key() -> Key {
    Key::named("pirita-import-components")
}

pub fn start_key() -> Key {
    Key::named("pirita-import-start")
}

pub fn later_key() -> Key {
    Key::named("pirita-import-later")
}

pub fn copy_key() -> Key {
    Key::named("pirita-import-copy")
}

pub fn cancel_key() -> Key {
    Key::named("pirita-import-cancel")
}

fn note(prefix: &str, index: u64, title: &str, detail: &str, cx: &ViewCx<'_>) -> View {
    ui::middle(
        view::row(Key::indexed(&format!("{prefix}-row"), index))
            .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.sm)
            .gap(cx.theme.spacing.md)
            .child(
                view::icon(
                    Key::indexed(&format!("{prefix}-icon"), index),
                    "info",
                    icon::SM,
                )
                .tint(Role::TextLo),
            )
            .child(ui::title_over_detail(prefix, index, title, detail, cx)),
    )
}

/// The page: the bottles found, what comes with them, the notes and the buttons.
pub fn page(
    cx: &ViewCx<'_>,
    state: &ImportState,
    probe: Option<&Probe>,
    content_width: f32,
) -> View {
    let scale = &cx.theme.type_scale;
    let mut rows: Vec<View> = state
        .candidates
        .iter()
        .enumerate()
        .map(|(index, cand)| {
            let on = state.chosen.get(index).copied().unwrap_or(false);
            let detail = if cand.exists {
                copy::ALREADY_IMPORTED.to_owned()
            } else {
                copy::bottle_line(
                    cand.imported.programs.len(),
                    &cand.imported.bottle.base.runner.0,
                    cand.size,
                )
            };
            row(
                pick_key(index),
                vec![
                    ui::title_over_detail("pirita-import", index as u64, cand.name(), &detail, cx),
                    check_capsule_mark(
                        pick_key(index),
                        Key::indexed("pirita-import-check", index as u64),
                        on && !cand.exists,
                        !cand.exists,
                        cx,
                    ),
                ],
                if cand.exists {
                    RowState::Disabled
                } else {
                    RowState::Control
                },
                cx,
            )
        })
        .collect();
    for (index, bad) in state.unreadable.iter().enumerate() {
        rows.push(note(
            "pirita-import-bad",
            index as u64,
            &bad.name,
            &copy::unreadable_line(&bad.error),
            cx,
        ));
    }
    if state.candidates.is_empty() && state.unreadable.is_empty() && state.scanned {
        rows.push(
            ui::middle(
                view::row(Key::named("pirita-import-none"))
                    .height(cx.theme.metrics.window_row)
                    .padding_xy(cx.theme.spacing.sm, 0.0),
            )
            .child(ui::text(
                Key::named("pirita-import-none-text"),
                copy::IMPORT_NONE,
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )),
        );
    }
    let names: Vec<String> = state
        .candidates
        .iter()
        .filter(|c| !c.exists)
        .flat_map(|c| [&c.runner_dir, &c.dxvk_dir, &c.vkd3d_dir])
        .flatten()
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .collect();
    let mut found_rows = rows;
    if !names.is_empty() {
        found_rows.push(row(
            components_key(),
            vec![
                ui::title_over_detail(
                    "pirita-import-comp",
                    0,
                    copy::RUNNERS_AND_COMPONENTS,
                    &names.join(", "),
                    cx,
                ),
                check_capsule_mark(
                    components_key(),
                    Key::named("pirita-import-comp-check"),
                    state.components,
                    true,
                    cx,
                ),
            ],
            RowState::Control,
            cx,
        ));
    }
    let found_count = found_rows.len();
    let found = first_section(
        Key::named("pirita-import-found"),
        &copy::found_in_bottles(state.candidates.len()),
        card(Key::named("pirita-import-found-card"), found_rows, cx),
        cx,
    );
    let tools_line = match probe {
        Some(p) if !p.missing.is_empty() => copy::tools_line(&p.missing),
        Some(_) => copy::ALL_PRESENT.to_owned(),
        None => String::new(),
    };
    let notes = section(
        Key::named("pirita-import-notes-section"),
        copy::NOTES,
        card(
            Key::named("pirita-import-notes"),
            vec![
                note(
                    "pirita-import-btrfs",
                    0,
                    copy::BTRFS_NOTE,
                    copy::BOTTLES_UNTOUCHED,
                    cx,
                ),
                note(
                    "pirita-import-tools",
                    1,
                    copy::SYSTEM_TOOLS,
                    &tools_line,
                    cx,
                ),
            ],
            cx,
        ),
        cx,
    );
    let count = state.selection().len();
    let mut column = view::col(Key::named("pirita-import-actions")).gap(cx.theme.spacing.md);
    column.style.margin.top = taffy::LengthPercentageAuto::length(control::SECTION_GAP);
    if let Some(ask) = &state.ask {
        column = column.child(card(
            Key::named("pirita-import-ask"),
            vec![
                note(
                    "pirita-import-ask",
                    0,
                    copy::NO_REFLINK,
                    &copy::ask_line(&ask.name, ask.size, ask.free),
                    cx,
                ),
                view::row(Key::named("pirita-import-ask-buttons"))
                    .gap(cx.theme.spacing.sm)
                    .justify(Justify::End)
                    .padding_xy(cx.theme.spacing.sm, cx.theme.spacing.sm)
                    .child(button(
                        cancel_key(),
                        copy::CANCEL,
                        ButtonKind::Cancel,
                        true,
                        cx,
                    ))
                    .child(button(
                        copy_key(),
                        copy::REAL_COPY,
                        ButtonKind::Main,
                        true,
                        cx,
                    )),
            ],
            cx,
        ));
    } else if state.running {
        column = column.child(
            ui::text(
                Key::named("pirita-import-running"),
                &format!("{} · {}", copy::IMPORTING, copy::size_text(state.progress)),
                scale.row_secondary,
                Weight::Regular,
                Role::TextLo,
            )
            .padding_xy(cx.theme.spacing.sm, 0.0),
        );
        column = column.child(button(
            cancel_key(),
            copy::CANCEL,
            ButtonKind::Cancel,
            true,
            cx,
        ));
    } else {
        column = column.child(
            view::row(Key::named("pirita-import-buttons"))
                .gap(cx.theme.spacing.sm)
                .justify(Justify::End)
                .child(button(
                    later_key(),
                    copy::NOT_NOW,
                    ButtonKind::Cancel,
                    true,
                    cx,
                ))
                .child(button(
                    start_key(),
                    &copy::import_n(count),
                    ButtonKind::Main,
                    count > 0,
                    cx,
                )),
        );
    }
    celestina_app::page::cards(
        "pirita-import",
        content_width,
        vec![(found, found_count), (notes, 2), (column, 1)],
    )
}

impl Pirita {
    /// Reads Bottles' folder on a worker.
    pub(super) fn import_scan(&mut self) {
        let (Some(dirs), Some(root)) = (
            self.dirs.clone(),
            self.probe.as_ref().and_then(|p| p.bottles_root.clone()),
        ) else {
            self.import.scanned = true;
            return;
        };
        self.import.scanned = false;
        self.spawn("pirita-import-scan", move |post| {
            let _ = post(Message::Import(Msg::Scanned(scan(&root, &dirs.bottles))));
        });
    }

    fn import_start(&mut self, mode: Mode) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        let chosen = self.import.selection();
        if chosen.is_empty() {
            return;
        }
        let cancel = CancellationToken::new();
        self.import.cancel = Some(cancel.clone());
        self.import.running = true;
        self.import.ask = None;
        self.import.progress = 0;
        let components = self.import.components;
        let home = self.home.clone();
        self.spawn("pirita-import", move |post| {
            run(
                &dirs,
                home.as_deref(),
                &chosen,
                components,
                mode,
                &cancel,
                &|m| post(Message::Import(m)),
            );
        });
    }

    /// A click on the import page; whether `key` was one of its keys.
    pub(super) fn import_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        if key == later_key() {
            self.go(Page::Library, cx);
        } else if key == start_key() {
            self.import_start(Mode::Reflink);
        } else if key == copy_key() {
            self.import_start(Mode::Real);
        } else if key == cancel_key() {
            match self.import.cancel.take() {
                Some(cancel) if self.import.running => cancel.cancel(),
                _ => {}
            }
            self.import.ask = None;
            self.import.running = false;
        } else if key == components_key() {
            self.import.components = !self.import.components;
        } else if let Some(index) = (0..self.import.candidates.len()).find(|i| pick_key(*i) == key)
        {
            if let Some(on) = self.import.chosen.get_mut(index) {
                *on = !*on;
            }
        } else {
            return false;
        }
        true
    }

    pub(super) fn import_message(&mut self, msg: Msg, cx: &mut AppCx<'_>) {
        match msg {
            Msg::Scanned(scan) => {
                self.import.unreadable = scan.unreadable;
                self.import.load(scan.candidates);
            }
            Msg::Ask(ask) => {
                self.import.running = false;
                self.import.ask = Some(ask);
            }
            Msg::Progress(bytes) => self.import.progress = bytes,
            Msg::Done(result) => {
                self.import.running = false;
                self.import.cancel = None;
                match result {
                    Ok(count) => {
                        if count > 0 {
                            Self::notice(cx, copy::NOTICE_IMPORT_DONE, false);
                            self.reload();
                            self.read_runners();
                            self.go(Page::Library, cx);
                        }
                        self.import_scan();
                    }
                    Err(_) => Self::notice(cx, copy::NOTICE_IMPORT_FAILED, true),
                }
            }
        }
    }
}
