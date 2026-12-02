//! The files source (CEL-I-030): one bounded walk of a root directory on a
//! worker thread of its own, and one filter of that listing per query.
//!
//! The file system is hostile input. The walk follows no symbolic link, goes
//! no deeper than [`Limits::depth`], keeps at most [`Limits::entries`]
//! entries, skips what it cannot read, and reads names lossily and cut to
//! [`MAX_TEXT`] characters. The caller is never blocked: [`FileSearch::query`]
//! stores the text and raises a generation number, the worker answers the
//! latest generation only, and a filter in flight gives up when a newer query
//! arrives. Dropping the [`FileSearch`] ends the worker without joining it.

use std::{
    cmp::Ordering as Order,
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex, MutexGuard, PoisonError,
    },
    thread,
};

use celestina_shell::launcher::fold;
use walkdir::{DirEntry, WalkDir};

use super::{flat, has_terms, terms, MAX_TEXT};

/// The bounds of one walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The deepest level listed, the root's own children being level 1.
    pub depth: usize,
    /// The most entries kept.
    pub entries: usize,
}

impl Limits {
    /// The bounds of the walk of the home directory.
    pub const DEFAULT: Limits = Limits {
        depth: 16,
        entries: 200_000,
    };
}

/// The most hits one answer carries.
pub const MAX_HITS: usize = 50;

/// The directory names the walk never enters: build and package trees whose
/// thousands of files nobody opens from a launcher.
pub const SKIPPED_DIRS: [&str; 3] = ["target", "node_modules", "__pycache__"];

/// The file that marks a directory as a cache (the Cache Directory Tagging
/// Specification); the walk does not enter a directory that holds one.
const CACHE_TAG: &str = "CACHEDIR.TAG";

/// How many entries a filter reads between two looks at the latest generation.
const CHECK_EVERY: usize = 4096;

/// What a hit is, for its glyph.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Folder,
    Image,
    Video,
    /// Text or code.
    Text,
    Other,
}

const IMAGE_EXTENSIONS: [&str; 11] = [
    "avif", "bmp", "gif", "heic", "ico", "jpeg", "jpg", "png", "svg", "tiff", "webp",
];
const VIDEO_EXTENSIONS: [&str; 8] = ["avi", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "webm"];
const TEXT_EXTENSIONS: [&str; 28] = [
    "c", "conf", "cpp", "css", "csv", "go", "h", "html", "ini", "java", "js", "json", "kdl", "log",
    "lua", "md", "py", "qml", "rs", "sh", "tex", "toml", "ts", "txt", "xml", "yaml", "yml", "zsh",
];

fn kind(relative: &Path, folder: bool) -> Kind {
    if folder {
        return Kind::Folder;
    }
    let Some(extension) = relative
        .extension()
        .and_then(|extension| extension.to_str())
    else {
        return Kind::Other;
    };
    let extension = extension.to_ascii_lowercase();
    let among = |table: &[&str]| table.contains(&extension.as_str());
    if among(&IMAGE_EXTENSIONS) {
        Kind::Image
    } else if among(&VIDEO_EXTENSIONS) {
        Kind::Video
    } else if among(&TEXT_EXTENSIONS) {
        Kind::Text
    } else {
        Kind::Other
    }
}

/// One listed file or directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The path below the root.
    relative: PathBuf,
    /// The name, lossy, cut to its first line and [`MAX_TEXT`] characters,
    /// and folded once so no query folds it again.
    folded: String,
    /// The level below the root, from 1.
    depth: usize,
    folder: bool,
}

/// A file or directory that answers a query.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileHit {
    pub path: PathBuf,
    /// The name, lossy and bounded.
    pub name: String,
    /// The directory that holds it, with the root written `~`, bounded.
    pub parent: String,
    pub kind: Kind,
}

/// What the worker tells its owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilesNews {
    /// The answer to the query of `generation`; `cut` when a bound ended the
    /// walk before the tree did.
    Results {
        generation: u64,
        hits: Vec<FileHit>,
        cut: bool,
    },
}

/// Whether the walk lists `entry` and, for a directory, enters it.
fn wanted(entry: &DirEntry) -> bool {
    if entry.depth() == 0 {
        return true;
    }
    let kind = entry.file_type();
    if !(kind.is_dir() || kind.is_file()) {
        // Symbolic links, sockets, pipes and devices.
        return false;
    }
    let name = entry.file_name();
    if name.as_encoded_bytes().first() == Some(&b'.') {
        return false;
    }
    if kind.is_dir() {
        if SKIPPED_DIRS.iter().any(|skipped| name == *skipped) {
            return false;
        }
        if entry.path().join(CACHE_TAG).symlink_metadata().is_ok() {
            return false;
        }
    }
    true
}

/// Whether the directory at `path` can be read and holds anything.
fn holds_something(path: &Path) -> bool {
    std::fs::read_dir(path).is_ok_and(|mut children| children.next().is_some())
}

/// Lists what is under `root` within `limits`, and whether a bound cut the
/// walk: the entry count, or a directory at the deepest level that holds
/// something. Hidden names, symbolic links, [`SKIPPED_DIRS`] and directories
/// holding a `CACHEDIR.TAG` are absent, and a directory that cannot be read
/// is skipped. Raising `stop` ends the walk at its next entry.
#[must_use]
pub fn list(root: &Path, limits: &Limits, stop: &AtomicBool) -> (Vec<Entry>, bool) {
    let mut entries = Vec::new();
    let mut cut = false;
    let walk = WalkDir::new(root)
        .follow_links(false)
        // A network or removable mount under the home is not walked: a hung
        // one would hold the thread where the stop flag is never read.
        .same_file_system(true)
        .max_depth(limits.depth)
        .into_iter()
        .filter_entry(wanted);
    for item in walk {
        if stop.load(Ordering::SeqCst) {
            break;
        }
        // An entry that cannot be read, or a directory that cannot be
        // opened: the walk goes on without it.
        let Ok(item) = item else { continue };
        if item.depth() == 0 {
            continue;
        }
        let Ok(relative) = item.path().strip_prefix(root) else {
            continue;
        };
        if entries.len() >= limits.entries {
            cut = true;
            break;
        }
        let folder = item.file_type().is_dir();
        if folder && item.depth() >= limits.depth && holds_something(item.path()) {
            cut = true;
        }
        entries.push(Entry {
            relative: relative.to_owned(),
            folded: fold(&flat(&item.file_name().to_string_lossy())),
            depth: item.depth(),
            folder,
        });
    }
    (entries, cut)
}

/// How well a name answers a query, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Rank {
    /// The name's words are the query's terms.
    Exact,
    /// The name starts with the first term.
    Prefix,
    /// A word of the name starts with the first term.
    WordPrefix,
    Substring,
}

fn words(folded: &str) -> impl Iterator<Item = &str> {
    folded
        .split(|character: char| !character.is_alphanumeric())
        .filter(|word| !word.is_empty())
}

fn rank(folded: &str, terms: &[String]) -> Rank {
    let Some(first) = terms.first() else {
        return Rank::Substring;
    };
    if words(folded).eq(terms.iter().map(String::as_str)) {
        Rank::Exact
    } else if folded.starts_with(first.as_str()) {
        Rank::Prefix
    } else if words(folded).any(|word| word.starts_with(first.as_str())) {
        Rank::WordPrefix
    } else {
        Rank::Substring
    }
}

fn parent_label(relative: &Path) -> String {
    let below = relative
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| flat(&parent.to_string_lossy()));
    let below = below
        .iter()
        .flat_map(|parent| std::iter::once('/').chain(parent.chars()));
    std::iter::once('~').chain(below).take(MAX_TEXT).collect()
}

fn name_of(relative: &Path) -> String {
    relative
        .file_name()
        // The whole name on one row: cutting at a line break would show a
        // name whose extension is not the file's.
        .map(|name| flat(&name.to_string_lossy()))
        .unwrap_or_default()
}

fn hit(entry: &Entry, root: &Path) -> FileHit {
    FileHit {
        path: root.join(&entry.relative),
        name: name_of(&entry.relative),
        parent: parent_label(&entry.relative),
        kind: kind(&entry.relative, entry.folder),
    }
}

/// The entries whose name holds every one of `terms`, at most [`MAX_HITS`]:
/// exact names first, then names that start with the first term, then names
/// with a word that starts with it, then the rest; within each, the shallower
/// path and then the name. No term, no hit.
///
/// `None` when `latest` is no longer `mine`, looked at every 4096 entries: a
/// newer query arrived and this answer would be dropped anyway.
#[must_use]
pub fn filter(
    entries: &[Entry],
    root: &Path,
    terms: &[String],
    latest: &AtomicU64,
    mine: u64,
) -> Option<Vec<FileHit>> {
    let mut found: Vec<(Rank, &Entry)> = Vec::new();
    for (index, entry) in entries.iter().enumerate() {
        if index % CHECK_EVERY == 0 && latest.load(Ordering::SeqCst) != mine {
            return None;
        }
        if !terms.is_empty() && has_terms(&entry.folded, terms) {
            found.push((rank(&entry.folded, terms), entry));
        }
    }
    if latest.load(Ordering::SeqCst) != mine {
        return None;
    }
    let order = |a: &(Rank, &Entry), b: &(Rank, &Entry)| -> Order {
        a.0.cmp(&b.0)
            .then_with(|| a.1.depth.cmp(&b.1.depth))
            .then_with(|| a.1.folded.cmp(&b.1.folded))
            .then_with(|| a.1.relative.cmp(&b.1.relative))
    };
    if found.len() > MAX_HITS {
        // The best fifty without sorting every match of a one-letter query.
        found.select_nth_unstable_by(MAX_HITS, order);
        found.truncate(MAX_HITS);
    }
    found.sort_unstable_by(order);
    Some(found.iter().map(|(_, entry)| hit(entry, root)).collect())
}

/// What the owner and the worker share.
struct Shared {
    /// Raised when the owner is dropped.
    stop: AtomicBool,
    /// The generation of the latest query; 0 before the first.
    latest: AtomicU64,
    /// The latest query's text, written together with `latest`.
    query: Mutex<String>,
    /// Signalled when `latest` or `stop` changes.
    wake: Condvar,
}

impl Shared {
    fn query(&self) -> MutexGuard<'_, String> {
        // The text is replaced whole under the lock, so a poisoned lock still
        // guards a whole text.
        self.query.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The files search of one visit to the launcher's files mode.
pub struct FileSearch {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for FileSearch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("FileSearch")
            .field("generation", &self.shared.latest.load(Ordering::SeqCst))
            .finish_non_exhaustive()
    }
}

impl FileSearch {
    /// Starts the worker, which walks `root` within `limits` at once and then
    /// answers each query through `notify`, on its own thread. A query made
    /// during the walk is answered when the walk ends.
    ///
    /// If the thread cannot be started the failure is logged and no query is
    /// ever answered.
    #[must_use]
    pub fn start(
        root: PathBuf,
        limits: Limits,
        notify: Box<dyn Fn(FilesNews) + Send>,
    ) -> FileSearch {
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            latest: AtomicU64::new(0),
            query: Mutex::new(String::new()),
            wake: Condvar::new(),
        });
        let theirs = Arc::clone(&shared);
        let started = thread::Builder::new()
            .name("launcher-files".to_owned())
            .spawn(move || worker(&root, &limits, &theirs, notify.as_ref()));
        if let Err(error) = started {
            tracing::warn!("files: the search worker did not start: {error}");
        }
        FileSearch { shared }
    }

    /// Whether the worker's thread still runs: it holds a clone of the shared
    /// state, which goes when the thread ends, however it ends (a panic
    /// included) or when it never started.
    #[must_use]
    pub fn alive(&self) -> bool {
        Arc::strong_count(&self.shared) > 1
    }

    /// Makes `text` the query to answer and returns its generation. It only
    /// stores the text: the worker filters, and answers the latest generation.
    pub fn query(&self, text: &str) -> u64 {
        // `terms` reads no further than this.
        let text: String = text.chars().take(MAX_TEXT).collect();
        let mut query = self.shared.query();
        *query = text;
        let generation = self.shared.latest.fetch_add(1, Ordering::SeqCst) + 1;
        drop(query);
        self.shared.wake.notify_one();
        generation
    }
}

impl Drop for FileSearch {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        // A filter in flight sees a newer generation and gives up.
        self.shared.latest.fetch_add(1, Ordering::SeqCst);
        // Taken so the worker is either before its look at `stop` or already
        // waiting: the signal cannot fall between the two.
        drop(self.shared.query());
        self.shared.wake.notify_all();
    }
}

fn worker(root: &Path, limits: &Limits, shared: &Shared, notify: &(dyn Fn(FilesNews) + Send)) {
    let (entries, cut) = list(root, limits, &shared.stop);
    if shared.stop.load(Ordering::SeqCst) {
        return;
    }
    if cut {
        tracing::info!(
            "files: the walk was cut at its bounds ({} entries, depth {})",
            entries.len(),
            limits.depth
        );
    }
    let mut answered = 0;
    loop {
        let (generation, text) = {
            let mut query = shared.query();
            loop {
                if shared.stop.load(Ordering::SeqCst) {
                    return;
                }
                let generation = shared.latest.load(Ordering::SeqCst);
                if generation != answered {
                    break (generation, query.clone());
                }
                query = shared
                    .wake
                    .wait(query)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        answered = generation;
        let Some(hits) = filter(&entries, root, &terms(&text), &shared.latest, generation) else {
            continue;
        };
        if shared.stop.load(Ordering::SeqCst) {
            return;
        }
        if shared.latest.load(Ordering::SeqCst) == generation {
            notify(FilesNews::Results {
                generation,
                hits,
                cut,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        ffi::OsStr,
        fs,
        os::unix::{ffi::OsStrExt, fs::PermissionsExt},
        sync::mpsc,
        time::{Duration, Instant},
    };

    use super::*;

    const WAIT: Duration = Duration::from_secs(5);

    /// A tree under the temporary directory, named after the test and the
    /// process, removed when dropped.
    struct Tree(PathBuf);

    impl Tree {
        fn new(test: &str) -> Tree {
            let root =
                std::env::temp_dir().join(format!("celestina-files-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).expect("the test tree is created");
            Tree(root)
        }

        fn root(&self) -> &Path {
            &self.0
        }

        fn dir(&self, relative: &str) -> PathBuf {
            let path = self.0.join(relative);
            fs::create_dir_all(&path).expect("a directory is created");
            path
        }

        fn file(&self, relative: &str) -> PathBuf {
            let path = self.0.join(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("a parent is created");
            }
            fs::write(&path, b"").expect("a file is created");
            path
        }

        /// `folders` directories of `files` empty files each.
        fn fill(&self, folders: usize, files: usize) {
            for folder in 0..folders {
                let path = self.dir(&format!("folder-{folder:04}"));
                for file in 0..files {
                    fs::write(path.join(format!("item-{folder:04}-{file:04}.txt")), b"")
                        .expect("a file is created");
                }
            }
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn listed(tree: &Tree, limits: &Limits) -> (Vec<String>, bool) {
        let (entries, cut) = list(tree.root(), limits, &AtomicBool::new(false));
        let mut names: Vec<String> = entries
            .iter()
            .map(|entry| entry.relative.to_string_lossy().into_owned())
            .collect();
        names.sort();
        (names, cut)
    }

    fn found(tree: &Tree, query: &str) -> Vec<FileHit> {
        let (entries, _) = list(tree.root(), &Limits::DEFAULT, &AtomicBool::new(false));
        filter(&entries, tree.root(), &terms(query), &AtomicU64::new(1), 1)
            .expect("no newer query arrived")
    }

    #[test]
    fn the_default_limits_are_the_specs() {
        assert_eq!(Limits::DEFAULT.depth, 16);
        assert_eq!(Limits::DEFAULT.entries, 200_000);
        assert_eq!(MAX_HITS, 50);
    }

    #[test]
    fn hidden_build_and_cache_directories_are_absent() {
        let tree = Tree::new("skipped");
        tree.file("kept/one.txt");
        tree.file(".hidden/secret.txt");
        tree.file("kept/.dotfile");
        tree.file("target/debug/built");
        tree.file("deep/node_modules/package/index.js");
        tree.file("deep/__pycache__/module.pyc");
        tree.file("cache/CACHEDIR.TAG");
        tree.file("cache/blob");
        // A file, not a directory, may carry a skipped directory's name.
        tree.file("kept/target");
        let (names, cut) = listed(&tree, &Limits::DEFAULT);
        assert_eq!(names, ["deep", "kept", "kept/one.txt", "kept/target"]);
        assert!(!cut);
    }

    #[test]
    fn a_symbolic_link_to_the_parent_does_not_loop() {
        let tree = Tree::new("loop");
        tree.file("a/file.txt");
        std::os::unix::fs::symlink(tree.root(), tree.root().join("a/loop"))
            .expect("a link is created");
        std::os::unix::fs::symlink(tree.root().join("a/file.txt"), tree.root().join("a/alias"))
            .expect("a link is created");
        let (names, cut) = listed(&tree, &Limits::DEFAULT);
        assert_eq!(names, ["a", "a/file.txt"]);
        assert!(!cut);
    }

    #[test]
    fn an_unreadable_directory_is_skipped() {
        let tree = Tree::new("unreadable");
        tree.file("open/file.txt");
        let closed = tree.dir("closed");
        tree.file("closed/inside.txt");
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o000))
            .expect("the directory is closed");
        let (names, cut) = listed(&tree, &Limits::DEFAULT);
        fs::set_permissions(&closed, fs::Permissions::from_mode(0o700))
            .expect("the directory is opened again");
        // Root reads a closed directory; anyone else does not.
        let names: Vec<String> = names
            .into_iter()
            .filter(|name| name != "closed/inside.txt")
            .collect();
        assert_eq!(names, ["closed", "open", "open/file.txt"]);
        assert!(!cut);
    }

    #[test]
    fn the_entry_bound_cuts_and_says_so() {
        let tree = Tree::new("entries");
        tree.fill(1, 30);
        let limits = Limits {
            depth: 16,
            entries: 10,
        };
        let (names, cut) = listed(&tree, &limits);
        assert_eq!(names.len(), 10);
        assert!(cut);
        let exact = Limits {
            depth: 16,
            entries: 31,
        };
        let (names, cut) = listed(&tree, &exact);
        assert_eq!(names.len(), 31);
        assert!(!cut, "a tree that fits its bound exactly is not cut");
    }

    #[test]
    fn the_depth_bound_cuts_and_says_so() {
        let tree = Tree::new("depth");
        tree.file("one/two/three/file.txt");
        tree.dir("one/empty");
        let limits = Limits {
            depth: 2,
            entries: 100,
        };
        let (names, cut) = listed(&tree, &limits);
        assert_eq!(names, ["one", "one/empty", "one/two"]);
        assert!(cut);
        let (names, cut) = listed(
            &tree,
            &Limits {
                depth: 1,
                entries: 100,
            },
        );
        assert_eq!(names, ["one"]);
        assert!(cut);
        let (names, cut) = listed(
            &tree,
            &Limits {
                depth: 0,
                entries: 100,
            },
        );
        assert!(names.is_empty());
        assert!(!cut);
    }

    #[test]
    fn a_raised_stop_ends_the_walk() {
        let tree = Tree::new("stopped");
        tree.fill(2, 20);
        let (entries, cut) = list(tree.root(), &Limits::DEFAULT, &AtomicBool::new(true));
        assert!(entries.is_empty());
        assert!(!cut);
    }

    #[test]
    fn hits_are_ordered_by_match_then_depth_then_name() {
        let tree = Tree::new("order");
        tree.file("preport.txt");
        tree.file("annual-report.txt");
        tree.file("sub/report-a.txt");
        tree.file("report-c.txt");
        tree.file("report-b.txt");
        tree.file("deep/deeper/report");
        tree.file("unrelated.txt");
        let hits = found(&tree, "report");
        let names: Vec<&str> = hits.iter().map(|hit| hit.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "report",
                "report-b.txt",
                "report-c.txt",
                "report-a.txt",
                "annual-report.txt",
                "preport.txt",
            ]
        );
        assert_eq!(hits[0].path, tree.root().join("deep/deeper/report"));
        assert_eq!(hits[0].parent, "~/deep/deeper");
        assert_eq!(hits[1].parent, "~");
        assert_eq!(hits[3].parent, "~/sub");
    }

    #[test]
    fn every_term_must_be_in_the_name_folded() {
        let tree = Tree::new("terms");
        tree.file("\u{c1}rbol Grande.TXT");
        tree.file("arbol.txt");
        tree.file("grande/other.txt");
        let names = |query: &str| -> Vec<String> {
            found(&tree, query)
                .into_iter()
                .map(|hit| hit.name)
                .collect()
        };
        assert_eq!(names("arbol grande"), ["\u{c1}rbol Grande.TXT"]);
        // Both start with the term at the same depth: the folded name orders them.
        assert_eq!(names("\u{c1}RBOL"), ["\u{c1}rbol Grande.TXT", "arbol.txt"]);
        // The exact name goes before the name that only holds both terms.
        assert_eq!(names("arbol.txt"), ["arbol.txt", "\u{c1}rbol Grande.TXT"]);
        assert!(names("").is_empty());
        assert!(names("  ...  ").is_empty());
        assert!(names("absent").is_empty());
    }

    #[test]
    fn a_hit_has_its_kind() {
        let tree = Tree::new("kinds");
        tree.dir("kind-folder.png");
        tree.file("kind-photo.JPG");
        tree.file("kind-film.mkv");
        tree.file("kind-code.rs");
        tree.file("kind-archive.zip");
        tree.file("kind-bare");
        let mut kinds: Vec<(String, Kind)> = found(&tree, "kind")
            .into_iter()
            .map(|hit| (hit.name, hit.kind))
            .collect();
        kinds.sort_by(|a, b| a.0.cmp(&b.0));
        let expected = [
            ("kind-archive.zip", Kind::Other),
            ("kind-bare", Kind::Other),
            ("kind-code.rs", Kind::Text),
            ("kind-film.mkv", Kind::Video),
            ("kind-folder.png", Kind::Folder),
            ("kind-photo.JPG", Kind::Image),
        ];
        let kinds: Vec<(&str, Kind)> = kinds
            .iter()
            .map(|(name, kind)| (name.as_str(), *kind))
            .collect();
        assert_eq!(kinds, expected);
    }

    #[test]
    fn an_answer_has_at_most_fifty_hits() {
        let tree = Tree::new("many");
        tree.fill(1, 80);
        let hits = found(&tree, "item");
        assert_eq!(hits.len(), MAX_HITS);
        assert_eq!(hits[0].name, "item-0000-0000.txt");
        assert_eq!(hits[49].name, "item-0000-0049.txt");
    }

    #[test]
    fn a_hostile_name_is_one_bounded_row() {
        let tree = Tree::new("hostile");
        // The longest name the file system takes: 255 bytes, with a newline,
        // right-to-left text and an emoji.
        let head = "evil\n\u{202e}\u{5e9}\u{5dc}\u{5d5}\u{5dd}\u{1f600}";
        let long = format!("{head}{}", "x".repeat(255 - head.len()));
        assert_eq!(long.len(), 255);
        tree.file(&long);
        // Bytes that are not UTF-8.
        let raw = OsStr::from_bytes(b"evil-\xff\xfe-raw");
        fs::write(tree.root().join(raw), b"").expect("a file is created");
        // A directory whose name has a newline, holding a file.
        tree.file("evil\ndir/evil-inside.txt");
        // A lone carriage return and a tab, which a text layout may break at.
        tree.file("evil\rcr\ttab.txt");
        let hits = found(&tree, "evil");
        assert_eq!(hits.len(), 5);
        for hit in &hits {
            assert!(hit.name.chars().count() <= MAX_TEXT);
            assert!(!hit.name.chars().any(char::is_control));
            assert!(!hit.name.contains('\u{202e}'));
            assert!(hit.parent.chars().count() <= MAX_TEXT);
            assert!(!hit.parent.chars().any(char::is_control));
        }
        let names: Vec<&str> = hits.iter().map(|hit| hit.name.as_str()).collect();
        for name in [
            "evil dir",
            "evil cr tab.txt",
            "evil-\u{fffd}\u{fffd}-raw",
            "evil-inside.txt",
        ] {
            assert!(names.contains(&name), "{name:?} in {names:?}");
        }
        let inside = hits
            .iter()
            .find(|hit| hit.name == "evil-inside.txt")
            .expect("the file inside the hostile directory");
        assert_eq!(inside.parent, "~/evil dir");
        assert!(hits.iter().any(|hit| hit.path == tree.root().join(raw)));
    }

    #[test]
    fn a_deep_parent_is_bounded() {
        let tree = Tree::new("deep-parent");
        let relative = format!("{0}/{0}/{0}/needle.txt", "d".repeat(200));
        tree.file(&relative);
        let hits = found(&tree, "needle");
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].parent.chars().count(), MAX_TEXT);
        assert!(hits[0].parent.starts_with("~/ddd"));
    }

    #[test]
    fn a_filter_gives_up_when_a_newer_query_arrived() {
        let tree = Tree::new("newer");
        tree.fill(1, 5);
        let (entries, _) = list(tree.root(), &Limits::DEFAULT, &AtomicBool::new(false));
        let terms = terms("item");
        let latest = AtomicU64::new(2);
        assert_eq!(filter(&entries, tree.root(), &terms, &latest, 1), None);
        assert_eq!(filter(&entries, tree.root(), &[], &latest, 1), None);
        let hits = filter(&entries, tree.root(), &terms, &latest, 2);
        assert_eq!(hits.map(|hits| hits.len()), Some(5));
    }

    fn search(tree: &Tree) -> (FileSearch, mpsc::Receiver<FilesNews>) {
        let (sender, receiver) = mpsc::channel();
        let search = FileSearch::start(
            tree.root().to_owned(),
            Limits::DEFAULT,
            Box::new(move |news| {
                let _ = sender.send(news);
            }),
        );
        (search, receiver)
    }

    #[test]
    fn two_queries_in_a_row_deliver_the_second() {
        let tree = Tree::new("generations");
        tree.fill(4, 50);
        tree.file("first.txt");
        tree.file("second.txt");
        let (search, news) = search(&tree);
        let first = search.query("first");
        let second = search.query("second");
        assert_eq!((first, second), (1, 2));
        loop {
            let FilesNews::Results {
                generation,
                hits,
                cut,
            } = news.recv_timeout(WAIT).expect("an answer arrives");
            assert!(!cut);
            if generation == second {
                let names: Vec<&str> = hits.iter().map(|hit| hit.name.as_str()).collect();
                assert_eq!(names, ["second.txt"]);
                break;
            }
            // The worker may have answered the first before the second came.
            assert_eq!(generation, first);
        }
        // Nothing follows the latest answer, and a later query is answered.
        assert_eq!(
            news.recv_timeout(Duration::from_millis(50)),
            Err(mpsc::RecvTimeoutError::Timeout)
        );
        let third = search.query("first");
        let FilesNews::Results {
            generation, hits, ..
        } = news.recv_timeout(WAIT).expect("an answer arrives");
        assert_eq!(generation, third);
        assert_eq!(hits.len(), 1);
    }

    #[test]
    fn a_cut_walk_says_so_with_its_results() {
        let tree = Tree::new("cut-news");
        tree.fill(1, 30);
        let (sender, news) = mpsc::channel();
        let search = FileSearch::start(
            tree.root().to_owned(),
            Limits {
                depth: 16,
                entries: 10,
            },
            Box::new(move |news| {
                let _ = sender.send(news);
            }),
        );
        let generation = search.query("item");
        let answer = news.recv_timeout(WAIT).expect("an answer arrives");
        let FilesNews::Results {
            generation: answered,
            hits,
            cut,
        } = answer;
        assert_eq!(answered, generation);
        assert!(cut);
        assert!(hits.len() <= 10);
    }

    #[test]
    fn dropping_the_search_during_a_walk_ends_the_thread() {
        let tree = Tree::new("drop");
        tree.fill(100, 500);
        let held = Arc::new(());
        let theirs = Arc::clone(&held);
        let search = FileSearch::start(
            tree.root().to_owned(),
            Limits::DEFAULT,
            Box::new(move |_| {
                let _ = &theirs;
            }),
        );
        search.query("item");
        assert_eq!(Arc::strong_count(&held), 2);
        drop(search);
        let deadline = Instant::now() + WAIT;
        while Arc::strong_count(&held) > 1 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(Arc::strong_count(&held), 1, "the worker still runs");
    }

    #[test]
    fn dropping_an_idle_search_ends_the_thread() {
        let tree = Tree::new("drop-idle");
        tree.file("one.txt");
        let held = Arc::new(());
        let theirs = Arc::clone(&held);
        let (sender, news) = mpsc::channel();
        let search = FileSearch::start(
            tree.root().to_owned(),
            Limits::DEFAULT,
            Box::new(move |news| {
                let _ = &theirs;
                let _ = sender.send(news);
            }),
        );
        search.query("one");
        news.recv_timeout(WAIT).expect("an answer arrives");
        drop(search);
        let deadline = Instant::now() + WAIT;
        while Arc::strong_count(&held) > 1 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(Arc::strong_count(&held), 1, "the worker still waits");
    }

    /// The unit's one cost measure: run with `--ignored --nocapture`.
    #[test]
    #[ignore = "a measurement over 130 000 generated files, run once by hand"]
    fn measure_the_walk_and_one_filter() {
        let tree = Tree::new("measure");
        tree.fill(260, 499);
        let stop = AtomicBool::new(false);
        let started = Instant::now();
        let (entries, cut) = list(tree.root(), &Limits::DEFAULT, &stop);
        let walked = started.elapsed();
        assert_eq!(entries.len(), 130_000);
        assert!(!cut);
        let terms = terms("item 0123");
        let latest = AtomicU64::new(1);
        let started = Instant::now();
        let hits = filter(&entries, tree.root(), &terms, &latest, 1);
        let filtered = started.elapsed();
        assert_eq!(hits.map(|hits| hits.len()), Some(MAX_HITS));
        let broad = super::terms("i");
        let started = Instant::now();
        let hits = filter(&entries, tree.root(), &broad, &latest, 1);
        let filtered_broad = started.elapsed();
        assert_eq!(hits.map(|hits| hits.len()), Some(MAX_HITS));
        println!(
            "files: list of {} entries {walked:?}; filter \"item 0123\" {filtered:?}; \
             filter \"i\" (every entry matches) {filtered_broad:?}",
            entries.len()
        );
    }
}
