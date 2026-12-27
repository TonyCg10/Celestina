//! Read-only package database: the `PackageDb` trait and its libalpm
//! implementation over `/var/lib/pacman` (no lock, no write handle).

use std::collections::{HashMap, HashSet};

use alpm::{Alpm, Package, PackageReason, SigLevel};
use serde::{Deserialize, Serialize};

/// Most results one search returns.
pub const MAX_SEARCH_RESULTS: usize = 300;
/// Longest query the database searches for, in bytes.
pub const MAX_QUERY_BYTES: usize = 128;
const MAX_LIST: usize = 500;
const MAX_FILES: usize = 50_000;

/// Why a package was installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstallReason {
    Explicit,
    Dependency,
}

/// The fields of `pacman -Si` / `-Qi` a package page shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PkgInfo {
    pub name: String,
    pub version: String,
    pub description: String,
    pub url: Option<String>,
    pub licenses: Vec<String>,
    /// Sync repository; `None` for a package only the local database knows.
    pub repo: Option<String>,
    pub installed: bool,
    /// Compressed size to download, bytes (sync side).
    pub download_size: u64,
    pub installed_size: u64,
    pub depends: Vec<String>,
    pub optdepends: Vec<String>,
    pub provides: Vec<String>,
    pub required_by: Vec<String>,
    pub optional_for: Vec<String>,
    /// Installed files, relative to `/`; empty unless installed and asked for.
    pub files: Vec<String>,
    pub reason: Option<InstallReason>,
    pub build_date: i64,
    pub install_date: Option<i64>,
    pub packager: Option<String>,
}

/// Reads of the pacman databases. Implementations are cheap to call per key press.
pub trait PackageDb {
    /// Packages whose name, description or provides contain every word of `query`.
    fn search(&self, query: &str) -> Vec<PkgInfo>;
    /// One package, without its file list.
    fn info(&self, name: &str) -> Option<PkgInfo>;
    /// [`PackageDb::info`] plus the installed file list.
    fn full_info(&self, name: &str) -> Option<PkgInfo> {
        self.info(name)
    }
    /// Every installed package, without files and without reverse dependencies.
    fn installed(&self) -> Vec<PkgInfo>;
    /// Every installed package with its pkgbase and the `.desktop` files it ships, as paths
    /// relative to `/`.
    fn package_apps(&self) -> Vec<PackageApps> {
        self.installed()
            .into_iter()
            .map(|info| PackageApps {
                base: info.name.clone(),
                desktops: self
                    .full_info(&info.name)
                    .map(|full| {
                        full.files
                            .into_iter()
                            .filter(|f| is_desktop_file(f))
                            .collect()
                    })
                    .unwrap_or_default(),
                name: info.name,
                aliases: Vec::new(),
            })
            .collect()
    }
}

/// An installed package as the leftover rules see it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageApps {
    pub name: String,
    pub base: String,
    pub desktops: Vec<String>,
    /// The package names it replaces or provides.
    pub aliases: Vec<String>,
}

/// Whether `path` (relative to `/`) is a desktop entry of an application.
#[must_use]
pub fn is_desktop_file(path: &str) -> bool {
    path.starts_with("usr/share/applications/") && path.ends_with(".desktop")
}

/// Why the database could not be opened.
#[derive(Debug)]
pub enum DbError {
    Alpm(alpm::Error),
    /// `pacman-conf` failed.
    Config(String),
}

impl std::fmt::Display for DbError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Alpm(e) => write!(f, "cannot open the package database: {e}"),
            Self::Config(e) => write!(f, "cannot read pacman.conf: {e}"),
        }
    }
}

impl std::error::Error for DbError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Alpm(e) => Some(e),
            Self::Config(_) => None,
        }
    }
}

impl From<alpm::Error> for DbError {
    fn from(e: alpm::Error) -> Self {
        Self::Alpm(e)
    }
}

/// libalpm over the system databases. Not `Sync`: keep it on the thread that opened it.
pub struct AlpmDb {
    handle: Alpm,
}

impl AlpmDb {
    /// Opens `/var/lib/pacman` and registers the repositories `pacman.conf` lists.
    ///
    /// # Errors
    ///
    /// [`DbError`] when libalpm or `pacman-conf` fails.
    pub fn open() -> Result<Self, DbError> {
        let conf = pacmanconf::Config::new().map_err(|e| DbError::Config(e.to_string()))?;
        let handle = Alpm::new("/", "/var/lib/pacman")?;
        for repo in &conf.repos {
            handle.register_syncdb(repo.name.as_str(), SigLevel::USE_DEFAULT)?;
        }
        Ok(Self { handle })
    }

    fn local(&self, name: &str) -> Option<&Package> {
        self.handle.localdb().pkg(name).ok()
    }

    fn sync(&self, name: &str) -> Option<(&str, &Package)> {
        self.handle
            .syncdbs()
            .iter()
            .find_map(|db| db.pkg(name).ok().map(|p| (db.name(), p)))
    }

    fn build(&self, name: &str, with_files: bool) -> Option<PkgInfo> {
        let local = self.local(name);
        let sync = self.sync(name);
        let main = sync.map(|(_, p)| p).or(local)?;
        let mut info = base_info(main, sync.map(|(r, _)| r));
        info.installed = local.is_some();
        if let Some(l) = local {
            info.installed_size = u64::try_from(l.isize()).unwrap_or(0);
            info.install_date = l.install_date();
            info.reason = Some(reason(l.reason()));
            if with_files {
                info.files = l
                    .files()
                    .files()
                    .iter()
                    .take(MAX_FILES)
                    .map(|f| String::from_utf8_lossy(f.name()).into_owned())
                    .collect();
            }
        }
        // A sync package's inverses span every sync database, installed or not; the local
        // package's are the installed set's, which is what removal needs.
        let inverse = local.unwrap_or(main);
        info.required_by = capped(inverse.required_by().iter().map(|s| s.to_string()));
        info.optional_for = capped(inverse.optional_for().iter().map(|s| s.to_string()));
        Some(info)
    }
}

fn reason(r: PackageReason) -> InstallReason {
    match r {
        PackageReason::Explicit => InstallReason::Explicit,
        PackageReason::Depend => InstallReason::Dependency,
    }
}

fn capped(it: impl Iterator<Item = String>) -> Vec<String> {
    it.take(MAX_LIST).collect()
}

fn base_info(p: &Package, repo: Option<&str>) -> PkgInfo {
    PkgInfo {
        name: p.name().to_owned(),
        version: p.version().to_string(),
        description: p.desc().unwrap_or_default().to_owned(),
        url: p.url().map(str::to_owned),
        licenses: capped(p.licenses().iter().map(str::to_owned)),
        repo: repo.map(str::to_owned),
        installed: false,
        download_size: u64::try_from(p.size()).unwrap_or(0),
        installed_size: u64::try_from(p.isize()).unwrap_or(0),
        depends: capped(p.depends().iter().map(|d| d.to_string())),
        optdepends: capped(p.optdepends().iter().map(|d| d.to_string())),
        provides: capped(p.provides().iter().map(|d| d.to_string())),
        required_by: Vec::new(),
        optional_for: Vec::new(),
        files: Vec::new(),
        reason: None,
        build_date: p.build_date(),
        install_date: None,
        packager: p.packager().map(str::to_owned),
    }
}

/// ASCII-case-insensitive substring test without allocating.
fn contains_ci(hay: &str, needle_lc: &str) -> bool {
    let (h, n) = (hay.as_bytes(), needle_lc.as_bytes());
    n.is_empty() || (n.len() <= h.len() && h.windows(n.len()).any(|w| w.eq_ignore_ascii_case(n)))
}

/// How well `p` answers `q` (lowercase; `words` its words): `None` when it does not, else
/// lower is better: exact name, name prefix, name contains, every word in the name, then
/// description or provides.
fn match_rank(p: &Package, q: &str, words: &[&str]) -> Option<u8> {
    let hit = words.iter().all(|w| {
        contains_ci(p.name(), w)
            || p.desc().is_some_and(|d| contains_ci(d, w))
            || p.provides().iter().any(|d| contains_ci(d.name(), w))
    });
    if !hit {
        return None;
    }
    let name = p.name().to_lowercase();
    Some(if name == q {
        0
    } else if name.starts_with(q) {
        1
    } else if name.contains(q) {
        2
    } else if words.iter().all(|w| name.contains(w)) {
        3
    } else {
        4
    })
}

impl PackageDb for AlpmDb {
    fn search(&self, query: &str) -> Vec<PkgInfo> {
        let q = truncate(query, MAX_QUERY_BYTES).to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        if words.is_empty() {
            return Vec::new();
        }
        // Rank before cutting: the best matches may sit in any repository.
        let mut seen: HashSet<&str> = HashSet::new();
        let mut hits: Vec<(u8, &Package, &str)> = Vec::new();
        for db in self.handle.syncdbs() {
            for p in db.pkgs() {
                let Some(rank) = match_rank(p, &q, &words) else {
                    continue;
                };
                if seen.insert(p.name()) {
                    hits.push((rank, p, db.name()));
                }
            }
        }
        hits.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.name().cmp(b.1.name())));
        hits.truncate(MAX_SEARCH_RESULTS);
        hits.into_iter()
            .map(|(_, p, repo)| {
                let mut info = base_info(p, Some(repo));
                info.installed = self.local(p.name()).is_some();
                info
            })
            .collect()
    }

    fn info(&self, name: &str) -> Option<PkgInfo> {
        self.build(name, false)
    }

    fn full_info(&self, name: &str) -> Option<PkgInfo> {
        self.build(name, true)
    }

    fn package_apps(&self) -> Vec<PackageApps> {
        self.handle
            .localdb()
            .pkgs()
            .iter()
            .map(|p| PackageApps {
                name: p.name().to_owned(),
                base: p.base().unwrap_or_else(|| p.name()).to_owned(),
                aliases: p
                    .replaces()
                    .iter()
                    .chain(p.provides().iter())
                    .map(|dep| dep.name().to_owned())
                    .collect(),
                desktops: p
                    .files()
                    .files()
                    .iter()
                    .map(|f| String::from_utf8_lossy(f.name()).into_owned())
                    .filter(|f| is_desktop_file(f))
                    .collect(),
            })
            .collect()
    }

    fn installed(&self) -> Vec<PkgInfo> {
        let mut repo_of: HashMap<&str, &str> = HashMap::new();
        for db in self.handle.syncdbs() {
            for p in db.pkgs() {
                repo_of.entry(p.name()).or_insert_with(|| db.name());
            }
        }
        self.handle
            .localdb()
            .pkgs()
            .iter()
            .map(|p| {
                let mut info = base_info(p, repo_of.get(p.name()).copied());
                info.installed = true;
                info.install_date = p.install_date();
                info.reason = Some(reason(p.reason()));
                info
            })
            .collect()
    }
}

fn truncate(s: &str, max: usize) -> &str {
    let mut end = s.len().min(max);
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

#[cfg(test)]
pub(crate) mod fake {
    use super::{PackageDb, PkgInfo};

    /// An in-memory database for tests; never touches `/var/lib/pacman`.
    #[derive(Default)]
    pub struct FakeDb {
        pub pkgs: Vec<PkgInfo>,
    }

    impl FakeDb {
        pub fn with(pkgs: &[(&str, &str, &str, bool)]) -> Self {
            Self {
                pkgs: pkgs
                    .iter()
                    .map(|(name, repo, desc, installed)| PkgInfo {
                        name: (*name).into(),
                        version: "1.0-1".into(),
                        description: (*desc).into(),
                        repo: Some((*repo).into()),
                        installed: *installed,
                        ..PkgInfo::default()
                    })
                    .collect(),
            }
        }
    }

    impl PackageDb for FakeDb {
        fn search(&self, query: &str) -> Vec<PkgInfo> {
            let q = query.to_lowercase();
            self.pkgs
                .iter()
                .filter(|p| {
                    q.split_whitespace().all(|w| {
                        p.name.to_lowercase().contains(w)
                            || p.description.to_lowercase().contains(w)
                    })
                })
                .cloned()
                .collect()
        }
        fn info(&self, name: &str) -> Option<PkgInfo> {
            self.pkgs.iter().find(|p| p.name == name).cloned()
        }
        fn installed(&self) -> Vec<PkgInfo> {
            self.pkgs.iter().filter(|p| p.installed).cloned().collect()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contains_ci_ignores_ascii_case() {
        assert!(contains_ci("Fast Web Browser", "web"));
        assert!(!contains_ci("abc", "abcd"));
        assert!(contains_ci("abc", ""));
    }

    #[test]
    fn truncate_keeps_char_boundaries() {
        assert_eq!(truncate("\u{e1}\u{e1}\u{e1}", 3), "\u{e1}");
    }

    /// A throwaway pacman root with one sync repository `core` and the `local` packages.
    struct Root(std::path::PathBuf);

    impl Root {
        fn new(sync: &[(String, String)], local: &[(String, String)]) -> Self {
            use std::fs;
            let dir = crate::catalog::test_support::TempDir::new();
            let root = dir.0.clone();
            std::mem::forget(dir);
            let db = root.join("db");
            fs::create_dir_all(db.join("sync")).unwrap();
            fs::create_dir_all(db.join("local")).unwrap();
            fs::write(db.join("local/ALPM_DB_VERSION"), "9\n").unwrap();
            for (name, body) in local {
                let at = db.join("local").join(format!("{name}-1.0-1"));
                fs::create_dir_all(&at).unwrap();
                fs::write(
                    at.join("desc"),
                    format!("%NAME%\n{name}\n\n%VERSION%\n1.0-1\n\n{body}"),
                )
                .unwrap();
            }
            let stage = root.join("stage");
            for (name, body) in sync {
                let at = stage.join(format!("{name}-1.0-1"));
                fs::create_dir_all(&at).unwrap();
                fs::write(
                    at.join("desc"),
                    format!("%NAME%\n{name}\n\n%VERSION%\n1.0-1\n\n{body}"),
                )
                .unwrap();
            }
            let status = std::process::Command::new("tar")
                .arg("czf")
                .arg(db.join("sync/core.db"))
                .arg("-C")
                .arg(&stage)
                .args(sync.iter().map(|(name, _)| format!("{name}-1.0-1")))
                .status()
                .unwrap();
            assert!(status.success());
            Self(root)
        }

        fn open(&self) -> AlpmDb {
            let handle = Alpm::new(
                self.0.to_str().unwrap(),
                self.0.join("db").to_str().unwrap(),
            )
            .unwrap();
            handle.register_syncdb("core", SigLevel::NONE).unwrap();
            AlpmDb { handle }
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn entry(name: &str, body: &str) -> (String, String) {
        (name.to_owned(), body.to_owned())
    }

    #[test]
    fn required_by_counts_installed_dependents_only() {
        let root = Root::new(
            &[
                entry("lib", ""),
                entry("installed-app", "%DEPENDS%\nlib\n"),
                entry("other-app", "%DEPENDS%\nlib\n"),
            ],
            &[entry("lib", ""), entry("installed-app", "%DEPENDS%\nlib\n")],
        );
        let db = root.open();
        let info = db.info("lib").unwrap();
        assert_eq!(info.required_by, vec!["installed-app".to_owned()]);
        assert!(db.info("other-app").unwrap().required_by.is_empty());
    }

    #[test]
    fn search_ranks_before_it_cuts() {
        let mut sync: Vec<_> = (0..MAX_SEARCH_RESULTS + 50)
            .map(|n| entry(&format!("aaa-{n:04}"), "%DESC%\nwritten in go\n"))
            .collect();
        sync.push(entry("go", "%DESC%\nthe language\n"));
        sync.push(entry("go-tools", ""));
        let root = Root::new(&sync, &[]);
        let found = root.open().search("go");
        assert_eq!(found.len(), MAX_SEARCH_RESULTS);
        assert_eq!(found[0].name, "go");
        assert_eq!(found[1].name, "go-tools");
    }

    /// Opens the real system database read-only; run by hand with `--ignored`.
    #[test]
    #[ignore = "reads /var/lib/pacman"]
    fn system_db_answers_for_pacman() {
        let db = AlpmDb::open().unwrap();
        assert!(db.info("pacman").is_some_and(|p| p.installed));
        assert!(!db.search("pacman").is_empty());
    }
}
