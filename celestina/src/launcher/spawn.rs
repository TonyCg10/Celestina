//! Starting an application the launcher found (design §5.5, Launcher): the
//! entry's `Exec` split and expanded by `celestina_core::desktop_entry`
//! (never a shell, so a `.desktop` file's `$()` or `;` does nothing), run
//! through `setsid -f` in a session of its own with the launcher's
//! environment, its standard streams on `/dev/null`, and never through the
//! compositor.
//!
//! `setsid -f` forks and exits at once, so the application is reparented
//! away from the shell; the short-lived `setsid` itself is reaped on a
//! detached thread, so no zombie is left behind and the loop never waits.
//!
//! [`spawn_program`] starts a fixed program the shell itself names (the
//! connectivity pages' editing UIs) the same way, with no arguments, and
//! [`open`] hands a URL or a path to `xdg-open` as one argument.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::Path,
    process::{Command, Stdio},
    thread,
};

use celestina_core::desktop_entry::{exec_argv, DesktopEntry};

/// The program that detaches the application from the shell's session.
const SETSID: [&str; 2] = ["setsid", "-f"];

/// The session's terminal for an entry with `Terminal=true`, the same one
/// the halted launcher used (`celestina-qt/src/provider_adapter/launcher.rs`
/// at c7fb0b5d8a48ace14d3f7e1184aa4f780d90f413), followed by its option to
/// run a command.
const TERMINAL: [&str; 2] = ["kitty", "-e"];

/// The program that opens a URL or a file with its default application.
const OPENER: &str = "xdg-open";

/// Why an application was not started.
#[derive(Debug, thiserror::Error)]
pub enum SpawnError {
    /// The entry's `Exec` names no program.
    #[error("{name} names no program to run")]
    NoProgram { name: String },
    /// `setsid` could not be started.
    #[error("cannot start {name}")]
    Start {
        name: String,
        #[source]
        source: io::Error,
    },
}

/// The command line that starts `entry`: `setsid -f`, the session's
/// terminal for a terminal application, then the entry's `Exec` with its
/// field codes expanded for a launch that names no file. Empty when the
/// `Exec` names no program.
#[must_use]
pub fn spawn_argv(entry: &DesktopEntry) -> Vec<String> {
    let Some(program) = exec_argv(entry) else {
        return Vec::new();
    };
    let terminal: &[&str] = if entry.terminal { &TERMINAL } else { &[] };
    SETSID
        .iter()
        .chain(terminal)
        .map(|word| (*word).to_owned())
        .chain(program)
        .collect()
}

/// Starts `entry` as [`spawn_argv`] spells it, from the home directory
/// when there is one.
///
/// # Errors
///
/// [`SpawnError`] when the entry names no program or `setsid` cannot start.
pub fn spawn(entry: &DesktopEntry) -> Result<(), SpawnError> {
    let argv: Vec<OsString> = spawn_argv(entry).into_iter().map(OsString::from).collect();
    start(&argv, &entry.name, &entry.id)
}

/// Starts the program at `path` with no arguments, detached by `setsid -f`
/// as [`spawn`] starts an entry; `name` is how errors and the journal call
/// it.
///
/// # Errors
///
/// [`SpawnError::Start`] when `setsid` cannot start.
pub fn spawn_program(path: &Path, name: &str) -> Result<(), SpawnError> {
    let argv: Vec<OsString> = SETSID
        .iter()
        .map(OsString::from)
        .chain(std::iter::once(path.as_os_str().to_owned()))
        .collect();
    start(&argv, name, name)
}

/// Starts the command line `argv` the shell itself names (the capture menu's
/// actions), detached the same way. `argv[0]` is the program.
///
/// # Errors
///
/// [`SpawnError::NoProgram`] for an empty `argv`, [`SpawnError::Start`] when
/// `setsid` cannot start.
pub fn spawn_command(argv: &[&str]) -> Result<(), SpawnError> {
    let Some(name) = argv.first() else {
        return Err(SpawnError::NoProgram {
            name: String::new(),
        });
    };
    start(&command_argv(argv), name, name)
}

/// The command line [`spawn_command`] starts: `setsid -f` and `argv`.
#[must_use]
pub fn command_argv(argv: &[&str]) -> Vec<OsString> {
    SETSID.iter().chain(argv).map(OsString::from).collect()
}

/// The session menu's update: the terminal runs the AUR helper, which
/// updates the repositories and the AUR in one go (CEL-I-043).
pub const UPDATE_ARGV: [&str; 3] = ["kitty", "-e", "paru"];

/// The Flatpak update: the terminal runs `flatpak update`, which asks for
/// its own confirmation; the shell never runs it (CEL-I-053).
pub const FLATPAK_UPDATE_ARGV: [&str; 4] = ["kitty", "-e", "flatpak", "update"];

/// The update without `paru`: the terminal runs `sudo pacman -Syu` and asks
/// for the password itself; the shell never runs `sudo`.
pub const UPDATE_ARGV_NO_PARU: [&str; 5] = ["kitty", "-e", "sudo", "pacman", "-Syu"];

/// The terminal command of the update: [`UPDATE_ARGV`], or
/// [`UPDATE_ARGV_NO_PARU`] when `paru` is missing.
#[must_use]
pub fn update_argv(paru_missing: bool) -> &'static [&'static str] {
    if paru_missing {
        &UPDATE_ARGV_NO_PARU
    } else {
        &UPDATE_ARGV
    }
}

/// The command line that opens `target`: `setsid -f xdg-open` and the target
/// as one argument, whatever it holds.
#[must_use]
pub fn open_argv(target: &OsStr) -> Vec<OsString> {
    SETSID
        .iter()
        .map(OsString::from)
        .chain([OsString::from(OPENER), target.to_owned()])
        .collect()
}

/// Opens `target` (a URL or a path) with its default application, detached
/// as [`spawn`] starts an entry. No shell reads the target.
///
/// # Errors
///
/// [`SpawnError::Start`] when `setsid` cannot start.
pub fn open(target: &OsStr) -> Result<(), SpawnError> {
    start(&open_argv(target), OPENER, OPENER)
}

/// Runs `argv` with its streams on `/dev/null` from the home directory, and
/// reaps the short-lived `setsid` on a thread of its own.
fn start(argv: &[OsString], name: &str, id: &str) -> Result<(), SpawnError> {
    let Some((program, args)) = argv.split_first() else {
        return Err(SpawnError::NoProgram {
            name: name.to_owned(),
        });
    };
    let mut command = Command::new(program);
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
        command.current_dir(home);
    }
    let mut child = command.spawn().map_err(|source| SpawnError::Start {
        name: name.to_owned(),
        source,
    })?;
    let id = id.to_owned();
    // `setsid -f` exits right after its fork; reaping it here keeps the
    // shell free of zombies without the loop waiting on it.
    let reaper = thread::Builder::new()
        .name("launcher-reap".to_owned())
        .spawn(move || match child.wait() {
            Ok(status) if !status.success() => {
                tracing::warn!(%id, %status, "launcher: setsid failed");
            }
            Ok(_) => {}
            Err(err) => tracing::warn!(%id, %err, "launcher: setsid not reaped"),
        });
    if let Err(err) = reaper {
        tracing::warn!(%err, "launcher: no thread to reap setsid; it stays a zombie until exit");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(exec: &str) -> DesktopEntry {
        DesktopEntry {
            id: "app.desktop".to_owned(),
            name: "App".to_owned(),
            exec: exec.to_owned(),
            is_application: true,
            ..DesktopEntry::default()
        }
    }

    #[test]
    fn spawn_builds_setsid_argv_from_exec_with_field_codes_stripped() {
        assert_eq!(
            spawn_argv(&entry("firefox %u --new-window %F")),
            ["setsid", "-f", "firefox", "--new-window"]
        );
        // Quoting is the specification's, never a shell's.
        assert_eq!(
            spawn_argv(&entry("\"/opt/My App/run\" --name=%c $(rm -rf ~)")),
            [
                "setsid",
                "-f",
                "/opt/My App/run",
                "--name=App",
                "$(rm",
                "-rf",
                "~)"
            ]
        );
        // `%%` is a literal percent sign.
        assert_eq!(
            spawn_argv(&entry("printf 100%%")),
            ["setsid", "-f", "printf", "100%"]
        );
    }

    #[test]
    fn a_terminal_application_runs_inside_the_terminal() {
        let mut top = entry("htop");
        top.terminal = true;
        assert_eq!(spawn_argv(&top), ["setsid", "-f", "kitty", "-e", "htop"]);
    }

    #[test]
    fn an_exec_without_a_program_starts_nothing() {
        assert!(spawn_argv(&entry("")).is_empty());
        assert!(spawn_argv(&entry("%f %U")).is_empty());
        assert!(matches!(
            spawn(&entry("")),
            Err(SpawnError::NoProgram { .. })
        ));
    }

    #[test]
    fn update_argv_is_kitty_dash_e_paru() {
        assert_eq!(UPDATE_ARGV, ["kitty", "-e", "paru"]);
        assert_eq!(
            command_argv(&UPDATE_ARGV),
            ["setsid", "-f", "kitty", "-e", "paru"]
        );
    }

    #[test]
    fn flatpak_update_argv_is_kitty_dash_e_flatpak_update() {
        assert_eq!(FLATPAK_UPDATE_ARGV, ["kitty", "-e", "flatpak", "update"]);
        assert_eq!(
            command_argv(&FLATPAK_UPDATE_ARGV),
            ["setsid", "-f", "kitty", "-e", "flatpak", "update"]
        );
    }

    #[test]
    fn update_argv_follows_paru() {
        assert_eq!(
            UPDATE_ARGV_NO_PARU,
            ["kitty", "-e", "sudo", "pacman", "-Syu"]
        );
        assert_eq!(update_argv(false), UPDATE_ARGV.as_slice());
        assert_eq!(update_argv(true), UPDATE_ARGV_NO_PARU.as_slice());
    }

    #[test]
    fn a_target_is_one_argument_of_the_opener_whatever_it_holds() {
        let url = OsStr::new("https://example.org/?q=a b;$(reboot)&c=`d`");
        assert_eq!(
            open_argv(url),
            ["setsid", "-f", "xdg-open", &url.to_string_lossy()]
        );
    }
}
