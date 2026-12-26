//! `ajustes.toml` (the General page's choices), the default-browser calls and the age of the engine package. Blocking calls: workers only.

use std::{
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

use berilo_core::omnibox::{Engine, DEFAULT_ENGINE, ENGINES};
use serde::{Deserialize, Serialize};

pub const FILE: &str = "ajustes.toml";
const MAX_FILE_BYTES: u64 = 16 * 1024;
const XDG_SETTINGS: &str = "/usr/bin/xdg-settings";
const XDG_TIMEOUT: Duration = Duration::from_secs(5);
const PACMAN_LOCAL: &str = "/var/lib/pacman/local";
const MAX_DESC_BYTES: u64 = 64 * 1024;
const MAX_PACMAN_ENTRIES: usize = 20_000;
/// The engine package older than this many days gets the notice (threat model 4.3).
pub const STALE_DAYS: u64 = 42;
const WEEK_SECS: u64 = 7 * 24 * 3600;

/// How long a tab idles before it sleeps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SleepAfter {
    #[serde(rename = "15m")]
    Min15,
    #[default]
    #[serde(rename = "1h")]
    Hour1,
    #[serde(rename = "4h")]
    Hours4,
    #[serde(rename = "never")]
    Never,
}

impl SleepAfter {
    pub const ALL: [SleepAfter; 4] = [Self::Min15, Self::Hour1, Self::Hours4, Self::Never];

    /// The profile's `sleep_minutes`; 0 turns the timer off.
    pub fn minutes(self) -> u32 {
        match self {
            Self::Min15 => 15,
            Self::Hour1 => 60,
            Self::Hours4 => 240,
            Self::Never => 0,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DownloadsTo {
    #[default]
    #[serde(rename = "descargas")]
    Folder,
    #[serde(rename = "preguntar")]
    Ask,
}

/// Who resolves names: a provider over HTTPS, or the system.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dns {
    #[default]
    #[serde(rename = "cloudflare")]
    Cloudflare,
    #[serde(rename = "quad9")]
    Quad9,
    #[serde(rename = "mullvad")]
    Mullvad,
    #[serde(rename = "sistema")]
    System,
}

impl Dns {
    pub const ALL: [Dns; 4] = [Self::Cloudflare, Self::Quad9, Self::Mullvad, Self::System];
}

/// What the General page keeps.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Settings {
    /// The keyword of the engine bare words search with (`berilo_core::omnibox::ENGINES`).
    pub engine: String,
    pub sleep: SleepAfter,
    pub downloads: DownloadsTo,
    pub dns: Dns,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            engine: DEFAULT_ENGINE.keyword.to_owned(),
            sleep: SleepAfter::default(),
            downloads: DownloadsTo::default(),
            dns: Dns::default(),
        }
    }
}

impl Settings {
    /// The engine named by `engine`; the default one when it names none.
    pub fn engine(&self) -> Engine {
        ENGINES
            .iter()
            .find(|e| e.keyword == self.engine)
            .copied()
            .unwrap_or(DEFAULT_ENGINE)
    }
}

pub fn path(data: &Path) -> PathBuf {
    data.join(FILE)
}

/// Reads the file; a missing, oversized or damaged one gives the defaults.
pub fn load(data: &Path) -> Settings {
    let Ok(file) = std::fs::File::open(path(data)) else {
        return Settings::default();
    };
    let mut text = String::new();
    if file
        .take(MAX_FILE_BYTES + 1)
        .read_to_string(&mut text)
        .is_err()
        || text.len() as u64 > MAX_FILE_BYTES
    {
        return Settings::default();
    }
    toml::from_str(&text).unwrap_or_default()
}

/// Writes a 0600 temp file beside the file, syncs it and renames it over.
pub fn save(data: &Path, settings: &Settings) -> std::io::Result<()> {
    let text = toml::to_string(settings).map_err(std::io::Error::other)?;
    berilo_core::store::write_private(&path(data), text.as_bytes())
}

/// The whole command line of `xdg-settings` for reading or setting the
/// default browser to the desktop entry `entry`.
pub fn default_browser_argv(set: bool, entry: &'static str) -> Vec<&'static str> {
    if set {
        vec![XDG_SETTINGS, "set", "default-web-browser", entry]
    } else {
        vec![XDG_SETTINGS, "get", "default-web-browser"]
    }
}

/// Runs `argv` without a shell and without a terminal, killing it after
/// [`XDG_TIMEOUT`]; its capped standard output when it exited with success.
fn run(argv: &[&str]) -> Option<String> {
    let (program, args) = argv.split_first()?;
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let deadline = Instant::now() + XDG_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(25)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let mut out = String::new();
    if let Some(stdout) = child.stdout.take() {
        let _ = stdout.take(4096).read_to_string(&mut out);
    }
    status.success().then_some(out)
}

/// Whether `entry` is the default browser; `None` when it could not be read.
pub fn read_default_browser(entry: &'static str) -> Option<bool> {
    run(&default_browser_argv(false, entry)).map(|out| is_default(&out, entry))
}

pub fn is_default(output: &str, entry: &str) -> bool {
    output.trim() == entry
}

/// Makes `entry` the default browser, then reads it back.
pub fn set_default_browser(entry: &'static str) -> Option<bool> {
    run(&default_browser_argv(true, entry))?;
    read_default_browser(entry)
}

/// The `%BUILDDATE%` of a pacman `desc` file, in seconds since the epoch.
pub fn build_date(desc: &str) -> Option<u64> {
    let mut lines = desc.lines();
    lines.find(|l| l.trim() == "%BUILDDATE%")?;
    lines.next()?.trim().parse().ok()
}

/// Whole weeks the package is old when it is older than [`STALE_DAYS`];
/// `None` when it is newer, or built after `now`.
pub fn stale_weeks(desc: &str, now: u64) -> Option<u32> {
    let age = now.checked_sub(build_date(desc)?)?;
    (age > STALE_DAYS * 24 * 3600).then(|| u32::try_from(age / WEEK_SECS).unwrap_or(u32::MAX))
}

/// The weeks the installed `cef` package has gone without an update, when
/// that is past the threshold.
pub fn engine_notice_weeks(now: u64) -> Option<u32> {
    let mut newest: Option<String> = None;
    for entry in std::fs::read_dir(PACMAN_LOCAL)
        .ok()?
        .take(MAX_PACMAN_ENTRIES)
        .flatten()
    {
        let name = entry.file_name();
        let is_cef = name
            .to_str()
            .and_then(|n| n.strip_prefix("cef-"))
            .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()));
        if !is_cef {
            continue;
        }
        let mut text = String::new();
        let read = std::fs::File::open(entry.path().join("desc"))
            .and_then(|f| f.take(MAX_DESC_BYTES).read_to_string(&mut text));
        if read.is_ok() && build_date(&text) > newest.as_deref().and_then(build_date) {
            newest = Some(text);
        }
    }
    stale_weeks(&newest?, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir() -> PathBuf {
        static SEQ: AtomicU64 = AtomicU64::new(0);
        std::env::temp_dir().join(format!(
            "berilo-ajustes-{}-{}",
            std::process::id(),
            SEQ.fetch_add(1, Ordering::Relaxed)
        ))
    }

    const DESC: &str = "%NAME%\ncef\n\n%VERSION%\n140.1-1\n\n%BUILDDATE%\n1700000000\n\n%INSTALLDATE%\n1700000500\n";
    const DAY: u64 = 24 * 3600;

    #[test]
    fn the_file_round_trips_with_mode_0600() {
        let data = temp_dir();
        let settings = Settings {
            engine: "g".into(),
            sleep: SleepAfter::Never,
            downloads: DownloadsTo::Ask,
            dns: Dns::Quad9,
        };
        assert!(save(&data, &settings).is_ok());
        assert_eq!(load(&data), settings);
        let mode = std::fs::metadata(path(&data))
            .map(|m| std::os::unix::fs::PermissionsExt::mode(&m.permissions()) & 0o777);
        assert_eq!(mode.ok(), Some(0o600));
        let _ = std::fs::remove_dir_all(&data);
    }

    #[test]
    fn a_missing_corrupt_or_unknown_file_gives_the_defaults() {
        let data = temp_dir();
        assert_eq!(load(&data), Settings::default());
        std::fs::create_dir_all(&data).ok();
        for bad in [
            "engine = [",
            "engine = \"g\"\nunknown = 1\n",
            "sleep = \"3h\"\n",
        ] {
            std::fs::write(path(&data), bad).ok();
            assert_eq!(load(&data), Settings::default(), "{bad}");
        }
        std::fs::write(path(&data), vec![b'#'; 20_000]).ok();
        assert_eq!(load(&data), Settings::default());
        let _ = std::fs::remove_dir_all(&data);
        let defaults = Settings::default();
        assert_eq!(
            (defaults.sleep.minutes(), defaults.engine().keyword),
            (60, "d")
        );
        assert_eq!(
            Settings {
                engine: "zz".into(),
                ..Settings::default()
            }
            .engine(),
            DEFAULT_ENGINE
        );
    }

    #[test]
    fn sleep_choices_feed_the_profile_minutes() {
        let minutes: Vec<u32> = SleepAfter::ALL.iter().map(|s| s.minutes()).collect();
        assert_eq!(minutes, [15, 60, 240, 0]);
    }

    #[test]
    fn the_default_browser_command_lines_are_exact() {
        const ENTRY: &str = "browser.desktop";
        assert_eq!(
            default_browser_argv(true, ENTRY),
            ["/usr/bin/xdg-settings", "set", "default-web-browser", ENTRY]
        );
        assert_eq!(
            default_browser_argv(false, ENTRY),
            ["/usr/bin/xdg-settings", "get", "default-web-browser"]
        );
        assert!(is_default(&format!("{ENTRY}\n"), ENTRY));
        assert!(!is_default("firefox.desktop\n", ENTRY));
    }

    #[test]
    fn the_build_date_is_read_from_the_desc_text() {
        assert_eq!(build_date(DESC), Some(1_700_000_000));
        assert_eq!(build_date("%NAME%\ncef\n"), None);
        assert_eq!(build_date("%BUILDDATE%\nsoon\n"), None);
        assert_eq!(build_date("%BUILDDATE%\n"), None);
    }

    #[test]
    fn the_notice_shows_only_past_42_days() {
        let built = 1_700_000_000;
        assert_eq!(
            stale_weeks(DESC, built + 42 * DAY),
            None,
            "exactly 42 days is not older"
        );
        assert_eq!(stale_weeks(DESC, built + 42 * DAY + 1), Some(6));
        assert_eq!(stale_weeks(DESC, built + 49 * DAY), Some(7));
        assert_eq!(stale_weeks(DESC, built + DAY), None);
        assert_eq!(stale_weeks(DESC, built - 1), None, "built in the future");
    }
}
