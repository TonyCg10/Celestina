//! What the window knows: bottles and loose programs read from disk, play
//! activity, runners, the edits a program page makes and the move of a
//! program into its own prefix. Pure but for the loads and `make_loose`.

use crate::run::state::Failure;
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use celestina_core::CancellationToken;
use pirita_core::{
    catalogue::{Family, Runner, RunnerSource},
    launch::{RunnerLayout, RUNNER_LIB_DIRS},
    resolve, store, BaseSettings, Bottle, BottleFile, BottleSlug, Effective, Field, Folder, Home,
    Program, ProgramId, ProgramSettings, RunnerId, Setting, StoreError, Sync, Version,
};

use crate::copy;
use pirita_io::{
    bottles_override,
    copy::{clone_tree, CopyError},
    paths::Dirs,
};

/// Folders read from each of the two roots; the rest are ignored.
pub const MAX_ENTRIES: usize = 256;
pub use pirita_io::manage::{MANIFEST, PREFIX};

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

/// What the watcher's ledger says of one program: its play time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PlayTotals {
    pub total_secs: u64,
    pub today_secs: u64,
    /// The end of the last session, in seconds since the Unix epoch.
    pub last_unix: Option<u64>,
}

/// Whether a program's game is on screen or frozen by the console pause.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
    Running,
    Paused,
}

/// Play totals from `sessions.tsv` and the processes found by the scan.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    totals: BTreeMap<ProgramId, PlayTotals>,
    live: BTreeMap<ProgramId, Live>,
    /// Programs whose sandbox did not start; kept until a retry or a start.
    failures: BTreeMap<ProgramId, Failure>,
}

impl Activity {
    pub fn new(
        totals: BTreeMap<ProgramId, PlayTotals>,
        live: BTreeMap<ProgramId, Live>,
    ) -> Activity {
        Activity {
            totals,
            live,
            failures: BTreeMap::new(),
        }
    }

    pub fn with_failures(mut self, failures: BTreeMap<ProgramId, Failure>) -> Activity {
        self.failures = failures;
        self
    }

    /// Keeps the failures `old` showed: a failure file is read only once. A
    /// program that runs again has none.
    pub fn carry_failures(&mut self, old: &Activity) {
        for (id, failure) in &old.failures {
            self.failures.entry(id.clone()).or_insert(*failure);
        }
        let live = &self.live;
        self.failures.retain(|id, _| !live.contains_key(id));
    }

    pub fn failure_of(&self, id: &ProgramId) -> Option<Failure> {
        self.failures.get(id).copied()
    }

    pub fn set_failure(&mut self, id: &ProgramId, failure: Failure) {
        self.failures.insert(id.clone(), failure);
    }

    pub fn clear_failure(&mut self, id: &ProgramId) {
        self.failures.remove(id);
    }

    pub fn totals_of(&self, id: &ProgramId) -> PlayTotals {
        self.totals.get(id).copied().unwrap_or_default()
    }

    pub fn live_of(&self, id: &ProgramId) -> Option<Live> {
        self.live.get(id).copied()
    }

    pub fn any_live(&self) -> bool {
        !self.live.is_empty()
    }
}

/// Where the window gets its [`Activity`]: the watcher's ledger and the scan
/// for running games. Read on a worker.
pub trait ActivitySource: Send + std::marker::Sync {
    fn read(&self) -> Activity;
}

/// A source with nothing played and nothing running.
#[derive(Clone, Copy, Debug, Default)]
pub struct NoActivity;

impl ActivitySource for NoActivity {
    fn read(&self) -> Activity {
        Activity::default()
    }
}

/// The badge on a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Badge {
    Paused,
    Running,
    /// Its sandbox did not start.
    Failed,
}

/// What a tile or row says of a program besides its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub badge: Option<Badge>,
    /// `"41 h · hoy"`, `"64 h · ahora"` or `"sin jugar"`.
    pub subtitle: String,
}

/// The seconds in a day: the unit `days_ago` counts.
const DAY: u64 = 86_400;

/// When `last` was, as a person says it, `now` being seconds since the epoch.
pub fn when(now: u64, last: Option<u64>) -> Option<String> {
    last.map(|last| copy::days_ago(now.saturating_sub(last) / DAY))
}

/// The badge and subtitle of `id` from the ledger's totals and the scan.
pub fn card_state(activity: &Activity, id: &ProgramId, now: u64) -> Card {
    let totals = activity.totals_of(id);
    let live = activity.live_of(id);
    let badge = live
        .map(|live| match live {
            Live::Running => Badge::Running,
            Live::Paused => Badge::Paused,
        })
        .or_else(|| activity.failure_of(id).map(|_| Badge::Failed));
    let subtitle = if totals.total_secs == 0 && live.is_none() {
        copy::NEVER_PLAYED.to_owned()
    } else {
        let played = copy::duration_short(totals.total_secs);
        let when = match live {
            Some(Live::Running) => copy::NOW.to_owned(),
            Some(Live::Paused) => copy::days_ago(0),
            None => when(now, totals.last_unix).unwrap_or_else(|| copy::days_ago(0)),
        };
        format!("{played} · {when}")
    };
    Card { badge, subtitle }
}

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
    FrameLimit(u16),
    /// 0–20, the program's or the bottle's own FSR sharpness.
    FsrSharpness(u8),
    Sync(Sync),
    Gamescope(bool),
    Exe(PathBuf),
    Args(String),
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
    Cover(Option<PathBuf>, pirita_core::CoverOrigin),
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
        Edit::FrameLimit(limit) => own.frame_rate_limit = Setting::Own(limit),
        Edit::Sync(sync) => own.sync = Setting::Own(sync),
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
        Edit::Dxvk(version) => own.dxvk = Setting::Own(version),
        Edit::Vkd3d(version) => own.vkd3d = Setting::Own(version),
        Edit::VirtualDesktop(on) => {
            own.virtual_desktop = Setting::Own(on.then(|| {
                base.virtual_desktop
                    .unwrap_or(crate::app::program::DEFAULT_VIRTUAL_DESKTOP)
            }));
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
                file.bottle.dependencies.push(pirita_core::Dependency {
                    name: verb,
                    source: pirita_core::DependencySource::Winetricks,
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
        Edit::FrameLimit(limit) => base.frame_rate_limit = limit,
        Edit::FsrSharpness(value) => base.fsr_sharpness = value,
        Edit::Sync(sync) => base.sync = sync,
        Edit::Gamescope(on) => base.gamescope.on = on,
        Edit::Dxvk(version) => base.dxvk = version,
        Edit::Vkd3d(version) => base.vkd3d = version,
        Edit::VirtualDesktop(on) => {
            base.virtual_desktop = on.then(|| {
                base.virtual_desktop
                    .unwrap_or(crate::app::program::DEFAULT_VIRTUAL_DESKTOP)
            });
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
        Edit::Reset(_) | Edit::Exe(_) | Edit::Args(_) | Edit::BackToIsolated | Edit::Cover(..) => {}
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

/// The real source: the session ledger and the marks live watchers leave in
/// `$XDG_RUNTIME_DIR/pirita/live/`. Read on a worker.
#[derive(Clone, Debug)]
pub struct RunActivity {
    pub sessions: PathBuf,
    pub runtime_dir: Option<PathBuf>,
}

impl ActivitySource for RunActivity {
    fn read(&self) -> Activity {
        let now = pirita_io::watch::session::unix_now();
        let day = crate::run::centre::day_start(now);
        let totals = pirita_io::watch::session::totals(&self.sessions, day)
            .unwrap_or_default()
            .into_iter()
            .map(|(id, sums)| {
                let totals = PlayTotals {
                    total_secs: sums.total,
                    today_secs: sums.today,
                    last_unix: Some(sums.last).filter(|last| *last > 0),
                };
                (id, totals)
            })
            .collect();
        let live = self
            .runtime_dir
            .as_deref()
            .map(|runtime| crate::run::state::read_all(runtime, Path::new("/proc")))
            .unwrap_or_default()
            .into_iter()
            .map(|(id, state)| {
                let live = match state {
                    crate::run::state::LiveState::Running => Live::Running,
                    crate::run::state::LiveState::Paused { .. } => Live::Paused,
                };
                (id, live)
            })
            .collect();
        let failures = self
            .runtime_dir
            .as_deref()
            .map(crate::run::state::take_failures)
            .unwrap_or_default();
        Activity::new(totals, live).with_failures(failures)
    }
}
