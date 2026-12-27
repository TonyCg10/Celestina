//! Environment management: make, duplicate and delete a bottle's folder, and
//! retire a loose program's. Every function blocks; call it from a worker.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use celestina_core::CancellationToken;
use pirita_core::launch::RunnerLayout;
use pirita_core::{store, Bottle, BottleFile, BottleSlug, Home, ProgramId, RunnerId};

use super::bottles_sync::wine_running;
use super::copy::{clone_tree, CopyError};
use super::paths::Dirs;
use super::prefix::{self, PrefixError};
use super::sandbox::{Sandbox, SandboxError};

/// The manifest of a bottle or loose folder.
pub const MANIFEST: &str = "pirita.toml";
/// The Wine prefix inside it.
pub const PREFIX: &str = "prefix";
/// What a loose folder's manifest becomes when its program is removed: the
/// library no longer reads it, and the files stay.
pub const RETIRED: &str = "pirita.toml.quitado";

#[derive(Debug, thiserror::Error)]
pub enum ManageError {
    #[error("{path} is not a folder of Pirita's")]
    Outside { path: PathBuf },
    /// One of its programs is running or paused.
    #[error("{0:?} is running")]
    Running(ProgramId),
    /// A process still uses its prefix, with or without a watcher.
    #[error("Wine is running in this prefix")]
    WineRunning,
    #[error(transparent)]
    Store(#[from] store::StoreError),
    #[error(transparent)]
    Copy(#[from] CopyError),
    #[error(transparent)]
    Prefix(#[from] PrefixError),
    #[error(transparent)]
    Sandbox(#[from] SandboxError),
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> ManageError + '_ {
    move |source| ManageError::Io {
        path: path.to_owned(),
        source,
    }
}

/// A slug and folder no bottle has: `name`'s slug, then `-2`, `-3`…
fn free_folder(dirs: &Dirs, name: &str) -> (BottleSlug, PathBuf) {
    let mut taken = BTreeSet::new();
    for entry in fs::read_dir(&dirs.bottles).into_iter().flatten().flatten() {
        if let Ok(file) = store::load(&entry.path().join(MANIFEST)) {
            taken.insert(file.bottle.slug.as_str().to_owned());
        }
        taken.insert(entry.file_name().to_string_lossy().into_owned());
    }
    let base = BottleSlug::from_name(name);
    let slug = std::iter::once(base.clone())
        .chain((2u32..).map(|n| BottleSlug::from_name(&format!("{}-{n}", base.as_str()))))
        .find(|slug| !taken.contains(slug.as_str()))
        .unwrap_or(base);
    let dir = dirs.bottles.join(slug.as_str());
    (slug, dir)
}

/// Makes the folder of a new bottle and hands it to `fill`; a failure removes it.
fn new_folder(
    dirs: &Dirs,
    name: &str,
    fill: impl FnOnce(&BottleSlug, &Path) -> Result<(), ManageError>,
) -> Result<PathBuf, ManageError> {
    fs::create_dir_all(&dirs.bottles).map_err(io_error(&dirs.bottles))?;
    let (slug, dir) = free_folder(dirs, name);
    // Not `create_dir_all`: a folder someone else made is never filled or removed.
    fs::create_dir(&dir).map_err(io_error(&dir))?;
    if let Err(error) = fill(&slug, &dir) {
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    Ok(dir)
}

/// Creates the bottle `name` with a fresh prefix made by `runner`.
/// `sandbox_for` builds the sandbox once the prefix's path is known.
///
/// # Errors
///
/// [`ManageError`]; nothing stays on disk.
pub fn create(
    dirs: &Dirs,
    name: &str,
    runner: &RunnerId,
    layout: &RunnerLayout,
    host_env: &[(String, String)],
    sandbox_for: impl FnOnce(&Path) -> Result<Sandbox, SandboxError>,
) -> Result<PathBuf, ManageError> {
    new_folder(dirs, name, |slug, dir| {
        let prefix_dir = dir.join(PREFIX);
        let sandbox = sandbox_for(&prefix_dir)?;
        prefix::create(&sandbox, layout, host_env, &prefix_dir)?;
        let mut bottle = Bottle::new(name);
        bottle.slug = slug.clone();
        bottle.base.runner = runner.clone();
        store::save(&dir.join(MANIFEST), &BottleFile::new(bottle))?;
        Ok(())
    })
}

/// `dir` must be a real folder directly inside one of `roots`.
fn own_folder(roots: &[&Path], dir: &Path) -> Result<(), ManageError> {
    let inside = dir.file_name().is_some()
        && dir.parent().is_some_and(|parent| roots.contains(&parent))
        && fs::symlink_metadata(dir).is_ok_and(|data| data.is_dir());
    if inside {
        Ok(())
    } else {
        Err(ManageError::Outside {
            path: dir.to_owned(),
        })
    }
}

/// Neither the watcher's marks (`live`) nor a process of the prefix of `dir`
/// may show it in use: a game can outlive its watcher.
fn not_running(dir: &Path, file: &BottleFile, live: &[ProgramId]) -> Result<(), ManageError> {
    if let Some(program) = file.programs.iter().find(|p| live.contains(&p.id)) {
        return Err(ManageError::Running(program.id.clone()));
    }
    if wine_running(Path::new("/proc"), &dir.join(PREFIX)) {
        return Err(ManageError::WineRunning);
    }
    Ok(())
}

/// Copies the bottle in `dir` as `name`: the prefix by reflink (else for real)
/// and its programs with new ids, their paths moved to the copy.
///
/// # Errors
///
/// [`ManageError`]; nothing stays on disk.
pub fn duplicate(
    dirs: &Dirs,
    dir: &Path,
    name: &str,
    live: &[ProgramId],
    new_id: &mut dyn FnMut() -> ProgramId,
    cancel: &CancellationToken,
) -> Result<PathBuf, ManageError> {
    own_folder(&[&dirs.bottles], dir)?;
    let mut file = store::load(&dir.join(MANIFEST))?;
    not_running(dir, &file, live)?;
    new_folder(dirs, name, |slug, to| {
        let from_prefix = dir.join(PREFIX);
        if from_prefix.is_dir() {
            clone_tree(&from_prefix, &to.join(PREFIX), cancel)?;
        }
        let moved = |path: &Path| {
            path.strip_prefix(dir)
                .map_or_else(|_| path.to_owned(), |rest| to.join(rest))
        };
        file.bottle.name = name.to_owned();
        file.bottle.slug = slug.clone();
        for program in &mut file.programs {
            program.id = new_id();
            program.home = Home::Bottle(slug.clone());
            program.exe = moved(&program.exe);
            program.cwd = program.cwd.as_deref().map(moved);
            program.icon = program.icon.as_deref().map(moved);
            program.cover = program.cover.as_deref().map(moved);
        }
        store::save(&to.join(MANIFEST), &file)?;
        Ok(())
    })
}

/// Deletes the bottle or loose folder `dir` with everything in it. Links
/// inside are removed as links.
///
/// # Errors
///
/// [`ManageError::Outside`], [`ManageError::Running`] or the delete's error.
pub fn delete(dirs: &Dirs, dir: &Path, live: &[ProgramId]) -> Result<(), ManageError> {
    own_folder(&[&dirs.bottles, &dirs.loose], dir)?;
    not_running(dir, &store::load(&dir.join(MANIFEST))?, live)?;
    fs::remove_dir_all(dir).map_err(io_error(dir))
}

/// Takes a loose program out of the library; its folder and files stay.
///
/// # Errors
///
/// As [`delete`].
pub fn retire(dirs: &Dirs, dir: &Path, live: &[ProgramId]) -> Result<(), ManageError> {
    own_folder(&[&dirs.loose], dir)?;
    let manifest = dir.join(MANIFEST);
    not_running(dir, &store::load(&manifest)?, live)?;
    fs::rename(&manifest, dir.join(RETIRED)).map_err(io_error(&manifest))
}
