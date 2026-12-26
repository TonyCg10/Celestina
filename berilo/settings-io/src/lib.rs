//! The default-browser calls and the age of the engine package. Blocking calls: workers only.

use std::{
    io::Read,
    process::{Command, Stdio},
    time::{Duration, Instant},
};

const XDG_SETTINGS: &str = "/usr/bin/xdg-settings";
const XDG_TIMEOUT: Duration = Duration::from_secs(5);
const PACMAN_LOCAL: &str = "/var/lib/pacman/local";
const MAX_DESC_BYTES: u64 = 64 * 1024;
const MAX_PACMAN_ENTRIES: usize = 20_000;
const WEEK_SECS: u64 = 7 * 24 * 3600;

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

/// Whole weeks the package is old when it is older than `days` (threat model
/// 4.3); `None` when it is newer, or built after `now`.
pub fn stale_weeks(desc: &str, now: u64, days: u64) -> Option<u32> {
    let age = now.checked_sub(build_date(desc)?)?;
    (age > days * 24 * 3600).then(|| u32::try_from(age / WEEK_SECS).unwrap_or(u32::MAX))
}

/// The weeks the installed `cef` package has gone without an update, when
/// that is past the threshold.
pub fn engine_notice_weeks(now: u64, days: u64) -> Option<u32> {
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
    stale_weeks(&newest?, now, days)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESC: &str = "%NAME%\ncef\n\n%VERSION%\n140.1-1\n\n%BUILDDATE%\n1700000000\n\n%INSTALLDATE%\n1700000500\n";
    const DAY: u64 = 24 * 3600;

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
    fn the_notice_shows_only_past_the_days_given() {
        let built = 1_700_000_000;
        assert_eq!(
            stale_weeks(DESC, built + 42 * DAY, 42),
            None,
            "exactly 42 days is not older"
        );
        assert_eq!(stale_weeks(DESC, built + 42 * DAY + 1, 42), Some(6));
        assert_eq!(stale_weeks(DESC, built + 49 * DAY, 42), Some(7));
        assert_eq!(stale_weeks(DESC, built + 15 * DAY, 14), Some(2));
        assert_eq!(stale_weeks(DESC, built + 49 * DAY, 90), None);
        assert_eq!(
            stale_weeks(DESC, built - 1, 14),
            None,
            "built in the future"
        );
    }
}
