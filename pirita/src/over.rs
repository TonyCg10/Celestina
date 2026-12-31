//! `pirita --sobre <id>`: console mode on an overlay layer over the paused
//! game, on the game's output, until that game runs again or ends.

#[cfg(test)]
mod tests;

use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
    process::ExitCode,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
    time::{Duration, Instant},
};

use celestina_app::{
    args::CommonArgs, worker::Posts, App, AppCx, ImageCx, LayerOutput, Shortcut, TickCx, UiEvent,
    View, ViewCx, WindowId,
};
use celestina_app_overlay::{run_overlay, OverlaySpec};
use pirita_console::{
    self as console, clock_at,
    cover_search::Stage,
    covers::Covers,
    nav::{KEY_F10, KEY_MENU},
    Clock, Console, ConsoleAction,
};
use pirita_core::{
    apply_edit, catalogue, store, Activity, ActivitySource, CoverOrigin, Edit, Failure,
    ListSection, Live, ProgramId, RunnerId, WineVersion,
};
use pirita_io::{
    covers::{CoverJob, CoverResult},
    library::{keep_run_marks, Library, RunnerInfo},
    pad::{self, LastInput, PadEvent, PadKind},
    paths::Dirs,
    steamgriddb::{Grid, SgdbError},
    tools,
    watch::{output, PROC},
    wine,
};

use crate::{
    app::{
        console_mode::{ask_watcher, panel_warning},
        cover_host::HostIo,
        launch,
        program::{runner_choice, RunnerChoice},
        spawn_self, Launched,
    },
    run::{
        centre::day_start,
        state::{self as live, Ask, LiveState},
    },
};

/// The layer-shell namespace the compositor's rules match.
pub const NAMESPACE: &str = "pirita-over";

/// How often the running games are looked at.
const POLL: Duration = Duration::from_millis(500);
/// How often the frozen game's window and the running games are looked at
/// while the layer is up.
const LOOK: Duration = Duration::from_millis(200);
/// How often everything is read again, for the clock and the play times.
const REREAD: Duration = Duration::from_secs(15);
/// How long a layer that is leaving is waited for before giving up.
const LOCK_WAIT: Duration = Duration::from_secs(1);
/// How many times the activity is read after starting another game, long
/// enough for its sandbox to fail.
const START_READS: usize = 12;
/// How long a resume is waited for before the strip takes over.
const RESUME_WAIT: Duration = Duration::from_secs(2);
/// How long a choice still being saved keeps a leaving layer alive.
const SAVE_WAIT: Duration = Duration::from_secs(30);
/// The Menu key, console mode's "Opciones".
const SHORTCUT_MENU: u16 = 1;

/// The right to be the one layer: held while the process lives. `None` when
/// another layer keeps it for longer than `wait`.
pub fn claim(runtime_dir: &Path, wait: Duration) -> io::Result<Option<File>> {
    let dir = runtime_dir.join("pirita");
    fs::create_dir_all(&dir)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(dir.join("over.lock"))?;
    let until = Instant::now() + wait;
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if Instant::now() < until => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(TryLockError::WouldBlock) => return Ok(None),
            Err(TryLockError::Error(error)) => return Err(error),
        }
    }
}

/// Applies `edit` to program `id` of the manifest at `path`, keeping what
/// its watcher wrote there.
pub fn write(path: &Path, id: &ProgramId, edit: Edit) -> Result<(), String> {
    let mut file = store::load(path).map_err(|e| e.to_string())?;
    if !apply_edit(&mut file, id, edit) {
        return Err(format!("no program with id {}", id.0));
    }
    let file = keep_run_marks(path, file);
    store::save(path, &file).map_err(|e| e.to_string())
}

/// Whether the layer over `own` is done: its game no longer waits frozen, or
/// one started from the layer is on screen.
pub fn leaves(own: &ProgramId, started: &BTreeSet<ProgramId>, activity: &Activity) -> bool {
    activity.live_of(own) != Some(Live::Paused) || shown_of(started, activity).is_some()
}

/// The program started from the layer whose game has a window.
fn shown_of<'a>(started: &'a BTreeSet<ProgramId>, activity: &Activity) -> Option<&'a ProgramId> {
    started
        .iter()
        .find(|id| activity.live_of(id) == Some(Live::Running))
}

/// Whether a layer is up: its lock is held. The window leaves the pad to it.
pub fn is_up(runtime_dir: &Path) -> bool {
    OpenOptions::new()
        .write(true)
        .open(runtime_dir.join("pirita").join("over.lock"))
        .is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

pub enum Msg {
    /// The loop runs: read the folders.
    Start,
    /// What the layer shows first, and the game's output.
    Ready {
        library: Library,
        activity: Activity,
        output: Option<String>,
    },
    Activity(Activity),
    Clock(Clock),
    Pad(PadKind, PadEvent),
    CoverReady,
    Launched(ProgramId, Launched),
    /// The frozen game's window is no longer in front, or is again.
    Away(bool),
    /// The game was asked to go on: nothing more to show.
    Done,
    /// The game asked to go on did not: the watcher's strip takes over.
    NotResumed,
    /// A choice took too long to save.
    GiveUp,
    Runners(Vec<RunnerInfo>),
    /// The Wine version of a runner asked for.
    RunnerWine(ProgramId, RunnerId, Result<WineVersion, String>),
    /// The folders as a choice saved by the layer left them.
    Saved(Library),
    Cover(CoverResult),
}

/// What a press asks of the layer's process.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Effect {
    None,
    Quit,
    /// Give a running game's window the focus and leave.
    Focus(ProgramId),
    Ask(ProgramId, Ask),
    /// Ask the game to go on and take the layer away.
    Resume(ProgramId),
    Play(ProgramId),
    /// As `Play`, without the before script.
    PlayWithoutScript(ProgramId),
    /// The window on the program's page; the game stays frozen.
    Open(ProgramId),
    Runner(ProgramId, RunnerId),
    Hide(ProgramId, bool),
    Search(ProgramId),
    Cover(ProgramId, Grid),
    Offer,
}

/// A choice for the saver's queue.
struct SaveJob {
    manifest: PathBuf,
    id: ProgramId,
    edit: Edit,
}

/// The app on the overlay surface.
pub struct Over {
    own: ProgramId,
    /// The programs asked to start or go on from here.
    started: BTreeSet<ProgramId>,
    /// The opening programs already asked to close: a second "back" leaves.
    cancelled: BTreeSet<ProgramId>,
    /// Choices asked for and not yet written.
    pending: u32,
    /// The layer is done; it waits for its last writes.
    leaving: bool,
    /// The frozen game is off screen: the layer is put away and takes no pad.
    away: bool,
    /// The one-layer lock, let go as soon as this one is off screen.
    lock: Option<File>,
    /// The programs whose picked cover is still downloading.
    covering: BTreeSet<ProgramId>,
    /// Set when the game did not go on.
    failed: Arc<AtomicBool>,
    library: Library,
    activity: Activity,
    covers: Covers,
    console: Console,
    last_input: LastInput,
    shown: bool,
    source: Arc<dyn ActivitySource>,
    path: OsString,
    dirs: Option<Dirs>,
    runners: Vec<RunnerInfo>,
    /// The one saver's queue, once it started: choices are written in order.
    saver: Option<mpsc::Sender<SaveJob>>,
    /// The cover worker's inbox, once it started.
    cover_jobs: Option<mpsc::Sender<CoverJob>>,
    posts: Posts<Msg>,
}

impl Over {
    pub fn new(own: ProgramId, source: Arc<dyn ActivitySource>, path: OsString) -> Over {
        Over {
            own,
            started: BTreeSet::new(),
            cancelled: BTreeSet::new(),
            pending: 0,
            leaving: false,
            away: false,
            lock: None,
            covering: BTreeSet::new(),
            failed: Arc::default(),
            library: Library::default(),
            activity: Activity::default(),
            covers: Covers::default(),
            console: Console::over_game(Clock::default()),
            last_input: LastInput::default(),
            shown: false,
            source,
            path,
            dirs: None,
            runners: Vec::new(),
            saver: None,
            cover_jobs: None,
            posts: Posts::new(),
        }
    }

    /// What `action` makes the layer do.
    pub fn effect(&mut self, action: Option<ConsoleAction>) -> Effect {
        match action {
            None | Some(ConsoleAction::Wait) => Effect::None,
            Some(ConsoleAction::Play(id)) => {
                self.activity.clear_failure(&id);
                self.started.insert(id.clone());
                self.cancelled.remove(&id);
                Effect::Play(id)
            }
            Some(ConsoleAction::PlayWithoutScript(id)) => {
                self.activity.clear_failure(&id);
                self.started.insert(id.clone());
                self.cancelled.remove(&id);
                Effect::PlayWithoutScript(id)
            }
            Some(ConsoleAction::Resume(id)) => {
                self.started.insert(id.clone());
                Effect::Ask(id, Ask::Resume)
            }
            Some(ConsoleAction::CloseGame(id)) => {
                // Cancelling twice: the game is slow to hear it, and the
                // person wants out.
                let again = self.activity.live_of(&id) == Some(Live::Starting)
                    && !self.cancelled.insert(id.clone());
                if again {
                    Effect::Resume(self.own.clone())
                } else {
                    // A window it shows while closing is not one to go to.
                    self.started.remove(&id);
                    Effect::Ask(id, Ask::Close)
                }
            }
            // The running game's window shows once nothing covers it.
            Some(ConsoleAction::GoToGame(id)) => Effect::Focus(id),
            Some(ConsoleAction::KeepPlaying | ConsoleAction::Manage) => {
                Effect::Resume(self.own.clone())
            }
            Some(ConsoleAction::Options(_)) => Effect::Offer,
            Some(ConsoleAction::Window(id)) => Effect::Open(id),
            Some(ConsoleAction::ChooseRunner(id, runner)) => Effect::Runner(id, runner),
            Some(ConsoleAction::SetHidden(id, hidden)) => Effect::Hide(id, hidden),
            // A copy of the prefix would die with the layer: the panel does
            // not offer it over a game.
            Some(ConsoleAction::MakeLoose(..)) => Effect::None,
            Some(ConsoleAction::SearchCover(id)) => Effect::Search(id),
            Some(ConsoleAction::UseCover(id, grid)) => Effect::Cover(id, grid),
        }
    }

    /// The activity as a first read gives it, for tests.
    #[cfg(test)]
    fn take_activity(&mut self, activity: Activity) {
        self.read(activity);
    }

    /// Takes a fresh read; true when the layer is done.
    fn read(&mut self, mut activity: Activity) -> bool {
        activity.carry_failures(&self.activity);
        self.activity = activity;
        leaves(&self.own, &self.started, &self.activity)
    }

    /// Takes the layer away, once what was chosen on it is written.
    fn leave(&mut self, cx: &mut AppCx<'_>) {
        if self.pending == 0 {
            cx.quit();
            return;
        }
        if !self.leaving {
            self.retire();
            cx.hide_window();
            self.spawn("pirita-leaving", |post| {
                thread::sleep(SAVE_WAIT);
                post(Msg::GiveUp);
            });
        }
    }

    /// Off screen and only finishing its writes: it takes no more input, and
    /// another layer may start.
    fn retire(&mut self) {
        self.leaving = true;
        self.shown = false;
        self.lock = None;
    }

    /// A choice finished, written or not.
    fn settled(&mut self, cx: &mut AppCx<'_>) {
        self.pending = self.pending.saturating_sub(1);
        if self.leaving && self.pending == 0 {
            cx.quit();
        }
    }

    /// Focuses the window of the game of `id`, then leaves.
    fn focus_game(&mut self, id: ProgramId, cx: &mut AppCx<'_>) {
        let started = self.spawn_checked("pirita-go", move |post| {
            let window = celestina_core::xdg::runtime_dir()
                .ok()
                .and_then(|runtime| live::window_of(&runtime, &id));
            if let Some(window) = window {
                output::focus(window);
            }
            post(Msg::Done);
        });
        if !started {
            self.leave(cx);
        }
    }

    fn run(&mut self, effect: Effect, cx: &mut AppCx<'_>) {
        match effect {
            Effect::None => {}
            Effect::Quit => self.leave(cx),
            Effect::Focus(id) => self.focus_game(id, cx),
            Effect::Ask(id, ask) => self.spawn("pirita-ask", move |_| ask_watcher(&id, ask)),
            Effect::Resume(id) => {
                // The layer goes when the game is seen running; one that
                // does not is the strip's to show.
                let started = self.spawn_checked("pirita-ask", move |post| {
                    ask_watcher(&id, Ask::Resume);
                    thread::sleep(RESUME_WAIT);
                    post(Msg::NotResumed);
                });
                if !started {
                    cx.quit();
                }
            }
            Effect::Play(id) => self.play(id, false),
            Effect::PlayWithoutScript(id) => self.play(id, true),
            Effect::Open(id) => {
                let path = self.path.clone();
                let started = self.spawn_checked("pirita-page", move |post| {
                    // A window that cannot start keeps the layer up, saying so.
                    post(match spawn_self(&path, "--programa", &id) {
                        Ok(()) => Msg::Done,
                        failed => Msg::Launched(id, Launched::Played(failed)),
                    });
                });
                if !started {
                    cx.quit();
                }
            }
            Effect::Runner(id, runner) => {
                let wine = self
                    .runners
                    .iter()
                    .find(|info| info.id == runner)
                    .map(|info| info.wine.clone());
                if let Some(path) = wine {
                    self.pending += 1;
                    self.spawn("pirita-wine", move |post| {
                        let version = wine::version(&path).map_err(|e| e.to_string());
                        post(Msg::RunnerWine(id, runner, version));
                    });
                }
            }
            // Applied here too, so the shelf changes before the disk answers.
            Effect::Hide(id, hidden) => {
                self.save(&id, Edit::Hidden(ListSection::Console, hidden));
                if let Some(dir) = self.library.program(&id).map(|p| p.entry.dir.clone()) {
                    if let Some(entry) = self.library.entry_mut(&dir) {
                        apply_edit(
                            &mut entry.file,
                            &id,
                            Edit::Hidden(ListSection::Console, hidden),
                        );
                    }
                }
                self.console.settle(&self.library);
            }
            Effect::Search(id) => self.search_cover(&id),
            Effect::Cover(program, grid) => {
                let picked = program.clone();
                if self.cover_send(CoverJob::Use { program, grid }) {
                    if self.covering.insert(picked) {
                        self.pending += 1;
                    }
                } else if let Some(search) = self.console.cover_search_mut() {
                    search.failed(&SgdbError::Offline);
                }
            }
            Effect::Offer => self.offer_runners(),
        }
        cx.redraw();
    }

    fn offer_runners(&mut self) {
        let runners = self.runners.iter().map(|info| info.id.clone()).collect();
        self.console.offer_runners(runners);
    }

    /// Saves `edit` in the program's manifest as it is on disk now, and
    /// reads the folders again.
    fn save(&mut self, id: &ProgramId, edit: Edit) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        let Some(manifest) = self.library.program(id).map(|found| found.entry.manifest()) else {
            return;
        };
        if self.saver.is_none() {
            let (sender, receiver) = mpsc::channel::<SaveJob>();
            let started = self.spawn_checked("pirita-saver", move |post| {
                for job in receiver {
                    if let Err(error) = write(&job.manifest, &job.id, job.edit) {
                        eprintln!("pirita: {error}");
                    }
                    post(Msg::Saved(Library::load(&dirs).0));
                }
            });
            if started {
                self.saver = Some(sender);
            }
        }
        let job = SaveJob {
            manifest,
            id: id.clone(),
            edit,
        };
        if self.saver.as_ref().is_some_and(|s| s.send(job).is_ok()) {
            self.pending += 1;
        }
    }

    /// A runner is taken, unless it is older than what last touched a shared
    /// prefix: then the panel says so, as the program page does.
    fn runner_read(&mut self, id: ProgramId, runner: RunnerId, wine: Result<WineVersion, String>) {
        let Some(found) = self.library.program(&id) else {
            return;
        };
        let choice = match &wine {
            Ok(version) => runner_choice(
                found.entry.file.bottle.last_wine.as_ref(),
                &runner,
                version,
                !found.entry.is_loose(),
            ),
            Err(_) => RunnerChoice::Apply,
        };
        match choice {
            RunnerChoice::Warn(warning) => {
                if let Some(warning) = panel_warning(&self.library, &id, &warning) {
                    self.console.warn_runner(&id, warning);
                }
            }
            RunnerChoice::Apply => self.save(&id, Edit::Runner(runner)),
        }
    }

    /// Sends `job` to the cover worker, started with the first one. False
    /// without a data folder or a `curl`.
    fn cover_send(&mut self, job: CoverJob) -> bool {
        if self.cover_jobs.is_none() {
            let (Some(dirs), Some(curl), Some(delivery)) = (
                self.dirs.clone(),
                tools::check(&self.path).curl,
                self.posts.delivery(),
            ) else {
                return false;
            };
            self.cover_jobs = pirita_io::covers::spawn_worker(
                HostIo::new(curl),
                dirs.art,
                dirs.steamgriddb,
                move |result| delivery(Msg::Cover(result)),
            );
        }
        self.cover_jobs
            .as_ref()
            .is_some_and(|sender| sender.send(job).is_ok())
    }

    fn search_cover(&mut self, id: &ProgramId) {
        let Some(name) = self.library.program(id).map(|p| p.program.name.clone()) else {
            return;
        };
        let Some(seq) = self.console.start_cover_search(id, &name) else {
            return;
        };
        let job = CoverJob::Search {
            program: id.clone(),
            term: name,
            seq,
        };
        if !self.cover_send(job) {
            if let Some(search) = self.console.cover_search_mut() {
                search.failed(&SgdbError::Offline);
            }
        }
    }

    fn cover_result(&mut self, result: CoverResult, cx: &mut AppCx<'_>) {
        match result {
            CoverResult::Found {
                program,
                path,
                grid,
                auto: false,
            } => {
                let origin = CoverOrigin::SteamGridDb { grid };
                self.save(&program, Edit::Cover(Some(path), origin));
                self.covers.replaced(&program);
                if self.covering.remove(&program) {
                    self.settled(cx);
                }
                self.console.cover_taken(&program, &self.activity);
                if let Some(art) = self.dirs.as_ref().map(|dirs| dirs.art.clone()) {
                    self.spawn("pirita-cover-thumbs", move |_| {
                        pirita_io::covers::clear_thumbs(&art);
                    });
                }
            }
            other => {
                if let Some(search) = self.console.cover_search_mut() {
                    search.take(&other);
                }
                // The cover picked was not downloaded: say so in its place,
                // if its search is still open. A search's own failure is not
                // that.
                if let CoverResult::Failed {
                    program,
                    error,
                    auto: false,
                } = &other
                {
                    let open = self
                        .console
                        .cover_search_mut()
                        .filter(|search| search.program == *program);
                    let searching = open
                        .as_ref()
                        .is_some_and(|search| search.stage == Stage::Searching);
                    if !searching && self.covering.remove(program) {
                        if let Some(search) = open {
                            search.failed(error);
                        }
                        self.settled(cx);
                    }
                }
            }
        }
    }

    fn play(&self, id: ProgramId, skip_before_script: bool) {
        let isolated = self.library.program(&id).is_some_and(|found| {
            pirita_core::resolve(&found.entry.file.bottle.base, &found.program.settings).isolate
        });
        let (path, source) = (self.path.clone(), Arc::clone(&self.source));
        self.spawn("pirita-play", move |post| {
            let launched = launch(&path, &id, isolated, skip_before_script);
            post(Msg::Launched(id, launched));
            // A sandbox can fail seconds after the watcher was started.
            for _ in 0..START_READS {
                thread::sleep(POLL);
                if !post(Msg::Activity(source.read())) {
                    break;
                }
            }
        });
    }

    fn spawn(&self, name: &str, body: impl FnOnce(&dyn Fn(Msg) -> bool) + Send + 'static) {
        self.spawn_checked(name, body);
    }

    /// Whether the worker started.
    fn spawn_checked(
        &self,
        name: &str,
        body: impl FnOnce(&dyn Fn(Msg) -> bool) + Send + 'static,
    ) -> bool {
        let Some(delivery) = self.posts.delivery() else {
            return false;
        };
        thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || body(&*delivery))
            .is_ok()
    }

    /// Reads the folders, then watches the games until the layer ends.
    fn start(&self) {
        let Some(dirs) = self.dirs.clone() else {
            return;
        };
        if let Some(delivery) = self.posts.delivery() {
            self.covers.connect(delivery, || Msg::CoverReady);
        }
        let (source, own) = (Arc::clone(&self.source), self.own.clone());
        let (roots, path) = (dirs.clone(), self.path.clone());
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
        self.spawn("pirita-runners", move |post| {
            let home = home.unwrap_or_else(|| roots.runners.clone());
            let runners = catalogue::detect(&roots.roots(&home, &path))
                .iter()
                .map(RunnerInfo::from)
                .collect();
            post(Msg::Runners(runners));
        });
        self.spawn("pirita-over", move |post| {
            let (library, problems) = Library::load(&dirs);
            for problem in problems {
                eprintln!("pirita: {problem}");
            }
            let frozen = frozen_window(&own);
            let output = frozen.and_then(output::output_of);
            // Without the focus on its output the layer gets no keyboard.
            if let Some(name) = &output {
                output::focus_output(name);
            }
            let activity = source.read();
            let mut live = source.live();
            let now = pirita_io::watch::session::unix_now();
            post(Msg::Clock(clock_at(now, day_start(now))));
            if !post(Msg::Ready {
                library,
                activity,
                output,
            }) {
                return;
            }
            let mut read_at = Instant::now();
            let mut away = false;
            loop {
                thread::sleep(LOOK);
                // Unknown leaves things as they are.
                if let Some(shown) = frozen.and_then(output::window_in_front) {
                    if away == shown {
                        away = !shown;
                        if !post(Msg::Away(away)) {
                            return;
                        }
                    }
                }
                let now_live = source.live();
                if now_live == live && read_at.elapsed() < REREAD {
                    continue;
                }
                live = now_live;
                read_at = Instant::now();
                let now = pirita_io::watch::session::unix_now();
                if !post(Msg::Clock(clock_at(now, day_start(now))))
                    || !post(Msg::Activity(source.read()))
                {
                    return;
                }
            }
        });
    }
}

/// The frozen window of `id`, as its watcher marked it.
fn frozen_window(id: &ProgramId) -> Option<u64> {
    let runtime = celestina_core::xdg::runtime_dir().ok()?;
    match live::read_all(&runtime, Path::new(PROC)).get(id) {
        Some(LiveState::Paused { window_id }) => *window_id,
        _ => None,
    }
}

impl App for Over {
    type Message = Msg;

    fn view(&self, cx: &ViewCx<'_>) -> View {
        console::view(
            cx,
            &self.console,
            &self.library,
            &self.activity,
            &self.covers,
            &self.last_input,
            pirita_io::watch::session::unix_now(),
        )
    }

    fn event(&mut self, ev: UiEvent, cx: &mut AppCx<'_>) {
        if self.leaving {
            return;
        }
        if console::keys_or_pointer(&ev) && self.last_input.note(pad::InputDevice::Keys) {
            cx.redraw();
        }
        // A click may leave no node focused: the root takes the keys again.
        if matches!(ev, UiEvent::Click(_)) {
            cx.focus(console::root_key());
        }
        let Some(action) = self.console.on_event(&ev, &self.library, &self.activity) else {
            return;
        };
        let effect = self.effect(action);
        self.run(effect, cx);
    }

    fn window_activated(&mut self, _: Option<WindowId>, on: bool, cx: &mut AppCx<'_>) {
        // The keyboard comes back with no node focused.
        if on && self.shown && !self.leaving {
            cx.focus(console::root_key());
        }
    }

    fn message(&mut self, msg: Msg, cx: &mut AppCx<'_>) {
        match msg {
            Msg::Start => self.start(),
            Msg::Ready {
                library,
                activity,
                output,
            } => {
                self.library = library;
                if self.read(activity) {
                    self.leave(cx);
                    return;
                }
                self.console.show_first();
                self.shown = true;
                cx.set_main_output(output.map_or(LayerOutput::Focused, LayerOutput::Named));
                cx.show_window();
                cx.focus(console::root_key());
            }
            Msg::Activity(activity) => {
                if self.shown && !self.leaving && self.read(activity) {
                    // A game started here is on screen: it gets the focus.
                    match shown_of(&self.started, &self.activity).cloned() {
                        Some(id) => self.focus_game(id, cx),
                        None => self.leave(cx),
                    }
                }
            }
            Msg::Clock(clock) => self.console.set_clock(clock),
            // A layer belongs to the output, not to the game's window.
            Msg::Away(away) => {
                self.away = away;
                if self.shown && !self.leaving {
                    if away {
                        cx.hide_window();
                    } else {
                        cx.show_window();
                        cx.focus(console::root_key());
                    }
                }
            }
            // Guide is the watcher's: it resumes, and the layer sees it.
            Msg::Pad(kind, event) => {
                if !self.shown || self.away || event == PadEvent::Guide {
                    return;
                }
                self.last_input.note(pad::InputDevice::Pad(kind));
                let action = self.console.on_pad(event, &self.library, &self.activity);
                let effect = self.effect(action);
                self.run(effect, cx);
            }
            Msg::CoverReady => {}
            Msg::Launched(id, launched) => {
                let failure = match launched {
                    Launched::NoSandbox => Some(Failure::NoBwrap),
                    Launched::Played(Err(error)) => {
                        eprintln!("pirita: {error}");
                        Some(Failure::Start)
                    }
                    Launched::Played(Ok(())) => None,
                };
                if let Some(failure) = failure {
                    self.activity.set_failure(&id, failure);
                    self.started.remove(&id);
                }
            }
            Msg::Done => self.leave(cx),
            Msg::NotResumed => {
                if self.activity.live_of(&self.own) == Some(Live::Paused) {
                    self.failed.store(true, Ordering::SeqCst);
                    cx.quit();
                }
            }
            Msg::GiveUp => cx.quit(),
            Msg::Runners(runners) => {
                self.runners = runners;
                self.offer_runners();
            }
            Msg::RunnerWine(id, runner, wine) => {
                self.runner_read(id, runner, wine);
                self.settled(cx);
            }
            Msg::Saved(library) => {
                self.library = library;
                self.console.settle(&self.library);
                self.settled(cx);
            }
            Msg::Cover(result) => self.cover_result(result, cx),
        }
        cx.redraw();
    }

    fn shortcut(&mut self, id: u16, cx: &mut AppCx<'_>) {
        if id == SHORTCUT_MENU && self.shown {
            self.last_input.note(pad::InputDevice::Keys);
            let action = self.console.on_key(KEY_MENU, &self.library, &self.activity);
            let effect = self.effect(action);
            self.run(effect, cx);
        }
    }

    fn close_requested(&mut self, cx: &mut AppCx<'_>) {
        cx.quit();
    }

    fn images(&mut self, cx: &mut ImageCx<'_>) {
        self.covers.images(cx);
    }

    fn tick(&mut self, _cx: &mut TickCx<'_>) {}
}

/// The Menu key and Shift+F10, both console mode's "Opciones".
fn shortcuts() -> Vec<Shortcut> {
    [(KEY_MENU, false), (KEY_F10, true)]
        .into_iter()
        .map(|(keysym, shift)| Shortcut {
            id: SHORTCUT_MENU,
            keysym,
            ctrl: false,
            shift,
            alt: false,
        })
        .collect()
}

/// The layer over the paused game `id`. Fails, so the watcher shows its
/// strip, when there is nothing to draw it with.
pub fn main(id: ProgramId, common: &CommonArgs) -> ExitCode {
    let (Some(dirs), Ok(runtime)) = (Dirs::from_env(), celestina_core::xdg::runtime_dir()) else {
        eprintln!("pirita: no home or runtime folder");
        return ExitCode::FAILURE;
    };
    let layer = match claim(&runtime, LOCK_WAIT) {
        Ok(Some(lock)) => lock,
        // Another layer is up: it already does this one's work.
        Ok(None) => return ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pirita: {error}");
            return ExitCode::FAILURE;
        }
    };
    let source: Arc<dyn ActivitySource> = Arc::new(crate::app::state::RunActivity {
        sessions: dirs.sessions.clone(),
        runtime_dir: Some(runtime),
    });
    let mut app = Over::new(id, source, std::env::var_os("PATH").unwrap_or_default());
    app.dirs = Some(dirs);
    app.lock = Some(layer);
    let posts = app.posts.clone();
    let failed = Arc::clone(&app.failed);
    let spec = OverlaySpec {
        namespace: NAMESPACE,
        shortcuts: shortcuts(),
        exit_after: common.exit_after,
        metrics: common.metrics,
    };
    // Kept until the loop ends: dropping it stops the reader.
    let mut reader = None;
    let outcome = run_overlay(app, spec, |sender| {
        posts.connect(sender.clone());
        let _ = sender.send(Msg::Start);
        reader = Some(pad::spawn(move |kind, event| {
            sender.send(Msg::Pad(kind, event)).is_ok()
        }));
    });
    match outcome {
        Ok(summary) => {
            if let Some(summary) = summary {
                eprintln!("{summary}");
            }
            if failed.load(Ordering::SeqCst) {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(error) => {
            eprintln!("pirita: {error}");
            ExitCode::FAILURE
        }
    }
}
