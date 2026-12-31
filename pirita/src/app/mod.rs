//! Pirita's window: the library, a program's page, a bottle's page, the
//! dependencies and add-program modals, on `celestina-app`. State changes are
//! pure functions of [`state`], [`program`], [`deps`] and [`add`]; this file
//! wires them to the window and to workers.

pub mod add;
pub mod bottle;
mod bring;
pub mod components;
pub(crate) mod console_mode;
pub mod cover_dialog;
pub mod cover_host;
pub mod deps;
mod dropping;
mod entries_dialog;
mod environments;
pub mod first_start;
pub mod folders;
pub mod import;
mod jobs;
pub mod library;
pub mod nav;
pub mod origin;
pub mod program;
pub mod runners;
mod screens;
pub mod state;
mod tray;
pub mod ui;

pub use pirita_console::covers;

pub use tray::hide_key;

/// The key prefix of the "Cerrar el juego" question.
const CLOSE_PREFIX: &str = "pirita-close-game";

/// The most pages Back remembers.
const HISTORY_CAP: usize = 32;
/// How often, and how many times, the window rereads the activity after
/// starting a watcher: long enough for `bwrap`'s start watch and the D-Bus
/// proxy's wait.
const START_READ_EVERY: Duration = Duration::from_millis(500);
const START_READS: usize = 12;
/// The most reads spent on a game that is still opening: ten minutes.
const OPENING_READS: usize = 1200;

#[cfg(test)]
mod tests;

use pirita_core::{
    apply_bottle_edit, apply_edit, program_name, BottleEdit, DropPlace, DropQueue, Edit,
    ScriptMoment, Table,
};
use std::{
    collections::BTreeSet,
    ffi::OsString,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{mpsc, Arc},
    thread,
    time::Duration,
};

use celestina_app::{
    controls::{button_with_icon, segment_key, text_field, tool_button, ButtonKind, Label},
    worker::Posts,
    App, AppCx, FileFilter, MenuIcon, MenuItem, MenuItemKind, Notice, NoticeKind, ScrollState,
    Shortcut, TickCx, UiEvent, View, ViewCx, WindowOptions,
};
use celestina_app_pieces as pieces;
use celestina_core::CancellationToken;
use celestina_paint::IconThemes;
use celestina_ui::{view, Align, Justify, Key, PointerButton, PointerPhase};
use pirita_core::{
    catalogue, launch::prefix_env, store, BaseSettings, BottleFile, BottleSlug, Field, Home,
    ListSection, ProgramId, ProgramSettings, RunnerId, Setting, WineVersion,
};

use self::{
    add::{Candidate, Choice, Dest},
    bottle::{BottleData, InstallProgress},
    deps::DepsModal,
    library::{Filter, GridData, Scope, SEARCH_FIELD},
    nav::Page,
    program::{ComponentChoice, Control, Downgrade, More, PageData, RowId, RunnerChoice, Section},
    state::{Activity, ActivitySource, NoActivity},
};
use crate::copy;
use pirita_io::native::{self, FileKind};
use pirita_io::watch::place::{self, Screen};
use pirita_io::{
    controller, manage,
    paths::Dirs,
    prefix_tool::{self, Tool},
    sandbox, tools, wine, winetricks,
};

pub const SHORTCUT_ADD: u16 = 1;
pub const SHORTCUT_SEARCH: u16 = 2;
pub const SHORTCUT_BACK: u16 = 3;
/// The Menu key, console mode's "Opciones".
pub const SHORTCUT_MENU: u16 = 4;
/// F2 on a program's page.
pub const SHORTCUT_RENAME: u16 = 5;
/// Shift+F10, the focused program's menu, as the Menu key.
pub const SHORTCUT_CONTEXT: u16 = 6;
const KEY_F2: u32 = 0xffbf;
const KEY_N: u32 = 'n' as u32;
const KEY_F: u32 = 'f' as u32;
const KEY_LEFT: u32 = 0xff51;

/// The chooser tags: a program to add, a new executable for a program.
pub const TAG_ADD: u32 = 1;
pub const TAG_EXE: u32 = 2;
/// A file whose folder the folders dialog adds.
pub const TAG_FOLDER: u32 = 3;
/// A before or after script (`cover_dialog::TAG_COVER` is 4).
pub const TAG_SCRIPT: u32 = 5;

/// The window's size and its smallest. Token candidates.
const OPEN_SIZE: (u32, u32) = (1200, 740);
const MIN_SIZE: (u32, u32) = (720, 480);

/// The desktop entry's id, which the compositor matches.
pub const APP_ID: &str = crate::activation::NAME.0;

pub fn shortcuts() -> Vec<Shortcut> {
    let key = |id, keysym, ctrl, alt| Shortcut {
        id,
        keysym,
        ctrl,
        shift: false,
        alt,
    };
    vec![
        key(SHORTCUT_ADD, KEY_N, true, false),
        key(SHORTCUT_SEARCH, KEY_F, true, false),
        key(SHORTCUT_BACK, KEY_LEFT, false, true),
        key(SHORTCUT_MENU, pirita_console::nav::KEY_MENU, false, false),
        key(SHORTCUT_RENAME, KEY_F2, false, false),
        Shortcut {
            shift: true,
            ..key(SHORTCUT_CONTEXT, pirita_console::nav::KEY_F10, false, false)
        },
    ]
}

/// How the window opens.
pub fn window_options(exit_after: Option<Duration>, metrics: bool) -> WindowOptions {
    WindowOptions {
        app_id: APP_ID,
        title: copy::APP_NAME.to_owned(),
        size: OPEN_SIZE,
        min_size: Some(MIN_SIZE),
        max_size: None,
        shortcuts: shortcuts(),
        exit_after,
        metrics,
        icon_themes: IconThemes::SuiteOnly,
        start_hidden: false,
        drop_mime: Some(celestina_app::DROP_URI_LIST),
    }
}

/// What workers tell the loop.
pub enum Message {
    /// The loop runs: read the folders.
    Start,
    Loaded(Library, Vec<String>),
    Runners(Vec<RunnerInfo>),
    Activity(Activity),
    Saved(Result<(), String>),
    Verbs(Result<Vec<winetricks::Verb>, String>),
    RunnerWine {
        program: ProgramId,
        runner: RunnerId,
        wine: Result<WineVersion, String>,
    },
    BottleWine {
        dir: PathBuf,
        runner: RunnerId,
        wine: Result<WineVersion, String>,
    },
    ToolClosed(Result<(), String>),
    Duplicated(Result<(), String>),
    Environment(environments::Msg),
    Bring(bring::Msg),
    /// A folder job ended: the library it left is shown before its folders
    /// are let go, so no edit writes over it from an older one.
    Job {
        claim: jobs::Claim,
        library: Library,
        problems: Vec<String>,
        then: Box<Message>,
    },
    /// Something was asked of a folder that is being changed.
    Busy,
    Retired(Result<(), String>),
    Played(ProgramId, Result<(), String>),
    /// An isolated program was not started: `bwrap` is missing.
    NoSandbox(ProgramId),
    /// The folder a person chose, and whether it may be shared.
    FolderChecked(
        folders::Target,
        PathBuf,
        Result<PathBuf, pirita_core::FolderRefusal>,
    ),
    LooseMade(Result<(), String>),
    DepStep {
        dir: PathBuf,
        verb: String,
        result: Result<(), String>,
    },
    DepsDone {
        dir: PathBuf,
    },
    Added(Result<Box<Added>, String>),
    /// What a picked file is; `exe_for` is the program whose executable it replaces.
    Identified {
        path: PathBuf,
        kind: Option<FileKind>,
        exe_for: Option<ProgramId>,
    },
    /// The execute permission was given, or could not be.
    Permitted(ProgramId, Result<(), String>),
    Candidates(Vec<Candidate>),
    Probe(first_start::Probe),
    Import(import::Msg),
    Catalogue(runners::Msg),
    /// A second launch handed over: raise the window.
    Activate,
    /// Whether there is a gamepad whose Xbox mode can be leased.
    PadReady(bool),
    /// The connected monitors, `None` without niri.
    Screens(Option<Vec<Screen>>),
    Tray(pirita_io::tray::TrayEvent),
    Preferences(pirita_io::preferences::Preferences),
    /// A window shown again: `false` on the first of its two hops.
    Shown(bool),
    /// A second `pirita --consola` handed over, or this one starts so.
    EnterConsole,
    /// A second `pirita --programa ID` handed over.
    OpenProgram(ProgramId),
    Clock(pirita_console::Clock),
    Pad(pirita_io::pad::PadKind, pirita_io::pad::PadEvent),
    /// The picture loader decoded a cover: draw a frame that uploads it.
    CoverReady,
    /// The cover worker found, failed or has choices to show.
    Cover(pirita_io::covers::CoverResult),
    /// A dropped file, read, and where it goes.
    DropRead(PathBuf, Option<FileKind>, DropPlace),
}

/// A program the add flow made.
pub struct Added {
    pub entry: Entry,
    pub program: ProgramId,
    pub installer: bool,
    pub before: BTreeSet<PathBuf>,
}

enum AddStage {
    Choose(Choice),
    Working,
    Scanning {
        dir: PathBuf,
        program: ProgramId,
    },
    Installing {
        dir: PathBuf,
        program: ProgramId,
        before: BTreeSet<PathBuf>,
        was_live: bool,
    },
    Propose {
        dir: PathBuf,
        program: ProgramId,
        candidates: Vec<Candidate>,
        scroll: ScrollState,
    },
}

/// A choice of a menu a row opened.
enum Pick {
    Runner(RunnerId),
    Frame(u16),
    Sync(pirita_core::Sync),
    Controller(program::ControllerEntry),
    Output(screens::Entry),
    Sharpness(u8),
    Component(RowId, ComponentChoice),
    /// The mode of the N-th own folder of the folders dialog: writable or not.
    FolderMode(usize, bool),
    More(More),
    /// A filter of the library's narrow bar.
    Filter(Filter),
    /// Out of a section's lists (`true`) or back in them.
    Hide(ProgramId, ListSection, bool),
    Play(ProgramId),
    Open(ProgramId),
    /// Asks before closing the game.
    Close(ProgramId),
    Delete(runners::Doomed),
    /// The runner of the new environment.
    NewRunner(RunnerId),
    /// The runner a doomed one's programs move to.
    Replacement(RunnerId),
}

struct OpenMenu {
    program: Option<ProgramId>,
    bottle: Option<PathBuf>,
    picks: Vec<Pick>,
}

/// Whose script the open chooser is for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum ScriptOwner {
    Program(ProgramId),
    Bottle(PathBuf),
}

struct SaveJob {
    path: PathBuf,
    file: BottleFile,
}

/// The "Mando" menu of a page as picks.
fn controller_picks(
    shared: bool,
    base: &BaseSettings,
    own: &ProgramSettings,
) -> Vec<(String, Pick)> {
    let own = match &own.controller {
        Setting::Own(mode) => Some(*mode),
        Setting::Inherit => None,
    };
    program::controller_entries(shared, base.controller, own)
        .into_iter()
        .map(|entry| (entry.label.to_owned(), Pick::Controller(entry)))
        .collect()
}

/// The window.
pub struct Pirita {
    /// Whether there is a gamepad to lease, as last asked.
    pad_ready: Option<bool>,
    screens: Option<Vec<Screen>>,
    dirs: Option<Dirs>,
    path: OsString,
    source: Arc<dyn ActivitySource>,
    /// The bottle whose page asked for a file, and whether to install it.
    add_into: Option<(pirita_core::BottleSlug, bool)>,
    posts: Posts<Message>,
    saver: Option<mpsc::Sender<SaveJob>>,
    library: Library,
    loaded: bool,
    activity: Activity,
    runners: Vec<RunnerInfo>,
    page: Page,
    /// The pages left behind, each with its `origin`.
    history: Vec<(Page, ListSection)>,
    /// The list a program's page was reached from: the section it hides in
    /// and speaks of. Library where no list led to it.
    origin: ListSection,
    /// The game the "Cerrar el juego" question is about.
    closing: Option<ProgramId>,
    filter: Filter,
    /// The list page showing its hidden programs, instead of `filter`.
    hidden_view: Option<Page>,
    query: String,
    scroll: ScrollState,
    /// The search was opened where the band only had room for its button.
    search_open: bool,
    advanced_open: bool,
    /// The downgrade warning and the program it was raised for.
    warning: Option<(ProgramId, Downgrade)>,
    /// The same question on a bottle's page, by its folder.
    bottle_warning: Option<(PathBuf, Downgrade)>,
    deps: Option<DepsModal>,
    /// The program whose arguments the dialog edits.
    args: Option<ProgramId>,
    /// The program whose name is being edited on its page.
    renaming: Option<ProgramId>,
    /// The folders dialog's working copy.
    folders: Option<folders::Dialog>,
    install: Option<InstallProgress>,
    install_cancel: Option<CancellationToken>,
    /// The Wine tool that is open, and its bottle's folder.
    open_tool: Option<(PathBuf, Tool)>,
    /// The variables or overrides dialog, while it is open.
    entries: Option<entries_dialog::State>,
    /// The folders workers are changing.
    jobs: jobs::Jobs,
    /// The "Traer de Bottles" dialog.
    bring: Option<bring::State>,
    /// The new, rename or delete environment dialog.
    environment: Option<environments::Dialog>,
    /// The text of its name field.
    typed_name: String,
    add: Option<AddStage>,
    menu: Option<OpenMenu>,
    /// The drop target under a drag.
    drop_over: Option<Key>,
    drops: DropQueue,
    /// A dropped file is being read.
    drop_reading: bool,
    tray: tray::TrayState,
    exe_for: Option<ProgramId>,
    script_for: Option<(ScriptOwner, ScriptMoment)>,
    console: Option<pirita_console::Console>,
    /// The paused game the console waits on.
    awaiting: Option<console_mode::Awaiting>,
    /// The gamepad reader, held while the console shows.
    pad: Option<pirita_io::pad::PadHandle>,
    /// The device the console's hint bar draws glyphs for.
    last_input: pirita_io::pad::LastInput,
    /// The main window holds the keyboard focus; the console ignores the pad otherwise.
    focused: bool,
    clock: pirita_console::Clock,
    start_console: bool,
    home: Option<PathBuf>,
    probe: Option<first_start::Probe>,
    first_start_done: bool,
    import: import::ImportState,
    catalog: runners::Catalog,
    covers: covers::Covers,
    /// The cover worker's inbox, once it started.
    cover_jobs: Option<mpsc::Sender<pirita_io::covers::CoverJob>>,
    /// Programs the worker was asked about in this run.
    cover_asked: std::collections::HashSet<ProgramId>,
    cover_dialog: Option<cover_dialog::Dialog>,
}

impl std::fmt::Debug for Pirita {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pirita")
            .field("page", &self.page)
            .field("loaded", &self.loaded)
            .finish_non_exhaustive()
    }
}

use pirita_io::library::{
    keep_run_marks, make_loose, runner_layout, Entry, Library, ProgramRef, RunnerInfo,
};
use pirita_io::runners::{component_usage, copied, find, usage_of};
use pirita_io::watch::session::unix_now as now;

fn entries_table(id: RowId) -> Table {
    if id == RowId::Dll {
        Table::Dll
    } else {
        Table::Env
    }
}

/// A refusal the person can act on is said as it is.
fn manage_words(error: manage::ManageError) -> String {
    use manage::ManageError;
    match error {
        ManageError::Running(_) | ManageError::WineRunning => copy::NOTICE_CLOSE_FIRST.to_owned(),
        other => other.to_string(),
    }
}

/// The command that starts `pirita <mode> <id>` in a session of its own.
pub fn self_argv(setsid: &Path, exe: &Path, mode: &str, id: &ProgramId) -> Vec<OsString> {
    vec![
        setsid.as_os_str().to_owned(),
        OsString::from("--fork"),
        exe.as_os_str().to_owned(),
        OsString::from(mode),
        OsString::from(&id.0),
    ]
}

/// How starting a program went.
pub enum Launched {
    /// It is isolated and `bwrap` is missing: it was not started.
    NoSandbox,
    Played(Result<(), String>),
}

/// Starts `id` in a watcher of its own. An isolated program never starts
/// without `bwrap`: the watcher refuses too, but only its log would say so.
/// `skip_before_script` is "Jugar sin el script", for this start only.
/// Blocks.
pub(crate) fn launch(
    path: &std::ffi::OsStr,
    id: &ProgramId,
    isolated: bool,
    skip_before_script: bool,
) -> Launched {
    if isolated && tools::which(path, "bwrap").is_none() {
        return Launched::NoSandbox;
    }
    // The last failure is this start's to replace.
    if let Ok(runtime) = celestina_core::xdg::runtime_dir() {
        crate::run::state::clear_failure(&runtime, id);
        let skip = crate::run::state::set_skip_before_script(&runtime, id, skip_before_script);
        if let Err(error) = skip {
            return Launched::Played(Err(error.to_string()));
        }
    }
    Launched::Played(spawn_self(path, "--run", id))
}

/// winetricks' newest script under `tools` and its version (the file's suffix).
pub fn winetricks_script(tools_dir: &Path) -> Option<(PathBuf, String)> {
    let mut found: Vec<(String, PathBuf)> = std::fs::read_dir(tools_dir)
        .ok()?
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_string_lossy().into_owned();
            let version = name.strip_prefix("winetricks-")?.to_owned();
            (!version.is_empty()
                && !version.ends_with(".new")
                && !version.ends_with(".tar.gz")
                && !version.ends_with(".staging")
                && version
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-'))
            .then(|| (version, entry.path()))
        })
        .collect();
    found.sort();
    found.pop().map(|(version, path)| (path, version))
}

impl Pirita {
    /// A window over `dirs` (none without a home), with `source` giving the
    /// play totals and the running games, and `path` the host's `PATH`.
    pub fn new(dirs: Option<Dirs>, source: Arc<dyn ActivitySource>, path: OsString) -> Pirita {
        Pirita {
            dirs,
            path,
            source,
            add_into: None,
            drop_over: None,
            drops: DropQueue::default(),
            drop_reading: false,
            posts: Posts::new(),
            saver: None,
            library: Library::default(),
            loaded: false,
            activity: Activity::default(),
            runners: Vec::new(),
            page: Page::Library,
            pad_ready: None,
            screens: None,
            history: Vec::new(),
            origin: ListSection::Library,
            closing: None,
            filter: Filter::All,
            hidden_view: None,
            query: String::new(),
            scroll: ScrollState::new(),
            search_open: false,
            advanced_open: false,
            warning: None,
            bottle_warning: None,
            deps: None,
            args: None,
            renaming: None,
            folders: None,
            install: None,
            install_cancel: None,
            open_tool: None,
            entries: None,
            environment: None,
            bring: None,
            jobs: jobs::Jobs::default(),
            typed_name: String::new(),
            add: None,
            menu: None,
            tray: tray::TrayState::default(),
            exe_for: None,
            script_for: None,
            console: None,
            awaiting: None,
            pad: None,
            last_input: pirita_io::pad::LastInput::default(),
            focused: true,
            clock: pirita_console::Clock::default(),
            start_console: false,
            home: None,
            probe: None,
            first_start_done: false,
            import: import::ImportState::default(),
            catalog: runners::Catalog {
                sources: catalogue::defaults(),
                ..runners::Catalog::default()
            },
            covers: covers::Covers::default(),
            cover_jobs: None,
            cover_asked: std::collections::HashSet::new(),
            cover_dialog: None,
        }
    }

    /// The home folder Bottles is looked for under; tests leave it unset.
    pub fn with_home(mut self, home: Option<PathBuf>) -> Pirita {
        self.home = home;
        self
    }

    /// A window over the person's own folders and the host's `PATH`.
    pub fn from_env() -> Pirita {
        let dirs = Dirs::from_env();
        let activity: Arc<dyn ActivitySource> = match &dirs {
            Some(dirs) => Arc::new(state::RunActivity {
                sessions: dirs.sessions.clone(),
                runtime_dir: celestina_core::xdg::runtime_dir().ok(),
            }),
            None => Arc::new(NoActivity),
        };
        Pirita::new(dirs, activity, std::env::var_os("PATH").unwrap_or_default())
            .with_home(std::env::var_os("HOME").map(PathBuf::from))
    }

    /// How workers reach the loop; `run`'s setup connects it.
    pub fn posts(&self) -> Posts<Message> {
        self.posts.clone()
    }

    /// Opens on the page of `id` (`pirita --programa`); the loaded library
    /// drops a page whose program is gone.
    pub fn starting_on(mut self, id: Option<ProgramId>) -> Pirita {
        if let Some(id) = id {
            self.page = Page::Program(id);
        }
        self
    }

    /// Opens in console mode once the loop runs (`pirita --consola`).
    pub fn starting_in_console(mut self, on: bool) -> Pirita {
        self.start_console = on;
        self
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub fn library(&self) -> &Library {
        &self.library
    }

    /// Starts the first reads: bottles, runners and activity.
    pub fn start(&mut self) {
        if let Some(delivery) = self.posts.delivery() {
            self.covers.connect(delivery, || Message::CoverReady);
        }
        self.reload();
        self.read_runners();
        self.read_activity();
        self.components_read();
        self.sources_read();
        self.probe_host();
    }

    /// Looks for Bottles and the host tools on a worker.
    fn probe_host(&self) {
        let (Some(home), path) = (self.home.clone(), self.path.clone()) else {
            return;
        };
        self.spawn("pirita-probe", move |post| {
            post(Message::Probe(first_start::probe(&home, &path)));
        });
    }

    /// Opens the import page once, when Bottles has bottles and Pirita none.
    fn check_first_start(&mut self) {
        if self.first_start_done || !self.loaded {
            return;
        }
        let Some(probe) = self.probe.clone() else {
            return;
        };
        self.first_start_done = true;
        if first_start::opens_import(&probe, &self.library) {
            self.page = Page::Import;
            self.import_scan();
        }
    }

    /// Whether the worker started.
    fn spawn(
        &self,
        name: &str,
        body: impl FnOnce(&dyn Fn(Message) -> bool) + Send + 'static,
    ) -> bool {
        let Some(delivery) = self.posts.delivery() else {
            return false;
        };
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || body(&*delivery))
            .is_ok()
    }

    /// Asks Turmalina and niri off the loop, for the "Mando" and "Monitor"
    /// rows of a page.
    fn probe_pad(&self) {
        if matches!(self.page, Page::Program(_) | Page::Bottle(_)) {
            self.probe_screens();
            self.spawn("pirita-pad-probe", |post| {
                post(Message::PadReady(controller::available()));
            });
        }
    }

    fn probe_screens(&self) {
        self.spawn("pirita-outputs", |post| {
            post(Message::Screens(place::outputs()));
        });
    }

    fn reload(&self) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        self.spawn("pirita-library", move |post| {
            let (library, problems) = Library::load(&dirs);
            post(Message::Loaded(library, problems));
        });
    }

    fn read_runners(&self) {
        let (Some(dirs), Some(home)) = (
            self.dirs.clone(),
            self.home
                .clone()
                .or_else(|| self.dirs.as_ref().map(|d| d.runners.clone())),
        ) else {
            return;
        };
        let path = self.path.clone();
        self.spawn("pirita-runners", move |post| {
            let roots = dirs.roots(&home, &path);
            let runners = catalogue::detect(&roots)
                .iter()
                .map(RunnerInfo::from)
                .collect();
            post(Message::Runners(runners));
        });
    }

    fn read_activity(&self) {
        let source = Arc::clone(&self.source);
        self.spawn("pirita-activity", move |post| {
            post(Message::Activity(source.read()));
        });
    }

    /// The page's "Jugar", which does nothing while the game opens.
    fn play_unless_opening(&mut self, id: &ProgramId) {
        if self.activity.live_of(id) != Some(state::Live::Starting) {
            self.play(id);
        }
    }

    /// Rereads the activity until the watcher of `id` shows it past its
    /// start or failed: a sandbox can fail seconds after the watcher was
    /// started, and a first prefix takes long.
    fn follow_start(&self, id: ProgramId) {
        let source = Arc::clone(&self.source);
        self.spawn("pirita-start-watch", move |post| {
            let mut seen = false;
            for read in 0..OPENING_READS {
                thread::sleep(START_READ_EVERY);
                // While it stays opening there is nothing new to read.
                if seen && source.live().get(&id) == Some(&state::Live::Starting) {
                    continue;
                }
                let activity = source.read();
                let live = activity.live_of(&id);
                // Opened or failed; or a watcher that left nothing to see.
                let settled = match live {
                    Some(state::Live::Starting) => false,
                    Some(_) => true,
                    None => seen || read >= START_READS || activity.failure_of(&id).is_some(),
                };
                seen |= live.is_some();
                if !post(Message::Activity(activity)) || settled {
                    break;
                }
            }
        });
    }

    fn save(&mut self, dir: &Path) {
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir) else {
            return;
        };
        let job = SaveJob {
            path: entry.manifest(),
            file: entry.file.clone(),
        };
        if self.saver.is_none() {
            let Some(delivery) = self.posts.delivery() else {
                return;
            };
            let (sender, receiver) = mpsc::channel::<SaveJob>();
            let spawned = thread::Builder::new()
                .name("pirita-saver".to_owned())
                .spawn(move || {
                    for job in receiver {
                        let file = keep_run_marks(&job.path, job.file);
                        let result = store::save(&job.path, &file).map_err(|e| e.to_string());
                        let _ = delivery(Message::Saved(result));
                    }
                });
            if spawned.is_ok() {
                self.saver = Some(sender);
            }
        }
        if let Some(saver) = &self.saver {
            let _ = saver.send(job);
        }
    }

    /// `false` when the program's folder is held and nothing changed.
    fn edit_program(&mut self, id: &ProgramId, edit: Edit) -> bool {
        let Some(dir) = self.library.program(id).map(|p| p.entry.dir.clone()) else {
            return false;
        };
        if self.jobs.holds(&dir) {
            self.say_busy();
            return false;
        }
        if let Some(entry) = self.library.entry_mut(&dir) {
            if apply_edit(&mut entry.file, id, edit) {
                self.save(&dir);
            }
        }
        true
    }

    /// The name of the page's program becomes a field holding it, focused.
    fn rename_start(&mut self, cx: &mut AppCx<'_>) {
        // Already renaming, the field only takes the focus: what was typed stays.
        if let Some(name) = self.rename_begin() {
            cx.set_field_text(program::RENAME_FIELD, &name);
        }
        if self.renaming.is_some() {
            cx.focus(program::rename_field_key());
        }
    }

    /// Starts renaming the page's program; the name the field starts with,
    /// or `None` when there is nothing new to start.
    fn rename_begin(&mut self) -> Option<String> {
        let found = self
            .current_program()
            .and_then(|id| self.library.program(&id))?;
        let (id, name) = (found.program.id.clone(), found.program.name.clone());
        if self.renaming.as_ref() == Some(&id) {
            return None;
        }
        self.renaming = Some(id);
        Some(name)
    }

    fn rename_save(&mut self, cx: &mut AppCx<'_>) {
        let typed = cx
            .field_text(program::RENAME_FIELD)
            .unwrap_or_default()
            .to_owned();
        if self.rename_submit(&typed) {
            cx.focus(program::rename_key());
        }
    }

    /// Saves `typed` as the name; whether renaming ended. An empty one keeps
    /// the field, and so does a folder being worked on, with what was typed.
    fn rename_submit(&mut self, typed: &str) -> bool {
        let (Some(id), Some(name)) = (self.renaming.clone(), program_name(typed)) else {
            return false;
        };
        let unchanged = self
            .library
            .program(&id)
            .is_some_and(|p| p.program.name == name);
        let done = unchanged || self.edit_program(&id, Edit::Rename(name));
        if done {
            self.renaming = None;
        }
        done
    }

    /// Back to the name, with the focus on its pencil.
    fn rename_end(&mut self, cx: &mut AppCx<'_>) {
        if self.renaming.take().is_some() {
            cx.focus(program::rename_key());
        }
    }

    /// The page's "Jugar sin el script", for this start only.
    fn play_without_script(&mut self, id: &ProgramId) {
        if self.activity.live_of(id) != Some(state::Live::Starting) {
            self.start_game(id, true);
        }
    }

    /// [`launch`]es the program on a worker.
    fn play(&mut self, id: &ProgramId) {
        self.start_game(id, false);
    }

    fn start_game(&mut self, id: &ProgramId, skip_before_script: bool) {
        // A retry: the plate goes, and comes back if the watcher fails again.
        self.activity.clear_failure(id);
        let found = self.library.program(id);
        if found.is_some_and(|found| self.jobs.holds(&found.entry.dir)) {
            self.say_busy();
            return;
        }
        let path = self.path.clone();
        let isolated = self.library.program(id).is_some_and(|found| {
            pirita_core::resolve(&found.entry.file.bottle.base, &found.program.settings).isolate
        });
        let id = id.clone();
        self.spawn("pirita-play", move |post| {
            match launch(&path, &id, isolated, skip_before_script) {
                Launched::NoSandbox => post(Message::NoSandbox(id)),
                Launched::Played(played) => post(Message::Played(id, played)),
            };
        });
    }

    /// Closes the search and forgets the word: a field that is hidden, or
    /// that comes back empty, must not keep filtering. True when the field's
    /// text is to be emptied.
    fn hide_search(&mut self) -> bool {
        let open = std::mem::take(&mut self.search_open);
        let typed = !self.query.is_empty();
        self.query.clear();
        open || typed
    }

    /// Moves to `page`, remembering the one left.
    fn travel(&mut self, page: Page) {
        if self.page == page {
            return;
        }
        let origin = match (&page, &self.page) {
            (Page::Program(_), Page::Program(_)) => self.origin,
            (Page::Program(_), from) => {
                scope_of(from).map_or(ListSection::Library, |scope| scope.section())
            }
            _ => ListSection::Library,
        };
        let before = std::mem::replace(&mut self.page, page);
        self.history.push((before, self.origin));
        if self.history.len() > HISTORY_CAP {
            self.history.remove(0);
        }
        self.origin = origin;
    }

    /// Back to the page left last, as it was reached. False with none left.
    fn retreat(&mut self) -> bool {
        let Some((page, origin)) = self.history.pop() else {
            return false;
        };
        self.page = page;
        self.origin = origin;
        true
    }

    /// A program's page asked for from console mode or the layer.
    fn jump_to_program(&mut self, id: ProgramId, cx: &mut AppCx<'_>) {
        self.go(Page::Program(id), cx);
        self.origin = ListSection::Library;
    }

    fn go(&mut self, page: Page, cx: &mut AppCx<'_>) {
        self.travel(page);
        self.scroll = ScrollState::new();
        if self.hide_search() {
            cx.set_field_text(SEARCH_FIELD, "");
        }
        self.advanced_open = false;
        self.warning = None;
        self.bottle_warning = None;
        self.renaming = None;
        self.probe_pad();
    }

    fn back(&mut self, cx: &mut AppCx<'_>) -> bool {
        if !self.retreat() {
            return false;
        }
        if self.hide_search() {
            cx.set_field_text(SEARCH_FIELD, "");
        }
        self.scroll = ScrollState::new();
        self.warning = None;
        self.bottle_warning = None;
        self.renaming = None;
        self.probe_pad();
        true
    }

    fn notice(cx: &mut AppCx<'_>, text: &str, error: bool) {
        cx.show_notice(Notice {
            icon: if error { "circle-alert" } else { "info" },
            text: text.to_owned(),
            kind: if error {
                NoticeKind::Error
            } else {
                NoticeKind::Info
            },
        });
    }

    fn open_menu(
        &mut self,
        anchor: Key,
        program: Option<ProgramId>,
        bottle: Option<PathBuf>,
        entries: Vec<(String, Pick)>,
        cx: &mut AppCx<'_>,
    ) {
        let items = entries
            .iter()
            .map(|(label, pick)| MenuItem {
                label: label.clone(),
                detail: match pick {
                    Pick::Controller(entry) => Some(entry.detail.clone()),
                    Pick::Output(entry) => entry.detail.clone(),
                    _ => None,
                },
                kind: match pick {
                    Pick::Controller(entry) => MenuItemKind::Choice {
                        current: entry.current,
                    },
                    Pick::Output(entry) => MenuItemKind::Choice {
                        current: entry.current,
                    },
                    Pick::Filter(f) => MenuItemKind::Choice {
                        current: *f == self.filter_on(&self.page),
                    },
                    _ => MenuItemKind::Action,
                },
                enabled: true,
                icon: pick_icon(pick),
                ..MenuItem::default()
            })
            .collect();
        self.menu = Some(OpenMenu {
            program,
            bottle,
            picks: entries.into_iter().map(|(_, pick)| pick).collect(),
        });
        if self
            .menu
            .as_ref()
            .is_some_and(|menu| matches!(menu.picks.first(), Some(Pick::Controller(_))))
        {
            self.probe_pad();
        }
        // A monitor plugged since the page opened is in the next menu.
        if self
            .menu
            .as_ref()
            .is_some_and(|menu| matches!(menu.picks.first(), Some(Pick::Output(_))))
        {
            self.probe_screens();
        }
        cx.open_menu(anchor, items);
    }

    fn runner_entries(&self) -> Vec<(String, Pick)> {
        self.runners
            .iter()
            .map(|r| (r.id.0.clone(), Pick::Runner(r.id.clone())))
            .collect()
    }

    fn current_program(&self) -> Option<ProgramId> {
        match &self.page {
            Page::Program(id) => Some(id.clone()),
            _ => None,
        }
    }

    fn row_pressed(&mut self, id: RowId, reset: bool, cx: &mut AppCx<'_>) {
        if matches!(self.page, Page::Bottle(_)) {
            self.bottle_row_pressed(id, cx);
            return;
        }
        let Some(program_id) = self.current_program() else {
            return;
        };
        let Some(found) = self.library.program(&program_id) else {
            return;
        };
        if reset {
            if let Some(edit) = id.reset_edit() {
                self.edit_program(&program_id, edit);
            }
            cx.redraw();
            return;
        }
        let shared = !found.entry.is_loose();
        let all: Vec<program::SettingRow> = [
            Section::Launch,
            Section::Scripts,
            Section::Isolation,
            Section::Performance,
            Section::Advanced,
        ]
        .into_iter()
        .flat_map(|s| program::rows(s, &found.entry.file.bottle.base, found.program, shared))
        .collect();
        let Some(row) = all.into_iter().find(|r| r.id == id) else {
            return;
        };
        match row.control {
            Control::Switch(current) => {
                if let Some(edit) = program::toggle_edit(id, current) {
                    self.edit_program(&program_id, edit);
                }
            }
            Control::Menu(_) => {
                let entries = if id == RowId::Controller {
                    controller_picks(
                        shared && !found.program.native,
                        &found.entry.file.bottle.base,
                        &found.program.settings,
                    )
                } else if id == RowId::Output {
                    let own = match &found.program.settings.output {
                        Setting::Own(name) => Some(name.as_deref()),
                        Setting::Inherit => None,
                    };
                    let now = pirita_core::resolve(
                        &found.entry.file.bottle.base,
                        &found.program.settings,
                    );
                    self.output_picks(shared && !found.program.native, own, now.output.as_deref())
                } else {
                    self.row_entries(id, shared)
                };
                if !entries.is_empty() {
                    self.open_menu(id.select_key(), Some(program_id), None, entries, cx);
                }
            }
            Control::Action(..) if id == RowId::Exe => {
                self.exe_for = Some(program_id);
                cx.choose_open_filters(false, add_filters(), TAG_EXE);
            }
            Control::File(_) => {
                if let Some(moment) = id.script() {
                    self.choose_script(ScriptOwner::Program(program_id), moment, cx);
                }
            }
            Control::Button(_) if id == RowId::Folders => {
                self.open_folders_of_program(&program_id);
            }
            Control::Button(_) if id == RowId::Env || id == RowId::Dll => {
                let owner = entries_dialog::Owner::Program(program_id);
                self.open_entries(owner, entries_table(id), cx);
            }
            Control::Action(..) if id == RowId::Args => {
                let current = found.program.args.clone();
                self.args = Some(program_id);
                cx.set_field_text(program::ARGS_FIELD, &current);
                cx.focus(program::args_field_key());
            }
            _ => {}
        }
        cx.redraw();
    }

    /// The "Monitor" menu of a page as picks.
    fn output_picks(
        &self,
        shared: bool,
        own: Option<Option<&str>>,
        shown: Option<&str>,
    ) -> Vec<(String, Pick)> {
        let screens = self.screens.as_deref().unwrap_or_default();
        screens::entries(screens, shared, own, shown)
            .into_iter()
            .map(|entry| (entry.label.clone(), Pick::Output(entry)))
            .collect()
    }

    /// What the drop-down of a setting row lists.
    fn row_entries(&self, id: RowId, shared: bool) -> Vec<(String, Pick)> {
        match id {
            RowId::Runner => self.runner_entries(),
            RowId::FrameLimit => program::FRAME_LIMITS
                .iter()
                .map(|l| (program::frame_limit_label(*l), Pick::Frame(*l)))
                .collect(),
            RowId::FsrSharpness => (0..=20)
                .map(|value: u8| (value.to_string(), Pick::Sharpness(value)))
                .collect(),
            RowId::Sync => program::SYNCS
                .iter()
                .map(|s| (program::sync_label(*s).to_owned(), Pick::Sync(*s)))
                .collect(),
            RowId::Dxvk | RowId::Vkd3d => {
                let kind = if id == RowId::Dxvk {
                    catalogue::Kind::Dxvk
                } else {
                    catalogue::Kind::Vkd3d
                };
                let tags: Vec<String> = self
                    .catalog
                    .installed
                    .iter()
                    .filter(|item| item.kind == kind)
                    .map(|item| item.tag.clone())
                    .collect();
                program::component_entries(shared, &tags)
                    .into_iter()
                    .map(|(label, choice)| (label, Pick::Component(id, choice)))
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// A click on a setting row of the bottle's page.
    fn bottle_row_pressed(&mut self, id: RowId, cx: &mut AppCx<'_>) {
        let Page::Bottle(slug) = &self.page else {
            return;
        };
        let Some(entry) = self.library.bottle(slug) else {
            return;
        };
        let dir = entry.dir.clone();
        let base = &entry.file.bottle.base;
        let row = [
            Section::Launch,
            Section::Scripts,
            Section::Performance,
            Section::Advanced,
        ]
        .into_iter()
        .flat_map(|section| bottle::setting_rows(section, base))
        .find(|row| row.id == id);
        match row.map(|row| row.control) {
            Some(Control::Switch(current)) => {
                if let Some(edit) = program::toggle_edit(id, current) {
                    self.bottle_edit(&dir, BottleEdit::Set(edit));
                }
            }
            Some(Control::Menu(_)) => {
                let entries = if id == RowId::Controller {
                    controller_picks(false, base, &ProgramSettings::default())
                } else if id == RowId::Output {
                    self.output_picks(false, None, base.output.as_deref())
                } else {
                    self.row_entries(id, false)
                };
                if !entries.is_empty() {
                    self.open_menu(id.select_key(), None, Some(dir), entries, cx);
                }
            }
            Some(Control::File(_)) => {
                if let Some(moment) = id.script() {
                    self.choose_script(ScriptOwner::Bottle(dir), moment, cx);
                }
            }
            Some(Control::Button(_)) if id == RowId::Env || id == RowId::Dll => {
                let owner = entries_dialog::Owner::Bottle(dir);
                self.open_entries(owner, entries_table(id), cx);
            }
            _ => {}
        }
        cx.redraw();
    }

    fn choose_script(&mut self, owner: ScriptOwner, moment: ScriptMoment, cx: &mut AppCx<'_>) {
        self.script_for = Some((owner, moment));
        let all = FileFilter {
            name: copy::ADD_ALL_FILES.to_owned(),
            globs: vec!["*".to_owned()],
        };
        cx.choose_open_filters(false, vec![all], TAG_SCRIPT);
    }

    /// The "Quitar" of a script row, on the page that shows.
    fn remove_script(&mut self, moment: ScriptMoment) {
        let owner = match &self.page {
            Page::Program(id) => Some(ScriptOwner::Program(id.clone())),
            Page::Bottle(slug) => self
                .library
                .bottle(slug)
                .map(|entry| ScriptOwner::Bottle(entry.dir.clone())),
            _ => None,
        };
        if let Some(owner) = owner {
            self.set_script(owner, moment, None);
        }
    }

    /// Sets a script, or none. A script failure shown for the old one goes.
    fn set_script(&mut self, owner: ScriptOwner, moment: ScriptMoment, path: Option<PathBuf>) {
        let edit = match moment {
            ScriptMoment::Before => Edit::PreScript(path),
            ScriptMoment::After => Edit::PostScript(path),
        };
        let changed: Vec<ProgramId> = match owner {
            ScriptOwner::Program(id) => {
                if !self.edit_program(&id, edit) {
                    return;
                }
                vec![id]
            }
            ScriptOwner::Bottle(dir) => {
                if !self.bottle_edit(&dir, BottleEdit::Set(edit)) {
                    return;
                }
                self.library
                    .entries
                    .iter()
                    .filter(|entry| entry.dir == dir)
                    .flat_map(|entry| entry.file.programs.iter().map(|p| p.id.clone()))
                    .collect()
            }
        };
        for id in changed {
            self.forget_script_failure(&id);
        }
    }

    fn forget_script_failure(&mut self, id: &ProgramId) {
        let failure = self.activity.failure_of(id);
        if !matches!(failure, Some(crate::run::state::Failure::Script(..))) {
            return;
        }
        self.activity.clear_failure(id);
        if let Ok(runtime) = celestina_core::xdg::runtime_dir() {
            crate::run::state::clear_failure(&runtime, id);
        }
    }

    fn pick_applied(
        &mut self,
        pick: Pick,
        program: Option<ProgramId>,
        bottle: Option<PathBuf>,
        cx: &mut AppCx<'_>,
    ) {
        match (pick, program, bottle) {
            (Pick::Close(id), _, _) => self.ask_close(id, cx),
            (Pick::Play(id), _, _) => self.play(&id),
            (Pick::Open(id), _, _) => self.go(Page::Program(id), cx),
            (Pick::Delete(doomed), _, _) => self.ask_delete(doomed),
            (Pick::Replacement(id), _, _) => self.catalog.replacement = Some(id),
            (Pick::NewRunner(id), _, _) => {
                if let Some(environments::Dialog::New { runner, .. }) = self.environment.as_mut() {
                    *runner = Some(id);
                }
            }
            (Pick::Runner(runner), Some(id), _) => self.choose_runner(&id, runner),
            (Pick::Frame(limit), Some(id), _) => {
                self.edit_program(&id, Edit::FrameLimit(limit));
            }
            (Pick::Sync(sync), Some(id), _) => {
                self.edit_program(&id, Edit::Sync(sync));
            }
            (Pick::Controller(entry), Some(id), _) => {
                let edit = entry
                    .choice
                    .map_or(Edit::Reset(Field::Controller), Edit::Controller);
                self.edit_program(&id, edit);
            }
            (Pick::Controller(entry), None, Some(dir)) => {
                if let Some(mode) = entry.choice {
                    self.bottle_edit(&dir, BottleEdit::Set(Edit::Controller(mode)));
                }
            }
            (Pick::Output(entry), Some(id), _) => {
                let edit = entry
                    .choice
                    .map_or(Edit::Reset(Field::Output), Edit::Output);
                self.edit_program(&id, edit);
            }
            (Pick::Output(entry), None, Some(dir)) => {
                if let Some(name) = entry.choice {
                    self.bottle_edit(&dir, BottleEdit::Set(Edit::Output(name)));
                }
            }
            (Pick::Component(row, choice), Some(id), _) => {
                if let Some(edit) = choice.edit(row) {
                    self.edit_program(&id, edit);
                }
            }
            (Pick::FolderMode(index, writable), _, _) => self.folder_mode_picked(index, writable),
            (Pick::Filter(filter), _, _) => self.set_filter(filter),
            (Pick::Hide(id, section, hide), _, _) => {
                self.edit_program(&id, Edit::Hidden(section, hide));
            }
            (Pick::More(more), program, bottle) => self.more_applied(more, program, bottle, cx),
            (Pick::Runner(runner), None, Some(dir)) => self.choose_bottle_runner(dir, runner),
            (Pick::Frame(limit), None, Some(dir)) => {
                self.bottle_edit(&dir, BottleEdit::Set(Edit::FrameLimit(limit)));
            }
            (Pick::Sync(sync), None, Some(dir)) => {
                self.bottle_edit(&dir, BottleEdit::Set(Edit::Sync(sync)));
            }
            (Pick::Sharpness(value), None, Some(dir)) => {
                self.bottle_edit(&dir, BottleEdit::Set(Edit::FsrSharpness(value)));
            }
            (Pick::Component(row, choice), None, Some(dir)) => {
                if let Some(edit) = choice.edit(row) {
                    self.bottle_edit(&dir, BottleEdit::Set(edit));
                }
            }
            _ => {}
        }
        cx.redraw();
    }

    fn more_applied(
        &mut self,
        more: More,
        program: Option<ProgramId>,
        bottle: Option<PathBuf>,
        cx: &mut AppCx<'_>,
    ) {
        let found = program.as_ref().and_then(|id| self.library.program(id));
        let dir = found
            .map(|p| p.entry.dir.clone())
            .or(bottle.clone())
            .filter(|dir| self.library.entries.iter().any(|e| e.dir == *dir));
        let Some(dir) = dir else {
            return;
        };
        match more {
            More::ChangeCover => {
                if let Some(id) = &program {
                    self.cover_open(id, cx);
                }
            }
            More::OpenPrefix => self.open_path(&dir.join(state::PREFIX), cx),
            More::MakeLoose => {
                let runner = found
                    .filter(|p| !p.entry.is_loose())
                    .map(|p| p.entry.file.bottle.base.runner.clone());
                if let (Some(runner), Some(id)) = (runner, program) {
                    self.make_loose(runner, &id);
                }
            }
            More::InstallDeps => {
                if self.tools_ready() && self.install.is_none() {
                    self.open_deps(dir);
                }
            }
            More::Duplicate => self.duplicate_bottle(&dir, cx),
            More::Rename => self.open_rename(&dir, cx),
            More::Hide | More::Show => {
                if let Some(id) = program {
                    self.edit_program(&id, Edit::Hidden(self.origin, more == More::Hide));
                }
            }
            More::FromBottles => self.open_bring(&dir, cx),
            More::DeleteBottle => self.open_delete_bottle(&dir, cx),
            More::Remove => {
                if let Some(id) = program {
                    self.remove_program(&dir, &id, cx);
                }
            }
        }
    }

    /// `false` when the bottle's folder is held and nothing changed.
    fn bottle_edit(&mut self, dir: &Path, edit: BottleEdit) -> bool {
        if self.jobs.holds(dir) {
            self.say_busy();
            return false;
        }
        if let Some(entry) = self.library.entry_mut(dir) {
            apply_bottle_edit(&mut entry.file, edit);
            self.save(dir);
        }
        true
    }

    /// Reads the chosen runner's Wine before deciding whether to ask first.
    fn choose_runner(&mut self, program: &ProgramId, runner: RunnerId) {
        let Some(info) = find(&self.runners, &runner).cloned() else {
            return;
        };
        let program = program.clone();
        self.spawn("pirita-wine", move |post| {
            post(Message::RunnerWine {
                program,
                runner: info.id.clone(),
                wine: wine::version(&info.wine).map_err(|e| e.to_string()),
            });
        });
    }

    /// As [`Pirita::choose_runner`], for every program of a bottle.
    fn choose_bottle_runner(&mut self, dir: PathBuf, runner: RunnerId) {
        let Some(info) = find(&self.runners, &runner).cloned() else {
            return;
        };
        self.spawn("pirita-wine", move |post| {
            post(Message::BottleWine {
                dir,
                runner: info.id.clone(),
                wine: wine::version(&info.wine).map_err(|e| e.to_string()),
            });
        });
    }

    /// Applies the bottle's new runner, or asks first when it is older than
    /// the one that last touched its prefix.
    fn bottle_runner_read(
        &mut self,
        dir: PathBuf,
        runner: RunnerId,
        wine: Result<WineVersion, String>,
    ) {
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir) else {
            return;
        };
        let choice = match &wine {
            Ok(version) => {
                program::runner_choice(entry.file.bottle.last_wine.as_ref(), &runner, version, true)
            }
            Err(_) => RunnerChoice::Apply,
        };
        match choice {
            RunnerChoice::Warn(warning) => self.bottle_warning = Some((dir, warning)),
            RunnerChoice::Apply => {
                self.bottle_warning = None;
                self.bottle_edit(&dir, BottleEdit::Runner(runner));
            }
        }
    }

    fn make_loose(&mut self, runner: RunnerId, id: &ProgramId) {
        let (Some(dirs), Some(found)) = (self.dirs.clone(), self.library.program(id)) else {
            return;
        };
        let source = found.entry.clone();
        let id = id.clone();
        self.warning = None;
        let Some(claim) = self.claim(std::slice::from_ref(&source.dir)) else {
            return;
        };
        self.spawn_job("pirita-loose", claim, move || {
            let result = make_loose(&dirs, &source, &id, &runner, &CancellationToken::new())
                .map(|_| ())
                .map_err(|e| e.to_string());
            Message::LooseMade(result)
        });
    }

    fn open_deps(&mut self, dir: PathBuf) {
        let Some((script, _)) = self.dirs.as_ref().and_then(|d| winetricks_script(&d.tools)) else {
            return;
        };
        let Some(bash) = tools::which(&self.path, "bash") else {
            return;
        };
        self.deps = Some(DepsModal::new(dir));
        let env: Vec<(String, String)> = pirita_io::host_env();
        self.spawn("pirita-verbs", move |post| {
            let result = winetricks::verbs(&bash, &script, &env).map_err(|e| e.to_string());
            post(Message::Verbs(result));
        });
    }

    fn start_install(&mut self, dir: &Path, queue: Vec<String>, cx: &mut AppCx<'_>) {
        // One winetricks at a time, in any bottle, and none beside a tool.
        if self.install.is_some() || self.open_tool.is_some() {
            return;
        }
        if self.jobs.holds(dir) {
            self.say_busy();
            return;
        }
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir) else {
            return;
        };
        let Some(runner) = find(&self.runners, &entry.file.bottle.base.runner).cloned() else {
            Self::notice(cx, copy::NOTICE_DEP_FAILED, true);
            return;
        };
        let (Some((script, _)), Some(bash)) = (
            self.dirs.as_ref().and_then(|d| winetricks_script(&d.tools)),
            tools::which(&self.path, "bash"),
        ) else {
            return;
        };
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        let host: Vec<(String, String)> = pirita_io::host_env();
        let layout = runner_layout(&runner);
        let prefix = entry.prefix();
        let env = prefix_env(&host, &layout, &prefix).into_vec();
        let base = entry.file.bottle.base.clone();
        let cancel = CancellationToken::new();
        self.install_cancel = Some(cancel.clone());
        self.install = Some(InstallProgress {
            dir: dir.to_owned(),
            queue: queue.clone(),
            done: 0,
        });
        let dir = dir.to_owned();
        let started = self.spawn("pirita-deps", move |post| {
            let place = sandbox::Place {
                runner: Some(&layout.dist),
                prefix: &prefix,
                exe: None,
                cwd: &prefix,
            };
            let cache = dirs.data().join("cache/winetricks");
            let sandbox = sandbox::from_env(&dirs, host, &base, place, sandbox::Run::Tool);
            for verb in queue {
                if cancel.is_cancelled() {
                    break;
                }
                let result = match &sandbox {
                    Ok(sandbox) => winetricks::run(
                        sandbox.clone(),
                        &bash,
                        &script,
                        &cache,
                        &verb,
                        &env,
                        &cancel,
                    )
                    .map_err(|e| e.to_string()),
                    Err(error) => Err(error.to_string()),
                };
                let failed = result.is_err();
                post(Message::DepStep {
                    dir: dir.clone(),
                    verb,
                    result,
                });
                if failed {
                    break;
                }
            }
            post(Message::DepsDone { dir });
        });
        if !started {
            // Nothing will send `DepsDone`: free the slot for the next install.
            self.install = None;
            self.install_cancel = None;
            Self::notice(cx, copy::NOTICE_DEP_FAILED, true);
        }
    }

    /// The list of the open environment, import or entries dialog.
    fn dialog_scroll(&mut self) -> Option<&mut ScrollState> {
        if let Some(environments::Dialog::Delete { scroll, .. }) = self.environment.as_mut() {
            return Some(scroll);
        }
        if let Some(state) = self.bring.as_mut() {
            return Some(&mut state.scroll);
        }
        self.entries.as_mut().map(|state| &mut state.scroll)
    }

    /// The name of a program of `entry` that is running or paused.
    fn running_in<'a>(&self, entry: &'a Entry) -> Option<&'a str> {
        let programs = entry.file.programs.iter();
        programs
            .filter(|p| self.activity.live_of(&p.id).is_some())
            .map(|p| p.name.as_str())
            .next()
    }

    /// The notice of a failed folder job: its reason when the person can act on it.
    fn refused(cx: &mut AppCx<'_>, why: &str, otherwise: &'static str) {
        let words = if why == copy::NOTICE_CLOSE_FIRST {
            copy::NOTICE_CLOSE_FIRST
        } else {
            otherwise
        };
        Self::notice(cx, words, true);
    }

    /// Says that the folder asked about is being changed.
    fn say_busy(&self) {
        self.spawn("pirita-busy", |post| {
            post(Message::Busy);
        });
    }

    /// Holds `folders` for a worker; `None`, and the person is told, when one
    /// of them is busy.
    fn claim(&self, folders: &[PathBuf]) -> Option<jobs::Claim> {
        let claim = if folders.iter().any(|dir| self.busy_in(dir)) {
            None
        } else {
            self.jobs.claim(folders)
        };
        if claim.is_none() {
            self.say_busy();
        }
        claim
    }

    /// Runs `work` on a worker that keeps `claim` until the window shows the
    /// library it left; whether it started.
    fn spawn_job(
        &self,
        name: &str,
        claim: jobs::Claim,
        work: impl FnOnce() -> Message + Send + 'static,
    ) -> bool {
        let Some(dirs) = self.dirs.clone() else {
            return false;
        };
        self.spawn(name, move |post| {
            let then = Box::new(work());
            let (library, problems) = Library::load(&dirs);
            post(Message::Job {
                claim,
                library,
                problems,
                then,
            });
        })
    }

    /// The programs of the folder `dir` that are running or paused.
    fn live_in(&self, dir: &Path) -> Vec<ProgramId> {
        let entry = self.library.entries.iter().find(|e| e.dir == dir);
        entry
            .into_iter()
            .flat_map(|e| &e.file.programs)
            .filter(|p| self.activity.live_of(&p.id).is_some())
            .map(|p| p.id.clone())
            .collect()
    }

    /// Whether something is writing in the bottle in `dir`.
    fn busy_in(&self, dir: &Path) -> bool {
        self.jobs.holds(dir)
            || self.install.as_ref().is_some_and(|i| i.dir == dir)
            || self.open_tool.as_ref().is_some_and(|(open, _)| open == dir)
            || self
                .bring
                .as_ref()
                .is_some_and(|b| b.dir == dir && matches!(b.step, bring::Step::Working))
    }

    fn duplicate_bottle(&mut self, dir: &Path, cx: &mut AppCx<'_>) {
        let (Some(dirs), Some(entry)) = (
            self.dirs.clone(),
            self.library.entries.iter().find(|e| e.dir == dir),
        ) else {
            return;
        };
        let name = copy::copy_name(entry.name());
        let live = self.live_in(dir);
        if !live.is_empty() {
            Self::notice(cx, copy::NOTICE_CLOSE_FIRST, true);
            return;
        }
        let Some(claim) = self.claim(&[dir.to_owned()]) else {
            return;
        };
        let dir = dir.to_owned();
        self.spawn_job("pirita-duplicate", claim, move || {
            let result = manage::duplicate(
                &dirs,
                &dir,
                &name,
                &live,
                &mut add::new_program_id,
                &CancellationToken::new(),
            )
            .map(|_| ())
            .map_err(manage_words);
            Message::Duplicated(result)
        });
    }

    /// A program of a bottle leaves its manifest; a loose one retires its
    /// folder. A running program stays.
    fn remove_program(&mut self, dir: &Path, id: &ProgramId, cx: &mut AppCx<'_>) {
        let (Some(dirs), Some(found)) = (self.dirs.clone(), self.library.program(id)) else {
            return;
        };
        if self.activity.live_of(id).is_some() {
            Self::notice(cx, copy::NOTICE_CLOSE_FIRST, true);
            return;
        }
        if found.entry.is_loose() {
            let Some(claim) = self.claim(&[dir.to_owned()]) else {
                return;
            };
            let (dir, live) = (dir.to_owned(), self.live_in(dir));
            self.spawn_job("pirita-retire", claim, move || {
                Message::Retired(manage::retire(&dirs, &dir, &live).map_err(manage_words))
            });
        } else if self.bottle_edit(dir, BottleEdit::RemoveProgram(id.clone())) {
            Self::notice(cx, copy::NOTICE_REMOVED, false);
        } else {
            return;
        }
        self.back(cx);
    }

    /// Opens one of Wine's tools on the bottle in `dir`, in its sandbox.
    fn start_tool(&mut self, dir: &Path, tool: Tool, cx: &mut AppCx<'_>) {
        if self.open_tool.is_some() || self.install.is_some() {
            return;
        }
        if self.jobs.holds(dir) {
            self.say_busy();
            return;
        }
        let (Some(entry), Some(dirs)) = (
            self.library.entries.iter().find(|e| e.dir == dir),
            self.dirs.clone(),
        ) else {
            return;
        };
        let base = entry.file.bottle.base.clone();
        let Some(runner) = find(&self.runners, &base.runner).cloned() else {
            Self::notice(cx, copy::NOTICE_TOOL_FAILED, true);
            return;
        };
        let host: Vec<(String, String)> = pirita_io::host_env();
        let layout = runner_layout(&runner);
        let prefix = entry.prefix();
        let env = prefix_env(&host, &layout, &prefix).into_vec();
        self.open_tool = Some((dir.to_owned(), tool));
        let started = self.spawn("pirita-tool", move |post| {
            let place = sandbox::Place {
                runner: Some(&layout.dist),
                prefix: &prefix,
                exe: None,
                cwd: &prefix,
            };
            let result = sandbox::from_env(&dirs, host, &base, place, sandbox::Run::Tool)
                .map_err(|e| e.to_string())
                .and_then(|sandbox| {
                    prefix_tool::run(
                        &sandbox,
                        &layout,
                        &prefix,
                        tool,
                        &env,
                        &CancellationToken::new(),
                    )
                    .map_err(|e| e.to_string())
                });
            post(Message::ToolClosed(result));
        });
        if !started {
            self.open_tool = None;
            Self::notice(cx, copy::NOTICE_TOOL_FAILED, true);
        }
    }

    fn confirm_add(&mut self, choice: Choice, cx: &mut AppCx<'_>) {
        let Some(dirs) = self.dirs.clone() else {
            Self::notice(cx, copy::NOTICE_NO_HOME, true);
            return;
        };
        if choice.native.is_some() {
            self.add = Some(AddStage::Working);
            self.spawn("pirita-add", move |post| {
                let id = add::new_program_id();
                let program = add::program_of(&choice, id.clone(), Home::Loose);
                let result = native::create_native(&dirs, &program)
                    .map(|entry| {
                        Box::new(Added {
                            entry,
                            program: id,
                            installer: false,
                            before: BTreeSet::new(),
                        })
                    })
                    .map_err(|error| error.to_string());
                post(Message::Added(result));
            });
            return;
        }
        let target = match &choice.dest {
            Dest::Bottle(slug) => self.library.bottle(slug).cloned(),
            Dest::Loose => None,
        };
        let runner = self.runners.first().cloned();
        if target.is_none() && (choice.dest != Dest::Loose || runner.is_none()) {
            Self::notice(cx, copy::NOTICE_ADD_FAILED, true);
            return;
        }
        // The add writes the bottle's manifest: nothing else may meanwhile.
        let claim = match &target {
            Some(entry) => match self.claim(std::slice::from_ref(&entry.dir)) {
                Some(claim) => Some(claim),
                None => return,
            },
            None => None,
        };
        self.add = Some(AddStage::Working);
        let host: Vec<(String, String)> = pirita_io::host_env();
        self.spawn("pirita-add", move |post| {
            let id = add::new_program_id();
            let result = (|| -> Result<Added, String> {
                let entry = match (target, runner) {
                    (Some(mut entry), _) => {
                        let program = add::program_of(
                            &choice,
                            id.clone(),
                            Home::Bottle(entry.file.bottle.slug.clone()),
                        );
                        // Add to what is on disk, not to the copy the window held.
                        entry.file = store::load(&entry.manifest()).map_err(|e| e.to_string())?;
                        entry.file.programs.push(program);
                        store::save(&entry.manifest(), &entry.file).map_err(|e| e.to_string())?;
                        entry
                    }
                    (None, Some(runner)) => {
                        let program = add::program_of(&choice, id.clone(), Home::Loose);
                        add::create_loose(&dirs, &program, &runner, &host)
                            .map_err(|e| e.to_string())?
                    }
                    (None, None) => return Err(copy::NOTICE_ADD_FAILED.to_owned()),
                };
                let before = if choice.installer {
                    add::list_lnks(&entry.prefix())
                } else {
                    BTreeSet::new()
                };
                Ok(Added {
                    entry,
                    program: id,
                    installer: choice.installer,
                    before,
                })
            })();
            // Released before the message: what it starts must not find it held.
            drop(claim);
            post(Message::Added(result.map(Box::new)));
        });
    }

    /// Reads what the picked file is, on a worker: it says whether Wine or
    /// Linux runs it.
    fn identify(&self, path: PathBuf, exe_for: Option<ProgramId>) {
        self.spawn("pirita-kind", move |post| {
            let kind = native::file_kind(&path)
                .map_err(|error| eprintln!("pirita: {}: {error}", path.display()))
                .ok();
            post(Message::Identified {
                path,
                kind,
                exe_for,
            });
        });
    }

    /// The picked file, known: the add dialog, or a program's new executable,
    /// which keeps the program's kind.
    fn identified(
        &mut self,
        path: PathBuf,
        kind: Option<FileKind>,
        exe_for: Option<ProgramId>,
        cx: &mut AppCx<'_>,
    ) {
        let kind = kind.filter(|kind| *kind != FileKind::Unknown);
        match (exe_for, kind) {
            (None, Some(kind)) => {
                let (place, installer) = match self.add_into.take() {
                    Some((bottle, installer)) => (DropPlace::Bottle(bottle), installer),
                    None => (DropPlace::Ask, false),
                };
                self.add_file(path, kind, place, installer, cx);
            }
            (Some(id), Some(kind))
                if self
                    .library
                    .program(&id)
                    .is_some_and(|found| found.program.native == kind.is_native()) =>
            {
                // The last start's failure names the old file.
                self.activity.clear_failure(&id);
                if let Ok(runtime) = celestina_core::xdg::runtime_dir() {
                    crate::run::state::clear_failure(&runtime, &id);
                }
                self.edit_program(&id, Edit::Exe(path));
            }
            _ => Self::notice(cx, copy::NOT_A_PROGRAM, true),
        }
    }

    /// A known program file for `place`: added there, or asked about.
    fn add_file(
        &mut self,
        path: PathBuf,
        kind: FileKind,
        place: DropPlace,
        installer: bool,
        cx: &mut AppCx<'_>,
    ) {
        let ask = place == DropPlace::Ask;
        let choice = match place {
            DropPlace::Bottle(bottle) => Choice::here(path, kind, bottle, installer),
            _ if kind.is_native() => Choice::native(path, kind),
            DropPlace::Ask => Choice::new(path, &self.library),
            // With no library to take a bottle from, it stays loose.
            DropPlace::Loose => Choice {
                installer,
                ..Choice::new(path, &Library::default())
            },
        };
        if ask {
            self.add = Some(AddStage::Choose(choice));
        } else {
            self.confirm_add(choice, cx);
        }
    }

    /// "Dar permiso y jugar": the only place a file's mode changes.
    fn permit_and_play(&mut self, id: &ProgramId) {
        let Some(found) = self.library.program(id) else {
            return;
        };
        let (id, exe) = (id.clone(), found.program.exe.clone());
        self.spawn("pirita-permit", move |post| {
            let result = native::make_executable(&exe).map_err(|error| error.to_string());
            post(Message::Permitted(id, result));
        });
    }

    fn scan_installer(&mut self, dir: PathBuf, program: ProgramId, before: BTreeSet<PathBuf>) {
        let prefix = dir.join(state::PREFIX);
        self.add = Some(AddStage::Scanning { dir, program });
        self.spawn("pirita-lnk", move |post| {
            post(Message::Candidates(add::new_candidates(&prefix, &before)));
        });
    }

    /// Takes `candidate` as the executable of the installer's program, named for the shortcut.
    fn take_candidate(&mut self, dir: &Path, id: &ProgramId, candidate: &Candidate) {
        if self.jobs.holds(dir) {
            self.say_busy();
            return;
        }
        if let Some(entry) = self.library.entry_mut(dir) {
            if let Some(program) = entry.file.programs.iter_mut().find(|p| &p.id == id) {
                program.exe = candidate.exe.clone();
                program.cwd = None;
                program.name = candidate.name.clone();
            }
            self.save(dir);
        }
    }

    fn data_ready(&self) -> bool {
        self.dirs.is_some()
    }

    fn tools_ready(&self) -> bool {
        self.dirs
            .as_ref()
            .and_then(|d| winetricks_script(&d.tools))
            .is_some()
            && tools::which(&self.path, "bash").is_some()
            && !self.runners.is_empty()
    }

    /// The environment `key` adds into, and whether it runs an installer: the
    /// buttons of its page, above the list or inside the empty one.
    fn bottle_add(&self, key: Key) -> Option<(BottleSlug, bool)> {
        let Page::Bottle(slug) = &self.page else {
            return None;
        };
        let install = key == bottle::install_program_key() || key == library::empty_install_key();
        let add = key == bottle::add_key() || key == library::empty_add_key();
        (install || add).then(|| (slug.clone(), install))
    }

    /// The handler of a click or Enter on `key`.
    fn pressed(&mut self, key: Key, cx: &mut AppCx<'_>) {
        if self.modal_pressed(key, cx) {
            cx.redraw();
            return;
        }
        let items = nav::side_items(&self.library, &self.activity);
        if nav::is_new_bottle(&items, key) {
            self.open_new_bottle(cx);
            cx.redraw();
            return;
        }
        if let Some(page) = nav::page_of(&items, key) {
            self.go(page, cx);
            cx.redraw();
            return;
        }
        let filters = self.filters();
        for (index, (filter, _)) in filters.iter().enumerate() {
            if segment_key(&library::filter_key(), index) == key {
                self.set_filter(*filter);
                cx.redraw();
                return;
            }
        }
        if key == library::filter_menu_key() {
            let entries = filters
                .into_iter()
                .map(|(filter, label)| (label, Pick::Filter(filter)))
                .collect();
            self.open_menu(library::filter_menu_key(), None, None, entries, cx);
            cx.redraw();
            return;
        }
        if key == pieces::search_button_key(nav::PREFIX) {
            self.open_search(cx);
        } else if let Some(into) = self.bottle_add(key) {
            self.add_into = Some(into);
            cx.choose_open_filters(false, add_filters(), TAG_ADD);
        } else if key == library::add_key()
            || key == library::empty_add_key()
            || key == nav::add_key()
        {
            self.add_into = None;
            cx.choose_open_filters(false, add_filters(), TAG_ADD);
        } else if key == library::show_hidden_key() {
            self.set_filter(Filter::Hidden);
        } else if key == library::console_key() {
            self.enter_console(cx);
        } else if key == hide_key() {
            self.hide_by_person(cx);
        } else if key == library::import_key() {
            self.go(Page::Import, cx);
            self.import_scan();
        } else if self.origin_pressed(key, cx)
            || self.import_pressed(key, cx)
            || self.catalogue_pressed(key)
        {
        } else if key == back_key() {
            self.back(cx);
        } else if key == program::rename_key() {
            self.rename_start(cx);
        } else if key == program::rename_save_key() || key == program::rename_field_key() {
            self.rename_save(cx);
        } else if key == program::rename_cancel_key() {
            self.rename_end(cx);
        } else if key == program::play_key() || key == program::retry_key() {
            if let Some(id) = self.current_program() {
                self.play_unless_opening(&id);
            }
        } else if key == program::skip_script_key() {
            if let Some(id) = self.current_program() {
                self.play_without_script(&id);
            }
        } else if let Some(moment) = RowId::removed_by(key).and_then(RowId::script) {
            self.remove_script(moment);
        } else if key == program::permit_key() {
            if let Some(id) = self.current_program() {
                self.permit_and_play(&id);
            }
        } else if key == program::close_game_key() {
            if let Some(id) = self.current_program() {
                self.ask_close(id, cx);
            }
        } else if key == program::cancel_start_key() {
            if let Some(id) = self.current_program() {
                self.ask_watcher(id, crate::run::state::Ask::Close);
            }
        } else if key == program::cover_key() {
            if let Some(id) = self.current_program() {
                self.cover_open(&id, cx);
            }
        } else if key == program::folder_key() {
            self.open_folder(cx);
        } else if key == program::more_key() {
            if let Some(id) = self.current_program() {
                let found = self.library.program(&id);
                let shared = found.is_some_and(|p| !p.entry.is_loose());
                let native = found.is_some_and(|p| p.program.native);
                let section = self.origin;
                let hidden = found.is_some_and(|p| p.program.hidden_in.contains(&section));
                let entries = program::more_of_program(shared, native, hidden)
                    .into_iter()
                    .map(|more| (more.label().to_owned(), Pick::More(more)))
                    .collect();
                self.open_menu(program::more_key(), Some(id), None, entries, cx);
            }
        } else if key == program::advanced_key() {
            self.advanced_open = !self.advanced_open;
        } else if key == program::isolate_back_key() {
            if let Some(id) = self.current_program() {
                self.edit_program(&id, Edit::BackToIsolated);
            }
        } else if key == program::warn_cancel_key() {
            self.warning = None;
            self.bottle_warning = None;
        } else if key == bottle::warn_apply_key() {
            if let Some((dir, warning)) = self.bottle_warning.take() {
                self.bottle_edit(&dir, BottleEdit::Runner(warning.chosen));
            }
        } else if key == program::warn_loose_key() {
            if let Some((id, warning)) = self.warning.clone() {
                self.make_loose(warning.chosen, &id);
            }
        } else if let Some((id, reset)) = RowId::of_key(key) {
            self.row_pressed(id, reset, cx);
        } else if !self.grid_or_list_pressed(key, cx) {
            self.bottle_pressed(key, cx);
        }
        cx.redraw();
    }

    /// What the filter shows on `page`: its hidden programs while asked and
    /// there are some, else the grid's own filter. An environment's page has
    /// no other one.
    fn filter_on(&self, page: &Page) -> Filter {
        let asked = self.hidden_view.as_ref() == Some(page);
        match scope_of(page) {
            Some(scope)
                if asked && library::hidden_count(&self.library, &scope, &self.activity) > 0 =>
            {
                Filter::Hidden
            }
            Some(Scope::Everything | Scope::Loose) => self.filter,
            _ => Filter::All,
        }
    }

    /// The filters of the page's list.
    fn filters(&self) -> Vec<(Filter, String)> {
        scope_of(&self.page).map_or_else(Vec::new, |scope| {
            let hidden = library::hidden_count(&self.library, &scope, &self.activity);
            library::filter_options(&scope, hidden)
        })
    }

    /// Leaves the hidden view once nothing is left in it.
    fn settle_hidden(&mut self) {
        let emptied = self.hidden_view.as_ref().is_some_and(|page| {
            self.loaded
                && scope_of(page).is_none_or(|scope| {
                    library::hidden_count(&self.library, &scope, &self.activity) == 0
                })
        });
        if emptied {
            // Only the list on screen starts again from its top.
            if self.hidden_view.take().as_ref() == Some(&self.page) {
                self.scroll = ScrollState::new();
            }
        }
        if let Some(console) = self.console.as_mut() {
            console.settle(&self.library);
        }
    }

    /// As [`library::why_empty`]; before the folders are read there is
    /// nothing to say but that nothing matches.
    fn why_empty(&self, scope: &Scope) -> library::Empty {
        if !self.loaded {
            return library::Empty::NoMatch;
        }
        let query = match scope {
            Scope::Bottle(_) => "",
            _ => &self.query,
        };
        library::why_empty(&self.library, scope, &self.activity, query)
    }

    /// The programs the page lists, in its order.
    fn listed(&self) -> Vec<ProgramRef<'_>> {
        scope_of(&self.page).map_or_else(Vec::new, |scope| {
            let query = match scope {
                Scope::Bottle(_) => "",
                _ => &self.query,
            };
            let filter = self.filter_on(&self.page);
            library::visible(&self.library, &scope, &self.activity, filter, query)
        })
    }

    fn shown_ids(&self) -> Vec<ProgramId> {
        self.listed()
            .into_iter()
            .map(|p| p.program.id.clone())
            .collect()
    }

    /// What a right click on `key` offers: the actions its row or tile has.
    fn context_entries(&self, key: Key) -> Vec<(String, Pick)> {
        let program = |id: &ProgramId| {
            let Some(found) = self.library.program(id) else {
                return Vec::new();
            };
            let Some(section) = scope_of(&self.page).map(|scope| scope.section()) else {
                return Vec::new();
            };
            let hidden = found.program.hidden_in.contains(&section);
            let toggle = (
                if hidden { copy::SHOW } else { copy::HIDE }.to_owned(),
                Pick::Hide(id.clone(), section, !hidden),
            );
            let page = (copy::OPEN_PAGE.to_owned(), Pick::Open(id.clone()));
            let mut entries = if self.activity.live_of(id).is_some() {
                let close = copy::CENTRE_CLOSE_GAME.to_owned();
                vec![page, (close, Pick::Close(id.clone()))]
            } else {
                vec![(copy::PLAY.to_owned(), Pick::Play(id.clone())), page]
            };
            // In the hidden view, showing it again is what one came for.
            if self.filter_on(&self.page) == Filter::Hidden {
                entries.insert(0, toggle);
            } else {
                entries.push(toggle);
            }
            entries
        };
        let delete = |doomed| vec![(copy::DELETE.to_owned(), Pick::Delete(doomed))];
        let at = |kind, len| (0..len).find(|i| ui::menu_key(kind, *i) == key);
        let shown = self.shown_ids();
        let kind = match self.page {
            Page::Bottle(_) => "program",
            _ => "tile",
        };
        if let Some(index) = at(kind, shown.len()) {
            return shown.get(index).map_or_else(Vec::new, program);
        }
        if let Some(index) = at("runner", self.runners.len()) {
            let found = self.runners.get(index).cloned();
            return found.map_or_else(Vec::new, |r| delete(runners::Doomed::Runner(r)));
        }
        if let Some(index) = at("component", self.catalog.installed.len()) {
            let found = self.catalog.installed.get(index).cloned();
            return found.map_or_else(Vec::new, |c| delete(runners::Doomed::Component(c)));
        }
        Vec::new()
    }

    /// The right-click area of the program tile or row that `focused` is in:
    /// where the keyboard's menu keys open its menu.
    fn menu_area_of(&self, focused: Key) -> Option<Key> {
        let bottle = matches!(self.page, Page::Bottle(_));
        (0..self.shown_ids().len()).find_map(|index| {
            let (kind, keys) = if bottle {
                (
                    "program",
                    [
                        bottle::program_row_key(index),
                        bottle::program_play_key(index),
                        bottle::program_close_key(index),
                    ],
                )
            } else {
                (
                    "tile",
                    [
                        library::tile_key(index),
                        library::tile_play_key(index),
                        library::tile_close_key(index),
                    ],
                )
            };
            keys.contains(&focused).then(|| ui::menu_key(kind, index))
        })
    }

    /// The Menu key or Shift+F10 on a focused program.
    fn keyboard_menu(&mut self, cx: &mut AppCx<'_>) {
        let Some(focused) = cx.focused() else {
            return;
        };
        let Some(area) = self.menu_area_of(focused) else {
            return;
        };
        let entries = self.context_entries(area);
        self.open_menu(focused, None, None, entries, cx);
        cx.redraw();
    }

    fn grid_or_list_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        if let Some(id) = library::close_of(key, &self.shown_ids()) {
            self.ask_close(id, cx);
            return true;
        }
        match library::tile_of(key, &self.shown_ids()) {
            Some((id, true)) => {
                // The same button cancels while the game opens.
                if self.activity.live_of(&id) == Some(state::Live::Starting) {
                    self.ask_watcher(id, crate::run::state::Ask::Close);
                } else {
                    self.play(&id);
                }
                true
            }
            Some((id, false)) => {
                self.go(Page::Program(id), cx);
                true
            }
            None => false,
        }
    }

    fn bottle_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) {
        let Page::Bottle(slug) = self.page.clone() else {
            return;
        };
        let Some(entry) = self.library.bottle(&slug).cloned() else {
            return;
        };
        let listed = self.shown_ids();
        if let Some(id) = bottle::close_of(key, &listed) {
            self.ask_close(id, cx);
        } else if let Some((id, play)) = bottle::program_of(key, &listed) {
            if play {
                self.play(&id);
            } else {
                self.go(Page::Program(id), cx);
            }
        } else if key == bottle::isolate_key() {
            self.bottle_edit(
                &entry.dir,
                BottleEdit::Isolate(!entry.file.bottle.base.isolate),
            );
        } else if key == bottle::network_key() {
            self.bottle_edit(
                &entry.dir,
                BottleEdit::Network(!entry.file.bottle.base.network),
            );
        } else if key == bottle::folders_key() {
            self.open_folders_of_bottle(&entry.dir);
        } else if key == bottle::more_key() {
            let entries = program::more_of_bottle()
                .into_iter()
                .map(|more| (more.label().to_owned(), Pick::More(more)))
                .collect();
            self.open_menu(
                bottle::more_key(),
                None,
                Some(entry.dir.clone()),
                entries,
                cx,
            );
        } else if let Some(index) = (0..Tool::ALL.len()).find(|i| bottle::tool_key(*i) == key) {
            self.start_tool(&entry.dir, Tool::ALL[index], cx);
        } else if key == bottle::deps_button_key() {
            self.open_deps(entry.dir.clone());
        } else if key == bottle::cancel_install_key() {
            if let Some(cancel) = &self.install_cancel {
                cancel.cancel();
            }
        }
    }

    fn open_folder(&mut self, cx: &mut AppCx<'_>) {
        let Some(id) = self.current_program() else {
            return;
        };
        let Some(found) = self.library.program(&id) else {
            return;
        };
        let dir = found.program.working_dir();
        self.open_path(&dir, cx);
    }

    fn open_path(&mut self, dir: &Path, cx: &mut AppCx<'_>) {
        if let Some(opener) = tools::which(&self.path, "xdg-open") {
            let _ = Command::new(opener)
                .arg(dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn();
        } else {
            Self::notice(cx, copy::NOTICE_PLAY_FAILED, true);
        }
    }

    /// Asks before closing the game of `id`.
    fn ask_close(&mut self, id: ProgramId, cx: &mut AppCx<'_>) {
        // The game may have ended since its button was drawn.
        if self.activity.live_of(&id).is_none() {
            return;
        }
        self.closing = Some(id);
        cx.redraw();
    }

    /// The "Cerrar el juego" question; none once its program is gone.
    fn close_modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        let found = self.library.program(self.closing.as_ref()?)?;
        let title = copy::centre_close_question(&found.program.name);
        let spec = pieces::Confirm {
            title: &title,
            body: None,
            verb: copy::CENTRE_CLOSE_GAME,
            busy: false,
        };
        Some(pieces::confirm(CLOSE_PREFIX, spec, cx))
    }

    /// Clicks inside a modal; whether `key` was one of its keys.
    fn modal_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        if self.closing.is_some() {
            if key == pieces::confirm_key(CLOSE_PREFIX) {
                if let Some(id) = self.closing.take() {
                    self.ask_watcher(id, crate::run::state::Ask::Close);
                }
            } else if key == pieces::cancel_key(CLOSE_PREFIX) {
                self.closing = None;
            } else {
                return false;
            }
            cx.redraw();
            return true;
        }
        if self.cover_dialog.is_some() {
            return self.cover_pressed(key, cx);
        }
        if let Some(doomed) = &self.catalog.doomed {
            if key == runners::replacement_key() {
                let entries: Vec<(String, Pick)> = match doomed {
                    runners::Doomed::Runner(info) => self
                        .runners
                        .iter()
                        .filter(|r| r.id != info.id)
                        .map(|r| (r.id.0.clone(), Pick::Replacement(r.id.clone())))
                        .collect(),
                    runners::Doomed::Component(_) => Vec::new(),
                };
                self.open_menu(key, None, None, entries, cx);
            } else if key == pieces::confirm_key(runners::DELETE_PREFIX) {
                self.delete_confirmed();
            } else if key == pieces::cancel_key(runners::DELETE_PREFIX) {
                self.catalog.doomed = None;
            }
            return true;
        }
        if self.catalog.origin.is_some() {
            self.origin_pressed(key, cx);
            return true;
        }
        if self.deps.is_some() {
            return self.deps_pressed(key, cx);
        }
        if self.entries.is_some() {
            self.entries_pressed(key, cx);
            return true;
        }
        if self.bring.is_some() {
            self.bring_pressed(key);
            return true;
        }
        if self.environment.is_some() {
            self.environment_pressed(key, cx);
            return true;
        }
        if self.folders.is_some() {
            return self.folders_pressed(key, cx);
        }
        if let Some(id) = self.args.clone() {
            if key == program::args_cancel_key() {
                self.args = None;
            } else if key == program::args_save_key() || key == program::args_field_key() {
                let text = cx.field_text(program::ARGS_FIELD).unwrap_or_default();
                let unchanged = self
                    .library
                    .program(&id)
                    .is_some_and(|p| p.program.args == text);
                // Saving untouched text must not cut long imported arguments.
                if !unchanged {
                    self.edit_program(&id, Edit::Args(program::clamp_args(text)));
                }
                self.args = None;
            }
            return key == program::args_cancel_key()
                || key == program::args_save_key()
                || key == program::args_field_key();
        }
        let Some(stage) = self.add.take() else {
            return false;
        };
        match stage {
            AddStage::Choose(mut choice) => {
                let dests = add::dests(&self.library);
                if key == add::cancel_key() {
                    return true;
                } else if key == add::confirm_key() {
                    self.confirm_add(choice, cx);
                    return true;
                } else if segment_key(&add::kind_key(), 0) == key {
                    choice.installer = true;
                } else if segment_key(&add::kind_key(), 1) == key {
                    choice.installer = false;
                } else if let Some((dest, _)) = (0..dests.len())
                    .find(|i| add::pick_key(*i) == key)
                    .and_then(|i| dests.get(i))
                {
                    choice.dest = dest.clone();
                }
                self.add = Some(AddStage::Choose(choice));
                true
            }
            AddStage::Installing {
                dir,
                program,
                before,
                was_live,
            } => {
                if key == add::cancel_key() {
                    true
                } else if key == add::done_key() {
                    self.scan_installer(dir, program, before);
                    true
                } else {
                    self.add = Some(AddStage::Installing {
                        dir,
                        program,
                        before,
                        was_live,
                    });
                    false
                }
            }
            AddStage::Propose {
                dir,
                program,
                candidates,
                scroll,
            } => {
                if key == add::keep_key() {
                    return true;
                }
                if let Some(candidate) = (0..candidates.len())
                    .find(|i| add::pick_key(*i) == key)
                    .and_then(|i| candidates.get(i))
                {
                    self.take_candidate(&dir, &program, candidate);
                    self.go(Page::Program(program), cx);
                    return true;
                }
                self.add = Some(AddStage::Propose {
                    dir,
                    program,
                    candidates,
                    scroll,
                });
                false
            }
            other => {
                self.add = Some(other);
                false
            }
        }
    }

    fn deps_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        let Some(modal) = self.deps.as_mut() else {
            return false;
        };
        let dir = modal.dir.clone();
        if key == deps::cancel_key() {
            self.deps = None;
            return true;
        }
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir).cloned() else {
            self.deps = None;
            return true;
        };
        if key == deps::install_key() {
            let queue = modal.queue(&entry.file.bottle);
            self.deps = None;
            if !queue.is_empty() {
                self.start_install(&dir, queue, cx);
            }
            return true;
        }
        let shown = deps::entries(
            modal.verbs.as_deref().unwrap_or(&[]),
            &entry.file.bottle,
            &modal.query_text,
        );
        match (0..shown.len())
            .find(|i| deps::verb_key(*i) == key)
            .and_then(|i| shown.get(i))
        {
            Some(found) if !found.installed => {
                modal.toggle(&found.verb);
                true
            }
            _ => false,
        }
    }

    fn message_handled(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        match msg {
            Message::Start => {
                self.start();
                self.start_clock();
                self.start_tray();
                self.start_pad();
                self.probe_pad();
                if self.start_console {
                    self.enter_console(cx);
                }
            }
            Message::CoverReady => cx.redraw(),
            Message::Activate => {
                self.probe_pad();
                self.raise(cx);
            }
            Message::Screens(screens) => {
                self.screens = screens;
                cx.redraw();
            }
            Message::PadReady(ready) => {
                self.pad_ready = Some(ready);
                cx.redraw();
            }
            Message::Tray(event) => self.tray_event(event, cx),
            Message::Preferences(preferences) => self.preferences_read(preferences),
            Message::Shown(ready) => self.window_shown(ready, cx),
            Message::EnterConsole => self.enter_console(cx),
            Message::OpenProgram(id) => {
                // The layer over a game may have just changed it on disk.
                self.reload();
                if self.in_console() {
                    self.leave_console(true, cx);
                }
                // A launch that hid the console must not bring it back over
                // the page asked for.
                let _ = self.tray.visibility.take_console();
                self.raise(cx);
                self.jump_to_program(id, cx);
                cx.redraw();
            }
            Message::Clock(clock) => self.console_clock(clock),
            Message::Pad(kind, event) => self.console_pad(kind, event, cx),
            Message::Loaded(library, problems) => {
                self.library = library;
                self.loaded = true;
                if !problems.is_empty() {
                    Self::notice(cx, &problems.join("; "), true);
                }
                if let Page::Program(id) = &self.page {
                    if self.library.program(id).is_none() {
                        self.page = Page::Library;
                        self.renaming = None;
                    }
                }
                self.check_first_start();
                self.covers_enqueue();
            }
            Message::Cover(result) => self.cover_result(result, cx),
            Message::Runners(runners) => {
                self.runners = runners;
                self.catalog.offers = runners::offers(&self.catalog, &self.runners, &self.library);
            }
            Message::Probe(probe) => {
                self.probe = Some(probe);
                self.check_first_start();
            }
            Message::Import(msg) => self.import_message(msg, cx),
            Message::Catalogue(msg) => self.catalogue_message(msg, cx),
            Message::Activity(activity) => {
                self.take_activity(activity);
                self.installer_progress();
                self.follow_console(cx);
                self.games_changed(cx);
            }
            Message::Saved(Ok(())) => {}
            Message::Saved(Err(_)) => {
                Self::notice(cx, copy::NOTICE_SAVE_FAILED, true);
                self.reload();
            }
            Message::Verbs(result) => {
                if let Some(modal) = self.deps.as_mut() {
                    modal.verbs = Some(result.unwrap_or_default());
                }
            }
            Message::RunnerWine {
                program,
                runner,
                wine,
            } => {
                let choice = self.library.program(&program).map(|found| match &wine {
                    Ok(version) => program::runner_choice(
                        found.entry.file.bottle.last_wine.as_ref(),
                        &runner,
                        version,
                        !found.entry.is_loose(),
                    ),
                    Err(_) => RunnerChoice::Apply,
                });
                match (choice, wine) {
                    (Some(RunnerChoice::Warn(warning)), _) => {
                        if !self.console_warns(&program, &warning) {
                            self.warning = Some((program, warning));
                        }
                    }
                    (Some(RunnerChoice::Apply), _) => {
                        self.edit_program(&program, Edit::Runner(runner));
                    }
                    (None, _) => {}
                }
            }
            Message::BottleWine { dir, runner, wine } => {
                self.bottle_runner_read(dir, runner, wine);
            }
            Message::Duplicated(result) => {
                match result {
                    Ok(()) => Self::notice(cx, copy::NOTICE_DUPLICATED, false),
                    Err(why) => Self::refused(cx, &why, copy::NOTICE_DUPLICATE_FAILED),
                }
                self.reload();
            }
            Message::Bring(msg) => self.bring_message(msg),
            Message::Job {
                claim,
                library,
                problems,
                then,
            } => {
                self.message_handled(Message::Loaded(library, problems), cx);
                self.message_handled(*then, cx);
                drop(claim);
            }
            Message::Busy => Self::notice(cx, copy::NOTICE_BUSY, true),
            Message::Environment(msg) => self.environment_message(msg, cx),
            Message::Retired(result) => {
                match result {
                    Ok(()) => Self::notice(cx, copy::NOTICE_REMOVED, false),
                    Err(why) => Self::refused(cx, &why, copy::NOTICE_REMOVE_FAILED),
                }
                self.reload();
            }
            Message::ToolClosed(result) => {
                self.open_tool = None;
                if result.is_err() {
                    Self::notice(cx, copy::NOTICE_TOOL_FAILED, true);
                }
            }
            Message::Played(id, Ok(())) => self.follow_start(id),
            Message::Played(id, Err(error)) => {
                eprintln!("pirita: {error}");
                // On the tile and the page too: console mode shows no notice.
                self.activity
                    .set_failure(&id, crate::run::state::Failure::Start);
                Self::notice(cx, copy::NOTICE_PLAY_FAILED, true);
            }
            Message::Identified {
                path,
                kind,
                exe_for,
            } => self.identified(path, kind, exe_for, cx),
            Message::DropRead(path, kind, place) => self.drop_read(path, kind, place, cx),
            Message::Permitted(id, Ok(())) => self.play_unless_opening(&id),
            Message::Permitted(_, Err(error)) => {
                eprintln!("pirita: {error}");
                Self::notice(cx, copy::NOTICE_PLAY_FAILED, true);
            }
            Message::NoSandbox(id) => {
                self.activity
                    .set_failure(&id, crate::run::state::Failure::NoBwrap);
            }
            Message::FolderChecked(target, asked, checked) => {
                self.folder_checked(&target, &asked, checked);
            }
            Message::LooseMade(Ok(())) => {
                Self::notice(cx, copy::NOTICE_LOOSE_DONE, false);
                self.reload();
            }
            Message::LooseMade(Err(_)) => Self::notice(cx, copy::NOTICE_LOOSE_FAILED, true),
            Message::DepStep { dir, .. } | Message::DepsDone { dir }
                if self.install.as_ref().is_none_or(|i| i.dir != dir) => {}
            Message::DepStep { dir, verb, result } => match result {
                Ok(()) => {
                    if let Some(install) = self.install.as_mut() {
                        install.done += 1;
                    }
                    self.bottle_edit(&dir, BottleEdit::Installed(verb));
                }
                Err(_) => {
                    let title = copy::verb_title(&verb).unwrap_or(&verb).to_owned();
                    Self::notice(cx, &format!("{} {title}", copy::NOTICE_DEP_FAILED), true);
                }
            },
            Message::DepsDone { .. } => {
                self.install = None;
                self.install_cancel = None;
            }
            Message::Added(Ok(added)) => self.added(*added, cx),
            Message::Added(Err(_)) => {
                self.add = None;
                Self::notice(cx, copy::NOTICE_ADD_FAILED, true);
            }
            Message::Candidates(list) => {
                let scanning = self
                    .add
                    .take_if(|stage| matches!(stage, AddStage::Scanning { .. }));
                if let Some(AddStage::Scanning { dir, program }) = scanning {
                    self.add = Some(AddStage::Propose {
                        dir,
                        program,
                        candidates: list,
                        scroll: ScrollState::new(),
                    });
                }
            }
        }
    }

    /// Takes a fresh read of the activity. The layer over a game writes its
    /// choices to disk, and its game resuming is what the window hears of
    /// them, console mode or not.
    fn take_activity(&mut self, mut activity: Activity) {
        activity.carry_failures(&self.activity);
        if activity.live() != self.activity.live() {
            self.reload();
        }
        self.activity = activity;
        self.settle_closing();
    }

    /// Drops the "Cerrar el juego" question once its game ended or its program
    /// left the library.
    fn settle_closing(&mut self) {
        let gone = self.closing.as_ref().is_some_and(|id| {
            self.activity.live_of(id).is_none() || self.library.program(id).is_none()
        });
        if gone {
            self.closing = None;
        }
    }

    fn added(&mut self, added: Added, cx: &mut AppCx<'_>) {
        let dir = added.entry.dir.clone();
        match self.library.entry_mut(&dir) {
            Some(slot) => *slot = added.entry,
            None => self.library.entries.push(added.entry),
        }
        if added.installer {
            self.play(&added.program);
            self.add = Some(AddStage::Installing {
                dir,
                program: added.program,
                before: added.before,
                was_live: false,
            });
        } else {
            self.add = None;
            self.go(Page::Program(added.program), cx);
        }
    }

    /// When the installer's game stops running, look for its shortcuts.
    fn installer_progress(&mut self) {
        let Some(AddStage::Installing {
            dir,
            program,
            before,
            was_live,
        }) = self
            .add
            .take_if(|stage| matches!(stage, AddStage::Installing { .. }))
        else {
            return;
        };
        let live = self.activity.live_of(&program).is_some();
        if live || !was_live {
            self.add = Some(AddStage::Installing {
                dir,
                program,
                before,
                was_live: was_live || live,
            });
        } else {
            self.scan_installer(dir, program, before);
        }
    }

    fn open_search(&mut self, cx: &mut AppCx<'_>) {
        self.search_open = true;
        cx.focus(library::search_key());
        cx.redraw();
    }

    fn set_filter(&mut self, filter: Filter) {
        let hidden = filter == Filter::Hidden;
        self.hidden_view = hidden.then(|| self.page.clone());
        // An environment's page has no filter of its own: the grid keeps its.
        if !matches!(self.page, Page::Bottle(_)) {
            self.filter = if hidden { Filter::All } else { filter };
        }
        self.scroll = ScrollState::new();
    }

    fn viewport(&self, cx: &ViewCx<'_>) -> f32 {
        let metrics = &cx.theme.metrics;
        (cx.size.1 - metrics.title_band - metrics.window_margin).max(120.0)
    }

    /// What stands before the page's title (the way back), the title, its
    /// search field and what follows the title.
    fn heading(&self, cx: &ViewCx<'_>) -> Heading {
        let mut leading = None;
        let mut search = None;
        let mut controls = Vec::new();
        let title = match &self.page {
            Page::Library | Page::Loose => {
                search = Some(text_field(
                    library::search_key(),
                    SEARCH_FIELD,
                    copy::SEARCH,
                    None,
                    true,
                    cx,
                ));
                controls = library::bar_controls(
                    cx,
                    &self.filters(),
                    self.filter_on(&self.page),
                    filter_fits_as_segments(cx),
                );
                if self.page == Page::Library {
                    copy::LIBRARY
                } else {
                    copy::LOOSE
                }
            }
            Page::Bottle(slug) => {
                let filters = self.filters();
                if !filters.is_empty() {
                    // Beside two buttons with words, always the menu button.
                    controls.push(library::filter_control(
                        cx,
                        &filters,
                        self.filter_on(&self.page),
                        false,
                    ));
                }
                controls.push(button_with_icon(
                    bottle::add_key(),
                    "plus",
                    copy::ADD_PROGRAM,
                    ButtonKind::Normal,
                    self.data_ready(),
                    cx,
                ));
                controls.push(button_with_icon(
                    bottle::install_program_key(),
                    "package",
                    copy::INSTALL,
                    ButtonKind::Normal,
                    self.data_ready(),
                    cx,
                ));
                controls.push(tool_button(
                    bottle::more_key(),
                    "settings",
                    Label::new(copy::MORE_ACTIONS),
                    true,
                    true,
                    cx,
                ));
                self.library.bottle(slug).map_or("", |b| b.name())
            }
            Page::Program(id) => {
                let found = self.library.program(id);
                let place = found.map_or_else(String::new, |p| p.entry.name().to_owned());
                leading = Some(tool_button(
                    back_key(),
                    "go-previous",
                    Label::owned(copy::back_to(&place)),
                    false,
                    true,
                    cx,
                ));
                found.map_or("", |p| p.program.name.as_str())
            }
            Page::Runners | Page::Components => {
                controls.push(button_with_icon(
                    runners::refresh_key(),
                    "view-refresh",
                    copy::REFRESH_VERSIONS,
                    ButtonKind::Normal,
                    !self.catalog.fetching,
                    cx,
                ));
                if self.page == Page::Runners {
                    copy::RUNNERS
                } else {
                    copy::COMPONENTS
                }
            }
            Page::Import => copy::WELCOME,
        };
        controls.push(self.hide_button(cx));
        // Without the search field after them, the controls end the title
        // band: past the default roundness they keep further from the corner.
        let corner = if search.is_none() {
            // style: allow the excess over the default radius
            (cx.theme.metrics.radius.window - celestina_tokens::generated::radius::WINDOW).max(0.0)
                / 2.0
        } else {
            0.0
        };
        // The frame folds the search before these controls cut the title.
        let width = controls.iter().map(ui::width_bound).sum::<f32>()
            + cx.theme.spacing.sm * controls.len().saturating_sub(1) as f32;
        let trailing = (!controls.is_empty()).then(|| {
            let mut row = view::row(Key::named("pirita-bar-controls"))
                .grow()
                .gap(cx.theme.spacing.sm)
                .align(Align::Center)
                .justify(Justify::End)
                .children(controls);
            row.style.padding.right = taffy::LengthPercentage::length(corner);
            row
        });
        (leading, title.to_owned(), search, trailing, width)
    }

    fn content(&self, cx: &ViewCx<'_>) -> View {
        let viewport = self.viewport(cx);
        let content_width = ui::content_width(cx);
        // Every page starts at the title's line and keeps to the left.
        let pane = |inner: View| {
            let column = view::col(Key::named("pirita-pane-column"))
                .width(content_width)
                .align(Align::Start);
            celestina_app::scroll_area(
                ui::page_scroll_key(),
                &self.scroll,
                viewport,
                column.child(inner),
            )
            .width(content_width)
        };
        match &self.page {
            Page::Library | Page::Loose => {
                let shown = self.listed();
                let Some(scope) = scope_of(&self.page) else {
                    return nav::empty_page(cx, copy::NO_MATCHES);
                };
                library::grid(
                    cx,
                    &GridData {
                        shown: &shown,
                        activity: &self.activity,
                        now: now(),
                        scroll: &self.scroll,
                        viewport_height: viewport,
                        covers: &self.covers,
                        section: scope.section(),
                        empty: self.why_empty(&scope),
                        can_add: self.data_ready(),
                    },
                )
            }
            Page::Bottle(slug) => match self.library.bottle(slug) {
                Some(entry) => {
                    let programs = self.listed();
                    pane(bottle::page(
                        cx,
                        &BottleData {
                            entry,
                            programs: &programs,
                            activity: &self.activity,
                            empty: self.why_empty(&Scope::Bottle(slug.clone())),
                            can_add: self.data_ready(),
                            install: self.install.as_ref().filter(|i| i.dir == entry.dir),
                            tools_ready: self.tools_ready(),
                            installing: self.install.is_some(),
                            covers: &self.covers,
                            content_width,
                            open_tool: self
                                .open_tool
                                .as_ref()
                                .map(|(dir, tool)| (dir.as_path(), *tool)),
                            warning: self
                                .bottle_warning
                                .as_ref()
                                .filter(|(dir, _)| *dir == entry.dir)
                                .map(|(_, warning)| warning),
                            pad_ready: self.pad_ready,
                            screens: self.screens.as_deref(),
                        },
                    ))
                }
                None => nav::empty_page(cx, copy::NO_MATCHES),
            },
            Page::Program(id) => match self.library.program(id) {
                Some(found) => pane(program::page(
                    cx,
                    &PageData {
                        program: found,
                        activity: &self.activity,
                        now: now(),
                        advanced_open: self.advanced_open,
                        warning: self
                            .warning
                            .as_ref()
                            .filter(|(id, _)| *id == found.program.id)
                            .map(|(_, warning)| warning),
                        others: found.entry.file.programs.len().saturating_sub(1),
                        renaming: self.renaming.as_ref() == Some(&found.program.id),
                        covers: &self.covers,
                        content_width,
                        pad_ready: self.pad_ready,
                        screens: self.screens.as_deref(),
                    },
                )),
                None => nav::empty_page(cx, copy::NO_MATCHES),
            },
            Page::Runners => match &self.dirs {
                Some(dirs) => pane(runners::page(
                    cx,
                    &runners::RunnersData {
                        runners: &self.runners,
                        usage: &usage_of(&self.library),
                        copied: &self
                            .runners
                            .iter()
                            .filter(|r| copied(dirs, r))
                            .map(|r| r.id.clone())
                            .collect(),
                        catalog: &self.catalog,
                        available: &runners::available(&self.catalog, dirs, true),
                        content_width,
                    },
                )),
                None => nav::empty_page(cx, copy::NO_MATCHES),
            },
            Page::Components => match &self.dirs {
                Some(dirs) => pane(components::page(
                    cx,
                    &self.catalog,
                    &runners::available(&self.catalog, dirs, false),
                    &self
                        .catalog
                        .installed
                        .iter()
                        .map(|item| component_usage(&self.library, item))
                        .collect::<Vec<_>>(),
                    content_width,
                )),
                None => nav::empty_page(cx, copy::NO_MATCHES),
            },
            Page::Import => pane(import::page(
                cx,
                &self.import,
                self.probe.as_ref(),
                content_width,
            )),
        }
    }

    fn ui_event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.console_event(&ev, cx) {
            return;
        }
        match ev {
            UiEvent::DropHover { key } => {
                self.drop_hover(key);
                cx.redraw();
            }
            UiEvent::Dropped { key, bytes } => {
                self.dropped(key, &bytes, cx);
                cx.redraw();
            }
            UiEvent::Click(key) | UiEvent::Activate(key) => {
                if presses(&ev) {
                    self.pressed(key, cx);
                }
            }
            UiEvent::FieldChanged(id) => {
                let text = cx.field_text(id).unwrap_or_default().to_owned();
                if id == SEARCH_FIELD {
                    self.query = text;
                    self.scroll = ScrollState::new();
                } else if id == environments::NAME_FIELD {
                    self.typed_name = text;
                } else if id == deps::QUERY_FIELD {
                    if let Some(modal) = self.deps.as_mut() {
                        modal.query_text = text;
                        modal.scroll = ScrollState::new();
                    }
                }
                cx.redraw();
            }
            UiEvent::Pointer(key, press)
                if press.phase == PointerPhase::Press
                    && press.button == Some(PointerButton::Right) =>
            {
                let entries = self.context_entries(key);
                if !entries.is_empty() {
                    let items = entries
                        .iter()
                        .map(|(label, pick)| MenuItem {
                            label: label.clone(),
                            enabled: true,
                            icon: pick_icon(pick),
                            ..MenuItem::default()
                        })
                        .collect();
                    self.menu = Some(OpenMenu {
                        program: None,
                        bottle: None,
                        picks: entries.into_iter().map(|(_, pick)| pick).collect(),
                    });
                    cx.open_menu_at_pointer(key, items);
                }
            }
            UiEvent::Escape if self.renaming.is_some() => {
                self.rename_end(cx);
                cx.redraw();
            }
            UiEvent::Escape if self.search_open => {
                if self.hide_search() {
                    cx.set_field_text(SEARCH_FIELD, "");
                }
                self.scroll = ScrollState::new();
                cx.redraw();
            }
            UiEvent::Scroll(key, _, dy) => {
                if let Some(scroll) = self.dialog_scroll() {
                    if scroll.wheel(dy) {
                        cx.redraw();
                    }
                    return;
                }
                let moved = match (self.deps.as_mut(), self.add.as_mut()) {
                    (Some(modal), _) if key != ui::page_scroll_key() => modal.scroll.wheel(dy),
                    (_, Some(AddStage::Propose { scroll, .. })) if key == add::list_key() => {
                        scroll.wheel(dy)
                    }
                    _ => self.scroll.wheel(dy),
                };
                if moved {
                    cx.redraw();
                }
            }
            _ => {}
        }
    }
}

/// The list a page shows, if it shows one of programs.
fn scope_of(page: &Page) -> Option<Scope> {
    match page {
        Page::Library => Some(Scope::Everything),
        Page::Loose => Some(Scope::Loose),
        Page::Bottle(slug) => Some(Scope::Bottle(slug.clone())),
        _ => None,
    }
}

/// Whether the bar is wide enough for the filter's segments.
fn filter_fits_as_segments(cx: &ViewCx<'_>) -> bool {
    cx.size.0 - nav_width(cx.size.0) >= library::FILTER_MIN_AREA * cx.text_scale
}

/// The glyph of a menu entry that has one.
fn pick_icon(pick: &Pick) -> Option<MenuIcon> {
    match pick {
        Pick::Hide(_, _, hide) => Some(MenuIcon::Semantic(if *hide { "eye-off" } else { "eye" })),
        Pick::More(More::Hide) => Some(MenuIcon::Semantic("eye-off")),
        Pick::More(More::Show) => Some(MenuIcon::Semantic("eye")),
        Pick::Close(_) => Some(MenuIcon::Semantic("power")),
        _ => None,
    }
}

/// Whether a click or activation is a press. A field that saves does so on
/// Enter (`Activate`) only: a click in it just places the caret.
fn presses(ev: &UiEvent) -> bool {
    let UiEvent::Click(key) = ev else {
        return true;
    };
    ![
        program::rename_field_key(),
        program::args_field_key(),
        entries_dialog::field_key(),
        cover_dialog::field_key(),
        environments::name_key(),
    ]
    .contains(key)
}

/// [`Pirita::heading`]'s leading view, title, search field, trailing view and
/// the width of its controls.
type Heading = (Option<View>, String, Option<View>, Option<View>, f32);

fn nav_width(window_width: f32) -> f32 {
    celestina_app::nav::width(celestina_app::nav::mode(window_width))
}

pub fn back_key() -> Key {
    Key::named("pirita-back")
}

/// The chooser's filters for a program or an installer: the known
/// extensions, and every file, since a Linux program may have none.
pub fn add_filters() -> Vec<FileFilter> {
    let filter = |name: &str, globs: &[&str]| FileFilter {
        name: name.to_owned(),
        globs: globs.iter().map(|g| (*g).to_owned()).collect(),
    };
    vec![
        filter(
            copy::ADD_EXE_FILTER,
            &[
                "*.exe",
                "*.EXE",
                "*.msi",
                "*.MSI",
                "*.sh",
                "*.SH",
                "*.AppImage",
                "*.appimage",
                "*.APPIMAGE",
            ],
        ),
        filter(copy::ADD_ALL_FILES, &["*"]),
    ]
}

/// Starts `pirita <mode> <id>` in a session of its own; blocks until it is
/// started.
pub(crate) fn spawn_self(path: &std::ffi::OsStr, mode: &str, id: &ProgramId) -> Result<(), String> {
    let setsid =
        tools::which(path, "setsid").ok_or_else(|| "setsid is not installed".to_owned())?;
    let exe = pirita_io::own_exe::own_exe().map_err(|e| e.to_string())?;
    let argv = self_argv(&setsid, &exe, mode, id);
    let Some((program, args)) = argv.split_first() else {
        return Err("empty command".to_owned());
    };
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let status = child.wait().map_err(|e| e.to_string())?;
    status
        .success()
        .then_some(())
        .ok_or_else(|| format!("setsid ended with {status}"))
}

impl App for Pirita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        if let Some(console) = &self.console {
            return pirita_console::view(
                cx,
                console,
                &self.library,
                &self.activity,
                &self.covers,
                &self.last_input,
                now(),
            );
        }
        let items = nav::side_items(&self.library, &self.activity);
        let lit = nav::lit_page(&self.page, &self.library);
        let (leading, title, search, trailing, trailing_width) = self.heading(cx);
        let spec = pieces::Frame {
            brand: Some(copy::APP_NAME),
            leading,
            title: &title,
            search,
            search_open: self.search_open,
            trailing,
            trailing_width,
            nav: Some(dropping::mark(
                nav::side_list(cx, &items, &lit, cx.size.0, self.data_ready()),
                self.drop_over,
            )),
            content: self.content(cx).grow(),
        };
        let mut window = pieces::frame(nav::PREFIX, spec, cx);
        window.children.extend(self.drop_views(cx));
        window
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        self.ui_event(ev, cx);
        self.next_drop();
        self.settle_hidden();
        self.settle_closing();
        self.sync_tray();
        self.aim_pad();
    }

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        self.message_handled(msg, cx);
        self.next_drop();
        self.settle_hidden();
        self.settle_closing();
        self.sync_tray();
        self.aim_pad();
        cx.redraw();
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.in_console() {
            if id == SHORTCUT_MENU || id == SHORTCUT_CONTEXT {
                self.console_menu(cx);
            }
            return;
        }
        match id {
            SHORTCUT_MENU | SHORTCUT_CONTEXT => self.keyboard_menu(cx),
            SHORTCUT_ADD if self.data_ready() => {
                // As the header's button: a bottle's page needs no question.
                self.add_into = match &self.page {
                    Page::Bottle(slug) => Some((slug.clone(), false)),
                    _ => None,
                };
                cx.choose_open_filters(false, add_filters(), TAG_ADD);
            }
            SHORTCUT_SEARCH if library::is_grid(&self.page) => self.open_search(cx),
            SHORTCUT_BACK if self.back(cx) => cx.redraw(),
            SHORTCUT_RENAME => {
                self.rename_start(cx);
                cx.redraw();
            }
            _ => {}
        }
    }

    fn navigate(&mut self, forward: bool, cx: &mut AppCx<'_>) {
        if !forward && self.back(cx) {
            cx.redraw();
        }
    }

    fn images(&mut self, cx: &mut celestina_app::ImageCx<'_>) {
        self.covers.images(cx);
    }

    fn tick(&mut self, cx: &mut TickCx<'_>) {
        self.scroll.follow(ui::page_scroll_key(), cx);
        if let Some(state) = self.entries.as_mut() {
            state.scroll.follow(entries_dialog::list_key(), cx);
        }
        if let Some(state) = self.bring.as_mut() {
            state.scroll.follow(bring::list_key(), cx);
        }
        if let Some(environments::Dialog::Delete { scroll, .. }) = self.environment.as_mut() {
            scroll.follow(environments::list_key(), cx);
        }
        if let Some(modal) = self.deps.as_mut() {
            modal.scroll.follow(deps::list_key(), cx);
        }
        if let Some(AddStage::Propose { scroll, .. }) = self.add.as_mut() {
            scroll.follow(add::list_key(), cx);
        }
        // A frame follows every closed dialog, however it closed.
        self.next_drop();
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        match tag {
            TAG_ADD => self.identify(path, None),
            TAG_EXE => {
                if let Some(id) = self.exe_for.take() {
                    self.identify(path, Some(id));
                }
            }
            TAG_FOLDER => self.folder_chosen(path),
            TAG_SCRIPT => {
                if let Some((owner, moment)) = self.script_for.take() {
                    self.set_script(owner, moment, Some(path));
                }
            }
            cover_dialog::TAG_COVER => self.cover_file_chosen(path),
            _ => {}
        }
        cx.redraw();
    }

    fn menu_picked(&mut self, _anchor: Key, index: usize, cx: &mut AppCx<'_>) {
        if let Some(menu) = self.menu.take() {
            let mut picks = menu.picks;
            if index < picks.len() {
                let pick = picks.swap_remove(index);
                self.pick_applied(pick, menu.program, menu.bottle, cx);
            }
        }
    }

    fn window_activated(
        &mut self,
        window: Option<celestina_app::WindowId>,
        activated: bool,
        cx: &mut AppCx<'_>,
    ) {
        if window.is_none() {
            self.focused = activated;
            // The keyboard comes back with no node focused.
            if activated && self.in_console() {
                cx.focus(crate::console::root_key());
            }
        }
        self.aim_pad();
        if activated {
            self.read_activity();
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if self.in_console() {
            return None;
        }
        if self.closing.is_some() {
            return self.close_modal(cx);
        }
        if let Some(dialog) = &self.cover_dialog {
            return Some(cover_dialog::modal(cx, dialog, &self.covers));
        }
        if let Some(modal) = &self.deps {
            let entry = self.library.entries.iter().find(|e| e.dir == modal.dir)?;
            let version = self
                .dirs
                .as_ref()
                .and_then(|d| winetricks_script(&d.tools))
                .map_or_else(String::new, |(_, version)| version);
            return Some(deps::modal(
                cx,
                modal,
                &entry.file.bottle,
                &entry.file.bottle.base.runner.0,
                &version,
            ));
        }
        if let Some(doomed) = &self.catalog.doomed {
            let used = match doomed {
                runners::Doomed::Runner(info) => {
                    usage_of(&self.library)
                        .get(&info.id)
                        .map(|programs| runners::InUse {
                            programs: *programs,
                            to: self.catalog.replacement.as_ref(),
                        })
                }
                runners::Doomed::Component(_) => None,
            };
            return Some(runners::delete_modal(cx, doomed, used));
        }
        if let Some(state) = &self.catalog.origin {
            return Some(origin::modal(cx, state));
        }
        if let Some(state) = &self.entries {
            return self
                .entries_data(state)
                .map(|data| entries_dialog::modal(cx, state, &data));
        }
        if let Some(state) = &self.bring {
            return Some(bring::modal(cx, state));
        }
        if let Some(dialog) = &self.environment {
            return Some(environments::modal(cx, dialog, &self.typed_name));
        }
        if let Some(dialog) = &self.folders {
            return Some(folders::modal(cx, dialog));
        }
        if self.args.is_some() {
            return Some(program::args_modal(cx));
        }
        match self.add.as_ref()? {
            AddStage::Choose(choice) => Some(add::choose_modal(cx, choice, &self.library)),
            AddStage::Installing { .. } => Some(add::installing_modal(cx)),
            AddStage::Propose {
                candidates, scroll, ..
            } => Some(add::propose_modal(cx, candidates, scroll)),
            AddStage::Working | AddStage::Scanning { .. } => None,
        }
    }

    fn modal_dismissed(&mut self, cx: &mut AppCx<'_>) {
        if self.closing.take().is_some() {
            cx.redraw();
            return;
        }
        if self.cover_dialog.is_some() {
            self.cover_close();
            cx.redraw();
            return;
        }
        if self.catalog.doomed.take().is_some() || self.catalog.origin.take().is_some() {
            cx.redraw();
            return;
        }
        // A copy on its way keeps its dialog until it answers.
        if let Some(state) = &self.bring {
            if !matches!(state.step, bring::Step::Working) {
                self.bring = None;
            }
            cx.redraw();
            return;
        }
        if self.entries.take().is_some() || self.environment.take().is_some() {
            cx.redraw();
            return;
        }
        if self.deps.take().is_none() && self.args.take().is_none() && self.folders.take().is_none()
        {
            self.add = None;
        }
        cx.redraw();
    }

    fn accepts_drop(&self, key: Key) -> bool {
        self.drop_target(key).is_some()
    }
}
