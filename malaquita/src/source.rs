//! What the window reads from the machine, behind one trait: the real one (alpm, the
//! catalog files, paru, flatpak, curl) and the scripted one of `MALAQUITA_FAKE=1`.
//! Every method blocks, so the window calls them from a worker.

use celestina_core::CancellationToken;
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    process::Command,
    sync::Arc,
    time::Duration,
};

use celestina_app::mode::Mode;
use malaquita_core::{
    alpm_read::{AlpmDb, PackageDb},
    aur::{self, AurError, AurInfo, AurRow, AurSearch},
    catalog::{Catalog, CatalogSources, FlatpakRef},
    flatpak::{self, Permissions},
    install::{self, HelperState},
    leftovers::{application_dirs, path_commands, store, trash as leftover_trash, Disk, RealDisk},
    run::{
        curl::{self, Fetch},
        RunEvent,
    },
    search::Origin,
};
use malaquita_proto::{Outcome, HELPER_PATH};

use crate::{
    fake,
    history::HistoryRead,
    installed::InstalledData,
    jobs::{installation_of, safe_word, Step},
    leftovers::Software,
    maintenance::MaintenanceRead,
    panel::{run::Control, steps::Runner},
    updates::UpdatesRead,
    worker::Workers,
};

/// The environment variable that selects the scripted source.
pub const VARIABLE: &str = "MALAQUITA_FAKE";

const FLATPAK: &str = "/usr/bin/flatpak";
const CURL: &str = "/usr/bin/curl";
/// Largest screenshot fetched, bytes, and the longest the fetch takes, seconds.
const SCREENSHOT_BYTES: u64 = 8 * 1024 * 1024;
const SCREENSHOT_SECS: u32 = 20;

/// What the window shares with every worker it starts.
#[derive(Clone)]
pub struct Env {
    pub source: Arc<dyn Source>,
    pub workers: Workers,
    /// Calisto, for `AppImage` programs.
    pub calisto: Arc<dyn calisto_client::Source>,
}

/// The catalog the window searches, loaded once on a worker.
#[derive(Debug, Default)]
pub struct Library {
    pub catalog: Catalog,
}

impl Library {
    /// The catalog entry with this application id (or its merge key).
    pub fn entry(&self, id: &str) -> Option<&malaquita_core::catalog::AppEntry> {
        let key = malaquita_core::catalog::index::app_key(id);
        self.catalog
            .apps()
            .iter()
            .find(|entry| entry.id == id || entry.key == key)
    }
}

/// What a Flatpak reference adds to its card: sizes and the permissions it asks for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FlatpakFacts {
    /// Bytes, decimal multiples as Flatpak prints them.
    pub download: Option<u64>,
    pub installed: Option<u64>,
    pub permissions: Option<Permissions>,
}

/// What the person asked a card's button for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OperateKind {
    Install,
    Remove,
    Update,
}

/// One install, removal or update of one origin of one application or package; the
/// bottom panel of the later chunk runs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Operate {
    pub kind: OperateKind,
    /// The application id, or the package name.
    pub id: String,
    pub name: String,
    pub origin: Origin,
    /// `id` names a package, not an application of the catalog: a package row or technical
    /// card, which must not resolve to a homonymous application's packages.
    pub package: bool,
}

/// The machine, as the window reads it.
pub trait Source: Send + Sync {
    /// Parses the catalog files (cached by their modification times).
    fn load(&self) -> Library;
    /// A fresh read-only handle on the package databases.
    ///
    /// # Errors
    /// Why it could not be opened, for the log.
    fn db(&self) -> Result<Box<dyn PackageDb>, String>;
    /// Whether `paru` is there; without it the AUR is hidden.
    fn aur_available(&self) -> bool;
    /// # Errors
    /// [`AurError`].
    fn aur_search(&self, query: &str) -> Result<Vec<AurRow>, AurError>;
    fn aur_info(&self, name: &str) -> Option<AurInfo>;
    fn flatpak_facts(&self, reference: &FlatpakRef) -> FlatpakFacts;
    /// The installed Flatpak applications as `(application id, installation)`.
    fn flatpak_installed(&self) -> HashSet<(String, String)>;
    /// A screenshot's local file, fetched on demand and cached; `None` offline.
    fn screenshot(&self, url: &str) -> Option<PathBuf>;
    /// What the Instalados page lists.
    ///
    /// # Errors
    /// Why the package databases did not open, for the log.
    fn installed(&self) -> Result<InstalledData, String>;
    /// The pending updates, and the Arch news since the last upgrade.
    fn updates(&self) -> UpdatesRead;
    /// The last transactions of `pacman.log` and of `flatpak history`.
    fn history(&self) -> HistoryRead;
    /// The six cleanup rows with their sizes computed.
    fn maintenance(&self) -> MaintenanceRead;
    /// Whether the packaged helper can be trusted.
    fn helper_state(&self) -> HelperState;
    /// Runs one step of a job to its end; the events go to `sink`, never a `Result`.
    fn run_step(&self, step: &Step, control: &Control, sink: &mut dyn FnMut(RunEvent)) -> Outcome;
    /// Opens an `https` address in the browser.
    ///
    /// # Errors
    /// Why it could not start, for the log.
    fn open_url(&self, url: &str) -> Result<(), String>;
    /// Opens Calisto's review of `pkgbase` in Barita.
    ///
    /// # Errors
    /// Why `barita` could not start, for the log.
    fn open_review(&self, pkgbase: &str) -> Result<(), String>;
    /// The terminal update the machine can always run: `kitty -e sudo pacman -Syu`.
    ///
    /// # Errors
    /// Why it could not start, for the log.
    fn terminal_update(&self) -> Result<(), String>;
    /// Opens Barita on an application's Flatpak permissions.
    ///
    /// # Errors
    /// Why `barita` could not start, for the log.
    fn open_in_barita(&self, app_id: &str) -> Result<(), String>;

    /// The installed packages and Flatpak apps with their desktop entries.
    fn software(&self) -> Software;
    /// The text of `pacman.log`'s tail.
    fn removed_log(&self) -> String;
    fn home(&self) -> PathBuf;
    /// The programs `PATH` resolves to.
    fn commands(&self) -> Vec<PathBuf>;
    /// The folders of desktop entries this session's environment names.
    fn desktop_dirs(&self) -> Vec<PathBuf>;
    fn disk(&self) -> Arc<dyn Disk + Send + Sync>;
    /// Moves one folder to the Trash.
    ///
    /// # Errors
    /// What the Trash answered.
    fn trash(&self, path: &Path, token: &CancellationToken)
        -> Result<leftover_trash::Sent, String>;
    /// Takes a moved folder back.
    ///
    /// # Errors
    /// Why it could not.
    fn restore(&self, info: &Path) -> Result<(), String>;
    /// The kept inventory and pending withdrawals.
    fn kept(&self) -> store::State;
    /// Changes the kept state as one step.
    fn keep(&self, change: &dyn Fn(&mut store::State));

    /// Opens Barita's permissions of the isolation profile `profile`.
    ///
    /// # Errors
    /// Why Barita did not start.
    fn open_profile(&self, profile: &str) -> Result<(), String>;
}

/// How much of `pacman.log` is read for removed packages.
const REMOVED_LOG_TAIL: u64 = 16 * 1024 * 1024;

fn state_file() -> Option<PathBuf> {
    celestina_core::xdg::state_home().map(|dir| dir.join("malaquita/leftovers.json"))
}

/// The source `mode` asks for.
pub fn source_of(mode: Mode) -> Arc<dyn Source> {
    match mode {
        Mode::Real => Arc::new(System::new()),
        Mode::Fake => Arc::new(fake::Scripted::new().animated()),
    }
}

/// The real machine.
pub struct System {
    aur: AurSearch,
    cache: Option<PathBuf>,
    runner: Runner,
}

impl System {
    pub fn new() -> System {
        System {
            aur: AurSearch::from_path(),
            cache: celestina_core::xdg::cache_home().map(|dir| dir.join("malaquita")),
            runner: Runner::system(),
        }
    }
}

impl Default for System {
    fn default() -> Self {
        System::new()
    }
}

/// `Download: 85.4 MB` and `Installed: 270.3 MB` of `flatpak remote-info`.
fn parse_remote_sizes(text: &str) -> (Option<u64>, Option<u64>) {
    let size_of = |label: &str| {
        text.lines()
            .find_map(|line| line.trim_start().strip_prefix(label))
            .and_then(flatpak::parse_size)
    };
    (size_of("Download:"), size_of("Installed:"))
}

impl Source for System {
    fn load(&self) -> Library {
        let cache = self
            .cache
            .clone()
            .unwrap_or_else(|| std::env::temp_dir().join("malaquita"));
        Library {
            catalog: Catalog::load(&CatalogSources::system(), &cache),
        }
    }

    fn db(&self) -> Result<Box<dyn PackageDb>, String> {
        AlpmDb::open()
            .map(|db| Box::new(db) as Box<dyn PackageDb>)
            .map_err(|error| error.to_string())
    }

    fn aur_available(&self) -> bool {
        self.aur.available()
    }

    fn aur_search(&self, query: &str) -> Result<Vec<AurRow>, AurError> {
        self.aur.search(query)
    }

    fn aur_info(&self, name: &str) -> Option<AurInfo> {
        self.aur
            .info(&[name])
            .ok()
            .and_then(|infos| infos.into_iter().find(|info| info.name == name))
    }

    fn flatpak_facts(&self, reference: &FlatpakRef) -> FlatpakFacts {
        let Some(installation) = installation_of(&reference.installation) else {
            return FlatpakFacts::default();
        };
        if !safe_word(&reference.remote) || !safe_word(&reference.reference) {
            return FlatpakFacts::default();
        }
        let base = vec![
            "remote-info".to_owned(),
            installation.flag(),
            reference.remote.clone(),
            reference.reference.clone(),
        ];
        let program = Path::new(FLATPAK);
        let (download, installed) = aur::run_bounded(program, &base)
            .map(|text| parse_remote_sizes(&text))
            .unwrap_or_default();
        let mut with_metadata = base;
        with_metadata.push("--show-metadata".to_owned());
        let permissions = aur::run_bounded(program, &with_metadata)
            .ok()
            .map(|text| flatpak::parse_permissions(&text));
        FlatpakFacts {
            download,
            installed,
            permissions,
        }
    }

    fn flatpak_installed(&self) -> HashSet<(String, String)> {
        crate::exec::which("flatpak")
            .and_then(|flatpak| {
                crate::exec::capture(
                    &flatpak,
                    &["list", "--app", "--columns=application,installation"],
                    Duration::from_secs(20),
                    1 << 20,
                )
                .ok()
            })
            .map(|got| flatpak::parse_installed_pairs(&got.stdout))
            .unwrap_or_default()
            .into_iter()
            .collect()
    }

    fn screenshot(&self, url: &str) -> Option<PathBuf> {
        let dir = self.cache.as_ref()?.join("screenshots");
        curl::fetch(
            Path::new(CURL),
            &Fetch {
                url,
                dest_dir: &dir,
                max_bytes: SCREENSHOT_BYTES,
                max_secs: SCREENSHOT_SECS,
            },
        )
        .ok()
    }

    fn installed(&self) -> Result<InstalledData, String> {
        crate::installed::read_system()
    }

    fn updates(&self) -> UpdatesRead {
        crate::updates::read_system(self.cache.as_deref())
    }

    fn history(&self) -> HistoryRead {
        crate::history::read_system()
    }

    fn maintenance(&self) -> MaintenanceRead {
        crate::maintenance::read_system()
    }

    fn helper_state(&self) -> HelperState {
        install::check(Path::new(HELPER_PATH))
    }

    fn run_step(&self, step: &Step, control: &Control, sink: &mut dyn FnMut(RunEvent)) -> Outcome {
        self.runner.run(step, control, sink)
    }

    fn software(&self) -> Software {
        crate::leftovers::real::software()
    }

    fn removed_log(&self) -> String {
        crate::exec::read_tail(Path::new("/var/log/pacman.log"), REMOVED_LOG_TAIL)
            .unwrap_or_default()
    }

    fn home(&self) -> PathBuf {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .unwrap_or_default()
    }

    fn commands(&self) -> Vec<PathBuf> {
        std::env::var_os("PATH")
            .map(|path| path_commands(&path))
            .unwrap_or_default()
    }

    fn disk(&self) -> Arc<dyn Disk + Send + Sync> {
        Arc::new(RealDisk)
    }

    fn desktop_dirs(&self) -> Vec<PathBuf> {
        application_dirs(
            &self.home(),
            std::env::var_os("XDG_DATA_HOME").as_deref(),
            std::env::var_os("XDG_DATA_DIRS").as_deref(),
        )
    }

    fn trash(
        &self,
        path: &Path,
        token: &CancellationToken,
    ) -> Result<leftover_trash::Sent, String> {
        leftover_trash::to_trash(path, token)
    }

    fn restore(&self, info: &Path) -> Result<(), String> {
        leftover_trash::restore(info)
    }

    fn kept(&self) -> store::State {
        state_file()
            .map(|path| store::load(&path))
            .unwrap_or_default()
    }

    fn keep(&self, change: &dyn Fn(&mut store::State)) {
        let Some(path) = state_file() else {
            return;
        };
        if let Err(error) = store::update(&path, change) {
            eprintln!("malaquita: the leftover state was not saved: {error}");
        }
    }

    fn open_url(&self, url: &str) -> Result<(), String> {
        if !url.starts_with("https://") || url.chars().any(char::is_whitespace) {
            return Err(format!("not an https address: {url:?}"));
        }
        launch(Command::new("xdg-open").arg(url))
    }

    fn open_review(&self, pkgbase: &str) -> Result<(), String> {
        if !valid_pkgbase(pkgbase) {
            return Err(format!("not a package base: {pkgbase:?}"));
        }
        launch(Command::new("barita").args(["--page", "aur", "--pkg", pkgbase]))
    }

    fn terminal_update(&self) -> Result<(), String> {
        launch(Command::new("setsid").args(["-f", "kitty", "-e", "sudo", "pacman", "-Syu"]))
    }

    fn open_in_barita(&self, _app_id: &str) -> Result<(), String> {
        launch(Command::new("barita").args(PERMISSIONS_ARGV))
    }

    fn open_profile(&self, profile: &str) -> Result<(), String> {
        launch(Command::new("barita").args(profile_argv(profile)))
    }
}

/// Barita's Permissions page on an isolation profile.
pub fn profile_argv(profile: &str) -> [String; 4] {
    [
        "--page".to_owned(),
        "permisos".to_owned(),
        "--app".to_owned(),
        format!("calisto:{profile}"),
    ]
}

/// Barita's Permissions page. Its `--app` opens only the Conexiones page, so the application is
/// not named: a Flatpak id is not a connection key.
const PERMISSIONS_ARGV: [&str; 2] = ["--page", "permissions"];

/// Whether `base` can be an Arch package base, by the rule Barita's `--pkg` applies.
fn valid_pkgbase(base: &str) -> bool {
    !base.is_empty()
        && base.len() <= 255
        && !base.starts_with(['-', '.'])
        && base
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'@' | b'.' | b'_' | b'+' | b'-'))
}

/// Starts `command` and reaps it on a thread, so no zombie is left per click.
fn launch(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let mut child = command
        .spawn()
        .map_err(|error| format!("{name}: {error}"))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_bases_follow_barita_rule() {
        for ok in ["notepad++", "foo@bar", "a_b.c-d", "Foo"] {
            assert!(valid_pkgbase(ok), "{ok}");
        }
        for bad in ["", "-x", ".x", "a/b", "a b", "--pkg"] {
            assert!(!valid_pkgbase(bad), "{bad}");
        }
    }

    /// Barita's `args.rs`: `--page` takes a slug (`permissions`) or `aur`, and `--app` only
    /// goes with the Conexiones page.
    #[test]
    fn permissions_argv_is_one_barita_accepts() {
        assert_eq!(PERMISSIONS_ARGV, ["--page", "permissions"]);
    }

    #[test]
    fn remote_info_sizes_are_read() {
        let text = "Ref: app/org.x.X/x86_64/stable\n  Download: 85.4 MB\n Installed: 270.3 MB\n";
        assert_eq!(
            parse_remote_sizes(text),
            (Some(85_400_000), Some(270_300_000))
        );
        assert_eq!(parse_remote_sizes("nothing"), (None, None));
    }

    #[test]
    fn unsafe_flatpak_words_are_refused() {
        assert!(safe_word("app/org.mozilla.firefox/x86_64/stable"));
        assert!(!safe_word("--user"));
        assert!(!safe_word(""));
        assert!(!safe_word("a b"));
        assert!(!safe_word("a;b"));
    }
}
