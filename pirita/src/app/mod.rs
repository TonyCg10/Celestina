//! Pirita's window: the library, a program's page, a bottle's page, the
//! dependencies and add-program modals, on `celestina-app`. State changes are
//! pure functions of [`state`], [`program`], [`deps`] and [`add`]; this file
//! wires them to the window and to workers.

pub mod add;
pub mod bottle;
pub mod components;
mod console_mode;
pub mod cover_dialog;
pub mod cover_host;
pub mod covers;
pub mod deps;
pub mod first_start;
pub mod folders;
pub mod import;
pub mod library;
pub mod nav;
pub mod origin;
pub mod program;
pub mod runners;
pub mod state;
pub mod ui;

/// How often, and how many times, the window rereads the activity after
/// starting a watcher: long enough for `bwrap`'s start watch and the D-Bus
/// proxy's wait.
const START_READ_EVERY: Duration = Duration::from_millis(500);
const START_READS: usize = 12;

#[cfg(test)]
mod tests;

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
    App, AppCx, FileFilter, MenuItem, MenuItemKind, Notice, NoticeKind, ScrollState, Shortcut,
    TickCx, UiEvent, View, ViewCx, WindowOptions,
};
use celestina_app_pieces as pieces;
use celestina_core::CancellationToken;
use celestina_paint::IconThemes;
use celestina_ui::{view, Align, Justify, Key, PointerButton, PointerPhase};
use pirita_core::{
    catalogue, launch::prefix_env, store, BottleFile, Home, ProgramId, RunnerId, WineVersion,
};

use self::{
    add::{Candidate, Choice, Dest},
    bottle::{BottleData, InstallProgress},
    deps::DepsModal,
    library::{Filter, GridData, Scope, SEARCH_FIELD},
    nav::Page,
    program::{ComponentChoice, Control, Downgrade, More, PageData, RowId, RunnerChoice, Section},
    state::{
        apply_bottle_edit, apply_edit, make_loose, runner_layout, Activity, ActivitySource, Edit,
        Entry, Library, NoActivity, RunnerInfo,
    },
};
use crate::copy;
use pirita_io::{paths::Dirs, sandbox, tools, wine, winetricks};

pub const SHORTCUT_ADD: u16 = 1;
pub const SHORTCUT_SEARCH: u16 = 2;
pub const SHORTCUT_BACK: u16 = 3;
const KEY_N: u32 = 'n' as u32;
const KEY_F: u32 = 'f' as u32;
const KEY_LEFT: u32 = 0xff51;

/// The chooser tags: a program to add, a new executable for a program.
pub const TAG_ADD: u32 = 1;
pub const TAG_EXE: u32 = 2;
/// A file whose folder the folders dialog adds.
pub const TAG_FOLDER: u32 = 3;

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
        drop_mime: None,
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
    Candidates(Vec<Candidate>),
    Probe(first_start::Probe),
    Import(import::Msg),
    Catalogue(runners::Msg),
    /// A second launch handed over: raise the window.
    Activate,
    /// A second `pirita --consola` handed over, or this one starts so.
    EnterConsole,
    Clock(crate::console::Clock),
    Pad(pirita_io::pad::PadKind, pirita_io::pad::PadEvent),
    /// The picture loader decoded a cover: draw a frame that uploads it.
    CoverReady,
    /// The cover worker found, failed or has choices to show.
    Cover(pirita_io::covers::CoverResult),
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
    Component(RowId, ComponentChoice),
    /// The mode of the N-th own folder of the folders dialog: writable or not.
    FolderMode(usize, bool),
    More(More),
    /// A filter of the library's narrow bar.
    Filter(Filter),
    Play(ProgramId),
    Open(ProgramId),
    Delete(runners::Doomed),
}

struct OpenMenu {
    program: Option<ProgramId>,
    bottle: Option<PathBuf>,
    picks: Vec<Pick>,
}

struct SaveJob {
    path: PathBuf,
    file: BottleFile,
}

/// The window.
pub struct Pirita {
    dirs: Option<Dirs>,
    path: OsString,
    source: Arc<dyn ActivitySource>,
    posts: Posts<Message>,
    saver: Option<mpsc::Sender<SaveJob>>,
    library: Library,
    loaded: bool,
    activity: Activity,
    runners: Vec<RunnerInfo>,
    page: Page,
    history: Vec<Page>,
    filter: Filter,
    query: String,
    scroll: ScrollState,
    /// The search was opened where the band only had room for its button.
    search_open: bool,
    advanced_open: bool,
    /// The downgrade warning and the program it was raised for.
    warning: Option<(ProgramId, Downgrade)>,
    deps: Option<DepsModal>,
    /// The program whose arguments the dialog edits.
    args: Option<ProgramId>,
    /// The folders dialog's working copy.
    folders: Option<folders::Dialog>,
    install: Option<InstallProgress>,
    install_cancel: Option<CancellationToken>,
    add: Option<AddStage>,
    menu: Option<OpenMenu>,
    exe_for: Option<ProgramId>,
    console: Option<crate::console::Console>,
    /// The gamepad reader, held while the console shows.
    pad: Option<pirita_io::pad::PadHandle>,
    /// The device the console's hint bar draws glyphs for.
    last_input: pirita_io::pad::LastInput,
    /// The main window holds the keyboard focus; the console ignores the pad otherwise.
    focused: bool,
    clock: crate::console::Clock,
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

use pirita_io::watch::session::unix_now as now;

/// The command that starts `pirita --run <id>` in a session of its own.
pub fn play_argv(
    setsid: &Path,
    exe: &Path,
    id: &ProgramId,
    secondary: Option<usize>,
) -> Vec<OsString> {
    let mut argv = vec![
        setsid.as_os_str().to_owned(),
        OsString::from("--fork"),
        exe.as_os_str().to_owned(),
        OsString::from("--run"),
        OsString::from(&id.0),
    ];
    if let Some(index) = secondary {
        argv.push(OsString::from("--secundario"));
        argv.push(OsString::from(index.to_string()));
    }
    argv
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
            posts: Posts::new(),
            saver: None,
            library: Library::default(),
            loaded: false,
            activity: Activity::default(),
            runners: Vec::new(),
            page: Page::Library,
            history: Vec::new(),
            filter: Filter::All,
            query: String::new(),
            scroll: ScrollState::new(),
            search_open: false,
            advanced_open: false,
            warning: None,
            deps: None,
            args: None,
            folders: None,
            install: None,
            install_cancel: None,
            add: None,
            menu: None,
            exe_for: None,
            console: None,
            pad: None,
            last_input: pirita_io::pad::LastInput::default(),
            focused: true,
            clock: crate::console::Clock::default(),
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
            self.covers.connect(delivery);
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

    /// Rereads the activity until the watcher of `id` shows it running or
    /// failed: a sandbox can fail seconds after the watcher was started.
    fn follow_start(&self, id: ProgramId) {
        let source = Arc::clone(&self.source);
        self.spawn("pirita-start-watch", move |post| {
            for _ in 0..START_READS {
                thread::sleep(START_READ_EVERY);
                let activity = source.read();
                let settled = activity.live_of(&id).is_some() || activity.failure_of(&id).is_some();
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
                        let file = state::keep_run_marks(&job.path, job.file);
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

    fn edit_program(&mut self, id: &ProgramId, edit: Edit) {
        let Some(dir) = self.library.program(id).map(|p| p.entry.dir.clone()) else {
            return;
        };
        if let Some(entry) = self.library.entry_mut(&dir) {
            if apply_edit(&mut entry.file, id, edit) {
                self.save(&dir);
            }
        }
    }

    fn play(&mut self, id: &ProgramId) {
        self.play_secondary(id, None);
    }

    /// Starts the program, or its `secondary`-th launcher, in a watcher of its own.
    /// An isolated program never starts without `bwrap`: the watcher refuses
    /// too, but only its log would say so.
    fn play_secondary(&mut self, id: &ProgramId, secondary: Option<usize>) {
        // A retry: the plate goes, and comes back if the watcher fails again.
        self.activity.clear_failure(id);
        let path = self.path.clone();
        let isolated = self.library.program(id).is_some_and(|found| {
            pirita_core::resolve(&found.entry.file.bottle.base, &found.program.settings).isolate
        });
        let id = id.clone();
        self.spawn("pirita-play", move |post| {
            if isolated && tools::which(&path, "bwrap").is_none() {
                post(Message::NoSandbox(id));
                return;
            }
            let played = spawn_run(&path, &id, secondary);
            post(Message::Played(id, played));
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

    fn go(&mut self, page: Page, cx: &mut AppCx<'_>) {
        if self.page != page {
            let before = std::mem::replace(&mut self.page, page);
            self.history.push(before);
            self.history.truncate(32);
        }
        self.scroll = ScrollState::new();
        if self.hide_search() {
            cx.set_field_text(SEARCH_FIELD, "");
        }
        self.advanced_open = false;
        self.warning = None;
    }

    fn back(&mut self, cx: &mut AppCx<'_>) -> bool {
        match self.history.pop() {
            Some(page) => {
                if self.hide_search() {
                    cx.set_field_text(SEARCH_FIELD, "");
                }
                self.page = page;
                self.scroll = ScrollState::new();
                self.warning = None;
                true
            }
            None => false,
        }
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
                kind: match pick {
                    Pick::Filter(f) => MenuItemKind::Choice {
                        current: *f == self.filter,
                    },
                    _ => MenuItemKind::Action,
                },
                enabled: true,
                ..MenuItem::default()
            })
            .collect();
        self.menu = Some(OpenMenu {
            program,
            bottle,
            picks: entries.into_iter().map(|(_, pick)| pick).collect(),
        });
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
                let entries: Vec<(String, Pick)> = match id {
                    RowId::Runner => self.runner_entries(),
                    RowId::FrameLimit => program::FRAME_LIMITS
                        .iter()
                        .map(|l| (program::frame_limit_label(*l), Pick::Frame(*l)))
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
                };
                if !entries.is_empty() {
                    self.open_menu(id.select_key(), Some(program_id), None, entries, cx);
                }
            }
            Control::Action(..) if id == RowId::Exe => {
                self.exe_for = Some(program_id);
                cx.choose_open_filtered(false, add_filter(), TAG_EXE);
            }
            Control::Button(_) if id == RowId::Folders => {
                self.open_folders_of_program(&program_id);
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

    fn pick_applied(
        &mut self,
        pick: Pick,
        program: Option<ProgramId>,
        bottle: Option<PathBuf>,
        cx: &mut AppCx<'_>,
    ) {
        match (pick, program, bottle) {
            (Pick::Play(id), _, _) => self.play(&id),
            (Pick::Open(id), _, _) => self.go(Page::Program(id), cx),
            (Pick::Delete(doomed), _, _) => self.catalog.doomed = Some(doomed),
            (Pick::Runner(runner), Some(id), _) => self.choose_runner(&id, runner),
            (Pick::Frame(limit), Some(id), _) => self.edit_program(&id, Edit::FrameLimit(limit)),
            (Pick::Sync(sync), Some(id), _) => self.edit_program(&id, Edit::Sync(sync)),
            (Pick::Component(row, choice), Some(id), _) => {
                if let Some(edit) = choice.edit(row) {
                    self.edit_program(&id, edit);
                }
            }
            (Pick::FolderMode(index, writable), _, _) => self.folder_mode_picked(index, writable),
            (Pick::Filter(filter), _, _) => self.set_filter(filter),
            (Pick::More(more), program, bottle) => self.more_applied(more, program, bottle, cx),
            (Pick::Runner(runner), None, Some(dir)) => {
                self.bottle_edit(&dir, state::BottleEdit::Runner(runner));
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
            More::OpenSecondary(index) => {
                if let Some(id) = &program {
                    self.play_secondary(id, Some(index));
                }
            }
            More::InstallDeps => {
                if self.tools_ready() && self.install.is_none() {
                    self.open_deps(dir);
                }
            }
        }
    }

    fn bottle_edit(&mut self, dir: &Path, edit: state::BottleEdit) {
        if let Some(entry) = self.library.entry_mut(dir) {
            apply_bottle_edit(&mut entry.file, edit);
            self.save(dir);
        }
    }

    /// Reads the chosen runner's Wine before deciding whether to ask first.
    fn choose_runner(&mut self, program: &ProgramId, runner: RunnerId) {
        let Some(info) = self.runners.iter().find(|r| r.id == runner).cloned() else {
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

    fn make_loose(&mut self, runner: RunnerId, id: &ProgramId) {
        let (Some(dirs), Some(found)) = (self.dirs.clone(), self.library.program(id)) else {
            return;
        };
        let source = found.entry.clone();
        let id = id.clone();
        self.warning = None;
        self.spawn("pirita-loose", move |post| {
            let result = make_loose(&dirs, &source, &id, &runner, &CancellationToken::new())
                .map(|_| ())
                .map_err(|e| e.to_string());
            post(Message::LooseMade(result));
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
        // One winetricks at a time, in any bottle.
        if self.install.is_some() {
            return;
        }
        let Some(entry) = self.library.entries.iter().find(|e| e.dir == dir) else {
            return;
        };
        let Some(runner) = self
            .runners
            .iter()
            .find(|r| r.id == entry.file.bottle.base.runner)
            .cloned()
        else {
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
                runner: &layout.dist,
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

    fn confirm_add(&mut self, choice: Choice, cx: &mut AppCx<'_>) {
        let Some(dirs) = self.dirs.clone() else {
            Self::notice(cx, copy::NOTICE_NO_HOME, true);
            return;
        };
        let target = match &choice.dest {
            Dest::Bottle(slug) => self.library.bottle(slug).cloned(),
            Dest::Loose => None,
        };
        let runner = self.runners.first().cloned();
        if target.is_none() && (choice.dest != Dest::Loose || runner.is_none()) {
            Self::notice(cx, copy::NOTICE_ADD_FAILED, true);
            return;
        }
        self.add = Some(AddStage::Working);
        let host: Vec<(String, String)> = pirita_io::host_env();
        self.spawn("pirita-add", move |post| {
            let id = add::new_program_id();
            let result = (|| -> Result<Added, String> {
                let entry = match (target, runner) {
                    (Some(mut entry), _) => {
                        let program = choice
                            .program(id.clone(), Home::Bottle(entry.file.bottle.slug.clone()));
                        // Add to what is on disk, not to the copy the window held.
                        entry.file = store::load(&entry.manifest()).map_err(|e| e.to_string())?;
                        entry.file.programs.push(program);
                        store::save(&entry.manifest(), &entry.file).map_err(|e| e.to_string())?;
                        entry
                    }
                    (None, Some(runner)) => {
                        let program = choice.program(id.clone(), Home::Loose);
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
            post(Message::Added(result.map(Box::new)));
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

    /// The handler of a click or Enter on `key`.
    fn pressed(&mut self, key: Key, cx: &mut AppCx<'_>) {
        if self.modal_pressed(key, cx) {
            cx.redraw();
            return;
        }
        let items = nav::side_items(&self.library);
        if let Some(page) = nav::page_of(&items, key) {
            self.go(page, cx);
            cx.redraw();
            return;
        }
        for (index, filter) in Filter::ALL.iter().enumerate() {
            if segment_key(&library::filter_key(), index) == key {
                self.set_filter(*filter);
                cx.redraw();
                return;
            }
        }
        if key == library::filter_menu_key() {
            let entries = library::filter_options()
                .into_iter()
                .map(|(filter, label)| (label.to_owned(), Pick::Filter(filter)))
                .collect();
            self.open_menu(library::filter_menu_key(), None, None, entries, cx);
            cx.redraw();
            return;
        }
        if key == pieces::search_button_key(nav::PREFIX) {
            self.open_search(cx);
        } else if key == library::add_key()
            || key == library::empty_add_key()
            || key == bottle::add_key()
            || key == nav::add_key()
        {
            cx.choose_open_filtered(false, add_filter(), TAG_ADD);
        } else if key == library::console_key() {
            self.enter_console(cx);
        } else if key == library::import_key() {
            self.go(Page::Import, cx);
            self.import_scan();
        } else if self.origin_pressed(key, cx)
            || self.import_pressed(key, cx)
            || self.catalogue_pressed(key)
        {
        } else if key == back_key() {
            self.back(cx);
        } else if key == program::play_key() || key == program::retry_key() {
            if let Some(id) = self.current_program() {
                self.play(&id);
            }
        } else if key == program::cover_key() {
            if let Some(id) = self.current_program() {
                self.cover_open(&id, cx);
            }
        } else if key == program::folder_key() {
            self.open_folder(cx);
        } else if key == program::more_key() {
            if let Some(id) = self.current_program() {
                let shared = self
                    .library
                    .program(&id)
                    .is_some_and(|p| !p.entry.is_loose());
                let launchers = self
                    .library
                    .program(&id)
                    .map(|p| p.program.secondary.clone())
                    .unwrap_or_default();
                let entries = program::more_of_program(shared, launchers.len())
                    .into_iter()
                    .map(|more| match more {
                        More::OpenSecondary(i) => (
                            launchers
                                .get(i)
                                .map_or_else(String::new, |l| copy::open_secondary(&l.name)),
                            Pick::More(more),
                        ),
                        _ => (more.label().to_owned(), Pick::More(more)),
                    })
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

    fn shown_ids(&self) -> Vec<ProgramId> {
        match &self.page {
            Page::Library => library::visible(
                &self.library,
                &Scope::Everything,
                &self.activity,
                self.filter,
                &self.query,
            ),
            Page::Loose => library::visible(
                &self.library,
                &Scope::Loose,
                &self.activity,
                self.filter,
                &self.query,
            ),
            _ => Vec::new(),
        }
        .into_iter()
        .map(|p| p.program.id.clone())
        .collect()
    }

    /// What a right click on `key` offers: the actions its row or tile has.
    fn context_entries(&self, key: Key) -> Vec<(String, Pick)> {
        let program = |id: &ProgramId| {
            vec![
                (copy::PLAY.to_owned(), Pick::Play(id.clone())),
                (copy::OPEN_PAGE.to_owned(), Pick::Open(id.clone())),
            ]
        };
        let delete = |doomed| vec![(copy::DELETE.to_owned(), Pick::Delete(doomed))];
        let at = |kind, len| (0..len).find(|i| ui::menu_key(kind, *i) == key);
        let shown = self.shown_ids();
        if let Some(index) = at("tile", shown.len()) {
            return shown.get(index).map_or_else(Vec::new, program);
        }
        if let Page::Bottle(slug) = &self.page {
            let listed = self.library.programs_of(slug);
            if let Some(index) = at("program", listed.len()) {
                let found = listed.get(index);
                return found.map_or_else(Vec::new, |p| program(&p.program.id));
            }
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

    fn grid_or_list_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        match library::tile_of(key, &self.shown_ids()) {
            Some((id, true)) => {
                self.play(&id);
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
        let listed: Vec<ProgramId> = entry
            .file
            .programs
            .iter()
            .take(bottle::MAX_LISTED)
            .map(|p| p.id.clone())
            .collect();
        if let Some((id, play)) = bottle::program_of(key, &listed) {
            if play {
                self.play(&id);
            } else {
                self.go(Page::Program(id), cx);
            }
        } else if key == bottle::runner_key() || key == bottle::runner_select_key() {
            let entries = self.runner_entries();
            if !entries.is_empty() {
                self.open_menu(
                    bottle::runner_select_key(),
                    None,
                    Some(entry.dir.clone()),
                    entries,
                    cx,
                );
            }
        } else if key == bottle::wayland_key() {
            self.bottle_edit(
                &entry.dir,
                state::BottleEdit::Wayland(!entry.file.bottle.base.wayland),
            );
        } else if key == bottle::isolate_key() {
            self.bottle_edit(
                &entry.dir,
                state::BottleEdit::Isolate(!entry.file.bottle.base.isolate),
            );
        } else if key == bottle::network_key() {
            self.bottle_edit(
                &entry.dir,
                state::BottleEdit::Network(!entry.file.bottle.base.network),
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

    /// Clicks inside a modal; whether `key` was one of its keys.
    fn modal_pressed(&mut self, key: Key, cx: &mut AppCx<'_>) -> bool {
        if self.cover_dialog.is_some() {
            return self.cover_pressed(key, cx);
        }
        if self.catalog.doomed.is_some() {
            if key == pieces::confirm_key(runners::DELETE_PREFIX) {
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
                if self.start_console {
                    self.enter_console(cx);
                }
            }
            Message::CoverReady => cx.redraw(),
            Message::Activate => cx.activate(),
            Message::EnterConsole => self.enter_console(cx),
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
            Message::Activity(mut activity) => {
                activity.carry_failures(&self.activity);
                self.activity = activity;
                self.installer_progress();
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
                        self.warning = Some((program, warning))
                    }
                    (Some(RunnerChoice::Apply), _) => {
                        self.edit_program(&program, Edit::Runner(runner))
                    }
                    (None, _) => {}
                }
            }
            Message::Played(id, Ok(())) => self.follow_start(id),
            Message::Played(_, Err(_)) => Self::notice(cx, copy::NOTICE_PLAY_FAILED, true),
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
                    self.bottle_edit(&dir, state::BottleEdit::Installed(verb));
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
                if let Some(AddStage::Scanning { dir, program }) = self.add.take() {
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
        }) = self.add.take()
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
        self.filter = filter;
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
                let area = cx.size.0 - nav_width(cx.size.0);
                controls = library::bar_controls(
                    cx,
                    self.filter,
                    area >= library::FILTER_MIN_AREA * cx.text_scale,
                );
                if self.page == Page::Library {
                    copy::LIBRARY
                } else {
                    copy::LOOSE
                }
            }
            Page::Bottle(slug) => {
                controls.push(button_with_icon(
                    bottle::add_key(),
                    "plus",
                    copy::ADD_PROGRAM,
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
                let scope = if self.page == Page::Library {
                    Scope::Everything
                } else {
                    Scope::Loose
                };
                let shown = library::visible(
                    &self.library,
                    &scope,
                    &self.activity,
                    self.filter,
                    &self.query,
                );
                library::grid(
                    cx,
                    &GridData {
                        shown: &shown,
                        activity: &self.activity,
                        now: now(),
                        scroll: &self.scroll,
                        viewport_height: viewport,
                        covers: &self.covers,
                        nothing: self.loaded && self.library.programs().is_empty(),
                    },
                )
            }
            Page::Bottle(slug) => match self.library.bottle(slug) {
                Some(entry) => {
                    let programs = self.library.programs_of(slug);
                    pane(bottle::page(
                        cx,
                        &BottleData {
                            entry,
                            programs: &programs,
                            install: self.install.as_ref().filter(|i| i.dir == entry.dir),
                            tools_ready: self.tools_ready(),
                            installing: self.install.is_some(),
                            covers: &self.covers,
                            content_width,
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
                        covers: &self.covers,
                        content_width,
                    },
                )),
                None => nav::empty_page(cx, copy::NO_MATCHES),
            },
            Page::Runners => match &self.dirs {
                Some(dirs) => pane(runners::page(
                    cx,
                    &runners::RunnersData {
                        runners: &self.runners,
                        usage: &runners::usage_of(&self.library),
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
                        .map(|item| runners::component_usage(&self.library, item))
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

/// The chooser's filter for a program or an installer.
pub fn add_filter() -> FileFilter {
    FileFilter {
        name: copy::ADD_EXE_FILTER.to_owned(),
        globs: ["*.exe", "*.EXE", "*.msi", "*.MSI"]
            .iter()
            .map(|g| (*g).to_owned())
            .collect(),
    }
}

/// Starts `pirita --run <id>` detached with `setsid`.
fn spawn_run(
    path: &std::ffi::OsStr,
    id: &ProgramId,
    secondary: Option<usize>,
) -> Result<(), String> {
    let setsid =
        tools::which(path, "setsid").ok_or_else(|| "setsid is not installed".to_owned())?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let argv = play_argv(&setsid, &exe, id, secondary);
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
    child.wait().map(|_| ()).map_err(|e| e.to_string())
}

impl App for Pirita {
    type Message = Message;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        if let Some(console) = &self.console {
            return crate::console::view(
                cx,
                console,
                &self.library,
                &self.activity,
                &self.covers,
                &self.last_input,
                now(),
            );
        }
        let items = nav::side_items(&self.library);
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
            nav: Some(nav::side_list(
                cx,
                &items,
                &lit,
                cx.size.0,
                self.data_ready(),
            )),
            content: self.content(cx).grow(),
        };
        pieces::frame(nav::PREFIX, spec, cx)
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.console_event(&ev, cx) {
            return;
        }
        match ev {
            UiEvent::Click(key) | UiEvent::Activate(key) => self.pressed(key, cx),
            UiEvent::FieldChanged(id) => {
                let text = cx.field_text(id).unwrap_or_default().to_owned();
                if id == SEARCH_FIELD {
                    self.query = text;
                    self.scroll = ScrollState::new();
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
                    let picks = entries.iter().map(|(label, _)| MenuItem {
                        label: label.clone(),
                        enabled: true,
                        ..MenuItem::default()
                    });
                    let items = picks.collect();
                    self.menu = Some(OpenMenu {
                        program: None,
                        bottle: None,
                        picks: entries.into_iter().map(|(_, pick)| pick).collect(),
                    });
                    cx.open_menu_at_pointer(key, items);
                }
            }
            UiEvent::Escape if self.search_open => {
                if self.hide_search() {
                    cx.set_field_text(SEARCH_FIELD, "");
                }
                self.scroll = ScrollState::new();
                cx.redraw();
            }
            UiEvent::Scroll(key, _, dy) => {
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

    fn message(&mut self, msg: Message, cx: &mut AppCx<'_>) {
        self.message_handled(msg, cx);
        cx.redraw();
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if self.in_console() {
            return;
        }
        match id {
            SHORTCUT_ADD if self.data_ready() => {
                cx.choose_open_filtered(false, add_filter(), TAG_ADD);
            }
            SHORTCUT_SEARCH if library::is_grid(&self.page) => self.open_search(cx),
            SHORTCUT_BACK if self.back(cx) => cx.redraw(),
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
        if let Some(modal) = self.deps.as_mut() {
            modal.scroll.follow(deps::list_key(), cx);
        }
        if let Some(AddStage::Propose { scroll, .. }) = self.add.as_mut() {
            scroll.follow(add::list_key(), cx);
        }
    }

    fn chosen(&mut self, tag: u32, paths: Vec<PathBuf>, cx: &mut AppCx<'_>) {
        let Some(path) = paths.into_iter().next() else {
            return;
        };
        match tag {
            TAG_ADD => {
                self.add = Some(AddStage::Choose(Choice::new(path, &self.library)));
            }
            TAG_EXE => {
                if let Some(id) = self.exe_for.take() {
                    self.edit_program(&id, Edit::Exe(path));
                }
            }
            TAG_FOLDER => self.folder_chosen(path),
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
        _cx: &mut AppCx<'_>,
    ) {
        if window.is_none() {
            self.focused = activated;
        }
        if activated {
            self.read_activity();
        }
    }

    fn modal(&self, cx: &ViewCx<'_>) -> Option<View> {
        if self.in_console() {
            return None;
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
            return Some(runners::delete_modal(cx, doomed));
        }
        if let Some(state) = &self.catalog.origin {
            return Some(origin::modal(cx, state));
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
        if self.cover_dialog.is_some() {
            self.cover_close();
            cx.redraw();
            return;
        }
        if self.catalog.doomed.take().is_some() || self.catalog.origin.take().is_some() {
            cx.redraw();
            return;
        }
        if self.deps.take().is_none() && self.args.take().is_none() && self.folders.take().is_none()
        {
            self.add = None;
        }
        cx.redraw();
    }
}
