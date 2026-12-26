//! AUR search and info: `paru -Ssa` / `paru -Sia` text (LC_ALL=C) parsed into rows and `Hit`s.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use crate::search::{Hit, Origin, MAX_HITS};

/// Most paru output kept per call, bytes; the child is killed past it.
pub const MAX_OUTPUT_BYTES: usize = 512 * 1024;
/// Most rows one search keeps.
pub const MAX_ROWS: usize = 100;
/// Most names one info call takes.
pub const MAX_INFO_NAMES: usize = 20;
/// Most words and longest word of a query.
const MAX_WORDS: usize = 8;
const MAX_WORD_BYTES: usize = 64;
/// paru talks to the AUR RPC; a stalled network ends here.
const TIMEOUT: Duration = Duration::from_secs(20);
/// Most queries the in-memory cache keeps.
const MAX_CACHED: usize = 64;
const MAX_FIELD: usize = 2048;

/// One line pair of `paru -Ssa`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AurRow {
    pub name: String,
    pub version: String,
    pub description: String,
    pub votes: Option<u32>,
    pub installed: bool,
    pub out_of_date: bool,
}

/// One record of `paru -Sia`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AurInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub url: Option<String>,
    pub licenses: Vec<String>,
    pub depends: Vec<String>,
    pub votes: Option<u32>,
    pub maintainer: Option<String>,
    /// The date paru prints, when the package is flagged.
    pub out_of_date: Option<String>,
}

/// Why the AUR could not be read.
#[derive(Debug)]
pub enum AurError {
    /// No `paru`: AUR rows and search are hidden.
    NoParu,
    /// The query had no usable word.
    EmptyQuery,
    Io(std::io::Error),
    /// paru did not answer in time.
    TimedOut,
}

impl std::fmt::Display for AurError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoParu => write!(f, "paru is not installed"),
            Self::EmptyQuery => write!(f, "the query has no usable word"),
            Self::Io(error) => write!(f, "paru failed: {error}"),
            Self::TimedOut => write!(f, "paru did not answer in time"),
        }
    }
}

impl std::error::Error for AurError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

/// The words of a query that are safe as paru arguments: no option look-alikes, bounded.
#[must_use]
pub fn query_words(query: &str) -> Vec<String> {
    query
        .split_whitespace()
        .map(|w| w.trim_start_matches('-'))
        .filter(|w| !w.is_empty() && !w.chars().any(char::is_control))
        .take(MAX_WORDS)
        .map(|w| clip(w, MAX_WORD_BYTES).to_owned())
        .collect()
}

fn clip(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Parses `paru -Ssa`: a header line `aur/<name> <version> (+votes pop) ...` and an indented
/// description. Lines of other repositories are ignored.
#[must_use]
pub fn parse_ssa(text: &str) -> Vec<AurRow> {
    let mut rows: Vec<AurRow> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        if line.starts_with(char::is_whitespace) {
            if open {
                if let Some(row) = rows.last_mut() {
                    if row.description.is_empty() {
                        row.description = clip(line.trim(), MAX_FIELD).to_owned();
                    }
                }
            }
            continue;
        }
        open = false;
        let Some(rest) = line.strip_prefix("aur/") else {
            continue;
        };
        if rows.len() >= MAX_ROWS {
            break;
        }
        let mut tokens = rest.split_whitespace();
        let (Some(name), Some(version)) = (tokens.next(), tokens.next()) else {
            continue;
        };
        let votes = line
            .split_whitespace()
            .find_map(|t| t.strip_prefix("(+"))
            .and_then(|t| t.parse::<u32>().ok());
        rows.push(AurRow {
            name: clip(name, MAX_WORD_BYTES * 2).to_owned(),
            version: clip(version, MAX_WORD_BYTES).to_owned(),
            description: String::new(),
            votes,
            installed: line.contains("Installed"),
            out_of_date: line.contains("Out-of-date"),
        });
        open = true;
    }
    rows
}

/// Parses `paru -Sia`: `Key : value` records, each starting at its `Name` line.
#[must_use]
pub fn parse_sia(text: &str) -> Vec<AurInfo> {
    let mut out: Vec<AurInfo> = Vec::new();
    let mut key = String::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            key.clear();
            continue;
        }
        let continued = line.starts_with(char::is_whitespace);
        let (field, value) = if continued {
            (key.clone(), line.trim().to_owned())
        } else if let Some((k, v)) = line.split_once(':') {
            (k.trim().to_owned(), v.trim().to_owned())
        } else {
            continue;
        };
        if field == "Name" {
            if out.len() >= MAX_INFO_NAMES {
                break;
            }
            out.push(AurInfo {
                name: clip(&value, MAX_FIELD).to_owned(),
                ..AurInfo::default()
            });
        }
        let Some(info) = out.last_mut() else { continue };
        key.clone_from(&field);
        let value = clip(&value, MAX_FIELD);
        let list = |old: &mut Vec<String>| {
            if value != "None" {
                old.extend(value.split_whitespace().map(str::to_owned));
            }
        };
        match field.as_str() {
            "Version" => info.version = value.to_owned(),
            "Description" if continued => {
                info.description.push(' ');
                info.description.push_str(value);
            }
            "Description" => info.description = value.to_owned(),
            "URL" if value != "None" => info.url = Some(value.to_owned()),
            "Licenses" => list(&mut info.licenses),
            "Depends On" => list(&mut info.depends),
            "Votes" => info.votes = value.parse().ok(),
            "Maintainer" if value != "None" => info.maintainer = Some(value.to_owned()),
            "Out Of Date" if !value.eq_ignore_ascii_case("no") && value != "None" => {
                info.out_of_date = Some(value.to_owned());
            }
            _ => {}
        }
    }
    out
}

/// The hit of an AUR row: no card, no repository package.
#[must_use]
pub fn row_hit(row: &AurRow) -> Hit {
    Hit {
        id: row.name.clone(),
        name: row.name.clone(),
        summary: row.description.clone(),
        icon: None,
        has_card: false,
        package: None,
        installed: row.installed,
        origins: vec![Origin::Aur],
        recommended: Origin::Aur,
    }
}

/// Adds the AUR rows to `hits`: a package already listed under that name gains the AUR origin,
/// the rest become rows of their own. The list stays bounded.
pub fn merge_rows(hits: &mut Vec<Hit>, rows: &[AurRow]) {
    for row in rows {
        if let Some(hit) = hits
            .iter_mut()
            .find(|h| h.id == row.name || h.package.as_deref() == Some(row.name.as_str()))
        {
            hit.add_origin(Origin::Aur);
        } else if hits.len() < MAX_HITS * 2 {
            hits.push(row_hit(row));
        }
    }
}

/// `paru` as a search backend: absent, or a path with a per-query cache.
#[derive(Debug)]
pub struct AurSearch {
    paru: Option<PathBuf>,
    rows: Mutex<HashMap<String, Vec<AurRow>>>,
    infos: Mutex<HashMap<String, Vec<AurInfo>>>,
}

impl AurSearch {
    /// Uses `paru` when it is a file; `None` hides the AUR.
    #[must_use]
    pub fn new(paru: Option<PathBuf>) -> Self {
        Self {
            paru: paru.filter(|p| p.is_file()),
            rows: Mutex::new(HashMap::new()),
            infos: Mutex::new(HashMap::new()),
        }
    }

    /// The `paru` found in `PATH`.
    #[must_use]
    pub fn from_path() -> Self {
        let found = std::env::var_os("PATH").and_then(|path| {
            std::env::split_paths(&path)
                .map(|dir| dir.join("paru"))
                .find(|candidate| candidate.is_file())
        });
        Self::new(found)
    }

    #[must_use]
    pub fn available(&self) -> bool {
        self.paru.is_some()
    }

    /// `paru -Ssa <words>`, cached per query for the session.
    ///
    /// # Errors
    /// [`AurError`].
    pub fn search(&self, query: &str) -> Result<Vec<AurRow>, AurError> {
        let paru = self.paru.as_deref().ok_or(AurError::NoParu)?;
        let words = query_words(query);
        if words.is_empty() {
            return Err(AurError::EmptyQuery);
        }
        let key = words.join(" ").to_lowercase();
        if let Some(rows) = lock(&self.rows).get(&key) {
            return Ok(rows.clone());
        }
        let mut args = vec!["-Ssa".to_owned(), "--".to_owned()];
        args.extend(words);
        let rows = parse_ssa(&run_bounded(paru, &args)?);
        remember(&mut lock(&self.rows), key, rows.clone());
        Ok(rows)
    }

    /// `paru -Sia <names>`, cached per name list.
    ///
    /// # Errors
    /// [`AurError`].
    pub fn info(&self, names: &[&str]) -> Result<Vec<AurInfo>, AurError> {
        let paru = self.paru.as_deref().ok_or(AurError::NoParu)?;
        let names: Vec<String> = names
            .iter()
            .flat_map(|n| query_words(n))
            .take(MAX_INFO_NAMES)
            .collect();
        if names.is_empty() {
            return Err(AurError::EmptyQuery);
        }
        let key = names.join(" ");
        if let Some(infos) = lock(&self.infos).get(&key) {
            return Ok(infos.clone());
        }
        let mut args = vec!["-Sia".to_owned(), "--".to_owned()];
        args.extend(names);
        let infos = parse_sia(&run_bounded(paru, &args)?);
        remember(&mut lock(&self.infos), key, infos.clone());
        Ok(infos)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn remember<T>(cache: &mut HashMap<String, T>, key: String, value: T) {
    if cache.len() >= MAX_CACHED {
        cache.clear();
    }
    cache.insert(key, value);
}

/// Runs `program args` with `LC_ALL=C` and returns its stdout, at most [`MAX_OUTPUT_BYTES`],
/// in at most [`TIMEOUT`]; the child is killed when either bound is passed. Also the window's
/// way to read `flatpak remote-info`.
pub fn run_bounded(program: &Path, args: &[String]) -> Result<String, AurError> {
    let mut child = Command::new(program)
        .args(args)
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(AurError::Io)?;
    let Some(stdout) = child.stdout.take() else {
        reap(&mut child);
        return Err(AurError::Io(std::io::Error::other("no stdout")));
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buffer = Vec::new();
        let _ = stdout
            .take(MAX_OUTPUT_BYTES as u64)
            .read_to_end(&mut buffer);
        // The receiver is gone after a timeout: nobody to tell.
        let _ = tx.send(buffer);
    });
    let result = rx.recv_timeout(TIMEOUT);
    // A cut-off output or a stalled child ends here; a finished one is already gone.
    reap(&mut child);
    match result {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes).into_owned()),
        Err(_) => Err(AurError::TimedOut),
    }
}

fn reap(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::testing::{dir, lock as spawn_lock, script};

    const SSA: &str = "\
aur/firefox-nightly-bin 2026.12.24-1 (+812 12.40)
    Firefox, nightly build
aur/firefox-old 1.0-1 (+3 0.01) (Out-of-date: 2026-01-02) [Installed: 1.0-1]
    Stale
extra/firefox 134.0-1
    Standalone web browser
aur/nodesc 0.1-1 (+1 0.00) (Orphaned)
";

    #[test]
    fn paru_ssa_output_parses_to_aur_hits() {
        let rows = parse_ssa(SSA);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[0].name, "firefox-nightly-bin");
        assert_eq!(rows[0].version, "2026.12.24-1");
        assert_eq!(rows[0].description, "Firefox, nightly build");
        assert_eq!(rows[0].votes, Some(812));
        assert!(!rows[0].installed && !rows[0].out_of_date);
        assert!(rows[1].installed && rows[1].out_of_date);
        assert_eq!(rows[2].description, "");
        let hit = row_hit(&rows[0]);
        assert_eq!(hit.origins, [Origin::Aur]);
        assert_eq!(hit.recommended, Origin::Aur);
        assert!(!hit.has_card);
    }

    #[test]
    fn aur_rows_merge_into_a_same_named_hit() {
        let extra = Origin::Repo {
            repo: "extra".into(),
        };
        let mut hit = row_hit(&AurRow {
            name: "foo".into(),
            version: "1".into(),
            description: String::new(),
            votes: None,
            installed: false,
            out_of_date: false,
        });
        hit.origins = vec![extra.clone()];
        hit.recommended = extra.clone();
        let mut hits = vec![hit];
        let rows = parse_ssa("aur/foo 1-1 (+1 0)\n    d\naur/bar 1-1 (+1 0)\n    d\n");
        merge_rows(&mut hits, &rows);
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].origins.len(), 2);
        assert_eq!(hits[0].recommended, extra);
        assert_eq!(hits[1].name, "bar");
    }

    #[test]
    fn paru_sia_output_parses_fields() {
        let text = "\
Repository      : aur
Name            : foo-bin
Version         : 1.2-3
Description     : A long
                  description
URL             : https://example.org
Licenses        : MIT  Apache
Depends On      : glibc  gtk3
Votes           : 42
Maintainer      : someone
Out Of Date     : No

Name            : bar
Version         : 2-1
Description     : B
Depends On      : None
Maintainer      : None
Out Of Date     : 2026-02-03
";
        let infos = parse_sia(text);
        assert_eq!(infos.len(), 2);
        assert_eq!(infos[0].description, "A long description");
        assert_eq!(infos[0].licenses, ["MIT", "Apache"]);
        assert_eq!(infos[0].depends, ["glibc", "gtk3"]);
        assert_eq!(infos[0].votes, Some(42));
        assert_eq!(infos[0].out_of_date, None);
        assert_eq!(infos[1].maintainer, None);
        assert!(infos[1].depends.is_empty());
        assert_eq!(infos[1].out_of_date.as_deref(), Some("2026-02-03"));
    }

    #[test]
    fn missing_paru_hides_aur() {
        let aur = AurSearch::new(Some(PathBuf::from("/nonexistent/paru")));
        assert!(!aur.available());
        assert!(matches!(aur.search("firefox"), Err(AurError::NoParu)));
        assert!(matches!(aur.info(&["x"]), Err(AurError::NoParu)));
        let mut hits = Vec::new();
        if aur.available() {
            merge_rows(&mut hits, &parse_ssa(SSA));
        }
        assert!(hits.is_empty());
    }

    #[test]
    fn query_words_drop_options_and_bound_the_count() {
        assert_eq!(query_words("  --foo -bar baz  "), ["foo", "bar", "baz"]);
        assert!(query_words("-- - ---").is_empty());
        assert_eq!(query_words(&"a ".repeat(20)).len(), MAX_WORDS);
        assert_eq!(query_words(&"x".repeat(500))[0].len(), MAX_WORD_BYTES);
    }

    #[test]
    fn output_is_bounded_and_cached_per_query() {
        let _guard = spawn_lock();
        let d = dir("aur");
        let log = d.join("calls");
        let paru = script(
            &d,
            "paru",
            &format!(
                "echo call >> {}\nprintf 'aur/foo 1-1 (+1 0)\\n    desc\\n'\nyes 'aur/x 1-1 (+1 0)' | head -c 2000000\n",
                log.display()
            ),
        );
        let aur = AurSearch::new(Some(paru));
        let rows = aur.search("Foo bar").expect("search");
        assert_eq!(rows[0].name, "foo");
        assert!(rows.len() <= MAX_ROWS);
        let again = aur.search("foo   BAR").expect("cached");
        assert_eq!(again, rows);
        let calls = std::fs::read_to_string(&log).expect("log");
        assert_eq!(calls.lines().count(), 1, "the second query hits the cache");
    }
}
