//! Tests of the rescue menu (`contrib/session/rescate-menu.sh`): keys in,
//! screen out, every command a stub. Nothing here runs `sudo`, `pacman`,
//! `systemctl`, `journalctl` or niri.
//!
//! language-contract: allow-non-english, the assertions quote the Spanish menu.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn menu() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("contrib/session/rescate-menu.sh")
}

const LOG: &str = "\
[2026-12-10T10:00:00-0500] [ALPM] transaction started
[2026-12-10T10:00:00-0500] [ALPM] upgraded old-one (1-1 -> 2-1)
[2026-12-10T10:00:00-0500] [ALPM] transaction completed
[2026-12-16T14:56:30-0500] [ALPM] transaction started
[2026-12-16T14:56:30-0500] [ALPM] upgraded glibc (2.44-1 -> 2.45-1)
[2026-12-16T14:56:30-0500] [ALPM] installed brand-new (1-1)
[2026-12-16T14:56:30-0500] [ALPM] upgraded mesa (3:26.3.2-3 -> 3:26.3.3-1)
[2026-12-16T14:56:30-0500] [ALPM] transaction completed
[2026-12-17T09:00:00-0500] [ALPM] transaction started
[2026-12-17T09:00:00-0500] [ALPM] installed other (1-1)
[2026-12-17T09:00:00-0500] [ALPM] transaction completed
";

const INSTALLED: &str = "glibc 2.45-1\nmesa 3:26.3.3-1\nold-one 2-1\nit87 2-1\n";

/// `text` without its colour sequences.
fn uncoloured(text: &str) -> String {
    let mut parts = text.split('\x1b');
    let mut plain = parts.next().unwrap_or_default().to_owned();
    for part in parts {
        plain.push_str(part.split_once('m').map_or(part, |(_, rest)| rest));
    }
    plain
}

struct Bench {
    dir: PathBuf,
}

impl Bench {
    /// A directory with stubs for every command, a pacman log and, in the
    /// cache, the old versions of its last upgrade.
    fn new(test: &str) -> Bench {
        let dir =
            std::env::temp_dir().join(format!("celestina-menu-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for sub in ["run", "cache"] {
            fs::create_dir_all(dir.join(sub)).expect("scratch");
        }
        for name in [
            "sudo",
            "pacman",
            "systemctl",
            "journalctl",
            "niri",
            "rebuild",
            "shell",
        ] {
            let path = dir.join(name);
            fs::write(
                &path,
                format!("#!/bin/sh\nprintf '%s\\n' \"{name} $*\" >> \"$LOG\"\n"),
            )
            .expect("stub");
            fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).expect("chmod");
        }
        // `pacman -Q` answers from a file and is not a command run.
        fs::write(
            dir.join("pacman"),
            "#!/bin/sh\nif [ \"$1\" = -Q ]; then grep \"^$2 \" \"$HOME/installed\"; exit; fi\n\
             printf '%s\\n' \"pacman $*\" >> \"$LOG\"\n",
        )
        .expect("stub");
        fs::write(dir.join("installed"), INSTALLED).expect("installed");
        fs::write(dir.join("pacman.log"), LOG).expect("log");
        let bench = Bench { dir };
        bench.cached("glibc-2.44-1-x86_64.pkg.tar.zst");
        bench.cached("mesa-3:26.3.2-3-x86_64_v4.pkg.tar.zst");
        bench.cached("mesa-3:26.3.2-3-x86_64_v4.pkg.tar.zst.sig");
        bench
    }

    fn cached(&self, name: &str) {
        fs::write(self.dir.join("cache").join(name), "").expect("cache file");
    }

    fn reason(&self, text: &str) {
        fs::write(self.dir.join("run/celestina-rescate.motivo"), text).expect("reason");
    }

    fn previous(&self) {
        fs::write(self.dir.join("niri.prev"), "old").expect("previous");
    }

    /// Feeds `keys` to the menu until its input ends; returns the screen and
    /// the commands run.
    fn press(&self, keys: &str) -> (String, Vec<String>) {
        let log = self.dir.join("log");
        let _ = fs::remove_file(&log);
        let stub = |name: &str| self.dir.join(name);
        let mut child = Command::new("/usr/bin/bash")
            .arg(menu())
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &self.dir)
            .env("LOG", &log)
            .env("XDG_RUNTIME_DIR", self.dir.join("run"))
            .env("CELESTINA_NIRI", self.dir.join("niri.fork"))
            .env("PREVIOUS_NIRI", self.dir.join("niri.prev"))
            .env("PACMAN_LOG", self.dir.join("pacman.log"))
            .env("PACMAN_CACHE", self.dir.join("cache"))
            .env("SUDO", stub("sudo"))
            .env("PACMAN", stub("pacman"))
            .env("SYSTEMCTL", stub("systemctl"))
            .env("JOURNALCTL", stub("journalctl"))
            .env("STOCK_NIRI", stub("niri"))
            .env("REBUILD", stub("rebuild"))
            .env("SHELL", stub("shell"))
            .env("SHELLY_LOG", self.dir.join("shelly.log"))
            .env("QUIT_WAIT", "0")
            .env("XDG_STATE_HOME", self.dir.join("state"))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("run the menu");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(keys.as_bytes())
            .expect("type");
        let output = child.wait_with_output().expect("wait");
        assert!(output.status.success(), "{output:?}");
        let ran = fs::read_to_string(&log)
            .unwrap_or_default()
            .lines()
            // The header asks the journal for the error line by itself.
            .filter(|line| !line.ends_with("-o cat"))
            .map(str::to_owned)
            .collect();
        (
            uncoloured(&String::from_utf8(output.stdout).expect("utf-8")),
            ran,
        )
    }
}

#[test]
fn the_header_says_why_the_rescue_runs() {
    let bench = Bench::new("header");
    bench.previous();
    bench.reason("code 127 after 0s\nprevious code 127 after 0s\n");
    let (screen, ran) = bench.press("");
    assert!(screen.contains("(código 127)"), "{screen}");
    assert!(screen.contains("y el anterior tampoco."), "{screen}");
    assert!(screen.contains("(también falló)"), "{screen}");
    assert!(screen.contains("Elige 1-6:"), "{screen}");
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn a_missing_previous_copy_disables_the_first_option() {
    let bench = Bench::new("nocopy");
    bench.reason("code 101 after 0s\n");
    let (screen, ran) = bench.press("1");
    assert!(
        screen.contains("No hay una copia anterior guardada."),
        "{screen}"
    );
    assert!(screen.contains("(no hay copia)"), "{screen}");
    assert!(ran.is_empty(), "{ran:?}");
    assert!(!bench
        .dir
        .join("state/celestina/celestina-anterior")
        .exists());
}

#[test]
fn going_back_leaves_the_flag_and_quits_niri() {
    let bench = Bench::new("back");
    bench.previous();
    bench.reason("requested\n");
    let (screen, ran) = bench.press("1");
    assert!(screen.contains("Has pedido el rescate."), "{screen}");
    assert!(bench
        .dir
        .join("state/celestina/celestina-anterior")
        .exists());
    assert_eq!(ran, ["niri msg action quit --skip-confirmation"]);
}

#[test]
fn rebuild_log_and_terminal_run_their_command_and_return() {
    let bench = Bench::new("simple");
    let (screen, ran) = bench.press("2x45");
    assert_eq!(
        ran,
        ["rebuild ", "journalctl --user -u niri.service -b", "shell "]
    );
    assert!(screen.matches("Elige 1-6:").count() >= 4, "{screen}");
}

#[test]
fn undo_installs_the_old_versions_of_the_last_upgrade() {
    let bench = Bench::new("undo");
    let (screen, ran) = bench.press("31sx");
    assert!(screen.contains("16-12-2026 14:56 · 2 paquetes"), "{screen}");
    assert!(screen.contains("Incluye glibc"), "{screen}");
    let cache = bench.dir.join("cache");
    assert_eq!(
        ran,
        [format!(
            "sudo {} -U {} {}",
            bench.dir.join("pacman").display(),
            cache.join("glibc-2.44-1-x86_64.pkg.tar.zst").display(),
            cache
                .join("mesa-3:26.3.2-3-x86_64_v4.pkg.tar.zst")
                .display()
        )]
    );
}

#[test]
fn undo_runs_nothing_without_a_yes() {
    let bench = Bench::new("cancel");
    let (_, ran) = bench.press("31n");
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn undo_is_all_or_nothing() {
    let bench = Bench::new("missing");
    fs::remove_file(bench.dir.join("cache/glibc-2.44-1-x86_64.pkg.tar.zst")).expect("remove");
    // Another version whose name starts the same does not stand in for it.
    bench.cached("glibc-2.44-1-1-x86_64.pkg.tar.zst");
    let (screen, ran) = bench.press("31sx");
    assert!(
        screen.contains("En la caché falta: glibc 2.44-1"),
        "{screen}"
    );
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn reboot_asks_first() {
    let bench = Bench::new("reboot");
    let (screen, ran) = bench.press("6n6s");
    assert!(screen.contains("¿Reiniciar el equipo? [s/N]"), "{screen}");
    assert_eq!(ran, ["systemctl reboot"]);
}

#[test]
fn the_menu_has_no_path_to_a_command_without_a_key() {
    let bench = Bench::new("noise");
    let (_, ran) = bench.press("x9\n ");
    assert!(ran.is_empty(), "{ran:?}");
    assert!(Path::new(&menu()).exists());
}

#[test]
fn one_package_is_singular() {
    let bench = Bench::new("one");
    let log = "[2026-12-24T16:34:30-0500] [ALPM] transaction started\n\
               [2026-12-24T16:34:30-0500] [ALPM] upgraded it87 (1-1 -> 2-1)\n\
               [2026-12-24T16:34:30-0500] [ALPM] transaction completed\n";
    fs::write(bench.dir.join("pacman.log"), log).expect("log");
    let (screen, _) = bench.press("31x");
    assert!(
        screen.contains("24-12-2026 16:34 · 1 paquete\n"),
        "{screen}"
    );
}

#[test]
fn undo_lists_the_last_updates_newest_first() {
    let bench = Bench::new("list");
    let (screen, ran) = bench.press("3q");
    let newest = screen
        .find("1  16-12-2026 14:56 · 2 paquetes")
        .expect("newest");
    let older = screen
        .find("2  10-12-2026 10:00 · 1 paquete")
        .expect("older");
    assert!(newest < older, "{screen}");
    assert!(!screen.contains("Shelly"), "{screen}");
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn undo_offers_only_the_last_five() {
    let bench = Bench::new("five");
    let log: String = (1..=7)
        .map(|day| {
            format!(
                "[2026-12-0{day}T10:00:00-0500] [ALPM] transaction started\n\
                 [2026-12-0{day}T10:00:00-0500] [ALPM] upgraded p{day} (1-1 -> 2-1)\n\
                 [2026-12-0{day}T10:00:00-0500] [ALPM] transaction completed\n"
            )
        })
        .collect();
    fs::write(bench.dir.join("pacman.log"), log).expect("log");
    let (screen, _) = bench.press("3q");
    assert!(screen.contains("5  03-12-2026"), "{screen}");
    assert!(!screen.contains("02-12-2026"), "{screen}");
}

#[test]
fn undo_says_when_shelly_was_used_after_them() {
    let bench = Bench::new("shelly");
    fs::write(bench.dir.join("shelly.log"), "used now").expect("shelly");
    let (screen, _) = bench.press("3q");
    assert!(screen.contains("Shelly se usó después"), "{screen}");
}

#[test]
fn undo_does_nothing_when_the_system_has_moved_on() {
    let bench = Bench::new("moved");
    // mesa was upgraded again since, and glibc is gone.
    fs::write(bench.dir.join("installed"), "mesa 3:26.3.4-1\n").expect("installed");
    let (screen, ran) = bench.press("31sx");
    assert!(screen.contains("glibc ya no está instalado"), "{screen}");
    assert!(screen.contains("mesa ya está en 3:26.3.4-1"), "{screen}");
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn undo_refuses_after_an_update_cut_short() {
    let bench = Bench::new("cut");
    let log = format!(
        "{LOG}[2026-12-20T09:00:00-0500] [ALPM] transaction started\n\
         [2026-12-20T09:00:00-0500] [ALPM] upgraded mesa (3:26.3.3-1 -> 3:26.3.4-1)\n"
    );
    fs::write(bench.dir.join("pacman.log"), log).expect("log");
    let (screen, ran) = bench.press("31sx");
    assert!(screen.contains("quedó a medias"), "{screen}");
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn an_escape_sequence_is_not_a_choice() {
    let bench = Bench::new("escape");
    bench.previous();
    // Ctrl+Left, byte by byte, ends in characters that are not options.
    let (_, ran) = bench.press("\x1b[1;5D");
    assert!(ran.is_empty(), "{ran:?}");
}

#[test]
fn a_failed_quit_takes_the_flag_back() {
    let bench = Bench::new("quit-fails");
    bench.previous();
    // The quit fails and niri still answers.
    fs::write(bench.dir.join("niri"), "#!/bin/sh\n[ \"$2\" = version ]\n").expect("stub");
    let (screen, _) = bench.press("1x");
    assert!(screen.contains("No se pudo cerrar niri"), "{screen}");
    assert!(!bench
        .dir
        .join("state/celestina/celestina-anterior")
        .exists());
}

#[test]
fn a_quit_that_ends_in_an_error_keeps_the_flag() {
    let bench = Bench::new("quit-eof");
    bench.previous();
    // niri stops before it answers, so the client fails and niri is gone.
    fs::write(bench.dir.join("niri"), "#!/bin/sh\nexit 1\n").expect("stub");
    let (screen, _) = bench.press("1");
    assert!(!screen.contains("No se pudo cerrar niri"), "{screen}");
    assert!(bench
        .dir
        .join("state/celestina/celestina-anterior")
        .exists());
}

#[test]
fn control_c_does_not_close_the_menu() {
    let bench = Bench::new("interrupt");
    let log = bench.dir.join("log");
    let mut child = Command::new("/usr/bin/bash")
        .arg(menu())
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", &bench.dir)
        .env("LOG", &log)
        .env("SYSTEMCTL", bench.dir.join("systemctl"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("run the menu");
    std::thread::sleep(std::time::Duration::from_millis(300));
    Command::new("/usr/bin/kill")
        .args(["-INT", &child.id().to_string()])
        .status()
        .expect("interrupt");
    std::thread::sleep(std::time::Duration::from_millis(100));
    child
        .stdin
        .take()
        .expect("stdin")
        .write_all(b"6s")
        .expect("type");
    assert!(child.wait().expect("wait").success());
    assert_eq!(fs::read_to_string(&log).expect("log"), "systemctl reboot\n");
}
