//! The cover worker: queue, one-request-a-second pacing, the 30-day memory of
//! programs SteamGridDB does not know, and the stop on a rejected key.
//! Its IO is a trait, so tests never reach the network.

use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    thread,
    time::{Duration, SystemTime},
};

use crate::steamgriddb::{self, ApiKey, GameHit, Grid, SgdbError};
use pirita_core::{Program, ProgramId};

/// A search with no result is not repeated for this many days.
pub const MISSING_DAYS: u64 = 30;
/// Two requests to SteamGridDB are at least this far apart.
const PACE: Duration = Duration::from_secs(1);
/// Thumbnails the dialog downloads for one search.
pub const MAX_THUMBS: usize = 12;
const EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];
const MISSING_FILE: &str = "missing.toml";
const THUMBS_DIR: &str = ".thumbs";

/// A day, counted from 1970-01-01.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date(pub u64);

/// Program id → the day SteamGridDB had nothing for it.
pub type Missing = BTreeMap<ProgramId, Date>;

pub fn missing_recently(memory: &Missing, id: &ProgramId, today: Date) -> bool {
    memory
        .get(id)
        .is_some_and(|day| today.0.saturating_sub(day.0) < MISSING_DAYS)
}

/// What the person or the start of the window asks of the worker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CoverJob {
    /// A program without a cover: search by its cleaned name, take the top grid.
    Auto { program: ProgramId, name: String },
    /// The dialog's search: the grids of the first hit, and their thumbnails.
    /// `seq` numbers the search; its answers carry it back.
    Search {
        program: ProgramId,
        term: String,
        seq: u64,
    },
    /// The grid the person chose in the dialog.
    Use { program: ProgramId, grid: Grid },
    /// A file the person chose: copied under the art folder.
    Copy { program: ProgramId, from: PathBuf },
    /// The person emptied the cover: no automatic job of this run may fill it.
    Forget { program: ProgramId },
}

impl CoverJob {
    fn is_auto(&self) -> bool {
        matches!(self, CoverJob::Auto { .. })
    }
}

/// What the worker tells the window.
#[derive(Debug)]
pub enum CoverResult {
    Found {
        program: ProgramId,
        path: PathBuf,
        grid: u64,
        /// An automatic job found it: the person did not ask.
        auto: bool,
    },
    Copied {
        program: ProgramId,
        path: PathBuf,
    },
    Choices {
        program: ProgramId,
        grids: Vec<Grid>,
        seq: u64,
    },
    Thumb {
        program: ProgramId,
        grid: u64,
        path: PathBuf,
        seq: u64,
    },
    Missing(ProgramId),
    Failed {
        program: ProgramId,
        error: SgdbError,
        /// An automatic job failed: the person did not ask.
        auto: bool,
    },
}

/// The jobs for the programs that want a cover: none that has one, none the
/// person chose or emptied.
pub fn wanted<'a>(programs: impl IntoIterator<Item = &'a Program>) -> Vec<CoverJob> {
    use pirita_core::CoverOrigin;
    programs
        .into_iter()
        .filter(|p| p.cover.is_none() && p.cover_origin != Some(CoverOrigin::Chosen))
        .map(|p| CoverJob::Auto {
            program: p.id.clone(),
            name: p.name.clone(),
        })
        .collect()
}

/// The host a worker runs on: requests, downloads, the picture check, the
/// clock. A test's fake never touches the network.
pub trait CoverIo: Send {
    fn search(&self, key: &ApiKey, term: &str) -> Result<Vec<GameHit>, SgdbError>;
    fn grids(&self, key: &ApiKey, game: u64) -> Result<Vec<Grid>, SgdbError>;
    /// Downloads `url` to `dest`, bounded.
    fn fetch(&self, url: &str, dest: &Path) -> Result<(), SgdbError>;
    /// Whether the decoder takes the picture within its bounds.
    fn accepts(&self, path: &Path) -> bool;
    /// Time since the worker started.
    fn now(&self) -> Duration;
    fn sleep(&self, time: Duration);
    fn today(&self) -> Date;
}

/// What the engine does after a job.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Done,
    /// The host is unreachable: the automatic queue waits for the next start.
    Offline,
}

/// Runs jobs one at a time, in order, over `io`.
pub struct Engine<I: CoverIo> {
    io: I,
    art: PathBuf,
    key_path: PathBuf,
    missing: Missing,
    /// The key file's mtime when the key was refused.
    rejected: Option<Option<SystemTime>>,
    last_request: Option<Duration>,
    /// Pictures this run refused: not asked for again until the next start.
    refused: HashSet<ProgramId>,
    /// Programs the person picked, copied or emptied this run: an automatic
    /// job never touches them.
    touched: HashSet<ProgramId>,
}

impl<I: CoverIo> Engine<I> {
    pub fn new(io: I, art: PathBuf, key_path: PathBuf) -> Engine<I> {
        let missing = read_missing(&art);
        Engine {
            io,
            art,
            key_path,
            missing,
            rejected: None,
            last_request: None,
            refused: HashSet::new(),
            touched: HashSet::new(),
        }
    }

    fn pace(&mut self) {
        let now = self.io.now();
        if let Some(last) = self.last_request {
            let due = last + PACE;
            if now < due {
                self.io.sleep(due - now);
            }
        }
        self.last_request = Some(self.io.now());
    }

    /// The key, read afresh each job so an edit applies without a restart.
    fn key(&mut self) -> Result<ApiKey, SgdbError> {
        let stamp = fs::metadata(&self.key_path).and_then(|m| m.modified()).ok();
        match self.rejected {
            Some(at) if at == stamp => return Err(SgdbError::Rejected),
            Some(_) => self.rejected = None,
            None => {}
        }
        steamgriddb::read_key(&self.key_path).ok_or(SgdbError::NoKey)
    }

    fn note(&mut self, error: &SgdbError) {
        if matches!(error, SgdbError::Rejected) {
            self.rejected = Some(fs::metadata(&self.key_path).and_then(|m| m.modified()).ok());
        }
    }

    fn search(&mut self, key: &ApiKey, term: &str) -> Result<Option<Vec<Grid>>, SgdbError> {
        self.pace();
        let hits = self.io.search(key, term)?;
        let Some(hit) = hits.first() else {
            return Ok(None);
        };
        self.pace();
        self.io.grids(key, hit.id).map(Some)
    }

    fn remember_missing(&mut self, id: &ProgramId) {
        self.missing.insert(id.clone(), self.io.today());
        write_missing(&self.art, &self.missing);
    }

    /// Runs `job`, telling `post` what came of it.
    pub fn run(&mut self, job: CoverJob, post: &mut dyn FnMut(CoverResult)) -> Step {
        let program = match &job {
            CoverJob::Auto { program, .. }
            | CoverJob::Search { program, .. }
            | CoverJob::Use { program, .. }
            | CoverJob::Copy { program, .. }
            | CoverJob::Forget { program } => program.clone(),
        };
        let auto = job.is_auto();
        if matches!(
            job,
            CoverJob::Use { .. } | CoverJob::Copy { .. } | CoverJob::Forget { .. }
        ) {
            self.touched.insert(program.clone());
        }
        let result = match job {
            CoverJob::Auto { name, .. } => self.auto(&program, &name, post),
            CoverJob::Forget { .. } => Ok(()),
            CoverJob::Search { term, seq, .. } => self.search_job(&program, &term, seq, post),
            CoverJob::Use { grid, .. } => self.use_grid(&program, &grid, false, post),
            CoverJob::Copy { from, .. } => self.copy_file(&program, &from, post),
        };
        match result {
            Ok(()) => Step::Done,
            Err(error) => {
                self.note(&error);
                let step = if matches!(error, SgdbError::Offline) {
                    Step::Offline
                } else {
                    Step::Done
                };
                post(CoverResult::Failed {
                    program,
                    error,
                    auto,
                });
                step
            }
        }
    }

    fn auto(
        &mut self,
        program: &ProgramId,
        name: &str,
        post: &mut dyn FnMut(CoverResult),
    ) -> Result<(), SgdbError> {
        if !program.is_file_name()
            || self.refused.contains(program)
            || self.touched.contains(program)
            || missing_recently(&self.missing, program, self.io.today())
        {
            return Ok(());
        }
        let key = self.key()?;
        let grids = self.search(&key, &steamgriddb::search_term(name))?;
        let Some(top) = grids.as_ref().and_then(|g| g.first()) else {
            self.remember_missing(program);
            post(CoverResult::Missing(program.clone()));
            return Ok(());
        };
        self.use_grid(program, &top.clone(), true, post)
    }

    fn search_job(
        &mut self,
        program: &ProgramId,
        term: &str,
        seq: u64,
        post: &mut dyn FnMut(CoverResult),
    ) -> Result<(), SgdbError> {
        let key = self.key()?;
        let grids = self.search(&key, term)?.unwrap_or_default();
        post(CoverResult::Choices {
            program: program.clone(),
            grids: grids.clone(),
            seq,
        });
        let dir = self.art.join(THUMBS_DIR);
        if fs::create_dir_all(&dir).is_err() {
            return Ok(());
        }
        for grid in grids.iter().take(MAX_THUMBS) {
            let dest = dir.join(format!(
                "{}-{}.{}",
                program.0,
                grid.id,
                extension_of(&grid.thumb)
            ));
            if self.io.fetch(&grid.thumb, &dest).is_ok() {
                post(CoverResult::Thumb {
                    program: program.clone(),
                    grid: grid.id,
                    path: dest,
                    seq,
                });
            }
        }
        Ok(())
    }

    fn use_grid(
        &mut self,
        program: &ProgramId,
        grid: &Grid,
        auto: bool,
        post: &mut dyn FnMut(CoverResult),
    ) -> Result<(), SgdbError> {
        if !program.is_file_name() {
            return Ok(());
        }
        fs::create_dir_all(&self.art)?;
        let ext = extension_of(&grid.url);
        let staged = self.art.join(format!("{}.sgdb.{ext}", program.0));
        self.pace();
        if let Err(error) = self.io.fetch(&grid.url, &staged) {
            let _ = fs::remove_file(&staged);
            if matches!(error, SgdbError::TooLarge) {
                self.refused.insert(program.clone());
            }
            return Err(error);
        }
        if !self.io.accepts(&staged) {
            let _ = fs::remove_file(&staged);
            self.refused.insert(program.clone());
            return Err(SgdbError::TooLarge);
        }
        let path = self.settle(program, &staged, ext)?;
        post(CoverResult::Found {
            program: program.clone(),
            path,
            grid: grid.id,
            auto,
        });
        Ok(())
    }

    fn copy_file(
        &mut self,
        program: &ProgramId,
        from: &Path,
        post: &mut dyn FnMut(CoverResult),
    ) -> Result<(), SgdbError> {
        let ext = from
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase)
            .filter(|e| EXTENSIONS.contains(&e.as_str()));
        let (true, Some(ext)) = (program.is_file_name(), ext) else {
            return Err(SgdbError::Malformed("not a picture".into()));
        };
        // A link or a device is not the person's picture; the size is bounded.
        let regular = fs::symlink_metadata(from)
            .is_ok_and(|m| m.is_file() && m.len() <= steamgriddb::IMAGE_CAP);
        if !regular {
            return Err(SgdbError::TooLarge);
        }
        fs::create_dir_all(&self.art)?;
        let staged = self.art.join(format!("{}.sgdb.{ext}", program.0));
        fs::copy(from, &staged)?;
        if !self.io.accepts(&staged) {
            let _ = fs::remove_file(&staged);
            return Err(SgdbError::TooLarge);
        }
        let ext = ext.as_str();
        let path = self.settle(program, &staged, ext.to_owned())?;
        post(CoverResult::Copied {
            program: program.clone(),
            path,
        });
        Ok(())
    }

    /// Renames the staged picture over the program's cover and drops older
    /// covers of another extension.
    fn settle(
        &self,
        program: &ProgramId,
        staged: &Path,
        ext: String,
    ) -> Result<PathBuf, SgdbError> {
        let path = self.art.join(format!("{}.{ext}", program.0));
        fs::rename(staged, &path)?;
        for other in EXTENSIONS.iter().filter(|e| **e != ext) {
            let _ = fs::remove_file(self.art.join(format!("{}.{other}", program.0)));
        }
        Ok(path)
    }
}

/// `png`, `jpg`, `jpeg` or `webp` from a URL's path, else `png`.
fn extension_of(url: &str) -> String {
    let path = url.split(['?', '#']).next().unwrap_or_default();
    path.rsplit('.')
        .next()
        .map(str::to_ascii_lowercase)
        .filter(|e| EXTENSIONS.contains(&e.as_str()))
        .unwrap_or_else(|| "png".to_owned())
}

/// The automatic jobs wait, the dialog's go first.
#[derive(Default)]
pub struct Queue {
    first: VecDeque<CoverJob>,
    auto: VecDeque<CoverJob>,
}

impl Queue {
    pub fn push(&mut self, job: CoverJob) {
        if job.is_auto() {
            self.auto.push_back(job);
        } else {
            self.first.push_back(job);
        }
    }

    fn pop(&mut self) -> Option<CoverJob> {
        self.first.pop_front().or_else(|| self.auto.pop_front())
    }
}

/// Runs the queue dry, asking `refill` for new jobs before each one. An offline host ends the automatic jobs; they come
/// back, unmarked, as the return value.
pub fn drain<I: CoverIo>(
    engine: &mut Engine<I>,
    queue: &mut Queue,
    refill: &mut dyn FnMut(&mut Queue),
    post: &mut dyn FnMut(CoverResult),
) -> Vec<CoverJob> {
    let mut left = Vec::new();
    loop {
        // What arrived while the last job ran goes before the next automatic one.
        refill(queue);
        let Some(job) = queue.pop() else { break };
        if engine.run(job, post) == Step::Offline {
            left.extend(std::mem::take(&mut queue.auto));
        }
    }
    left
}

/// A thread that serves jobs sent to the returned channel until it closes.
pub fn spawn_worker<I: CoverIo + 'static>(
    io: I,
    art: PathBuf,
    key_path: PathBuf,
    post: impl Fn(CoverResult) -> bool + Send + 'static,
) -> Option<mpsc::Sender<CoverJob>> {
    let (sender, receiver) = mpsc::channel::<CoverJob>();
    thread::Builder::new()
        .name("pirita-covers".to_owned())
        .spawn(move || {
            let mut engine = Engine::new(io, art, key_path);
            let mut queue = Queue::default();
            while let Ok(job) = receiver.recv() {
                queue.push(job);
                let mut refill = |queue: &mut Queue| {
                    while let Ok(more) = receiver.try_recv() {
                        queue.push(more);
                    }
                };
                drain(&mut engine, &mut queue, &mut refill, &mut |result| {
                    let _ = post(result);
                });
            }
        })
        .ok()?;
    Some(sender)
}

/// Removes the dialog's thumbnails.
pub fn clear_thumbs(art: &Path) {
    let _ = fs::remove_dir_all(art.join(THUMBS_DIR));
}

fn read_missing(art: &Path) -> Missing {
    let Ok(text) = fs::read_to_string(art.join(MISSING_FILE)) else {
        return Missing::new();
    };
    text.lines()
        .filter_map(|line| {
            let (id, day) = line.split_once(" = ")?;
            let id = id.strip_prefix('"')?.strip_suffix('"')?;
            Some((ProgramId(id.to_owned()), Date(day.trim().parse().ok()?)))
        })
        .collect()
}

/// Temp file and rename; a failure only means the search is made again.
fn write_missing(art: &Path, memory: &Missing) {
    let text: String = memory
        .iter()
        .filter(|(id, _)| id.is_file_name())
        .map(|(id, day)| format!("\"{}\" = {}\n", id.0, day.0))
        .collect();
    let part = art.join(format!("{MISSING_FILE}.part"));
    if fs::create_dir_all(art).is_ok()
        && fs::write(&part, text).is_ok()
        && fs::rename(&part, art.join(MISSING_FILE)).is_err()
    {
        let _ = fs::remove_file(&part);
    }
}

#[cfg(test)]
mod tests {
    use std::{
        fs::File,
        sync::{
            atomic::{AtomicU32, Ordering},
            Arc, Mutex,
        },
    };

    use std::time::UNIX_EPOCH;

    use pirita_core::{CoverOrigin, Home};

    use super::*;

    #[derive(Default)]
    struct World {
        searches: Vec<String>,
        grid_calls: u32,
        fetches: Vec<String>,
        clock: Duration,
        day: u64,
        hits: bool,
        offline: bool,
        rejected: bool,
        accepts: bool,
        /// Sent down the channel during the first search: a job that arrives
        /// while the worker drains its queue.
        inject: Option<(mpsc::Sender<CoverJob>, CoverJob)>,
    }

    #[derive(Clone)]
    struct Fake(Arc<Mutex<World>>);

    impl Fake {
        fn new() -> Fake {
            Fake(Arc::new(Mutex::new(World {
                hits: true,
                accepts: true,
                day: 100,
                ..World::default()
            })))
        }

        fn world(&self) -> std::sync::MutexGuard<'_, World> {
            self.0.lock().expect("world")
        }
    }

    fn grid(id: u64, score: i64) -> Grid {
        Grid {
            id,
            url: format!("https://cdn2.steamgriddb.com/grid/{id}.png"),
            thumb: format!("https://cdn2.steamgriddb.com/thumb/{id}.png"),
            score,
        }
    }

    impl CoverIo for Fake {
        fn search(&self, _key: &ApiKey, term: &str) -> Result<Vec<GameHit>, SgdbError> {
            let mut w = self.world();
            w.searches.push(term.to_owned());
            if let Some((sender, job)) = w.inject.take() {
                sender.send(job).expect("inject");
            }
            if w.offline {
                return Err(SgdbError::Offline);
            }
            if w.rejected {
                return Err(SgdbError::Rejected);
            }
            Ok(if w.hits {
                vec![GameHit {
                    id: 7,
                    name: term.to_owned(),
                }]
            } else {
                Vec::new()
            })
        }

        fn grids(&self, _key: &ApiKey, _game: u64) -> Result<Vec<Grid>, SgdbError> {
            self.world().grid_calls += 1;
            Ok(vec![grid(1, 9), grid(2, 5)])
        }

        fn fetch(&self, url: &str, dest: &Path) -> Result<(), SgdbError> {
            self.world().fetches.push(url.to_owned());
            fs::write(dest, b"picture").map_err(SgdbError::Io)
        }

        fn accepts(&self, _path: &Path) -> bool {
            self.world().accepts
        }

        fn now(&self) -> Duration {
            self.world().clock
        }

        fn sleep(&self, time: Duration) {
            self.world().clock += time;
        }

        fn today(&self) -> Date {
            Date(self.world().day)
        }
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Scratch {
            static N: AtomicU32 = AtomicU32::new(0);
            let dir = std::env::temp_dir().join(format!(
                "pirita-cover-{}-{}",
                std::process::id(),
                N.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir_all(dir.join("art")).expect("mkdir");
            fs::write(dir.join("key.toml"), "api_key = \"test-key\"\n").expect("key");
            Scratch(dir)
        }

        fn art(&self) -> PathBuf {
            self.0.join("art")
        }

        fn key(&self) -> PathBuf {
            self.0.join("key.toml")
        }

        fn engine(&self, io: Fake) -> Engine<Fake> {
            Engine::new(io, self.art(), self.key())
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn pid(text: &str) -> ProgramId {
        ProgramId(text.to_owned())
    }

    fn auto(id: &str, name: &str) -> CoverJob {
        CoverJob::Auto {
            program: pid(id),
            name: name.to_owned(),
        }
    }

    fn program(id: &str, cover: bool, origin: Option<CoverOrigin>) -> Program {
        Program {
            id: pid(id),
            name: format!("Game {id}"),
            exe: PathBuf::from("/games/a.exe"),
            cwd: None,
            args: String::new(),
            cover: cover.then(|| PathBuf::from("/art/x.png")),
            cover_origin: origin,
            icon: None,
            home: Home::Loose,
            settings: Default::default(),
            broken: false,
            native: false,
            hidden_in: Default::default(),
        }
    }

    fn run_all(
        engine: &mut Engine<Fake>,
        jobs: Vec<CoverJob>,
    ) -> (Vec<CoverResult>, Vec<CoverJob>) {
        let mut queue = Queue::default();
        for job in jobs {
            queue.push(job);
        }
        let mut out = Vec::new();
        let left = drain(engine, &mut queue, &mut |_| {}, &mut |r| out.push(r));
        (out, left)
    }

    #[test]
    fn auto_fills_programs_without_cover() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        let programs = [
            program("a", false, None),
            program("b", true, Some(CoverOrigin::Imported)),
            program("c", false, Some(CoverOrigin::Chosen)),
        ];
        let jobs = wanted(&programs);
        assert_eq!(jobs, vec![auto("a", "Game a")]);
        let (out, _) = run_all(&mut scratch.engine(fake.clone()), jobs);
        assert_eq!(fake.world().searches, ["Game a"]);
        assert!(matches!(
            out.as_slice(),
            [CoverResult::Found { grid: 1, .. }]
        ));
        assert!(scratch.art().join("a.png").is_file());
    }

    #[test]
    fn chosen_is_never_replaced() {
        let programs = [
            program("c", true, Some(CoverOrigin::Chosen)),
            program("d", false, Some(CoverOrigin::Chosen)),
        ];
        assert!(wanted(&programs).is_empty());
    }

    #[test]
    fn paces_one_per_second() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        let jobs = (0..5).map(|i| auto(&format!("p{i}"), "Name")).collect();
        run_all(&mut scratch.engine(fake.clone()), jobs);
        // Each job asks three times (search, grids, image): 15 requests.
        assert!(fake.world().clock >= Duration::from_secs(4));
        assert!(fake.world().clock >= Duration::from_secs(14));
    }

    #[test]
    fn missing_memory_lasts_30_days() {
        let mut memory = Missing::new();
        memory.insert(pid("a"), Date(10));
        assert!(missing_recently(&memory, &pid("a"), Date(10)));
        assert!(missing_recently(&memory, &pid("a"), Date(39)));
        assert!(!missing_recently(&memory, &pid("a"), Date(40)));
    }

    #[test]
    fn missing_memory_is_per_program() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        fake.world().hits = false;
        let mut engine = scratch.engine(fake.clone());
        let (out, _) = run_all(&mut engine, vec![auto("a", "Old Name")]);
        assert!(matches!(out.as_slice(), [CoverResult::Missing(_)]));
        // Renamed: the same program is not searched again within 30 days, a
        // new one is; a new start reads the memory from disk.
        fake.world().day = 120;
        let mut again = scratch.engine(fake.clone());
        let (out, _) = run_all(
            &mut again,
            vec![auto("a", "New Name"), auto("b", "New Name")],
        );
        assert_eq!(fake.world().searches, ["Old Name", "New Name"]);
        assert_eq!(out.len(), 1);
        fake.world().day = 131;
        let (_, _) = run_all(&mut scratch.engine(fake.clone()), vec![auto("a", "Third")]);
        assert_eq!(
            fake.world().searches.last().map(String::as_str),
            Some("Third")
        );
    }

    fn touch(path: &Path, seconds: u64) {
        let file = File::options().write(true).open(path).expect("open");
        file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
            .expect("mtime");
    }

    #[test]
    fn rejected_stops_until_mtime_changes() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        touch(&scratch.key(), 1_000);
        fake.world().rejected = true;
        let mut engine = scratch.engine(fake.clone());
        let (out, _) = run_all(&mut engine, vec![auto("a", "A"), auto("b", "B")]);
        assert_eq!(fake.world().searches.len(), 1);
        assert!(out.iter().all(|r| matches!(
            r,
            CoverResult::Failed {
                error: SgdbError::Rejected,
                ..
            }
        )));
    }

    #[test]
    fn new_key_file_clears_rejected() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        touch(&scratch.key(), 1_000);
        fake.world().rejected = true;
        let mut engine = scratch.engine(fake.clone());
        run_all(&mut engine, vec![auto("a", "A")]);
        fake.world().rejected = false;
        run_all(&mut engine, vec![auto("b", "B")]);
        assert_eq!(fake.world().searches.len(), 1, "still stopped");
        touch(&scratch.key(), 2_000);
        let (out, _) = run_all(&mut engine, vec![auto("b", "B")]);
        assert_eq!(fake.world().searches.len(), 2);
        assert!(matches!(out.as_slice(), [CoverResult::Found { .. }]));
    }

    #[test]
    fn offline_keeps_the_queue() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        fake.world().offline = true;
        let mut engine = scratch.engine(fake.clone());
        let (_, left) = run_all(
            &mut engine,
            vec![auto("a", "A"), auto("b", "B"), auto("c", "C")],
        );
        assert_eq!(fake.world().searches.len(), 1);
        assert_eq!(left.len(), 2);
        assert!(
            !scratch.art().join(MISSING_FILE).exists(),
            "offline is not a miss"
        );
    }

    #[test]
    fn oversized_image_is_refused_once() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        fake.world().accepts = false;
        let mut engine = scratch.engine(fake.clone());
        let (out, _) = run_all(&mut engine, vec![auto("a", "A")]);
        assert!(matches!(
            out.as_slice(),
            [CoverResult::Failed {
                error: SgdbError::TooLarge,
                ..
            }]
        ));
        assert!(!scratch.art().join("a.png").exists());
        assert!(!scratch.art().join("a.sgdb.png").exists());
        // No retry storm in this run, and no 30-day mark either.
        run_all(&mut engine, vec![auto("a", "A")]);
        assert_eq!(fake.world().searches.len(), 1);
        assert!(!scratch.art().join(MISSING_FILE).exists());
    }

    #[test]
    fn dialog_search_posts_choices_then_thumbs_and_goes_first() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        let mut engine = scratch.engine(fake.clone());
        let jobs = vec![
            auto("a", "A"),
            CoverJob::Search {
                program: pid("b"),
                term: "Term".to_owned(),
                seq: 1,
            },
        ];
        let (out, _) = run_all(&mut engine, jobs);
        assert_eq!(fake.world().searches, ["Term", "A"]);
        assert!(matches!(&out[0], CoverResult::Choices { grids, seq: 1, .. } if grids.len() == 2));
        assert!(matches!(
            &out[1],
            CoverResult::Thumb {
                grid: 1,
                seq: 1,
                ..
            }
        ));
    }

    #[test]
    fn using_a_grid_replaces_the_cover_and_drops_the_old_extension() {
        let scratch = Scratch::new();
        fs::write(scratch.art().join("a.jpg"), b"old").expect("old");
        let fake = Fake::new();
        let (out, _) = run_all(
            &mut scratch.engine(fake),
            vec![CoverJob::Use {
                program: pid("a"),
                grid: grid(2, 5),
            }],
        );
        assert!(matches!(
            out.as_slice(),
            [CoverResult::Found { grid: 2, .. }]
        ));
        assert!(scratch.art().join("a.png").is_file());
        assert!(!scratch.art().join("a.jpg").exists());
    }

    #[test]
    fn choose_file_copies_under_art_and_is_not_a_link() {
        let scratch = Scratch::new();
        let source = scratch.0.join("mine.png");
        fs::write(&source, b"picture").expect("source");
        let (out, _) = run_all(
            &mut scratch.engine(Fake::new()),
            vec![CoverJob::Copy {
                program: pid("a"),
                from: source.clone(),
            }],
        );
        let [CoverResult::Copied { path, .. }] = out.as_slice() else {
            panic!("{out:?}");
        };
        assert_eq!(path, &scratch.art().join("a.png"));
        let meta = fs::symlink_metadata(path).expect("meta");
        assert!(meta.is_file() && !meta.file_type().is_symlink());
        assert!(source.exists(), "the original stays");
        // A text file is not a picture.
        let text = scratch.0.join("notes.txt");
        fs::write(&text, b"x").expect("text");
        let (out, _) = run_all(
            &mut scratch.engine(Fake::new()),
            vec![CoverJob::Copy {
                program: pid("b"),
                from: text,
            }],
        );
        assert!(matches!(out.as_slice(), [CoverResult::Failed { .. }]));
    }

    #[test]
    fn the_key_never_reaches_a_result() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        fake.world().rejected = true;
        let (out, _) = run_all(&mut scratch.engine(fake), vec![auto("a", "A")]);
        assert!(!format!("{out:?}").contains("test-key"));
    }

    #[test]
    fn a_dialog_search_arriving_mid_batch_runs_before_the_next_auto() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        let (sender, receiver) = mpsc::channel();
        fake.world().inject = Some((
            sender,
            CoverJob::Search {
                program: pid("d"),
                term: "Dialog".to_owned(),
                seq: 1,
            },
        ));
        let mut engine = scratch.engine(fake.clone());
        let mut queue = Queue::default();
        for id in ["a1", "a2", "a3"] {
            queue.push(auto(id, id));
        }
        let mut out = Vec::new();
        drain(
            &mut engine,
            &mut queue,
            &mut |queue| {
                while let Ok(job) = receiver.try_recv() {
                    queue.push(job);
                }
            },
            &mut |r| out.push(r),
        );
        assert_eq!(fake.world().searches, ["a1", "Dialog", "a2", "a3"]);
    }

    #[test]
    fn forget_keeps_a_queued_auto_from_refilling_the_cover() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        let (out, _) = run_all(
            &mut scratch.engine(fake.clone()),
            vec![
                auto("p", "P"),
                auto("q", "Q"),
                CoverJob::Forget { program: pid("p") },
            ],
        );
        assert_eq!(fake.world().searches, ["Q"]);
        assert!(!scratch.art().join("p.png").exists());
        assert!(
            matches!(out.as_slice(), [CoverResult::Found { program, .. }] if *program == pid("q"))
        );
    }

    #[test]
    fn a_chosen_file_is_not_overwritten_by_an_auto_of_the_same_batch() {
        let scratch = Scratch::new();
        let source = scratch.0.join("mine.png");
        fs::write(&source, b"mine").expect("source");
        let fake = Fake::new();
        let (out, _) = run_all(
            &mut scratch.engine(fake.clone()),
            vec![
                auto("p", "P"),
                CoverJob::Copy {
                    program: pid("p"),
                    from: source,
                },
            ],
        );
        assert!(fake.world().searches.is_empty());
        assert_eq!(
            fs::read(scratch.art().join("p.png")).expect("cover"),
            b"mine"
        );
        assert!(matches!(out.as_slice(), [CoverResult::Copied { .. }]));
    }

    #[test]
    fn a_picked_grid_is_not_overwritten_by_an_auto_either() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        let (out, _) = run_all(
            &mut scratch.engine(fake.clone()),
            vec![
                auto("p", "P"),
                CoverJob::Use {
                    program: pid("p"),
                    grid: grid(2, 5),
                },
            ],
        );
        assert!(fake.world().searches.is_empty());
        assert!(matches!(
            out.as_slice(),
            [CoverResult::Found {
                grid: 2,
                auto: false,
                ..
            }]
        ));
    }

    #[test]
    fn results_say_whether_the_person_asked() {
        let scratch = Scratch::new();
        let fake = Fake::new();
        let (out, _) = run_all(&mut scratch.engine(fake.clone()), vec![auto("a", "A")]);
        assert!(matches!(
            out.as_slice(),
            [CoverResult::Found { auto: true, .. }]
        ));
        fake.world().accepts = false;
        let (out, _) = run_all(&mut scratch.engine(fake.clone()), vec![auto("b", "B")]);
        assert!(matches!(
            out.as_slice(),
            [CoverResult::Failed { auto: true, .. }]
        ));
        let (out, _) = run_all(
            &mut scratch.engine(fake),
            vec![CoverJob::Use {
                program: pid("c"),
                grid: grid(2, 5),
            }],
        );
        assert!(matches!(
            out.as_slice(),
            [CoverResult::Failed { auto: false, .. }]
        ));
    }
}
