//! What is on disk for the library: bottles and loose programs (`Library`),
//! installed runners (`RunnerInfo`) and the move of a program into its own prefix.

use std::{
    fs,
    path::{Path, PathBuf},
};

use celestina_core::CancellationToken;
use pirita_core::{
    catalogue::{Family, Runner, RunnerSource},
    launch::{RunnerLayout, RUNNER_LIB_DIRS},
    resolve, store, BaseSettings, Bottle, BottleFile, BottleSlug, Effective, Home, ListSection,
    Program, ProgramId, ProgramSettings, RunnerId, StoreError,
};

use crate::{
    bottles_override,
    copy::{clone_tree, CopyError},
    manage::{MANIFEST, PREFIX},
    paths::Dirs,
};

/// Folders read from each of the two roots; the rest are ignored.
pub const MAX_ENTRIES: usize = 256;

/// A bottle's or a loose program's folder and its manifest.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub dir: PathBuf,
    pub file: BottleFile,
}

impl Entry {
    pub fn prefix(&self) -> PathBuf {
        self.dir.join(PREFIX)
    }

    pub fn manifest(&self) -> PathBuf {
        self.dir.join(MANIFEST)
    }

    pub fn is_loose(&self) -> bool {
        self.file.loose
    }

    /// A native Linux program's folder: no prefix and no runner.
    pub fn is_native(&self) -> bool {
        self.is_loose() && self.file.programs.iter().any(|p| p.native)
    }

    pub fn name(&self) -> &str {
        &self.file.bottle.name
    }

    pub fn program(&self, id: &ProgramId) -> Option<&Program> {
        self.file.programs.iter().find(|p| &p.id == id)
    }
}

/// A program with the entry that holds it.
#[derive(Clone, Copy, Debug)]
pub struct ProgramRef<'a> {
    pub entry: &'a Entry,
    pub program: &'a Program,
}

impl ProgramRef<'_> {
    pub fn effective(&self) -> Effective {
        resolve(&self.entry.file.bottle.base, &self.program.settings)
    }
}

/// Everything on disk the library shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Library {
    pub entries: Vec<Entry>,
}

impl Library {
    /// The entries with a prefix, which a runner or a component can serve.
    pub fn wine_entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|entry| !entry.is_native())
    }

    /// Reads every `pirita.toml` under the bottles and loose roots. A folder
    /// that cannot be read is named in the second value and left out.
    pub fn load(dirs: &Dirs) -> (Library, Vec<String>) {
        let home = std::env::var_os("HOME").map(PathBuf::from);
        Self::load_with_home(dirs, home.as_deref())
    }

    /// As [`Library::load`]; a manifest without isolation keys gets them, with
    /// folders from Bottles' override under `home`, and is saved once.
    pub fn load_with_home(dirs: &Dirs, home: Option<&Path>) -> (Library, Vec<String>) {
        let mut override_text: Option<Option<String>> = None;
        let mut entries = Vec::new();
        let mut problems = Vec::new();
        for root in [&dirs.bottles, &dirs.loose] {
            let mut folders: Vec<PathBuf> = fs::read_dir(root)
                .map(|read| {
                    read.flatten()
                        .map(|entry| entry.path())
                        .filter(|path| path.join(MANIFEST).is_file())
                        .collect()
                })
                .unwrap_or_default();
            folders.sort();
            folders.truncate(MAX_ENTRIES);
            for dir in folders {
                match store::load(&dir.join(MANIFEST)) {
                    Ok(mut file) => {
                        // Without a home the folders cannot be checked: the
                        // watcher migrates the file when it runs.
                        if let (true, Some(home)) = (file.isolation_unset, home) {
                            let text =
                                override_text.get_or_insert_with(|| bottles_override::read(home));
                            bottles_override::migrate(
                                &dir.join(MANIFEST),
                                &mut file,
                                text.as_deref(),
                                home,
                                &dirs.data(),
                            );
                        }
                        entries.push(Entry { dir, file });
                    }
                    Err(error) => problems.push(error.to_string()),
                }
            }
        }
        (Library { entries }, problems)
    }

    /// The bottles, by name.
    pub fn bottles(&self) -> Vec<&Entry> {
        let mut bottles: Vec<&Entry> = self.entries.iter().filter(|e| !e.is_loose()).collect();
        bottles.sort_by_key(|e| e.name().to_lowercase());
        bottles
    }

    pub fn bottle(&self, slug: &BottleSlug) -> Option<&Entry> {
        self.entries
            .iter()
            .find(|e| !e.is_loose() && &e.file.bottle.slug == slug)
    }

    pub fn programs(&self) -> Vec<ProgramRef<'_>> {
        self.entries
            .iter()
            .flat_map(|entry| {
                entry
                    .file
                    .programs
                    .iter()
                    .map(move |program| ProgramRef { entry, program })
            })
            .collect()
    }

    pub fn loose_programs(&self) -> Vec<ProgramRef<'_>> {
        self.programs()
            .into_iter()
            .filter(|p| p.entry.is_loose())
            .collect()
    }

    pub fn programs_of(&self, slug: &BottleSlug) -> Vec<ProgramRef<'_>> {
        self.bottle(slug).map_or_else(Vec::new, |entry| {
            entry
                .file
                .programs
                .iter()
                .map(|program| ProgramRef { entry, program })
                .collect()
        })
    }

    pub fn program(&self, id: &ProgramId) -> Option<ProgramRef<'_>> {
        self.programs().into_iter().find(|p| &p.program.id == id)
    }

    pub fn entry_mut(&mut self, dir: &Path) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.dir == dir)
    }
}

/// A runner the person can choose, with what a launch needs of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunnerInfo {
    pub id: RunnerId,
    pub wine: PathBuf,
    pub family: Family,
    pub dir: PathBuf,
    pub source: RunnerSource,
    pub tag: Option<String>,
}

impl From<&Runner> for RunnerInfo {
    fn from(runner: &Runner) -> Self {
        RunnerInfo {
            id: runner.id.clone(),
            wine: runner.wine.clone(),
            family: runner.family,
            dir: runner.dir.clone(),
            source: runner.source,
            tag: runner.tag.clone(),
        }
    }
}

impl RunnerInfo {
    /// The catalogue's view of this runner.
    pub fn as_runner(&self) -> Runner {
        Runner {
            id: self.id.clone(),
            family: self.family,
            dir: self.dir.clone(),
            wine: self.wine.clone(),
            source: self.source,
            tag: self.tag.clone(),
        }
    }
}

/// Where a runner's `wine` and libraries are, read from its `wine` path
/// (`<dist>/bin/wine`).
pub fn runner_layout(runner: &RunnerInfo) -> RunnerLayout {
    let dist = runner
        .wine
        .parent()
        .and_then(Path::parent)
        .map_or_else(PathBuf::new, Path::to_path_buf);
    let bin = dist.join("bin");
    RunnerLayout {
        is_proton: runner.family == Family::Proton,
        wine: runner.wine.clone(),
        wineserver: bin.join("wineserver"),
        lib_dirs: RUNNER_LIB_DIRS
            .iter()
            .map(|name| dist.join(name))
            .filter(|path| path.is_dir())
            .collect(),
        dist,
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StateError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Copy(#[from] CopyError),
    #[error("{path}: {source}")]
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("cannot make the prefix: {0}")]
    Prefix(String),
    #[error("program {0:?} is not in its bottle")]
    NoProgram(String),
}

/// `root/base`, or `root/base-2`, `-3`… when taken.
pub fn unique_dir(root: &Path, base: &str) -> PathBuf {
    let first = root.join(base);
    if fs::symlink_metadata(&first).is_err() {
        return first;
    }
    (2u32..)
        .map(|n| root.join(format!("{base}-{n}")))
        .find(|path| fs::symlink_metadata(path).is_err())
        .unwrap_or(first)
}

/// The manifest of a program that leaves its bottle: its own prefix and
/// settings, every value set to what the program had.
pub fn loose_file(source: &BottleFile, program: &Program, runner: &RunnerId) -> BottleFile {
    let mut base: BaseSettings = resolve(&source.bottle.base, &program.settings);
    base.runner = runner.clone();
    let mut moved = program.clone();
    moved.home = Home::Loose;
    // Its own list is now another one, where nobody hid it.
    moved.hidden_in.remove(&ListSection::Own);
    moved.settings = ProgramSettings::default();
    let mut bottle = Bottle::new(&program.name);
    bottle.base = base;
    bottle.windows = source.bottle.windows.clone();
    bottle.dependencies = source.bottle.dependencies.clone();
    bottle.last_wine = source.bottle.last_wine.clone();
    bottle.applied_registry = source.bottle.applied_registry.clone();
    let mut file = BottleFile::new(bottle);
    file.loose = true;
    file.programs = vec![moved];
    file
}

/// Where a program made loose went.
#[derive(Clone, Debug, PartialEq)]
pub struct MadeLoose {
    pub dir: PathBuf,
    /// The bottle's manifest after the program left it.
    pub source: Entry,
}

/// Copies the prefix of `source` into a new folder under `dirs.loose`, writes
/// the program's own manifest there, and only then takes the program out of
/// the bottle's manifest. A failed copy leaves the new folder removed and the
/// bottle untouched.
///
/// # Errors
///
/// [`StateError`] for a program that is not in the bottle, a copy that
/// fails or cannot be cancelled in time, or a manifest that cannot be saved.
pub fn make_loose(
    dirs: &Dirs,
    source: &Entry,
    id: &ProgramId,
    runner: &RunnerId,
    cancel: &CancellationToken,
) -> Result<MadeLoose, StateError> {
    let program = source
        .program(id)
        .ok_or_else(|| StateError::NoProgram(id.0.clone()))?;
    let file = loose_file(&source.file, program, runner);
    let slug = BottleSlug::from_name(&program.name);
    fs::create_dir_all(&dirs.loose).map_err(io_at(&dirs.loose))?;
    let dir = unique_dir(&dirs.loose, slug.as_str());
    fs::create_dir(&dir).map_err(io_at(&dir))?;
    let copied = clone_tree(&source.prefix(), &dir.join(PREFIX), cancel)
        .map_err(StateError::from)
        .and_then(|()| store::save(&dir.join(MANIFEST), &file).map_err(StateError::from));
    if let Err(error) = copied {
        let _ = fs::remove_dir_all(&dir);
        return Err(error);
    }
    // The copy took minutes: edit what is on disk now, not the copy held in memory.
    let left = remove_from_manifest(source, id);
    match left {
        Ok(left) => Ok(MadeLoose { dir, source: left }),
        Err(error) => {
            let _ = fs::remove_dir_all(&dir);
            Err(error)
        }
    }
}

fn remove_from_manifest(source: &Entry, id: &ProgramId) -> Result<Entry, StateError> {
    let mut file = store::load(&source.manifest())?;
    file.programs.retain(|p| &p.id != id);
    store::save(&source.manifest(), &file)?;
    Ok(Entry {
        dir: source.dir.clone(),
        file,
    })
}

/// `file` with the two fields only the run watcher writes taken from the
/// manifest on disk, so a window save never undoes a launch's marks.
pub fn keep_run_marks(path: &Path, mut file: BottleFile) -> BottleFile {
    if let Ok(disk) = store::load(path) {
        file.bottle.last_wine = disk.bottle.last_wine;
        file.bottle.applied_registry = disk.bottle.applied_registry;
    }
    file
}

fn io_at(path: &Path) -> impl FnOnce(std::io::Error) -> StateError + '_ {
    move |source| StateError::Io {
        path: path.to_owned(),
        source,
    }
}
