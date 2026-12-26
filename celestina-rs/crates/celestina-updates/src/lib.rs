//! The pending package updates and when to look for them (CEL-I-043, design
//! `docs/superpowers/specs/2026-12-04-celestina-third-wave-design.md`,
//! "CEL-I-043").
//!
//! `checkupdates` (repositories) and `paru -Qua` (AUR) print `name old -> new`
//! lines; `flatpak remote-ls --updates` and `flatpak list` print tab-separated
//! rows (CEL-I-053). This module reads that text into a bounded list, maps
//! each tool's exit status to what it means, merges the answers into a [`Snapshot`]
//! that keeps the last good list when a check fails, and decides when the next
//! check is due. It is pure: it spawns nothing and reads no clock; time
//! arrives as arguments.

use std::collections::HashMap;
use std::time::Duration;

use celestina_core::text::bounded;

/// The most packages one list keeps; the rest are dropped.
pub const MAX_PACKAGES: usize = 2000;
/// The longest a name or a version is kept, in UTF-16 code units.
const FIELD_LIMIT: usize = 64;
/// Name suffixes of AUR packages built from a moving VCS head; they always
/// look outdated, so they are not counted. Official packages are not filtered.
const VCS_SUFFIXES: [&str; 6] = ["-git", "-svn", "-hg", "-bzr", "-cvs", "-darcs"];
/// The new version `paru` prints for a VCS package.
const LATEST_COMMIT: &str = "latest-commit";

/// The first check, counted from the start of the shell.
pub const FIRST: Duration = Duration::from_secs(120);
/// The time between two checks.
pub const PERIOD: Duration = Duration::from_secs(6 * 60 * 60);
/// A last check older than this is refreshed when the list is opened.
pub const STALE: Duration = Duration::from_secs(60 * 60);
/// How long a change of the pacman database must stay quiet before a check.
pub const DEBOUNCE: Duration = Duration::from_secs(10);
/// The longest one tool may run before it is killed.
pub const RUN_BOUND: Duration = Duration::from_secs(120);
/// How long after a resume the check waits, so the network is back before
/// `checkupdates` runs.
pub const RESUME_GRACE: Duration = Duration::from_secs(30);
/// The time to the next check after one that failed.
pub const RETRY_AFTER: Duration = Duration::from_secs(15 * 60);
/// How much more the wall clock must have advanced than the monotonic clock
/// to count as a resume from suspend.
pub const RESUME_GAP: Duration = Duration::from_secs(60);

/// Where a pending update comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// A repository package (`checkupdates`).
    Repo,
    /// An AUR package (`paru -Qua`).
    Aur,
    /// A Flatpak application or runtime (`flatpak remote-ls --updates`).
    Flatpak,
}

/// One pending update.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Package {
    /// The package name, bounded.
    pub name: String,
    /// The installed version, bounded.
    pub from: String,
    /// The available version, bounded.
    pub to: String,
    /// Where it comes from.
    pub origin: Origin,
}

/// Reads `name old -> new` lines into packages.
///
/// Blank lines, lines of any other shape and lines ending `[ignored]` are
/// skipped, as are AUR VCS packages (an [`Origin::Aur`] name ending in one of
/// `-git`, `-svn`, `-hg`, `-bzr`, `-cvs`, `-darcs`, or a new version of
/// `latest-commit`); official packages are never filtered by name.
/// At most [`MAX_PACKAGES`] are kept and each field is bounded to 64 units.
#[must_use]
pub fn parse_list(text: &str, origin: Origin) -> Vec<Package> {
    text.lines()
        .filter_map(|line| parse_line(line, origin))
        .take(MAX_PACKAGES)
        .collect()
}

fn parse_line(line: &str, origin: Origin) -> Option<Package> {
    let line = line.trim();
    if line.ends_with("[ignored]") {
        return None;
    }
    let mut words = line.split_whitespace();
    let (name, from, arrow, to) = (words.next()?, words.next()?, words.next()?, words.next()?);
    if arrow != "->" || words.next().is_some() {
        return None;
    }
    if origin == Origin::Aur
        && (to == LATEST_COMMIT || VCS_SUFFIXES.iter().any(|suffix| name.ends_with(suffix)))
    {
        return None;
    }
    Some(Package {
        name: bounded(name, FIELD_LIMIT),
        from: bounded(from, FIELD_LIMIT),
        to: bounded(to, FIELD_LIMIT),
        origin,
    })
}

/// Reads the Flatpak rows into packages (CEL-I-053).
///
/// `updates_text` is `flatpak remote-ls --updates
/// --columns=application,arch,branch,version,name`, `installed_text` is
/// `flatpak list --columns=application,arch,branch,version`; both are tab
/// separated, one row per line. Rows with an empty application are skipped,
/// as are `*.Locale` and `*.Debug` ids (they follow their parent in
/// `flatpak update`). The installed row with the same (application, arch,
/// branch) gives `from` (empty when there is none or it has no version).
/// `name` is the name column, else the application id; `to` is the version,
/// else the branch. At most [`MAX_PACKAGES`] are kept and each field is
/// bounded to 64 units.
#[must_use]
pub fn parse_flatpak(updates_text: &str, installed_text: &str) -> Vec<Package> {
    let installed: HashMap<(&str, &str, &str), &str> = installed_text
        .lines()
        .filter_map(|line| {
            let mut cols = line.split('\t').map(str::trim);
            let (app, arch, branch) = (cols.next()?, cols.next()?, cols.next()?);
            Some(((app, arch, branch), cols.next().unwrap_or("")))
        })
        .collect();
    updates_text
        .lines()
        .filter_map(|line| {
            let mut cols = line.split('\t').map(str::trim);
            let app = cols.next().filter(|app| !app.is_empty())?;
            if app.ends_with(".Locale") || app.ends_with(".Debug") {
                return None;
            }
            let arch = cols.next().unwrap_or("");
            let branch = cols.next().unwrap_or("");
            let version = cols.next().unwrap_or("");
            let name = cols.next().filter(|name| !name.is_empty()).unwrap_or(app);
            let to = if version.is_empty() { branch } else { version };
            let from = installed.get(&(app, arch, branch)).copied().unwrap_or("");
            Some(Package {
                name: bounded(name, FIELD_LIMIT),
                from: bounded(from, FIELD_LIMIT),
                to: bounded(to, FIELD_LIMIT),
                origin: Origin::Flatpak,
            })
        })
        .take(MAX_PACKAGES)
        .collect()
}

/// What one tool's run means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing is pending.
    None,
    /// Updates are pending; the tool's output, still to be parsed.
    List(String),
    /// The run failed or was cut short.
    Failed,
}

/// Maps a `checkupdates` run: exit `0` is a list, `2` is none, anything else,
/// including a signal or a timeout (`None`), is a failure.
#[must_use]
pub fn checkupdates_outcome(exit: Option<i32>, stdout: &str) -> Outcome {
    match exit {
        Some(0) => Outcome::List(stdout.to_owned()),
        Some(2) => Outcome::None,
        _ => Outcome::Failed,
    }
}

/// Maps a `paru -Qua` run: exit `0` is a list; `1` with empty output is none
/// (assumed to mirror pacman; never recorded) unless stderr has a line that
/// starts with `error` (paru's failures under `LC_ALL=C`), so a warning alone
/// never turns every check into a failure; anything else is a failure.
#[must_use]
pub fn paru_outcome(exit: Option<i32>, stdout: &str, stderr: &str) -> Outcome {
    let failed = stderr
        .lines()
        .any(|line| line.trim_start().starts_with("error"));
    match exit {
        Some(0) => Outcome::List(stdout.to_owned()),
        Some(1) if stdout.trim().is_empty() && !failed => Outcome::None,
        _ => Outcome::Failed,
    }
}

/// Maps a `flatpak remote-ls --updates` run: exit `0` is a list, or none when
/// the output is empty; anything else, including a signal or a timeout
/// (`None`), is a failure.
#[must_use]
pub fn flatpak_outcome(exit: Option<i32>, stdout: &str) -> Outcome {
    match exit {
        Some(0) if stdout.trim().is_empty() => Outcome::None,
        Some(0) => Outcome::List(stdout.to_owned()),
        _ => Outcome::Failed,
    }
}

/// How many updates each origin has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Split {
    /// Repository packages.
    pub repo: usize,
    /// AUR packages.
    pub aur: usize,
    /// Flatpak applications and runtimes.
    pub flatpak: usize,
}

/// The pending updates as last known, and when that was.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// The pending updates, repositories first.
    pub packages: Vec<Package>,
    /// Unix seconds of the last check that succeeded.
    pub checked_at_unix: Option<u64>,
    /// Unix seconds of the last check that failed.
    pub failed_at_unix: Option<u64>,
}

impl Snapshot {
    /// How many updates are pending.
    #[must_use]
    pub fn count(&self) -> usize {
        self.packages.len()
    }

    /// The pending updates by origin.
    #[must_use]
    pub fn split(&self) -> Split {
        let of = |origin| {
            self.packages
                .iter()
                .filter(|package| package.origin == origin)
                .count()
        };
        Split {
            repo: of(Origin::Repo),
            aur: of(Origin::Aur),
            flatpak: of(Origin::Flatpak),
        }
    }

    /// Whether the last check failed: a failure newer than the last success.
    #[must_use]
    pub fn has_error(&self) -> bool {
        match (self.failed_at_unix, self.checked_at_unix) {
            (Some(failed), Some(checked)) => failed > checked,
            (Some(_), None) => true,
            (None, _) => false,
        }
    }

    /// Joins the tools' outcomes at `now` (Unix seconds) onto `last`.
    ///
    /// All fine: the new list and `checked_at`. The repositories or the AUR
    /// failed: `last`'s list and `checked_at` are kept and `failed_at` is
    /// set. Flatpak alone failed (a remote of its own may be down while the
    /// system answers): the new system list with `last`'s Flatpak packages,
    /// and no failure, so one remote never freezes the rest. `aur: None` means
    /// there is no `paru`, `flatpak: None` no `flatpak`: the rest count
    /// alone. `flatpak_installed` is the output of `flatpak list` (empty when
    /// it was not run or failed: the old versions are then empty). The total
    /// stays within [`MAX_PACKAGES`].
    #[must_use]
    pub fn merged(
        repo: Outcome,
        aur: Option<Outcome>,
        flatpak: Option<Outcome>,
        flatpak_installed: &str,
        now: u64,
        last: &Snapshot,
    ) -> Snapshot {
        let mut packages = Vec::new();
        for (outcome, origin) in [
            (Some(repo), Origin::Repo),
            (aur, Origin::Aur),
            (flatpak, Origin::Flatpak),
        ] {
            match outcome {
                Some(Outcome::List(text)) if origin == Origin::Flatpak => {
                    packages.extend(parse_flatpak(&text, flatpak_installed));
                }
                Some(Outcome::List(text)) => packages.extend(parse_list(&text, origin)),
                Some(Outcome::Failed) if origin == Origin::Flatpak => packages.extend(
                    last.packages
                        .iter()
                        .filter(|package| package.origin == Origin::Flatpak)
                        .cloned(),
                ),
                Some(Outcome::Failed) => {
                    return Snapshot {
                        failed_at_unix: Some(now),
                        ..last.clone()
                    };
                }
                Some(Outcome::None) | None => {}
            }
        }
        packages.truncate(MAX_PACKAGES);
        Snapshot {
            packages,
            checked_at_unix: Some(now),
            failed_at_unix: last.failed_at_unix,
        }
    }
}

/// What asks for a check besides the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The machine woke from suspend: check at once.
    Resumed,
    /// The pacman database changed: check once it has been quiet for [`DEBOUNCE`].
    PacmanChanged,
    /// The list was opened: check at once if the last check is older than [`STALE`].
    ListOpened,
    /// A person asked to try again: check at once.
    Retry,
}

/// When the next check is due. Times are monotonic offsets from any fixed
/// origin the caller keeps; the schedule never reads a clock.
///
/// State: `periodic` is the clock's next check; `immediate` and `pacman_at`
/// are checks a trigger asked for; `running` blocks any start; `last_done` is
/// when a check last finished, success or failure. The next check is due at
/// the earliest of the three times. `last_failed` is whether the last
/// finished check failed: it is tried again after [`RETRY_AFTER`] and a list
/// opened meanwhile checks at once.
#[derive(Debug, Clone)]
pub struct Schedule {
    periodic: Duration,
    immediate: Option<Duration>,
    pacman_at: Option<Duration>,
    running: bool,
    last_done: Option<Duration>,
    last_failed: bool,
}

impl Schedule {
    /// A schedule for a shell started at `started`: the first check is
    /// [`FIRST`] later.
    #[must_use]
    pub fn new(started: Duration) -> Schedule {
        Schedule {
            periodic: started.saturating_add(FIRST),
            immediate: None,
            pacman_at: None,
            running: false,
            last_done: None,
            last_failed: false,
        }
    }

    /// Records a trigger at `now`. `Retry` makes a check due at once;
    /// `Resumed` makes one due [`RESUME_GRACE`] later, for the network to
    /// return; `PacmanChanged` makes one due [`DEBOUNCE`] after the latest such
    /// trigger; `ListOpened` does so only when no check has finished in the
    /// last [`STALE`] or the last check failed. A trigger arriving while a check runs is kept and acts
    /// once it ends, except `ListOpened`, which is dropped.
    pub fn on(&mut self, trigger: Trigger, now: Duration) {
        match trigger {
            Trigger::Retry => self.ask(now),
            Trigger::Resumed => self.ask(now.saturating_add(RESUME_GRACE)),
            Trigger::PacmanChanged => self.pacman_at = Some(now.saturating_add(DEBOUNCE)),
            Trigger::ListOpened => {
                let stale = self.last_failed
                    || self
                        .last_done
                        .is_none_or(|done| now.saturating_sub(done) > STALE);
                if stale && !self.running {
                    self.ask(now);
                }
            }
        }
    }

    /// Asks for a check at `at`, unless one is asked for sooner.
    fn ask(&mut self, at: Duration) {
        self.immediate = Some(self.immediate.map_or(at, |asked| asked.min(at)));
    }

    fn due_at(&self) -> Duration {
        [Some(self.periodic), self.immediate, self.pacman_at]
            .into_iter()
            .flatten()
            .min()
            .unwrap_or(self.periodic)
    }

    /// Whether a check must start now. True once per due check: it marks the
    /// check as running, clears the triggers it answers and moves the clock's
    /// next check a [`PERIOD`] on, until [`Schedule::finished`] says it ended.
    pub fn due(&mut self, now: Duration) -> bool {
        if self.running || now < self.due_at() {
            return false;
        }
        self.running = true;
        self.immediate = None;
        self.pacman_at = None;
        self.periodic = now.saturating_add(PERIOD);
        true
    }

    /// Marks the running check as ended at `now`; `ok` is whether it
    /// succeeded. The next clock check is a [`PERIOD`] later, or
    /// [`RETRY_AFTER`] after a failure.
    pub fn finished(&mut self, now: Duration, ok: bool) {
        self.running = false;
        self.last_done = Some(now);
        self.last_failed = !ok;
        self.periodic = now.saturating_add(if ok { PERIOD } else { RETRY_AFTER });
    }

    /// How long to wait from `now` before asking [`Schedule::due`] again;
    /// zero when overdue. While a check runs, [`RUN_BOUND`].
    #[must_use]
    pub fn next_wake(&self, now: Duration) -> Duration {
        if self.running {
            return RUN_BOUND;
        }
        self.due_at().saturating_sub(now)
    }
}

/// Whether the machine was suspended: the monotonic clock stops during
/// suspend and the wall clock does not, so a wall clock that gained
/// [`RESUME_GAP`] or more on the monotonic one means a resume.
#[must_use]
pub fn resumed(mono_elapsed: Duration, wall_elapsed: Duration) -> bool {
    wall_elapsed >= mono_elapsed.saturating_add(RESUME_GAP)
}

/// Whole minutes from `then` to `now` (Unix seconds), rounded down; zero if
/// `then` is in the future.
#[must_use]
pub fn age_minutes(now: u64, then: u64) -> u64 {
    now.saturating_sub(then) / 60
}

#[cfg(test)]
mod tests {
    use super::*;

    const PARU: &str = include_str!("../tests/fixtures/updates/paru-qua.txt");
    // Synthetic: no real with-updates `checkupdates` output was recorded.
    const SOME: &str = include_str!("../tests/fixtures/updates/checkupdates-some.txt");
    // Hand-written in the tool's real format and column order (the host's one
    // recorded row, 2026-12-05, was Bottles); not recorded output.
    const FLATPAK_UPDATES: &str = include_str!("../tests/fixtures/updates/flatpak-remote-ls.txt");
    const FLATPAK_LIST: &str = include_str!("../tests/fixtures/updates/flatpak-list.txt");

    const fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn pkg(name: &str, origin: Origin) -> Package {
        Package {
            name: name.into(),
            from: "1".into(),
            to: "2".into(),
            origin,
        }
    }

    #[test]
    fn checkupdates_none_is_exit_two() {
        assert_eq!(checkupdates_outcome(Some(2), ""), Outcome::None);
    }

    #[test]
    fn exit_codes_map_to_outcomes() {
        assert_eq!(
            checkupdates_outcome(Some(0), "a 1 -> 2\n"),
            Outcome::List("a 1 -> 2\n".into())
        );
        assert_eq!(checkupdates_outcome(Some(1), ""), Outcome::Failed);
        assert_eq!(checkupdates_outcome(Some(3), ""), Outcome::Failed);
        assert_eq!(checkupdates_outcome(None, ""), Outcome::Failed);
        assert_eq!(
            paru_outcome(Some(0), "a 1 -> 2", ""),
            Outcome::List("a 1 -> 2".into())
        );
        // Not recorded on a real host: assumed to mirror pacman.
        assert_eq!(paru_outcome(Some(1), "", ""), Outcome::None);
        assert_eq!(paru_outcome(Some(1), "boom", ""), Outcome::Failed);
        // An AUR failure that only spoke on stderr is not "nothing pending".
        assert_eq!(
            paru_outcome(Some(1), "", "error: no route"),
            Outcome::Failed
        );
        assert_eq!(
            paru_outcome(Some(1), "", "warning: foo: package not found in the AUR"),
            Outcome::None,
            "a warning alone is no failure"
        );
        assert_eq!(paru_outcome(Some(2), "", ""), Outcome::Failed);
        assert_eq!(paru_outcome(None, "", ""), Outcome::Failed);
    }

    #[test]
    fn parse_paru_sample_keeps_only_the_real_update() {
        let list = parse_list(PARU, Origin::Aur);
        assert_eq!(
            list,
            vec![Package {
                name: "decent-sampler-bin".into(),
                from: "1.43.2-1".into(),
                to: "1.46.0-1".into(),
                origin: Origin::Aur,
            }]
        );
    }

    #[test]
    fn vcs_suffixes_and_latest_commit_are_dropped() {
        let text = "a-git 1 -> 2\nb-svn 1 -> 2\nc-hg 1 -> 2\nd-bzr 1 -> 2\ne-cvs 1 -> 2\n\
                    f-darcs 1 -> 2\ng 1 -> latest-commit\nkeep 1 -> 2\n";
        let names: Vec<String> = parse_list(text, Origin::Aur)
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(names, vec!["keep".to_owned()]);
    }

    #[test]
    fn official_git_package_is_kept() {
        let list = parse_list("libgit-git 1 -> 2\nkeep 1 -> 2\n", Origin::Repo);
        let names: Vec<&str> = list.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["libgit-git", "keep"]);
    }

    #[test]
    fn epochs_are_kept() {
        let list = parse_list(SOME, Origin::Repo);
        let emacs = list.iter().find(|p| p.name == "emacs");
        assert_eq!(emacs.map(|p| p.from.as_str()), Some("1:24.2.7-1"));
        assert_eq!(emacs.map(|p| p.to.as_str()), Some("1:24.3.1-1"));
        // Blank line and `[ignored]` line are gone.
        assert_eq!(list.len(), 3);
    }

    #[test]
    fn odd_lines_are_skipped() {
        let text =
            "\n   \nno arrow 1 2\nx 1 -> 2 [ignored]\nx 1 -> 2 extra\nx 1 => 2\nonly\nok 1 -> 2\n";
        let list = parse_list(text, Origin::Repo);
        assert_eq!(list, vec![pkg_with("ok", "1", "2")]);
    }

    fn pkg_with(name: &str, from: &str, to: &str) -> Package {
        Package {
            name: name.into(),
            from: from.into(),
            to: to.into(),
            origin: Origin::Repo,
        }
    }

    #[test]
    fn a_huge_list_is_bounded() {
        let text: String = (0..3000).map(|i| format!("p{i} 1 -> 2\n")).collect();
        assert_eq!(parse_list(&text, Origin::Repo).len(), MAX_PACKAGES);
        let long = "n".repeat(500);
        let one = parse_list(&format!("{long} {long} -> {long}\n"), Origin::Repo);
        assert_eq!(one[0].name.len(), 64);
        assert_eq!(one[0].from.len(), 64);
        assert_eq!(one[0].to.len(), 64);
    }

    #[test]
    fn merged_keeps_the_last_list_on_failure() {
        let last = Snapshot {
            packages: vec![pkg("old", Origin::Repo)],
            checked_at_unix: Some(100),
            failed_at_unix: None,
        };
        for (repo, aur) in [
            (Outcome::Failed, Some(Outcome::None)),
            (Outcome::None, Some(Outcome::Failed)),
            (Outcome::Failed, None),
        ] {
            let got = Snapshot::merged(repo, aur, None, "", 200, &last);
            assert_eq!(got.packages, last.packages);
            assert_eq!(got.checked_at_unix, Some(100));
            assert_eq!(got.failed_at_unix, Some(200));
            assert!(got.has_error());
        }
        let ok = Snapshot::merged(Outcome::None, Some(Outcome::None), None, "", 300, &last);
        assert!(ok.packages.is_empty());
        assert_eq!(ok.checked_at_unix, Some(300));
        assert!(!ok.has_error());
        // A later success clears an older failure.
        let failed = Snapshot::merged(Outcome::Failed, None, None, "", 200, &last);
        let healed = Snapshot::merged(Outcome::None, None, None, "", 400, &failed);
        assert!(!healed.has_error());
    }

    #[test]
    fn merged_without_paru_counts_the_repos_alone() {
        let got = Snapshot::merged(
            Outcome::List("a 1 -> 2\nb 1 -> 2\n".into()),
            None,
            None,
            "",
            50,
            &Snapshot::default(),
        );
        assert_eq!(got.count(), 2);
        assert_eq!(
            got.split(),
            Split {
                repo: 2,
                aur: 0,
                flatpak: 0
            }
        );
        assert_eq!(got.checked_at_unix, Some(50));
    }

    #[test]
    fn split_counts_repo_and_aur() {
        let got = Snapshot::merged(
            Outcome::List("a 1 -> 2\nb 1 -> 2\n".into()),
            Some(Outcome::List(PARU.into())),
            None,
            "",
            50,
            &Snapshot::default(),
        );
        assert_eq!(got.count(), 3);
        assert_eq!(
            got.split(),
            Split {
                repo: 2,
                aur: 1,
                flatpak: 0
            }
        );
    }

    fn flatpak_pkg(name: &str, from: &str, to: &str) -> Package {
        Package {
            name: name.into(),
            from: from.into(),
            to: to.into(),
            origin: Origin::Flatpak,
        }
    }

    #[test]
    fn flatpak_sample_drops_locale_and_debug_and_joins_installed() {
        let got = parse_flatpak(FLATPAK_UPDATES, FLATPAK_LIST);
        assert_eq!(
            got,
            vec![
                flatpak_pkg("Botellas", "67.6", "67.7"),
                // No name column: the application id. Same version: kept,
                // the view says it is a new revision.
                flatpak_pkg("org.example.Nameless", "1.0", "1.0"),
                // No version: the branch; not installed: no old version.
                flatpak_pkg("org.freedesktop.Platform.GL.default", "", "23.08"),
            ]
        );
    }

    #[test]
    fn flatpak_join_needs_the_same_arch_and_branch() {
        let updates = "a.b\tx86_64\tstable\t2\tAB\n";
        let other_branch = "a.b\tx86_64\tbeta\t1\n";
        let other_arch = "a.b\taarch64\tstable\t1\n";
        let same = "a.b\tx86_64\tstable\t1\n";
        assert_eq!(parse_flatpak(updates, other_branch)[0].from, "");
        assert_eq!(parse_flatpak(updates, other_arch)[0].from, "");
        assert_eq!(parse_flatpak(updates, same)[0].from, "1");
        assert_eq!(parse_flatpak(updates, "")[0].from, "");
    }

    #[test]
    fn flatpak_odd_rows_are_skipped_or_defaulted() {
        let text = "\n\t\t\t\t\n  \nonly.app\n";
        let got = parse_flatpak(text, "");
        assert_eq!(got, vec![flatpak_pkg("only.app", "", "")]);
    }

    #[test]
    fn flatpak_list_is_bounded() {
        let text: String = (0..3000)
            .map(|i| format!("app.n{i}\tx86_64\tstable\t2\tN{i}\n"))
            .collect();
        assert_eq!(parse_flatpak(&text, "").len(), MAX_PACKAGES);
        let long = "n".repeat(500);
        let one = parse_flatpak(&format!("{long}\tx\tb\t{long}\t{long}\n"), "");
        assert_eq!(one[0].name.len(), 64);
        assert_eq!(one[0].to.len(), 64);
        let both = Snapshot::merged(
            Outcome::List(
                (0..MAX_PACKAGES)
                    .map(|i| format!("p{i} 1 -> 2\n"))
                    .collect(),
            ),
            None,
            Some(Outcome::List("a.b\tx\ts\t2\tAB\n".into())),
            "",
            1,
            &Snapshot::default(),
        );
        assert_eq!(both.count(), MAX_PACKAGES);
    }

    #[test]
    fn flatpak_exit_codes_map_to_outcomes() {
        assert_eq!(flatpak_outcome(Some(0), ""), Outcome::None);
        assert_eq!(flatpak_outcome(Some(0), " \n"), Outcome::None);
        assert_eq!(
            flatpak_outcome(Some(0), "a\tb\n"),
            Outcome::List("a\tb\n".into())
        );
        assert_eq!(flatpak_outcome(Some(1), "a\n"), Outcome::Failed);
        assert_eq!(flatpak_outcome(None, ""), Outcome::Failed);
    }

    #[test]
    fn merged_counts_the_three_origins() {
        let got = Snapshot::merged(
            Outcome::List("a 1 -> 2\n".into()),
            Some(Outcome::List(PARU.into())),
            Some(Outcome::List(FLATPAK_UPDATES.into())),
            FLATPAK_LIST,
            50,
            &Snapshot::default(),
        );
        assert_eq!(
            got.split(),
            Split {
                repo: 1,
                aur: 1,
                flatpak: 3
            }
        );
        assert_eq!(got.count(), 5);
        assert_eq!(got.packages[0].origin, Origin::Repo);
        assert_eq!(got.packages[4].origin, Origin::Flatpak);
    }

    #[test]
    fn a_failed_flatpak_keeps_its_last_packages_and_the_new_system_list() {
        let last = Snapshot {
            packages: vec![pkg("stale", Origin::Repo), flatpak_pkg("old", "1", "2")],
            checked_at_unix: Some(100),
            failed_at_unix: None,
        };
        let got = Snapshot::merged(
            Outcome::List("a 1 -> 2\n".into()),
            None,
            Some(Outcome::Failed),
            "",
            200,
            &last,
        );
        assert_eq!(got.packages.len(), 2);
        assert_eq!(got.packages[0].name, "a");
        assert_eq!(got.packages[1], flatpak_pkg("old", "1", "2"));
        assert_eq!(got.checked_at_unix, Some(200));
        assert!(!got.has_error());
        // No flatpak at all is no failure and no Flatpak count.
        let none = Snapshot::merged(Outcome::None, None, None, "", 300, &last);
        assert!(none.packages.is_empty());
        assert!(!none.has_error());
    }

    #[test]
    fn first_check_is_two_minutes_after_start() {
        let mut sch = Schedule::new(s(10));
        assert!(!sch.due(s(129)));
        assert_eq!(sch.next_wake(s(100)), s(30));
        assert!(sch.due(s(130)));
        assert!(!sch.due(s(131)));
    }

    #[test]
    fn then_every_six_hours() {
        let mut sch = Schedule::new(s(0));
        assert!(sch.due(s(120)));
        sch.finished(s(130), true);
        assert!(!sch.due(s(130) + PERIOD - s(1)));
        assert_eq!(sch.next_wake(s(130)), PERIOD);
        assert!(sch.due(s(130) + PERIOD));
    }

    #[test]
    fn resume_is_due_at_once() {
        let mut sch = Schedule::new(s(0));
        assert!(sch.due(s(120)));
        sch.finished(s(121), true);
        sch.on(Trigger::Resumed, s(500));
        // Not at once: the network needs [`RESUME_GRACE`] to come back.
        assert!(!sch.due(s(500)));
        assert_eq!(sch.next_wake(s(500)), RESUME_GRACE);
        assert!(!sch.due(s(500) + RESUME_GRACE - s(1)));
        assert!(sch.due(s(500) + RESUME_GRACE));
        sch.finished(s(501) + RESUME_GRACE, true);
        sch.on(Trigger::Retry, s(600));
        assert!(sch.due(s(600)));
    }

    #[test]
    fn a_retry_during_the_resume_grace_runs_at_once() {
        let mut sch = Schedule::new(s(0));
        assert!(sch.due(s(120)));
        sch.finished(s(121), true);
        sch.on(Trigger::Resumed, s(500));
        sch.on(Trigger::Retry, s(505));
        assert!(sch.due(s(505)));
    }

    #[test]
    fn a_failed_check_is_tried_again_in_fifteen_minutes() {
        let mut sch = Schedule::new(s(0));
        assert!(sch.due(s(120)));
        sch.finished(s(130), false);
        assert_eq!(sch.next_wake(s(130)), RETRY_AFTER);
        assert!(!sch.due(s(130) + RETRY_AFTER - s(1)));
        assert!(sch.due(s(130) + RETRY_AFTER));
        // A success goes back to the period.
        sch.finished(s(2000), true);
        assert_eq!(sch.next_wake(s(2000)), PERIOD);
    }

    #[test]
    fn opening_the_list_after_a_failure_checks_at_once() {
        let mut sch = Schedule::new(s(0));
        assert!(sch.due(s(120)));
        sch.finished(s(130), false);
        sch.on(Trigger::ListOpened, s(140));
        assert!(sch.due(s(140)));
        // After a success the hour of staleness holds again.
        sch.finished(s(150), true);
        sch.on(Trigger::ListOpened, s(160));
        assert!(!sch.due(s(160)));
    }

    #[test]
    fn pacman_change_waits_the_debounce() {
        let mut sch = Schedule::new(s(0));
        assert!(sch.due(s(120)));
        sch.finished(s(121), true);
        sch.on(Trigger::PacmanChanged, s(1000));
        assert!(!sch.due(s(1009)));
        // A second change restarts the wait.
        sch.on(Trigger::PacmanChanged, s(1005));
        assert!(!sch.due(s(1014)));
        assert!(sch.due(s(1015)));
    }

    #[test]
    fn list_opened_checks_only_when_stale() {
        let mut sch = Schedule::new(s(0));
        assert!(sch.due(s(120)));
        sch.finished(s(130), true);
        sch.on(Trigger::ListOpened, s(130) + STALE);
        assert!(!sch.due(s(130) + STALE));
        sch.on(Trigger::ListOpened, s(130) + STALE + s(1));
        assert!(sch.due(s(130) + STALE + s(1)));
    }

    #[test]
    fn no_second_check_while_one_runs() {
        let mut sch = Schedule::new(s(0));
        assert!(sch.due(s(120)));
        sch.on(Trigger::Resumed, s(130));
        sch.on(Trigger::Retry, s(131));
        sch.on(Trigger::ListOpened, s(132));
        assert!(!sch.due(s(133)));
        assert!(!sch.due(s(120) + PERIOD + PERIOD));
        sch.finished(s(140), true);
        assert!(sch.due(s(140)));
    }

    #[test]
    fn resume_is_detected_by_the_clock_gap() {
        assert!(!resumed(s(30), s(30)));
        assert!(!resumed(s(30), s(89)));
        assert!(resumed(s(30), s(90)));
        assert!(!resumed(s(90), s(30)));
        assert_eq!(age_minutes(1000, 0), 16);
        assert_eq!(age_minutes(10, 100), 0);
    }
}
