//! Filter list refresh (threat model 5.7): lists older than the chosen age are
//! fetched through the engine, checked and written whole (temp + rename) by one
//! builder thread, which then rebuilds the engines. A bad or failed list keeps
//! the previous copy. The person's own addresses are never logged.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{mpsc, Arc},
    time::{Duration, SystemTime},
};

use berilo_engine::{FetchError, FetchId};

use super::{lists, load_cached, Blocker, Config};

pub const FETCH_TIMEOUT: Duration = Duration::from_secs(60);

/// A list to fetch.
#[derive(Clone, PartialEq, Eq)]
pub struct Due {
    pub url: String,
    /// The stem of its cached file.
    name: String,
    own: bool,
}

/// An own list's address stays out of a printed message.
impl std::fmt::Debug for Due {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Due({})", self.label())
    }
}

impl Due {
    /// What a log line calls it.
    fn label(&self) -> &str {
        if self.own {
            "of the person's"
        } else {
            &self.name
        }
    }
}

pub(crate) fn is_https(url: &str) -> bool {
    url::Url::parse(url).is_ok_and(|u| u.scheme() == "https")
}

/// The cached file stem of an own list: FNV-1a of its address, the same in
/// every build.
pub(crate) fn own_name(url: &str) -> String {
    let hash = url.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("own-{hash:016x}")
}

fn list_path(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.txt"))
}

/// The lists `config` keeps on.
fn wanted(config: &Config) -> impl Iterator<Item = Due> + '_ {
    let house = lists::SOURCES
        .iter()
        .filter(|s| !config.off.iter().any(|id| id == s.id))
        .map(|s| Due {
            url: s.url.to_owned(),
            name: s.id.to_owned(),
            own: false,
        });
    let own = config
        .own
        .iter()
        .filter(|url| is_https(url))
        .map(|url| Due {
            url: url.clone(),
            name: own_name(url),
            own: true,
        });
    house.chain(own)
}

fn modified(dir: &Path, due: &Due) -> Option<SystemTime> {
    std::fs::metadata(list_path(dir, &due.name))
        .and_then(|m| m.modified())
        .ok()
}

/// The wanted lists whose copy is missing or stale, or all with `force`
/// (blocking).
pub fn due(dir: &Path, config: &Config, now: SystemTime, force: bool) -> Vec<Due> {
    wanted(config)
        .filter(|list| {
            force
                || modified(dir, list)
                    .is_none_or(|at| now.duration_since(at).is_ok_and(|age| age >= config.every))
        })
        .collect()
}

/// When a wanted list was last stored (blocking).
pub fn last_updated(dir: &Path, config: &Config) -> Option<SystemTime> {
    wanted(config).filter_map(|list| modified(dir, &list)).max()
}

/// When the lists were last stored, in the machine's time.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum When {
    /// `HH:MM`.
    Today(String),
    /// `DD/MM` and `HH:MM`.
    Day(String, String),
}

/// `at` as the machine's clock reads it, through `date` (blocking).
fn local(at: SystemTime) -> Option<(String, String)> {
    let secs = at.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs();
    let out = std::process::Command::new("/usr/bin/date")
        .arg(format!("-d@{secs}"))
        .arg("+%d/%m %H:%M")
        .output()
        .ok()?;
    let text = String::from_utf8(out.stdout).ok()?;
    let (day, time) = text.trim().split_once(' ')?;
    Some((day.to_owned(), time.to_owned()))
}

/// [`last_updated`] as the settings page says it (blocking).
pub fn updated_when(dir: &Path, config: &Config) -> Option<When> {
    let (day, time) = local(last_updated(dir, config)?)?;
    Some(match local(SystemTime::now()) {
        Some((today, _)) if today == day => When::Today(time),
        _ => When::Day(day, time),
    })
}

/// What the builder thread is asked.
pub(crate) enum Work {
    Fetched(Due, Result<Vec<u8>, FetchError>),
    Rebuild,
}

/// Starts the blocker's builder thread, once.
pub(crate) fn start_builder(blocker: &Arc<Blocker>, dir: PathBuf) {
    if blocker.builder.get().is_some() {
        return;
    }
    let (sender, work) = mpsc::channel::<Work>();
    let weak = Arc::downgrade(blocker);
    if blocker.builder.set(sender).is_err() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("berilo-list-writer".to_owned())
        .spawn(move || {
            while let Ok(first) = work.recv() {
                let Some(blocker) = weak.upgrade() else {
                    break;
                };
                // What piled up meanwhile is one build.
                let batch = std::iter::once(first).chain(work.try_iter()).collect();
                run_batch(&dir, &blocker, batch);
            }
        });
}

/// Stores what was fetched and rebuilds the engines once, if anything they are
/// built from changed.
fn run_batch(dir: &Path, blocker: &Blocker, batch: Vec<Work>) {
    let mut rebuild = false;
    for work in batch {
        match work {
            Work::Rebuild => rebuild = true,
            Work::Fetched(list, result) => {
                let stored = match result {
                    Ok(bytes) => store(dir, &list, &bytes),
                    Err(error) => {
                        eprintln!(
                            "berilo: filter list {} refresh failed: {error}",
                            list.label()
                        );
                        false
                    }
                };
                if let Ok(mut failed) = blocker.failed.lock() {
                    if stored {
                        failed.remove(&list.url);
                    } else {
                        failed.insert(list.url.clone());
                    }
                }
                rebuild |= stored;
            }
        }
    }
    if rebuild {
        let config = blocker.config();
        drop_removed(dir, &config);
        blocker.swap(Arc::new(load_cached(dir, &config)));
    }
    if let Some(built) = blocker.built.get() {
        built();
    }
}

/// Deletes the copies of own lists the person took out.
fn drop_removed(dir: &Path, config: &Config) {
    let keep: Vec<String> = config
        .own
        .iter()
        .map(|url| format!("{}.txt", own_name(url)))
        .collect();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("own-") && name.ends_with(".txt") && !keep.iter().any(|k| *k == *name) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Checks a fetched list and stores it; `false` keeps the previous copy.
fn store(dir: &Path, list: &Due, bytes: &[u8]) -> bool {
    if let Err(error) = lists::prepare(bytes, 0) {
        eprintln!("berilo: filter list {} refused: {error}", list.label());
        return false;
    }
    if let Err(error) = berilo_core::store::write_private(&list_path(dir, &list.name), bytes) {
        eprintln!("berilo: filter list {} not stored: {error}", list.label());
        return false;
    }
    true
}

/// Fetches in flight.
pub struct Updater {
    pending: HashMap<FetchId, Due>,
    blocker: Arc<Blocker>,
}

impl Updater {
    pub fn new(dir: PathBuf, blocker: Arc<Blocker>) -> Self {
        start_builder(&blocker, dir);
        Self {
            pending: HashMap::new(),
            blocker,
        }
    }

    pub fn started(&mut self, id: FetchId, list: Due) {
        self.pending.insert(id, list);
    }

    /// Whether no fetch is in flight.
    pub fn idle(&self) -> bool {
        self.pending.is_empty()
    }

    /// Whether `id` was one of the list fetches (its answer is consumed).
    pub fn fetched(&mut self, id: FetchId, result: &Result<Vec<u8>, FetchError>) -> bool {
        let Some(list) = self.pending.remove(&id) else {
            return false;
        };
        if let Some(builder) = self.blocker.builder.get() {
            let _ = builder.send(Work::Fetched(list, result.clone()));
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lists;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("berilo-update-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn names(list: &[Due]) -> Vec<&str> {
        list.iter().map(|d| d.name.as_str()).collect()
    }

    fn house(index: usize) -> Due {
        Due {
            url: lists::SOURCES[index].url.to_owned(),
            name: lists::SOURCES[index].id.to_owned(),
            own: false,
        }
    }

    #[test]
    fn missing_lists_are_due_fresh_ones_not() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir("due");
        let config = Config::default();
        let now = SystemTime::now();
        assert_eq!(due(&dir, &config, now, false).len(), lists::SOURCES.len());
        assert_eq!(last_updated(&dir, &config), None);
        std::fs::create_dir_all(&dir)?;
        std::fs::write(list_path(&dir, "easylist"), "||a.example^\n")?;
        let now = SystemTime::now();
        assert!(!names(&due(&dir, &config, now, false)).contains(&"easylist"));
        assert!(names(&due(&dir, &config, now + config.every, false)).contains(&"easylist"));
        assert!(names(&due(&dir, &config, now, true)).contains(&"easylist"));
        assert!(last_updated(&dir, &config).is_some());
        assert!(matches!(updated_when(&dir, &config), Some(When::Today(_))));
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn the_chosen_age_and_the_lists_off_steer_what_is_fetched() {
        let dir = temp_dir("every");
        let config = Config {
            off: vec!["easylist".to_owned()],
            own: vec![
                "https://a.example/l.txt".to_owned(),
                "http://a.example/plain.txt".to_owned(),
                "file:///etc/passwd".to_owned(),
            ],
            ..Config::default()
        };
        let all = due(&dir, &config, SystemTime::now(), false);
        assert!(!names(&all).contains(&"easylist"));
        let own: Vec<&str> = all
            .iter()
            .filter(|d| d.own)
            .map(|d| d.url.as_str())
            .collect();
        assert_eq!(own, ["https://a.example/l.txt"], "https only");
        let six_hours = Config {
            every: Duration::from_secs(6 * 3600),
            ..Config::default()
        };
        assert_eq!(std::fs::create_dir_all(&dir).ok(), Some(()));
        assert!(store(&dir, &house(0), b"||a.example^\n"));
        let later = SystemTime::now() + Duration::from_secs(7 * 3600);
        assert!(names(&due(&dir, &six_hours, later, false)).contains(&"easylist"));
        assert!(!names(&due(&dir, &Config::default(), later, false)).contains(&"easylist"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn refreshed_list_swaps_and_bad_one_keeps_the_old() -> Result<(), Box<dyn std::error::Error>> {
        let dir = temp_dir("apply");
        let blocker = Blocker::new(Arc::new(Lists::empty()));
        let fetched = |bytes: &[u8]| Work::Fetched(house(0), Ok(bytes.to_vec()));
        run_batch(&dir, &blocker, vec![fetched(b"||ads.example^\n")]);
        assert!(blocker.blocks(
            "https://ads.example/a.js",
            "https://x.example/",
            crate::Kind::Script
        ));
        run_batch(&dir, &blocker, vec![fetched(&[0xff, 0xfe])]);
        assert!(blocker.failed().contains(&house(0).url));
        let huge = vec![b'a'; lists::MAX_LIST_BYTES + 1];
        assert!(!store(&dir, &house(0), &huge), "the cap holds here too");
        let kept = std::fs::read(list_path(&dir, "easylist"))?;
        assert_eq!(kept, b"||ads.example^\n");
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_batch_is_one_build_and_drops_removed_own_lists() -> Result<(), Box<dyn std::error::Error>>
    {
        let dir = temp_dir("batch");
        std::fs::create_dir_all(&dir)?;
        let gone = list_path(&dir, &own_name("https://gone.example/l.txt"));
        std::fs::write(&gone, "||a.example^\n")?;
        let blocker = Blocker::new(Arc::new(Lists::empty()));
        let before = blocker.page_rules().0;
        run_batch(
            &dir,
            &blocker,
            vec![Work::Rebuild, Work::Rebuild, Work::Rebuild],
        );
        assert_eq!(blocker.page_rules().0, before + 1);
        assert!(!gone.exists());
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn new_rules_are_built_off_the_callers_thread() {
        let blocker = Arc::new(Blocker::new(Arc::new(Lists::empty())));
        let (done, built) = mpsc::channel();
        let done = std::sync::Mutex::new(done);
        blocker.on_built(move || {
            let _ = done.lock().map(|d| d.send(()));
        });
        start_builder(&blocker, temp_dir("builder"));
        blocker.configure(Config {
            rules: vec!["||typed.example^".to_owned()],
            ..Config::default()
        });
        assert!(built.recv_timeout(Duration::from_secs(10)).is_ok());
        assert!(blocker.blocks(
            "https://typed.example/a.js",
            "https://x.example/",
            crate::Kind::Script
        ));
    }
}
