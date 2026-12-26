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
//! [`spawn`] wraps the application in `systemd-run --user --scope` so that it
//! lives in its own `app-<id>-<n>.scope` under `app.slice`, the name Calisto
//! reads to tell which application a process belongs to (CEL-I-070). The
//! shell's own tools ([`spawn_command`], [`spawn_program`], [`open`]) stay
//! on plain `setsid -f`.
//!
//! [`spawn_program`] starts a fixed program the shell itself names (the
//! connectivity pages' editing UIs) the same way, with no arguments, and
//! [`open`] hands a URL or a path to `xdg-open` as one argument.

use std::{
    ffi::{OsStr, OsString},
    io,
    path::{Path, PathBuf},
    process::{self, Command, Stdio},
    sync::{
        atomic::{AtomicU32, Ordering},
        OnceLock,
    },
    thread,
};

use celestina_core::desktop_entry::{exec_argv, DesktopEntry, TERMINAL};

/// The program that detaches the application from the shell's session.
const SETSID: [&str; 2] = ["setsid", "-f"];

/// The program that puts a process in a transient scope of the user manager.
const SCOPER: &str = "systemd-run";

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

/// `id` as `systemd-escape` writes a unit name component: `/` becomes
/// `-`, a byte outside `[A-Za-z0-9:_.]` (and a leading `.`) becomes `\xNN`.
fn escape_unit(id: &str) -> String {
    let mut out = String::with_capacity(id.len());
    for (i, byte) in id.bytes().enumerate() {
        match byte {
            b'/' => out.push('-'),
            b'.' if i > 0 => out.push('.'),
            b':' | b'_' => out.push(char::from(byte)),
            b if b.is_ascii_alphanumeric() => out.push(char::from(b)),
            b => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    out
}

/// The scope name of the `n`th start of the desktop file `desktop_id`:
/// `app-<escaped id>-<n>.scope`, the shape Calisto's identity rule reads
/// (digits after the last dash). The `.desktop` suffix is not part of the id.
#[must_use]
pub fn scope_unit(desktop_id: &str, n: u32) -> String {
    let id = desktop_id.strip_suffix(".desktop").unwrap_or(desktop_id);
    format!("app-{}-{n}.scope", escape_unit(id))
}

/// `argv` run by `setsid -f systemd-run` as the scope `unit` under
/// `app.slice`; `argv` is the program and its arguments.
#[must_use]
pub fn scoped_argv(unit: &str, argv: &[String]) -> Vec<String> {
    let head = [
        "setsid",
        "-f",
        SCOPER,
        "--user",
        "--scope",
        "--collect",
        "--quiet",
        "--slice=app.slice",
    ];
    head.iter()
        .map(|word| (*word).to_owned())
        .chain([format!("--unit={unit}"), "--".to_owned()])
        .chain(argv.iter().cloned())
        .collect()
}

/// The next scope number. Seeded with the shell's pid so a restarted shell
/// does not reuse the names its predecessor's still-running scopes hold.
fn next_scope_number() -> u32 {
    static NEXT: OnceLock<AtomicU32> = OnceLock::new();
    NEXT.get_or_init(|| AtomicU32::new(process::id()))
        .fetch_add(1, Ordering::Relaxed)
}

/// Whether `systemd-run` is on `PATH`; looked up once, and logged once when
/// it is missing.
fn scoper_available() -> bool {
    static FOUND: OnceLock<bool> = OnceLock::new();
    *FOUND.get_or_init(|| {
        let found = std::env::var_os("PATH")
            .is_some_and(|path| std::env::split_paths(&path).any(|dir| dir.join(SCOPER).is_file()));
        if !found {
            tracing::warn!("launcher: systemd-run not found; applications start without a scope");
        }
        found
    })
}

/// The command line [`spawn`] runs for `entry`: [`spawn_argv`] inside the
/// scope `n` when `scoped`, [`spawn_argv`] itself otherwise.
fn launch_argv(entry: &DesktopEntry, n: u32, scoped: bool) -> Vec<String> {
    let plain = spawn_argv(entry);
    match plain.get(SETSID.len()..) {
        Some(program) if scoped && !program.is_empty() => {
            scoped_argv(&scope_unit(&entry.id, n), program)
        }
        _ => plain,
    }
}

/// Starts `entry` in its own scope, or as [`spawn_argv`] spells it when
/// `systemd-run` is missing, from the home directory when there is one.
/// `setsid -f` hides a scope that fails after the fork, so such a failure is
/// not seen here.
///
/// # Errors
///
/// [`SpawnError`] when the entry names no program or `setsid` cannot start.
pub fn spawn(entry: &DesktopEntry) -> Result<(), SpawnError> {
    let scoped = scoper_available();
    let n = if scoped { next_scope_number() } else { 0 };
    let argv: Vec<OsString> = launch_argv(entry, n, scoped)
        .into_iter()
        .map(OsString::from)
        .collect();
    start(&argv, &entry.name, &entry.id)
}

/// The command line that starts `program` with `args` as the application `desktop_id`: inside the
/// scope `n` when `scoped`, plain `setsid -f` otherwise. Every word is one argument, no shell reads any.
#[must_use]
pub fn program_argv(
    desktop_id: &str,
    program: &str,
    args: &[&str],
    n: u32,
    scoped: bool,
) -> Vec<String> {
    let words: Vec<String> = std::iter::once(program)
        .chain(args.iter().copied())
        .map(ToOwned::to_owned)
        .collect();
    if scoped {
        scoped_argv(&scope_unit(desktop_id, n), &words)
    } else {
        SETSID
            .iter()
            .map(|word| (*word).to_owned())
            .chain(words)
            .collect()
    }
}

/// Starts `program` with `args` in its own scope as the application `desktop_id`, as [`spawn`]
/// starts an entry (Calisto reads the application from the scope's name).
///
/// # Errors
///
/// [`SpawnError::Start`] when `setsid` cannot start.
pub fn spawn_program_args(
    desktop_id: &str,
    program: &str,
    args: &[&str],
) -> Result<(), SpawnError> {
    let scoped = scoper_available();
    let n = if scoped { next_scope_number() } else { 0 };
    let argv: Vec<OsString> = program_argv(desktop_id, program, args, n, scoped)
        .into_iter()
        .map(OsString::from)
        .collect();
    start(&argv, program, desktop_id)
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

/// The words after Malaquita's path that open its updates page.
const MALAQUITA_UPDATE_ARGS: [&str; 2] = ["--page", "actualizaciones"];

/// The executable `name` in a `PATH` directory, or in `~/.local/bin` where the
/// suite's deploy installs applications. The path is returned because
/// `setsid` resolves a bare name through the shell's `PATH` only, which does
/// not hold `~/.local/bin`.
#[must_use]
pub fn on_search_path(name: &str) -> Option<PathBuf> {
    use std::os::unix::fs::PermissionsExt;
    let home_bin = std::env::var_os("HOME").map(|home| Path::new(&home).join(".local/bin"));
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(home_bin)
        .map(|dir| dir.join(name))
        .find(|candidate| {
            std::fs::metadata(candidate)
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

/// The update through the Malaquita at `malaquita`, which opens (or raises) on its updates
/// page; `None` when the path is not UTF-8.
fn malaquita_update(malaquita: &Path) -> Option<Vec<String>> {
    let program = malaquita.to_str()?;
    Some(
        std::iter::once(program)
            .chain(MALAQUITA_UPDATE_ARGS)
            .map(str::to_owned)
            .collect(),
    )
}

/// The command of the update action: Malaquita when it is installed, else
/// the terminal update of [`update_argv`] (the shell never depends on
/// Malaquita being present).
#[must_use]
pub fn update_command(paru_missing: bool, malaquita: Option<&Path>) -> Vec<String> {
    malaquita
        .and_then(malaquita_update)
        .unwrap_or_else(|| owned(update_argv(paru_missing)))
}

/// The command of the Flatpak update action: Malaquita when installed, else the terminal's
/// `flatpak update`.
#[must_use]
pub fn flatpak_update_command(malaquita: Option<&Path>) -> Vec<String> {
    malaquita
        .and_then(malaquita_update)
        .unwrap_or_else(|| owned(&FLATPAK_UPDATE_ARGV))
}

fn owned(argv: &[&str]) -> Vec<String> {
    argv.iter().map(|word| (*word).to_owned()).collect()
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
    fn a_program_with_arguments_is_scoped_and_every_word_stays_one_argument() {
        let key = "exe:/usr/bin/x; $(rm -rf ~) %u";
        let scoped = program_argv(
            celestina_core::activation::BARITA.0,
            "barita",
            &["--app", key],
            7,
            true,
        );
        assert_eq!(&scoped[..3], ["setsid", "-f", "systemd-run"]);
        assert!(scoped.contains(&"--unit=app-org.celestina.Barita-7.scope".to_owned()));
        let tail = scoped.len() - 3;
        assert_eq!(scoped[tail..], ["barita", "--app", key]);
        assert_eq!(
            program_argv(
                celestina_core::activation::BARITA.0,
                "barita",
                &["--app", key],
                0,
                false
            ),
            ["setsid", "-f", "barita", "--app", key]
        );
    }

    #[test]
    fn the_quarantine_notice_launches_barita_with_a_fixed_argv() {
        let args = crate::providers::notifications::QUARANTINE_ARGS;
        let id = celestina_core::activation::BARITA.0;
        let scoped = program_argv(id, "barita", &args, 3, true);
        assert_eq!(&scoped[..3], ["setsid", "-f", "systemd-run"]);
        assert!(scoped.contains(&"--unit=app-org.celestina.Barita-3.scope".to_owned()));
        assert_eq!(
            scoped[scoped.len() - 3..],
            ["barita", "--area", "quarantine"]
        );
        assert_eq!(
            program_argv(id, "barita", &args, 0, false),
            ["setsid", "-f", "barita", "--area", "quarantine"]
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
    fn the_update_opens_malaquita_by_its_path_else_the_terminal() {
        let path = Path::new("/home/a/.local/bin/malaquita");
        let expected = ["/home/a/.local/bin/malaquita", "--page", "actualizaciones"];
        assert_eq!(update_command(false, Some(path)), expected);
        assert_eq!(update_command(true, Some(path)), expected);
        assert_eq!(flatpak_update_command(Some(path)), expected);
        assert_eq!(update_command(false, None), UPDATE_ARGV);
        assert_eq!(update_command(true, None), UPDATE_ARGV_NO_PARU);
        assert_eq!(flatpak_update_command(None), FLATPAK_UPDATE_ARGV);
    }

    #[test]
    fn the_search_path_gives_the_resolved_program() {
        let sh = on_search_path("sh").expect("sh is on the path");
        assert!(sh.is_absolute() && sh.ends_with("sh"));
        assert!(on_search_path("no-such-program-malaquita-test").is_none());
    }

    #[test]
    fn a_target_is_one_argument_of_the_opener_whatever_it_holds() {
        let url = OsStr::new("https://example.org/?q=a b;$(reboot)&c=`d`");
        assert_eq!(
            open_argv(url),
            ["setsid", "-f", "xdg-open", &url.to_string_lossy()]
        );
    }

    /// Calisto's `identify` for a plain desktop scope (`calisto-core/src/identity.rs`:
    /// unescape the component, then strip `app-` and split at the last dash),
    /// copied: the shell does not depend on Calisto.
    fn calisto_id(unit: &str) -> Option<String> {
        let bytes = unit.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'x') {
                if let Some(b) = unit
                    .get(i + 2..i + 4)
                    .and_then(|h| u8::from_str_radix(h, 16).ok())
                {
                    out.push(b);
                    i += 4;
                    continue;
                }
            }
            out.push(bytes[i]);
            i += 1;
        }
        let component = String::from_utf8_lossy(&out).into_owned();
        let stem = component.strip_suffix(".scope")?.strip_prefix("app-")?;
        let (id, digits) = stem.rsplit_once('-')?;
        (!id.is_empty() && !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
            .then(|| id.to_owned())
    }

    #[test]
    fn a_scoped_start_wraps_the_program_in_systemd_run() {
        let mut firefox = entry("firefox %u");
        firefox.id = "firefox.desktop".to_owned();
        assert_eq!(
            launch_argv(&firefox, 4242, true),
            [
                "setsid",
                "-f",
                "systemd-run",
                "--user",
                "--scope",
                "--collect",
                "--quiet",
                "--slice=app.slice",
                "--unit=app-firefox-4242.scope",
                "--",
                "firefox"
            ]
        );
    }

    #[test]
    fn a_terminal_application_is_scoped_with_its_terminal() {
        let mut top = entry("htop");
        top.terminal = true;
        top.id = "htop.desktop".to_owned();
        let argv = launch_argv(&top, 7, true);
        assert_eq!(argv[8], "--unit=app-htop-7.scope");
        assert_eq!(argv[10..], ["kitty", "-e", "htop"]);
    }

    #[test]
    fn without_systemd_run_the_start_is_todays_setsid() {
        let e = entry("firefox %u --new-window %F");
        assert_eq!(launch_argv(&e, 9, false), spawn_argv(&e));
        assert_eq!(
            launch_argv(&e, 9, false),
            ["setsid", "-f", "firefox", "--new-window"]
        );
    }

    #[test]
    fn an_entry_without_a_program_is_never_scoped() {
        assert!(launch_argv(&entry(""), 1, true).is_empty());
    }

    #[test]
    fn scope_names_escape_like_systemd_and_calisto_reads_the_id_back() {
        for (desktop_id, id, unit) in [
            (
                "org.example.App-Name.desktop",
                "org.example.App-Name",
                "app-org.example.App\\x2dName-5.scope",
            ),
            ("foo bar.desktop", "foo bar", "app-foo\\x20bar-5.scope"),
            ("a@b.desktop", "a@b", "app-a\\x40b-5.scope"),
            (".hidden.desktop", ".hidden", "app-\\x2ehidden-5.scope"),
            (
                "kde/org.kde.Dolphin.desktop",
                "kde-org.kde.Dolphin",
                "app-kde-org.kde.Dolphin-5.scope",
            ),
            (
                "\u{dc}n\u{ef}.desktop",
                "\u{dc}n\u{ef}",
                "app-\\xc3\\x9cn\\xc3\\xaf-5.scope",
            ),
            ("firefox", "firefox", "app-firefox-5.scope"),
        ] {
            let produced = scope_unit(desktop_id, 5);
            assert_eq!(produced, unit);
            assert_eq!(calisto_id(&produced).as_deref(), Some(id), "{desktop_id}");
        }
    }

    #[test]
    fn scope_numbers_rise_from_the_pid() {
        let a = next_scope_number();
        let b = next_scope_number();
        assert!(a >= process::id());
        assert!(b > a);
    }
}
