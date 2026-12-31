//! Tests of the session fallback under `contrib/session/`: the supervisor that
//! starts the distribution's niri with the rescue profile when the forked niri
//! fails at start. Every program is a stub; nothing here touches systemd, a
//! compositor, `sudo` or `/etc`.
//!
//! language-contract: allow-non-english, the assertions quote the Spanish notice.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn contrib(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("contrib/session")
        .join(name)
}

/// A fresh directory under the system temp dir, named for the test.
fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("celestina-session-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("run")).expect("create the scratch directory");
    fs::create_dir_all(dir.join("state/celestina")).expect("create the state directory");
    dir
}

/// A stub that appends `<name> <argv...>` to `$LOG`, then runs `tail`.
fn stub(dir: &Path, name: &str, tail: &str) -> PathBuf {
    let path = dir.join(name);
    fs::write(
        &path,
        format!("#!/bin/sh\nprintf '%s\\n' \"{name} $*\" >> \"$LOG\"\n{tail}\n"),
    )
    .expect("write a stub");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod a stub");
    path
}

/// What the supervisor drops from the user manager before the rescue.
const CLEARED: &str = "systemctl --user unset-environment DISPLAY WAYLAND_DISPLAY NIRI_SOCKET";

struct Run {
    status: Option<i32>,
    log: Vec<String>,
    reason: Option<String>,
}

/// Runs the real supervisor in `dir` against the stubs `dir/fork` and
/// `dir/stock`, with `extra` environment on top.
fn supervise(dir: &Path, extra: &[(&str, &str)], runtime_dir: bool) -> Run {
    let log = dir.join("log");
    let _ = fs::remove_file(&log);
    let mut command = Command::new("/bin/sh");
    command
        .arg(contrib("celestina-niri-session"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", dir)
        .env("LOG", &log)
        .env("CELESTINA_NIRI", dir.join("fork"))
        .env("STOCK_NIRI", dir.join("stock"))
        .env("SYSTEMCTL", dir.join("systemctl"))
        .env("PREVIOUS_NIRI", dir.join("niri.prev"))
        .env("NOTIFY_SEND", dir.join("notify-send"))
        .env("XDG_STATE_HOME", dir.join("state"))
        .env("RESCUE_CONFIG", dir.join("rescate.kdl"));
    if runtime_dir {
        command.env("XDG_RUNTIME_DIR", dir.join("run"));
    }
    for (name, value) in extra {
        command.env(name, value);
    }
    let output = command.output().expect("run the supervisor");
    Run {
        status: output.status.code(),
        log: fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            .map(str::to_owned)
            .collect(),
        reason: fs::read_to_string(dir.join("run/celestina-rescate.motivo")).ok(),
    }
}

/// A scratch directory with a fork stub ending in `fork_tail`, a healthy stock
/// stub and a rescue profile.
fn setup(test: &str, fork_tail: &str) -> PathBuf {
    let dir = scratch(test);
    stub(&dir, "fork", fork_tail);
    stub(&dir, "stock", "exit 0");
    stub(&dir, "systemctl", "exit \"${ACTIVE:-0}\"");
    fs::write(dir.join("rescate.kdl"), "").expect("write the profile");
    dir
}

fn rescue_line(dir: &Path) -> String {
    format!("stock --session -c {}", dir.join("rescate.kdl").display())
}

#[test]
fn healthy_fork_runs_once() {
    let dir = setup("healthy", "exit 0");
    let run = supervise(&dir, &[], true);
    assert_eq!(run.status, Some(0));
    assert_eq!(run.log, ["fork --session"]);
}

#[test]
fn missing_library_falls_back() {
    let dir = setup("library", "exit 127");
    let run = supervise(&dir, &[], true);
    assert_eq!(run.status, Some(0));
    assert_eq!(
        run.log,
        [
            "fork --session".to_owned(),
            CLEARED.to_owned(),
            rescue_line(&dir)
        ]
    );
    assert_eq!(run.reason.as_deref(), Some("code 127 after 0s\n"));
}

#[test]
fn crash_at_start_falls_back() {
    let dir = setup("crash", "exit 101");
    let run = supervise(&dir, &[], true);
    assert_eq!(
        run.log,
        [
            "fork --session".to_owned(),
            CLEARED.to_owned(),
            rescue_line(&dir)
        ]
    );
    assert_eq!(run.reason.as_deref(), Some("code 101 after 0s\n"));
}

#[test]
fn missing_binary_falls_back() {
    let dir = setup("missing", "exit 0");
    fs::remove_file(dir.join("fork")).expect("remove the fork");
    let run = supervise(&dir, &[], true);
    assert_eq!(run.log, [CLEARED.to_owned(), rescue_line(&dir)]);
    assert_eq!(run.reason.as_deref(), Some("code 127 after 0s\n"));
}

#[test]
fn late_failure_does_not_fall_back() {
    let dir = setup("late", "exit 1");
    let run = supervise(&dir, &[("FAIL_WINDOW", "0")], true);
    assert_eq!(run.status, Some(1));
    assert_eq!(run.log, ["fork --session"]);
}

#[test]
fn stop_request_does_not_fall_back() {
    let dir = setup("stop", "kill -TERM $PPID\nexit 1");
    let run = supervise(&dir, &[], true);
    assert_eq!(run.status, Some(1));
    assert_eq!(run.log, ["fork --session"]);
}

#[test]
fn flag_starts_rescue_once() {
    let dir = setup("flag", "exit 0");
    let flag = dir.join("run/celestina-rescate");
    fs::write(&flag, "").expect("write the flag");
    let run = supervise(&dir, &[], true);
    assert_eq!(run.log, [CLEARED.to_owned(), rescue_line(&dir)]);
    assert_eq!(run.reason.as_deref(), Some("requested\n"));
    assert!(!flag.exists());
}

#[test]
fn no_rescue_config_drops_the_argument() {
    let dir = setup("noconfig", "exit 127");
    fs::remove_file(dir.join("rescate.kdl")).expect("remove the profile");
    let run = supervise(&dir, &[], true);
    assert_eq!(run.log, ["fork --session", CLEARED, "stock --session"]);
}

#[test]
fn no_runtime_dir_still_starts() {
    let dir = setup("noruntime", "exit 0");
    let run = supervise(&dir, &[], false);
    assert_eq!(run.status, Some(0));
    assert_eq!(run.log, ["fork --session"]);
}

#[test]
fn paths_with_spaces() {
    let dir = setup("with spaces", "exit 127");
    let run = supervise(&dir, &[], true);
    assert_eq!(
        run.log,
        [
            "fork --session".to_owned(),
            CLEARED.to_owned(),
            rescue_line(&dir)
        ]
    );
}

fn read(name: &str) -> String {
    let path = contrib(name);
    fs::read_to_string(&path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

#[test]
fn the_rescue_entry_leaves_the_flag_and_starts_the_session() {
    let dir = scratch("entry");
    stub(&dir, "niri-session", "exit 0");
    stub(&dir, "systemctl", "echo inactive; exit 3");
    let log = dir.join("log");
    let status = Command::new("/bin/sh")
        .arg(contrib("celestina-rescate"))
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
        .env("LOG", &log)
        .env("XDG_RUNTIME_DIR", dir.join("run"))
        .status()
        .expect("run the entry");
    assert!(status.success());
    assert!(dir.join("run/celestina-rescate").exists());
    assert_eq!(
        fs::read_to_string(&log).expect("log"),
        "systemctl --user is-active niri.service\nniri-session \n"
    );
}

#[test]
fn the_rescue_entry_leaves_no_flag_over_a_running_session() {
    for state in ["active", "activating", "deactivating"] {
        let dir = scratch(&format!("entry-{state}"));
        stub(&dir, "niri-session", "exit 0");
        stub(&dir, "systemctl", &format!("echo {state}; exit 3"));
        let status = Command::new("/bin/sh")
            .arg(contrib("celestina-rescate"))
            .env_clear()
            .env("PATH", format!("{}:/usr/bin:/bin", dir.display()))
            .env("LOG", dir.join("log"))
            .env("XDG_RUNTIME_DIR", dir.join("run"))
            .status()
            .expect("run the entry");
        assert!(!status.success(), "{state}");
        assert!(!dir.join("run/celestina-rescate").exists(), "{state}");
    }
}

#[test]
fn rescue_config_validates_on_stock_niri() {
    let niri = Path::new("/usr/bin/niri");
    if !niri.exists() {
        return;
    }
    let output = Command::new(niri)
        .args(["validate", "-c"])
        .arg(contrib("rescate.kdl"))
        .output()
        .expect("run niri validate");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn rescue_config_has_a_way_out() {
    let profile = read("rescate.kdl");
    assert!(profile.contains("quit;"));
    assert!(profile.contains("spawn \"kitty\""));
    assert!(profile.contains("open-maximized true"));
    assert!(profile.contains("rescate-menu.sh"));
}

#[test]
fn rescue_entry_is_listed_after_niri() {
    // The greeter preselects the first session file by name.
    assert!(contrib("rescate.desktop").exists());
    assert!("rescate.desktop" > "niri.desktop");
    let entry = read("rescate.desktop");
    assert!(entry.contains("\nExec=/usr/local/bin/celestina-rescate\n"));
    assert!(entry.contains("\nName=Niri (rescate)\n"));
    assert!(entry.contains("\nType=Application\n"));
}

#[test]
fn the_drop_in_lets_the_child_notify() {
    let drop_in = read("niri.service.override.conf");
    assert!(drop_in.contains(
        "\nExecStart=\nExecStart=%h/.local/lib/celestina/celestina-niri-session\nNotifyAccess=all\n"
    ));
}

#[test]
fn installer_prints_drop_in_last() {
    let output = Command::new("/bin/sh")
        .arg(contrib("install.sh"))
        .env_clear()
        .env("HOME", "/home/someone")
        .output()
        .expect("run the installer");
    assert!(output.status.success(), "{output:?}");
    let text = String::from_utf8(output.stdout).expect("utf-8");
    let lines: Vec<&str> = text.lines().filter(|l| !l.starts_with('#')).collect();
    let drop_in = lines
        .iter()
        .position(|l| l.contains("niri.service.override.conf"))
        .expect("the drop-in line");
    for name in [
        "celestina-niri-session'",
        "rescate.kdl",
        "rescate-menu.sh",
        "menu-es.sh",
        "rescate.desktop",
        "celestina-rescate'",
        "libdisplay-info.hook",
    ] {
        let copy = lines
            .iter()
            .position(|l| l.contains("install ") && l.contains(name))
            .unwrap_or_else(|| panic!("no copy line for {name}"));
        assert!(copy < drop_in, "{name} is copied after the drop-in");
    }
    // Never switches to a supervisor that is not there.
    assert!(lines[drop_in].starts_with("test -x "), "{}", lines[drop_in]);
}

#[test]
fn hook_stops_only_an_abi_change() {
    let hook = read("95-celestina-libdisplay-info.hook");
    assert!(hook.contains(
        "\nTarget = usr/lib/libdisplay-info.so.*\nTarget = !usr/lib/libdisplay-info.so.4\nTarget = !usr/lib/libdisplay-info.so.0.4.*\n"
    ));
    // A new soname is new paths, which alpm counts as an install.
    assert!(hook.contains("\nOperation = Install\nOperation = Upgrade\n"));
    assert!(hook.contains("\nWhen = PreTransaction\n"));
    assert!(hook.contains("\nAbortOnFail\n"));
}

fn installer(home: &Path) -> String {
    let output = Command::new("/bin/sh")
        .arg(contrib("install.sh"))
        .env_clear()
        .env("HOME", home)
        .output()
        .expect("run the installer");
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).expect("utf-8")
}

#[test]
fn installer_comments_survive_a_paste_into_an_interactive_shell() {
    for line in installer(Path::new("/home/someone")).lines() {
        if line.starts_with('#') && !line.starts_with("#   ") {
            assert!(!line.contains('\''), "{line}");
        }
    }
}

#[test]
fn installing_twice_keeps_the_way_back() {
    let dir = scratch("twice");
    let dropins = dir.join(".config/systemd/user/niri.service.d");
    fs::create_dir_all(&dropins).expect("drop-in directory");
    let backup = installer(&dir)
        .lines()
        .find(|l| l.contains("override.conf.bak") && !l.starts_with('#'))
        .expect("the backup line")
        .to_owned();
    let run = || {
        Command::new("/bin/sh")
            .args(["-c", &backup])
            .status()
            .expect("run the line")
    };
    // Without a drop-in there is nothing to keep, and that is not an error.
    assert!(run().success());
    assert!(!dropins.join("override.conf.bak").exists());
    // With the supervisor already in place, it is not kept as the original.
    fs::write(
        dropins.join("override.conf"),
        "ExecStart=celestina-niri-session\n",
    )
    .expect("new");
    assert!(run().success());
    assert!(!dropins.join("override.conf.bak").exists());
    fs::write(dropins.join("override.conf"), "ExecStart=niri\n").expect("old");
    assert!(run().success());
    assert_eq!(
        fs::read_to_string(dropins.join("override.conf.bak")).expect("kept"),
        "ExecStart=niri\n"
    );
}

#[test]
fn the_way_back_removes_what_was_installed_as_root() {
    let text = installer(Path::new("/home/someone"));
    let back = &text[text.find("# The way back").expect("way back")..];
    for path in [
        "/usr/local/bin/celestina-rescate",
        "/usr/share/wayland-sessions/rescate.desktop",
        "/etc/pacman.d/hooks/95-celestina-libdisplay-info.hook",
    ] {
        assert!(back.contains(path), "{path}");
    }
}

/// Like [`setup`], with a previous copy ending in `tail` and a `notify-send`.
fn setup_previous(test: &str, fork_tail: &str, tail: &str) -> PathBuf {
    let dir = setup(test, fork_tail);
    stub(&dir, "niri.prev", tail);
    stub(&dir, "notify-send", "exit 0");
    dir
}

#[test]
fn a_survivor_is_kept_as_previous() {
    let dir = setup("survivor", "sleep 2");
    let run = supervise(&dir, &[("KEEP_AFTER", "1")], true);
    assert_eq!(run.log, ["fork --session"]);
    assert_eq!(
        fs::read(dir.join("niri.prev")).expect("kept"),
        fs::read(dir.join("fork")).expect("fork")
    );
}

#[test]
fn an_early_death_keeps_the_old_previous() {
    let dir = setup_previous("kept", "exit 127", "exit 0");
    let before = fs::read(dir.join("niri.prev")).expect("previous");
    supervise(&dir, &[], true);
    assert_eq!(fs::read(dir.join("niri.prev")).expect("previous"), before);
}

#[test]
fn a_failed_fork_runs_the_previous_one() {
    let dir = setup_previous("previous", "exit 127", "exit 0");
    let run = supervise(&dir, &[], true);
    assert_eq!(run.status, Some(0));
    assert_eq!(run.log, ["fork --session", "niri.prev --session"]);
}

#[test]
fn the_previous_session_says_so() {
    let dir = setup_previous("says", "exit 127", "sleep 2");
    let run = supervise(&dir, &[], true);
    assert!(
        run.log.contains(
            &"notify-send niri: estás en la versión anterior La nueva no arrancó (código 127)."
                .to_owned()
        ),
        "{:?}",
        run.log
    );
}

#[test]
fn a_failed_previous_runs_the_rescue() {
    let dir = setup_previous("both", "exit 127", "exit 139");
    let run = supervise(&dir, &[], true);
    assert_eq!(
        run.log,
        [
            "fork --session".to_owned(),
            "niri.prev --session".to_owned(),
            CLEARED.to_owned(),
            rescue_line(&dir)
        ]
    );
    assert_eq!(
        run.reason.as_deref(),
        Some("code 127 after 0s\nprevious code 139 after 0s\n")
    );
}

#[test]
fn the_same_file_is_not_tried_twice() {
    let dir = setup("same", "exit 127");
    fs::hard_link(dir.join("fork"), dir.join("niri.prev")).expect("link");
    let run = supervise(&dir, &[], true);
    assert_eq!(
        run.log,
        [
            "fork --session".to_owned(),
            CLEARED.to_owned(),
            rescue_line(&dir)
        ]
    );
}

#[test]
fn the_previous_flag_starts_the_previous_once() {
    let dir = setup_previous("asked", "exit 0", "exit 0");
    // Not in the runtime directory, which goes when the last session does.
    let flag = dir.join("state/celestina/celestina-anterior");
    fs::write(&flag, "").expect("flag");
    let run = supervise(&dir, &[], true);
    assert_eq!(run.log, ["niri.prev --session"]);
    assert!(!flag.exists());
}

#[test]
fn a_fork_that_dies_after_the_window_is_not_kept() {
    let dir = setup_previous("late-death", "sleep 2; exit 1", "exit 0");
    let before = fs::read(dir.join("niri.prev")).expect("previous");
    supervise(&dir, &[("FAIL_WINDOW", "1"), ("KEEP_AFTER", "30")], true);
    assert_eq!(fs::read(dir.join("niri.prev")).expect("previous"), before);
}

#[test]
fn a_previous_asked_for_that_fails_says_so() {
    let dir = setup_previous("asked-fails", "exit 0", "exit 1");
    fs::write(dir.join("state/celestina/celestina-anterior"), "").expect("flag");
    let run = supervise(&dir, &[], true);
    assert_eq!(
        run.log,
        ["niri.prev --session", CLEARED, rescue_line(&dir).as_str()]
    );
    assert_eq!(
        run.reason.as_deref(),
        Some("asked-previous\nprevious code 1 after 0s\n")
    );
}

#[test]
fn the_rescue_menu_has_a_key_that_opens_it_again() {
    let profile = read("rescate.kdl");
    assert!(profile.contains("Mod+M { spawn-sh"));
}

#[test]
fn a_pinned_previous_is_not_replaced() {
    let dir = setup_previous("pinned", "sleep 2", "exit 0");
    fs::write(dir.join("state/celestina/respaldo-fijo"), "").expect("pin");
    let before = fs::read(dir.join("niri.prev")).expect("previous");
    supervise(&dir, &[("KEEP_AFTER", "1")], true);
    assert_eq!(fs::read(dir.join("niri.prev")).expect("previous"), before);
}

#[test]
fn a_pin_without_a_previous_still_keeps_one() {
    let dir = setup("pin-empty", "sleep 2");
    fs::write(dir.join("state/celestina/respaldo-fijo"), "").expect("pin");
    supervise(&dir, &[("KEEP_AFTER", "1")], true);
    assert!(dir.join("niri.prev").exists());
}
