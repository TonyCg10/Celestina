//! Importing Bottles' bottles: finding them, copying each prefix (by reflink,
//! or for real after the person agrees), their runner and DXVK/VKD3D folders
//! and covers. The page that asks is `pirita`'s.

use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use celestina_core::CancellationToken;
use pirita_core::{
    import::{read_bottle, read_library, read_library_icons, ImportedBottle, MAX_YAML_BYTES},
    store, BottleFile, BottleSlug, Home, ProgramId,
};

use crate::{
    bottles_override,
    copy::{free_space, real_tree, reflink_tree, tree_size, CopyError},
    manage::{MANIFEST, PREFIX},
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
    /// `None`: its `bottle.yml` could not be read at all.
    pub error: Option<String>,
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
            unreadable.push(Unreadable { name, error: None });
            continue;
        };
        let mut imported = match read_bottle(&text, &dir) {
            Ok(imported) => imported,
            Err(error) => {
                unreadable.push(Unreadable {
                    name,
                    error: Some(error.to_string()),
                });
                continue;
            }
        };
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
            &stage.join(PREFIX),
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
        store::save(&stage.join(MANIFEST), &file).map_err(other)?;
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
