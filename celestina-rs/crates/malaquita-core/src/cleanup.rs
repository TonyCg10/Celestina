//! Maintenance rows: what each cleanup would free (pacman and paru caches,
//! orphans, unused Flatpak runtimes, journal, `~/.cache`) and the removal of
//! the user-owned ones. The filesystem sits behind [`Fs`] so tests use a fake.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use malaquita_proto::cache::{plan_remove, CacheFile};

use crate::flatpak::Ref;

/// Package versions the pacman cache keeps per package.
pub const KEEP_VERSIONS: usize = 2;
/// The journal row is off below this size (200 MiB).
pub const JOURNAL_MIN_BYTES: u64 = 200 * 1024 * 1024;
/// Most `~/.cache` directories listed, largest first.
const MAX_USER_DIRS: usize = 500;
/// Most directory entries one `read_dir` or one size walk visits.
const MAX_ENTRIES: usize = 200_000;
const MAX_DEPTH: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: PathBuf,
    pub is_dir: bool,
    /// Bytes of a file; 0 for a directory (see [`Fs::tree_size`]).
    pub size: u64,
}

/// The filesystem reads and removals cleanup needs.
pub trait Fs {
    /// Direct children, links not followed.
    fn read_dir(&self, dir: &Path) -> io::Result<Vec<Entry>>;
    /// Bytes under `path`, links not followed; 0 when unreadable.
    fn tree_size(&self, path: &Path) -> u64;
    /// Removes a file, a link, or a directory with its contents.
    fn remove_tree(&self, path: &Path) -> io::Result<()>;
}

/// The real filesystem.
#[derive(Debug, Clone, Copy, Default)]
pub struct RealFs;

impl Fs for RealFs {
    fn read_dir(&self, dir: &Path) -> io::Result<Vec<Entry>> {
        let mut out = Vec::new();
        for entry in std::fs::read_dir(dir)?.take(MAX_ENTRIES) {
            let Ok(entry) = entry else { continue };
            let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
                continue;
            };
            out.push(Entry {
                path: entry.path(),
                is_dir: meta.is_dir(),
                size: if meta.is_dir() { 0 } else { meta.len() },
            });
        }
        Ok(out)
    }

    fn tree_size(&self, path: &Path) -> u64 {
        let mut total: u64 = 0;
        let mut visited = 0;
        let mut stack = vec![(path.to_path_buf(), 0_usize)];
        while let Some((current, depth)) = stack.pop() {
            let Ok(meta) = std::fs::symlink_metadata(&current) else {
                continue;
            };
            if !meta.is_dir() {
                total = total.saturating_add(meta.len());
                continue;
            }
            if depth >= MAX_DEPTH {
                continue;
            }
            let Ok(children) = std::fs::read_dir(&current) else {
                continue;
            };
            for child in children.flatten() {
                visited += 1;
                if visited > MAX_ENTRIES {
                    return total;
                }
                stack.push((child.path(), depth + 1));
            }
        }
        total
    }

    fn remove_tree(&self, path: &Path) -> io::Result<()> {
        if std::fs::symlink_metadata(path)?.is_dir() {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowId {
    PacmanCache,
    ParuCache,
    Orphans,
    FlatpakRuntimes,
    Journal,
    UserCache,
}

impl RowId {
    /// Whether the window removes this row's items itself, as the user.
    #[must_use]
    pub fn is_user_owned(self) -> bool {
        matches!(self, Self::ParuCache | Self::UserCache)
    }
}

/// Why a row cannot be chosen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Disabled {
    /// Journal: under [`JOURNAL_MIN_BYTES`], nothing worth vacuuming.
    BelowThreshold,
    /// The size or the list could not be worked out.
    CouldNotCompute,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanItem {
    /// A file, directory or package name.
    pub label: String,
    /// Set for items the window deletes itself.
    pub path: Option<PathBuf>,
    pub size: u64,
    /// `~/.cache` directories only: the installed package or app it looks like.
    pub owner: Option<String>,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CleanRow {
    pub id: RowId,
    pub size: u64,
    pub items: Vec<CleanItem>,
    pub selected: bool,
    pub disabled: Option<Disabled>,
    /// The directory user-owned items must sit directly in.
    pub root: Option<PathBuf>,
}

impl CleanRow {
    /// What a run would remove: the row's items when it is chosen, except
    /// `~/.cache`, where only the directories chosen one by one count.
    #[must_use]
    pub fn chosen(&self) -> Vec<&CleanItem> {
        if self.disabled.is_some() {
            return Vec::new();
        }
        match self.id {
            RowId::UserCache => self.items.iter().filter(|i| i.selected).collect(),
            _ if self.selected => self.items.iter().collect(),
            _ => Vec::new(),
        }
    }

    #[must_use]
    pub fn chosen_size(&self) -> u64 {
        match self.id {
            RowId::Journal if self.selected && self.disabled.is_none() => self.size,
            _ => self.chosen().iter().map(|i| i.size).sum(),
        }
    }
}

/// What the caller read from the system (commands it ran, paths it resolved).
pub struct Inputs<'a> {
    pub pacman_cache: &'a Path,
    pub paru_clone: &'a Path,
    pub user_cache: &'a Path,
    /// Installed package names and Flatpak ids.
    pub installed: &'a HashSet<String>,
    /// `pacman -Qdtq` names with the size each frees.
    pub orphans: &'a [(String, u64)],
    /// The dry run's refs with sizes; `None`: it could not be worked out.
    pub unused_runtimes: Option<&'a [(Ref, u64)]>,
    /// `journalctl --disk-usage`, in bytes.
    pub journal_bytes: Option<u64>,
}

/// The six rows of Mantenimiento, sizes computed.
#[must_use]
pub fn size_rows(fs: &dyn Fs, inputs: &Inputs<'_>) -> Vec<CleanRow> {
    vec![
        pacman_cache(fs, inputs.pacman_cache),
        paru_cache(fs, inputs.paru_clone, inputs.installed),
        orphans(inputs.orphans),
        runtimes(inputs.unused_runtimes),
        journal(inputs.journal_bytes),
        user_cache(fs, inputs.user_cache, inputs.installed),
    ]
}

fn row(id: RowId, items: Vec<CleanItem>, default_on: bool, root: Option<PathBuf>) -> CleanRow {
    let size = items.iter().map(|i| i.size).sum();
    CleanRow {
        id,
        size,
        selected: default_on && size > 0,
        items,
        disabled: None,
        root,
    }
}

fn pacman_cache(fs: &dyn Fs, dir: &Path) -> CleanRow {
    let files: Vec<CacheFile> = fs
        .read_dir(dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| !e.is_dir)
        .filter_map(|e| CacheFile::classify(e.path, e.size))
        .collect();
    let mut items: Vec<CleanItem> = plan_remove(&files, KEEP_VERSIONS)
        .into_iter()
        .map(|f| CleanItem {
            label: file_name(&f.path),
            path: None,
            size: f.size,
            owner: None,
            selected: true,
        })
        .collect();
    items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.label.cmp(&b.label)));
    row(RowId::PacmanCache, items, true, None)
}

fn paru_cache(fs: &dyn Fs, clone_dir: &Path, installed: &HashSet<String>) -> CleanRow {
    let mut items: Vec<CleanItem> = fs
        .read_dir(clone_dir)
        .unwrap_or_default()
        .into_iter()
        .filter(|e| e.is_dir)
        .filter(|e| !installed.contains(&file_name(&e.path)))
        .map(|e| CleanItem {
            label: file_name(&e.path),
            size: fs.tree_size(&e.path),
            path: Some(e.path),
            owner: None,
            selected: true,
        })
        .collect();
    items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.label.cmp(&b.label)));
    row(RowId::ParuCache, items, true, Some(clone_dir.to_path_buf()))
}

fn orphans(orphans: &[(String, u64)]) -> CleanRow {
    let items = orphans
        .iter()
        .map(|(name, size)| CleanItem {
            label: name.clone(),
            path: None,
            size: *size,
            owner: None,
            selected: true,
        })
        .collect();
    row(RowId::Orphans, items, true, None)
}

fn runtimes(unused: Option<&[(Ref, u64)]>) -> CleanRow {
    let Some(unused) = unused else {
        let mut row = row(RowId::FlatpakRuntimes, Vec::new(), false, None);
        row.disabled = Some(Disabled::CouldNotCompute);
        return row;
    };
    let items = unused
        .iter()
        .map(|(r, size)| CleanItem {
            label: format!("{} {}", r.id, r.branch),
            path: None,
            size: *size,
            owner: None,
            selected: true,
        })
        .collect();
    row(RowId::FlatpakRuntimes, items, true, None)
}

fn journal(bytes: Option<u64>) -> CleanRow {
    let size = bytes.unwrap_or(0);
    let disabled = match bytes {
        None => Some(Disabled::CouldNotCompute),
        Some(b) if b < JOURNAL_MIN_BYTES => Some(Disabled::BelowThreshold),
        Some(_) => None,
    };
    CleanRow {
        id: RowId::Journal,
        size,
        items: Vec::new(),
        selected: false,
        disabled,
        root: None,
    }
}

fn user_cache(fs: &dyn Fs, dir: &Path, installed: &HashSet<String>) -> CleanRow {
    let lowered: Vec<String> = installed.iter().map(|n| n.to_lowercase()).collect();
    let mut items: Vec<CleanItem> = fs
        .read_dir(dir)
        .unwrap_or_default()
        .into_iter()
        // paru's clones have their own row.
        .filter(|e| e.is_dir && file_name(&e.path) != "paru")
        .map(|e| {
            let label = file_name(&e.path);
            CleanItem {
                owner: guess_owner(&label, installed, &lowered),
                size: fs.tree_size(&e.path),
                label,
                path: Some(e.path),
                selected: false,
            }
        })
        .collect();
    items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.label.cmp(&b.label)));
    items.truncate(MAX_USER_DIRS);
    row(RowId::UserCache, items, false, Some(dir.to_path_buf()))
}

/// The installed package or Flatpak id a cache directory is named after.
fn guess_owner(dir: &str, installed: &HashSet<String>, lowered: &[String]) -> Option<String> {
    if installed.contains(dir) {
        return Some(dir.to_owned());
    }
    let wanted = dir.to_lowercase();
    lowered
        .iter()
        .find(|name| {
            **name == wanted
                || (name.contains('.') && name.rsplit('.').next() == Some(wanted.as_str()))
        })
        .and_then(|name| {
            installed
                .iter()
                .find(|orig| orig.to_lowercase() == *name)
                .cloned()
        })
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// `Archived and active journals take up 45.2M in the file system.` into
/// bytes (binary units, as journalctl prints them).
#[must_use]
pub fn parse_journal_usage(text: &str) -> Option<u64> {
    let after = text.split("take up ").nth(1)?;
    let token = after.split_whitespace().next()?;
    let (number, unit) = token.split_at(token.find(|c: char| c.is_ascii_alphabetic())?);
    let multiplier: u64 = match unit {
        "B" => 1,
        "K" => 1 << 10,
        "M" => 1 << 20,
        "G" => 1 << 30,
        "T" => 1 << 40,
        _ => return None,
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    let whole: u64 = whole.parse().ok()?;
    let digits = fraction.get(..fraction.len().min(3))?;
    let scale = 10_u64.pow(u32::try_from(digits.len()).ok()?);
    let fraction: u64 = if digits.is_empty() {
        0
    } else {
        digits.parse().ok()?
    };
    whole
        .checked_mul(multiplier)?
        .checked_add(fraction.checked_mul(multiplier)? / scale)
}

/// The outcome of removing user-owned items.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct RemoveReport {
    pub freed: u64,
    /// Items not removed, with why. Nothing outside a row's root is touched.
    pub failed: Vec<(PathBuf, String)>,
}

/// Deletes the chosen items of the user-owned rows (paru clones and `~/.cache`
/// directories). Permanent. An item is only removed when it sits directly in
/// its row's root; anything else is refused and reported.
pub fn remove_user_rows(fs: &dyn Fs, rows: &[CleanRow]) -> RemoveReport {
    let mut report = RemoveReport::default();
    for row in rows.iter().filter(|r| r.id.is_user_owned()) {
        let Some(root) = row.root.as_deref() else {
            continue;
        };
        for item in row.chosen() {
            let Some(path) = item.path.as_deref() else {
                continue;
            };
            if let Err(why) = check_inside(root, path) {
                report.failed.push((path.to_path_buf(), why.to_owned()));
                continue;
            }
            match fs.remove_tree(path) {
                Ok(()) => report.freed = report.freed.saturating_add(item.size),
                Err(e) => report.failed.push((path.to_path_buf(), e.to_string())),
            }
        }
    }
    report
}

fn check_inside(root: &Path, path: &Path) -> Result<(), &'static str> {
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or("no file name")?;
    if name == "." || name == ".." || path.parent() != Some(root) {
        return Err("outside the cleanup root");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// A tree of `path -> size` files; directories exist by prefix.
    #[derive(Default)]
    struct FakeFs {
        files: RefCell<BTreeMap<PathBuf, u64>>,
    }

    impl FakeFs {
        fn with(files: &[(&str, u64)]) -> Self {
            let fs = Self::default();
            for (path, size) in files {
                fs.files.borrow_mut().insert(PathBuf::from(path), *size);
            }
            fs
        }
    }

    impl Fs for FakeFs {
        fn read_dir(&self, dir: &Path) -> io::Result<Vec<Entry>> {
            let files = self.files.borrow();
            let mut out: BTreeMap<PathBuf, Entry> = BTreeMap::new();
            for (path, size) in files.iter() {
                let Ok(rest) = path.strip_prefix(dir) else {
                    continue;
                };
                let mut parts = rest.components();
                let Some(first) = parts.next() else { continue };
                let child = dir.join(first);
                let is_dir = parts.next().is_some();
                out.entry(child.clone()).or_insert(Entry {
                    path: child,
                    is_dir,
                    size: if is_dir { 0 } else { *size },
                });
            }
            Ok(out.into_values().collect())
        }

        fn tree_size(&self, path: &Path) -> u64 {
            self.files
                .borrow()
                .iter()
                .filter(|(p, _)| p.starts_with(path))
                .map(|(_, s)| *s)
                .sum()
        }

        fn remove_tree(&self, path: &Path) -> io::Result<()> {
            self.files.borrow_mut().retain(|p, _| !p.starts_with(path));
            Ok(())
        }
    }

    fn installed(names: &[&str]) -> HashSet<String> {
        names.iter().map(|n| (*n).to_owned()).collect()
    }

    fn rows(fs: &FakeFs, installed: &HashSet<String>, journal: Option<u64>) -> Vec<CleanRow> {
        size_rows(
            fs,
            &Inputs {
                pacman_cache: Path::new("/c/pkg"),
                paru_clone: Path::new("/h/.cache/paru/clone"),
                user_cache: Path::new("/h/.cache"),
                installed,
                orphans: &[
                    ("docbook-xml".into(), 4_000_000),
                    ("xorg-xmodmap".into(), 90_000),
                ],
                unused_runtimes: Some(&[(
                    Ref {
                        id: "org.gnome.Platform".into(),
                        branch: "49".into(),
                    },
                    700_000_000,
                )]),
                journal_bytes: journal,
            },
        )
    }

    fn find(rows: &[CleanRow], id: RowId) -> &CleanRow {
        rows.iter().find(|r| r.id == id).expect("row present")
    }

    #[test]
    fn pacman_cache_row_counts_what_the_rule_removes() {
        let fs = FakeFs::with(&[
            ("/c/pkg/foo-1.0-1-x86_64.pkg.tar.zst", 100),
            ("/c/pkg/foo-1.1-1-x86_64.pkg.tar.zst", 100),
            ("/c/pkg/foo-1.2-1-x86_64.pkg.tar.zst", 100),
            ("/c/pkg/download-abc", 7),
            ("/c/pkg/notes.txt", 999),
        ]);
        let all = rows(&fs, &installed(&[]), None);
        let row = find(&all, RowId::PacmanCache);
        assert_eq!(row.size, 107);
        assert_eq!(row.items.len(), 2);
        assert!(row.selected);
        assert_eq!(all.len(), 6);
    }

    #[test]
    fn paru_cache_row_lists_only_packages_no_longer_installed() {
        let fs = FakeFs::with(&[
            ("/h/.cache/paru/clone/gone/PKGBUILD", 1000),
            ("/h/.cache/paru/clone/gone/src/a", 5000),
            ("/h/.cache/paru/clone/kept/PKGBUILD", 1000),
        ]);
        let all = rows(&fs, &installed(&["kept"]), None);
        let row = find(&all, RowId::ParuCache);
        assert_eq!(row.items.len(), 1);
        assert_eq!(row.items[0].label, "gone");
        assert_eq!(row.size, 6000);
        assert!(row.selected);
    }

    #[test]
    fn orphans_and_runtimes_carry_sizes_and_default_on() {
        let all = rows(&FakeFs::default(), &installed(&[]), None);
        let orphans = find(&all, RowId::Orphans);
        assert_eq!(orphans.size, 4_090_000);
        assert!(orphans.selected);
        let runtimes = find(&all, RowId::FlatpakRuntimes);
        assert_eq!(runtimes.size, 700_000_000);
        assert!(runtimes.selected);
        assert_eq!(runtimes.items[0].label, "org.gnome.Platform 49");
    }

    #[test]
    fn runtimes_row_is_off_when_the_dry_run_failed() {
        let all = size_rows(
            &FakeFs::default(),
            &Inputs {
                pacman_cache: Path::new("/c"),
                paru_clone: Path::new("/p"),
                user_cache: Path::new("/u"),
                installed: &installed(&[]),
                orphans: &[],
                unused_runtimes: None,
                journal_bytes: None,
            },
        );
        let row = find(&all, RowId::FlatpakRuntimes);
        assert_eq!(row.disabled, Some(Disabled::CouldNotCompute));
        assert!(!row.selected);
        assert!(row.chosen().is_empty());
    }

    #[test]
    fn journal_row_disabled_under_200mb() {
        let fs = FakeFs::default();
        let small = rows(
            &fs,
            &installed(&[]),
            parse_journal_usage("Archived and active journals take up 45.2M in the file system."),
        );
        let row = find(&small, RowId::Journal);
        assert_eq!(row.disabled, Some(Disabled::BelowThreshold));
        assert!(!row.selected);
        assert_eq!(row.chosen_size(), 0);
        let big = rows(
            &fs,
            &installed(&[]),
            parse_journal_usage("Archived and active journals take up 1.5G in the file system."),
        );
        let row = find(&big, RowId::Journal);
        assert_eq!(row.disabled, None);
        assert_eq!(row.size, 1_610_612_736);
        assert!(!row.selected, "journal is off by default");
        assert_eq!(
            find(&rows(&fs, &installed(&[]), None), RowId::Journal).disabled,
            Some(Disabled::CouldNotCompute)
        );
        assert_eq!(parse_journal_usage("nothing"), None);
        assert_eq!(parse_journal_usage("take up 12 in the"), None);
    }

    #[test]
    fn user_cache_rows_default_off() {
        let fs = FakeFs::with(&[
            ("/h/.cache/mozilla/a", 3000),
            ("/h/.cache/org.gnome.Loupe/b", 10),
            ("/h/.cache/paru/clone/x/y", 50),
            ("/h/.cache/loose-file", 99),
        ]);
        let all = rows(&fs, &installed(&["org.gnome.Loupe"]), None);
        let row = find(&all, RowId::UserCache);
        assert_eq!(row.items.len(), 2, "paru and plain files are not listed");
        assert!(row.items.iter().all(|i| !i.selected));
        assert!(!row.selected);
        assert!(row.chosen().is_empty());
        assert_eq!(row.items[0].label, "mozilla");
        assert_eq!(row.items[1].owner.as_deref(), Some("org.gnome.Loupe"));
    }

    #[test]
    fn owner_matches_the_last_segment_of_an_app_id() {
        let ids = installed(&["org.gnome.Loupe", "bash"]);
        let lowered: Vec<String> = ids.iter().map(|n| n.to_lowercase()).collect();
        assert_eq!(
            guess_owner("loupe", &ids, &lowered).as_deref(),
            Some("org.gnome.Loupe")
        );
        assert_eq!(guess_owner("bash", &ids, &lowered).as_deref(), Some("bash"));
        assert_eq!(guess_owner("zen", &ids, &lowered), None);
    }

    #[test]
    fn removing_user_rows_deletes_only_chosen_items_and_only_user_rows() {
        let fs = FakeFs::with(&[
            ("/h/.cache/mozilla/a", 3000),
            ("/h/.cache/zen/b", 10),
            ("/h/.cache/paru/clone/gone/PKGBUILD", 100),
            ("/c/pkg/foo-1.0-1-x86_64.pkg.tar.zst", 5),
        ]);
        let mut all = rows(&fs, &installed(&[]), None);
        for row in &mut all {
            if row.id == RowId::UserCache {
                row.items[0].selected = true;
            }
        }
        let report = remove_user_rows(&fs, &all);
        assert!(report.failed.is_empty(), "{:?}", report.failed);
        assert_eq!(report.freed, 3000 + 100);
        let left: Vec<String> = fs
            .files
            .borrow()
            .keys()
            .map(|p| p.display().to_string())
            .collect();
        assert_eq!(
            left,
            ["/c/pkg/foo-1.0-1-x86_64.pkg.tar.zst", "/h/.cache/zen/b"]
        );
    }

    #[test]
    fn removal_refuses_paths_outside_the_row_root() {
        let fs = FakeFs::with(&[("/etc/passwd", 1), ("/h/.cache/a/b", 1)]);
        let evil = |path: &str| CleanRow {
            id: RowId::UserCache,
            size: 1,
            items: vec![CleanItem {
                label: "x".into(),
                path: Some(PathBuf::from(path)),
                size: 1,
                owner: None,
                selected: true,
            }],
            selected: false,
            disabled: None,
            root: Some(PathBuf::from("/h/.cache")),
        };
        for path in ["/etc/passwd", "/h/.cache", "/h/.cache/a/b", "/h/.cache/.."] {
            let report = remove_user_rows(&fs, &[evil(path)]);
            assert_eq!(report.failed.len(), 1, "{path}");
            assert_eq!(report.freed, 0);
        }
        assert_eq!(fs.files.borrow().len(), 2);
    }

    #[test]
    fn real_fs_sizes_and_removes_without_following_links() {
        let base = std::env::temp_dir().join(format!("malaquita-cleanup-{}", std::process::id()));
        let outside = base.join("outside");
        let root = base.join("cache");
        std::fs::create_dir_all(outside.as_path()).expect("mkdir");
        std::fs::create_dir_all(root.join("app/inner")).expect("mkdir");
        std::fs::write(outside.join("keep"), b"keep me").expect("write");
        std::fs::write(root.join("app/inner/f"), vec![0_u8; 1234]).expect("write");
        std::os::unix::fs::symlink(&outside, root.join("app/link")).expect("symlink");
        let fs = RealFs;
        let entries = fs.read_dir(&root).expect("read_dir");
        assert_eq!(entries.len(), 1);
        assert!(entries[0].is_dir);
        let size = fs.tree_size(&root.join("app"));
        assert!((1234..1234 + 4096).contains(&size), "{size}");
        fs.remove_tree(&root.join("app")).expect("remove");
        assert!(outside.join("keep").exists());
        assert!(!root.join("app").exists());
        std::fs::remove_dir_all(&base).expect("cleanup");
    }
}
