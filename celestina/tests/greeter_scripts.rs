//! Tests of the greeter's files under `contrib/greetd/` (greeter design §5.5,
//! §6 item 11, §8): the compositor profile, the wrapper greetd starts, and the
//! script that only prints the install commands. The wrapper decides whether a
//! login screen or a niri with its default config (and terminal key binds)
//! starts, so its tests run the real script against stub `niri` and `agreety`
//! programs that record their argv, and look for the one thing that must never
//! happen: niri started without a validation that succeeded.
//!
//! Nothing here runs greetd, `agreety`, the real niri (other than
//! `niri validate -c <file>`, which only parses a file), `sudo` or anything
//! under `/etc`.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn manifest() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn contrib(name: &str) -> PathBuf {
    manifest().join("contrib/greetd").join(name)
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()))
}

/// A fresh directory under the system temp dir, named for the test.
fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("celestina-greeter-{test}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create the scratch directory");
    dir
}

fn write_executable(path: &Path, body: &str, mode: u32) {
    fs::write(path, body).expect("write a stub");
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("chmod a stub");
}

/// A stub that appends `<name> <argv...>` to `$LOG` and, when its first
/// argument is `validate`, exits with `$STUB_VALIDATE` (default 0).
fn recording_stub(dir: &Path, name: &str) -> PathBuf {
    let path = dir.join(name);
    write_executable(
        &path,
        &format!(
            "#!/bin/sh\n\
             printf '{name}' >> \"$LOG\"\n\
             for a in \"$@\"; do printf ' %s' \"$a\" >> \"$LOG\"; done\n\
             printf '\\n' >> \"$LOG\"\n\
             if [ \"${{1:-}}\" = validate ]; then exit \"${{STUB_VALIDATE:-0}}\"; fi\n\
             exit 0\n"
        ),
        0o755,
    );
    path
}

/// What the wrapper is given.
struct Wrapper<'a> {
    niri: &'a Path,
    agreety: &'a Path,
    validate_exit: i32,
    profile: Option<&'a str>,
}

/// Runs the real wrapper; returns its output and the stubs' log lines.
fn run_wrapper(dir: &Path, wrapper: &Wrapper) -> (Output, Vec<String>) {
    let log = dir.join("log");
    let _ = fs::remove_file(&log);
    let mut command = Command::new("/bin/sh");
    command
        .arg(contrib("celestina-greeter-session"))
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("LOG", &log)
        .env("NIRI", wrapper.niri)
        .env("AGREETY", wrapper.agreety)
        // Absent unless the test wrote a stub there: niri starts without it.
        .env("SYSTEMD_CAT", dir.join("systemd-cat"))
        .env("STUB_VALIDATE", wrapper.validate_exit.to_string());
    if let Some(profile) = wrapper.profile {
        command.arg(profile);
    }
    let output = command.output().expect("run the wrapper");
    let lines = fs::read_to_string(&log)
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect();
    (output, lines)
}

#[test]
fn the_wrapper_starts_niri_when_the_profile_validates() {
    let dir = scratch("starts-niri");
    let niri = recording_stub(&dir, "niri");
    let agreety = recording_stub(&dir, "agreety");
    let (output, log) = run_wrapper(
        &dir,
        &Wrapper {
            niri: &niri,
            agreety: &agreety,
            validate_exit: 0,
            profile: Some("/somewhere/profile.kdl"),
        },
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        log,
        [
            "niri validate -c /somewhere/profile.kdl",
            "niri -c /somewhere/profile.kdl"
        ]
    );
}

#[test]
fn the_wrapper_sends_niri_to_the_journal_when_systemd_cat_is_there() {
    let dir = scratch("journal");
    let niri = recording_stub(&dir, "niri");
    let agreety = recording_stub(&dir, "agreety");
    let _ = recording_stub(&dir, "systemd-cat");
    let (output, log) = run_wrapper(
        &dir,
        &Wrapper {
            niri: &niri,
            agreety: &agreety,
            validate_exit: 0,
            profile: Some("/somewhere/profile.kdl"),
        },
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        log,
        [
            "niri validate -c /somewhere/profile.kdl".to_owned(),
            format!(
                "systemd-cat -t celestina-greeter {} -c /somewhere/profile.kdl",
                niri.display()
            ),
        ]
    );
}

#[test]
fn the_wrapper_defaults_to_the_installed_profile() {
    let dir = scratch("default-profile");
    let niri = recording_stub(&dir, "niri");
    let agreety = recording_stub(&dir, "agreety");
    let (output, log) = run_wrapper(
        &dir,
        &Wrapper {
            niri: &niri,
            agreety: &agreety,
            validate_exit: 0,
            profile: None,
        },
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        log,
        [
            "niri validate -c /etc/greetd/celestina-greeter.kdl",
            "niri -c /etc/greetd/celestina-greeter.kdl"
        ]
    );
}

/// An empty argument is no profile at all: the wrapper validates the
/// installed path, and a failed validation still ends in the text login.
#[test]
fn an_empty_argument_takes_the_installed_profile() {
    let dir = scratch("empty-profile");
    let niri = recording_stub(&dir, "niri");
    let agreety = recording_stub(&dir, "agreety");
    for (validate_exit, started) in [
        (0, "niri -c /etc/greetd/celestina-greeter.kdl"),
        (1, "agreety --cmd niri-session"),
    ] {
        let (output, log) = run_wrapper(
            &dir,
            &Wrapper {
                niri: &niri,
                agreety: &agreety,
                validate_exit,
                profile: Some(""),
            },
        );
        assert!(output.status.success(), "{output:?}");
        assert_eq!(
            log,
            [
                "niri validate -c /etc/greetd/celestina-greeter.kdl",
                started
            ],
            "validate exit {validate_exit}"
        );
    }
}

#[test]
fn the_wrapper_falls_back_to_agreety_when_it_does_not() {
    let dir = scratch("falls-back");
    let niri = recording_stub(&dir, "niri");
    let agreety = recording_stub(&dir, "agreety");
    let (output, log) = run_wrapper(
        &dir,
        &Wrapper {
            niri: &niri,
            agreety: &agreety,
            validate_exit: 1,
            profile: Some("/somewhere/profile.kdl"),
        },
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        log,
        [
            "niri validate -c /somewhere/profile.kdl",
            "agreety --cmd niri-session"
        ]
    );
}

#[test]
fn the_wrapper_falls_back_when_niri_is_missing() {
    let dir = scratch("niri-missing");
    let agreety = recording_stub(&dir, "agreety");
    let missing = dir.join("no-such-niri");
    let (output, log) = run_wrapper(
        &dir,
        &Wrapper {
            niri: &missing,
            agreety: &agreety,
            validate_exit: 0,
            profile: Some("/somewhere/profile.kdl"),
        },
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(log, ["agreety --cmd niri-session"]);
}

/// The property the whole wrapper exists for: whatever goes wrong with the
/// validation, niri is not started.
#[test]
fn the_wrapper_never_starts_niri_without_a_successful_validation() {
    let dir = scratch("never-niri");
    let niri = recording_stub(&dir, "niri");
    let agreety = recording_stub(&dir, "agreety");
    let niri_started = |log: &[String]| log.iter().any(|l| l.starts_with("niri -c"));

    // Every way `niri validate` can end other than 0, including the codes a
    // shell gives a program it cannot run or that was killed.
    for code in [1, 2, 3, 100, 126, 127, 130, 137, 255] {
        let (output, log) = run_wrapper(
            &dir,
            &Wrapper {
                niri: &niri,
                agreety: &agreety,
                validate_exit: code,
                profile: Some("/somewhere/profile.kdl"),
            },
        );
        assert!(!niri_started(&log), "exit {code}: {log:?}");
        assert!(output.status.success(), "exit {code}: {output:?}");
        assert_eq!(
            log.last().map(String::as_str),
            Some("agreety --cmd niri-session"),
            "exit {code}"
        );
    }

    // A niri that cannot be run at all (present, not executable).
    let not_executable = dir.join("niri-not-executable");
    write_executable(&not_executable, "#!/bin/sh\nexit 0\n", 0o644);
    let (_, log) = run_wrapper(
        &dir,
        &Wrapper {
            niri: &not_executable,
            agreety: &agreety,
            validate_exit: 0,
            profile: Some("/somewhere/profile.kdl"),
        },
    );
    assert_eq!(log, ["agreety --cmd niri-session"]);

    // A directory where niri should be.
    let (_, log) = run_wrapper(
        &dir,
        &Wrapper {
            niri: &dir,
            agreety: &agreety,
            validate_exit: 0,
            profile: Some("/somewhere/profile.kdl"),
        },
    );
    assert_eq!(log, ["agreety --cmd niri-session"]);

    // The real niri, only ever asked to parse a file: a profile that is not
    // there, one that does not parse, and an unreadable one each end in the
    // text login and never in a niri start (the stub agreety records it, the
    // real niri is not started because validation fails).
    if Path::new("/usr/bin/niri").exists() {
        let real = Path::new("/usr/bin/niri");
        let broken = dir.join("broken.kdl");
        fs::write(&broken, "binds {\n    Mod+T { spawn \"kitty\"; }\n").expect("write");
        let unreadable = dir.join("unreadable.kdl");
        fs::write(&unreadable, "binds {\n}\n").expect("write");
        fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).expect("chmod");
        // Root reads a mode 0 file; the check is only meaningful for others.
        let skip_unreadable = fs::read_to_string(&unreadable).is_ok();
        let missing = dir.join("missing.kdl");
        // No empty argument here: it stands for the installed profile under
        // `/etc`, which exists and validates on a machine where the greeter
        // is installed. `an_empty_argument_takes_the_installed_profile`
        // covers it with stubs.
        let mut cases = vec![
            missing.to_string_lossy().into_owned(),
            broken.to_string_lossy().into_owned(),
        ];
        if !skip_unreadable {
            cases.push(unreadable.to_string_lossy().into_owned());
        }
        for profile in &cases {
            let (output, log) = run_wrapper(
                &dir,
                &Wrapper {
                    niri: real,
                    agreety: &agreety,
                    validate_exit: 0,
                    profile: Some(profile),
                },
            );
            assert!(output.status.success(), "{profile}: {output:?}");
            assert_eq!(log, ["agreety --cmd niri-session"], "{profile}");
        }
    } else {
        eprintln!("/usr/bin/niri is not installed: the real-niri cases were skipped");
    }
}

/// With no `agreety` either, the wrapper ends non-zero and starts nothing
/// with a default config.
#[test]
fn the_wrapper_fails_when_neither_niri_nor_agreety_can_start() {
    let dir = scratch("nothing");
    let niri = recording_stub(&dir, "niri");
    let missing = dir.join("no-such-agreety");
    let (output, log) = run_wrapper(
        &dir,
        &Wrapper {
            niri: &niri,
            agreety: &missing,
            validate_exit: 1,
            profile: Some("/somewhere/profile.kdl"),
        },
    );
    assert!(!output.status.success(), "{output:?}");
    assert_eq!(log, ["niri validate -c /somewhere/profile.kdl"]);
}

/// The script's own text: strict mode, no `eval`, no unquoted expansion, and
/// the one `exec` of niri sits inside the `if` that validates.
#[test]
fn the_wrapper_text_is_strict_posix_sh() {
    let path = contrib("celestina-greeter-session");
    let text = read(&path);
    let code: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert!(text.starts_with("#!/bin/sh\n"));
    assert_eq!(code.first().copied(), Some("set -eu"));
    assert!(
        fs::metadata(&path).expect("stat").permissions().mode() & 0o111 != 0,
        "the wrapper is executable"
    );
    for line in &code {
        assert!(!line.contains("eval"), "{line}");
        assert!(!line.contains('`') && !line.contains("$("), "{line}");
        // Only assignments (no word splitting there) may leave a `$` bare.
        let assignment = line.split_once('=').is_some_and(|(name, _)| {
            !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        });
        if !assignment {
            for (at, _) in line.match_indices('$') {
                assert!(line[..at].ends_with('"'), "unquoted expansion: {line}");
            }
        }
    }
    let exec_niri: Vec<usize> = code
        .iter()
        .enumerate()
        .filter(|(_, l)| l.starts_with("exec \"$NIRI\""))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(exec_niri.len(), 1, "{code:?}");
    let guard = code[..exec_niri[0]]
        .iter()
        .rposition(|l| l.starts_with("if "))
        .expect("an if before the exec");
    assert!(
        code[guard].contains("\"$NIRI\" validate -c \"$profile\""),
        "{}",
        code[guard]
    );
    assert!(
        !code[guard..exec_niri[0]]
            .iter()
            .any(|l| *l == "fi" || l.starts_with("else")),
        "the exec is inside the validating branch"
    );
    // The journal's exec sits in the same branch, right before niri's own.
    assert_eq!(
        code[exec_niri[0] - 1],
        "[ -x \"$SYSTEMD_CAT\" ] && exec \"$SYSTEMD_CAT\" -t celestina-greeter \"$NIRI\" -c \"$profile\""
    );
    assert!(guard < exec_niri[0] - 1);
    // Nothing runs niri but the validation and those two execs; nothing but
    // the wrapper's exec lines starts a program.
    assert_eq!(
        code.iter().filter(|l| l.contains("$NIRI")).count(),
        3,
        "{code:?}"
    );
    assert_eq!(
        code.last().copied(),
        Some("exec \"$AGREETY\" --cmd niri-session")
    );
}

/// The profile's text without comments.
fn profile_code() -> Vec<String> {
    read(&contrib("celestina-greeter.kdl"))
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with("//"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_profile_has_no_bind_and_spawns_only_the_greeter() {
    let code = profile_code();
    // The binds block is there and empty.
    let open = code
        .iter()
        .position(|l| l == "binds {")
        .expect("a binds block");
    assert_eq!(code[open + 1], "}", "binds is not empty: {code:?}");
    let joined = code.join("\n");
    assert!(!joined.contains("Mod+") && !joined.contains("Ctrl+") && !joined.contains("Alt+"));
    assert!(!joined.contains("Return") && !joined.contains("XF86"));
    // One spawn, the greeter then the quit, by absolute paths.
    assert_eq!(joined.matches("spawn").count(), 1, "{joined}");
    assert!(code.contains(
        &"spawn-at-startup \"/bin/sh\" \"-c\" \"/usr/local/bin/celestina-greeter; /usr/bin/niri msg action quit --skip-confirmation\"".to_owned()
    ));
    // What §5.5 lists.
    for line in [
        "hotkey-overlay {",
        "skip-at-startup",
        "xwayland-satellite {",
        "animations {",
        "background-color \"#050608\"",
        "xkb {",
        "numlock",
    ] {
        assert!(code.iter().any(|l| l == line), "{line}");
    }
    assert_eq!(code.iter().filter(|l| l.as_str() == "off").count(), 2);
    let xkb = code.iter().position(|l| l == "xkb {").expect("xkb");
    assert_eq!(
        code[xkb + 1],
        "}",
        "xkb is empty so niri takes the system keymap"
    );
    // No monitor layout in the repository, no window rule, no layer rule.
    for forbidden in ["output ", "window-rule", "layer-rule", "include"] {
        assert!(!joined.contains(forbidden), "{forbidden}");
    }
    // niri accepts it. Only parses a file; the compositor is not started.
    if Path::new("/usr/bin/niri").exists() {
        let output = Command::new("/usr/bin/niri")
            .args(["validate", "-c"])
            .arg(contrib("celestina-greeter.kdl"))
            .output()
            .expect("run niri validate");
        assert!(output.status.success(), "{output:?}");
    } else {
        eprintln!("/usr/bin/niri is not installed: the profile was not validated");
    }
}

#[test]
fn the_greetd_example_names_the_wrapper_and_the_greeter_user() {
    let text = read(&contrib("config.toml.example"));
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .collect();
    assert!(lines.contains(&"[terminal]") && lines.contains(&"vt = 1"));
    assert!(lines.contains(&"[default_session]"));
    assert!(lines.contains(&"command = \"/usr/local/bin/celestina-greeter-session\""));
    assert!(lines.contains(&"user = \"greeter\""));
    assert!(text.contains("# command = \"/usr/bin/agreety --cmd niri-session\""));
}

// ---------------------------------------------------------------------------
// install.sh
// ---------------------------------------------------------------------------

/// Runs `install.sh` with `PATH` pointing at a directory of stubs that
/// record any call to a program that would change the machine. Returns the
/// output and the record (empty when nothing was called).
fn run_install(test: &str, args: &[&str], user: Option<&str>) -> (Output, String) {
    let dir = scratch(test);
    let bin = dir.join("bin");
    fs::create_dir_all(&bin).expect("bin");
    let record = dir.join("record");
    for program in [
        "sudo",
        "install",
        "systemctl",
        "niri",
        "chown",
        "chmod",
        "mkdir",
        "tee",
        "awk",
        "cat",
        "cp",
        "mv",
        "rm",
        "id",
        "dirname",
        "sudoedit",
        "sed",
        "ln",
    ] {
        write_executable(
            &bin.join(program),
            &format!(
                "#!/bin/sh\necho '{program} '\"$*\" >> '{}'\nexit 0\n",
                record.display()
            ),
            0o755,
        );
    }
    let mut command = Command::new("/bin/sh");
    command
        .arg(contrib("install.sh"))
        .args(args)
        .env_clear()
        .env("PATH", &bin)
        .env("HOME", "/home/tester");
    if let Some(user) = user {
        command.env("USER", user);
    }
    let output = command.output().expect("run install.sh");
    let recorded = fs::read_to_string(&record).unwrap_or_default();
    (output, recorded)
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("utf-8")
}

#[test]
fn install_sh_only_prints() {
    let (output, record) = run_install("prints", &[], Some("tester"));
    assert!(output.status.success(), "{output:?}");
    assert_eq!(record, "", "install.sh started a program: {record}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let printed = stdout(&output);

    let repo = manifest().parent().expect("repo root").to_path_buf();
    let release = repo.join("celestina/target/release");
    for expected in [
        // The programs, with the built path.
        format!(
            "sudo install -m 0755 -o root -g root '{}/celestina-greeter' /usr/local/bin/celestina-greeter",
            release.display()
        ),
        format!(
            "sudo install -m 0755 -o root -g root '{}/celestina/contrib/greetd/celestina-greeter-session' /usr/local/bin/celestina-greeter-session",
            repo.display()
        ),
        // The font and the five icons.
        format!(
            "sudo install -m 0644 -o root -g root '{}/celestina-style/fonts/Geist-Variable.ttf' /usr/local/share/celestina/fonts/Geist-Variable.ttf",
            repo.display()
        ),
        "sudo install -d -m 0755 -o greeter -g greeter /var/lib/celestina-greeter".to_owned(),
        "sudo install -d -m 2750 -o tester -g greeter /var/lib/celestina-greeter/backdrop".to_owned(),
        "sudo chmod 2750 /var/lib/celestina-greeter/backdrop".to_owned(),
        "niri validate -c /etc/greetd/celestina-greeter.kdl".to_owned(),
        "sudo systemctl restart greetd".to_owned(),
        "command = \"/usr/local/bin/celestina-greeter-session\"".to_owned(),
        "# command = \"/usr/bin/agreety --cmd niri-session\"".to_owned(),
        "#      command = \"/usr/bin/agreety --cmd niri-session\"".to_owned(),
        "ends the graphical session".to_owned(),
        "MISSING".to_owned(),
        "| sudo tee -a /etc/greetd/celestina-greeter.kdl".to_owned(),
    ] {
        assert!(printed.contains(&expected), "missing {expected:?} in\n{printed}");
    }
    for icon in ["arrow-right", "circle-alert", "moon", "power", "rotate-ccw"] {
        let line = format!(
            "'{}/celestina-style/icons/{icon}.svg' /usr/local/share/celestina/icons/{icon}.svg",
            repo.display()
        );
        assert!(printed.contains(&line), "{line}");
    }
    assert_eq!(printed.matches("systemctl restart greetd").count(), 2);

    // Every file the commands install from the repository is really there.
    for line in printed
        .lines()
        .filter(|l| l.starts_with("sudo install -m "))
    {
        let source = line.split('\'').nth(1).expect("a quoted source");
        if source.ends_with("/celestina-greeter") {
            continue; // the binary exists after a release build
        }
        assert!(Path::new(source).is_file(), "{source} from {line}");
    }
}

#[test]
fn install_sh_script_has_no_command_that_installs() {
    let text = read(&contrib("install.sh"));
    assert!(text.starts_with("#!/bin/sh\n"));
    let code: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    assert!(code.contains(&"set -eu"));
    assert!(
        code.iter().all(|l| !l.contains('`')),
        "a backtick substitution"
    );
    // The one command substitution runs two built-ins.
    for line in &code {
        for (at, _) in line.match_indices("$(") {
            assert!(
                line[at..].starts_with("$(cd \"$here/../../..\" && pwd)"),
                "command substitution: {line}"
            );
        }
    }
    // A word that would change the machine starts no code line: it only
    // appears inside the text printed by `say`, `printf` or the `for` that
    // prints the icon commands.
    let programs = [
        "sudo",
        "install",
        "systemctl",
        "niri",
        "chown",
        "chmod",
        "mkdir",
        "tee",
        "awk",
        "cp",
        "mv",
        "rm",
        "ln",
        "sed",
        "eval",
        "exec",
        "sudoedit",
    ];
    for line in &code {
        let first = line.split_whitespace().next().unwrap_or("");
        assert!(!programs.contains(&first), "{line}");
    }
    // Lines that print: `say`, `printf`; the rest is control flow.
    let allowed = [
        "say",
        "printf",
        "for",
        "done",
        "case",
        "esac",
        "if",
        "fi",
        "exit",
        "set",
        "release=",
        "niri_config=",
        "user=",
        "contrib=",
        "style=",
        "profile=",
        "fonts=",
        "icons=",
        "state=",
        "awk_program=",
        "repo=",
        "here=",
        "}",
        "*)",
        "*/*)",
        ";;",
        "*\"'\"*)",
        "say()",
    ];
    for line in &code {
        assert!(
            allowed.iter().any(|a| line.starts_with(a)) || line.ends_with(";;"),
            "unexpected code line: {line}"
        );
    }
}

#[test]
fn install_sh_needs_a_user_and_prints_nothing_without_one() {
    let (output, record) = run_install("no-user", &[], None);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    assert!(stdout(&output).is_empty());
    assert_eq!(record, "");
}

#[test]
fn install_sh_takes_the_release_directory_and_the_niri_config() {
    let (output, record) = run_install(
        "args",
        &["/opt/build/release", "/tmp/niri.kdl"],
        Some("tester"),
    );
    assert!(output.status.success(), "{output:?}");
    assert_eq!(record, "");
    let printed = stdout(&output);
    assert!(
        printed.contains("'/opt/build/release/celestina-greeter' /usr/local/bin/celestina-greeter")
    );
    assert!(printed.contains("' '/tmp/niri.kdl' | sudo tee -a /etc/greetd/celestina-greeter.kdl"));
    let (output, _) = run_install("quote", &["/opt/it's"], Some("tester"));
    assert_eq!(output.status.code(), Some(2));
    assert!(stdout(&output).is_empty());
}

/// Runs the `awk` line install.sh prints for `config` (with the pipe to
/// `sudo tee` cut off: nothing is written) and returns what it prints.
fn run_awk_line(test: &str, config: &str) -> String {
    let dir = scratch(test);
    let path = dir.join("config.kdl");
    fs::write(&path, config).expect("write the fixture");
    let (output, record) = run_install(
        &format!("{test}-install"),
        &["/opt/release", &path.to_string_lossy()],
        Some("tester"),
    );
    assert_eq!(record, "");
    let printed = stdout(&output);
    let line = printed
        .lines()
        .find(|l| l.starts_with("awk '"))
        .expect("an awk line");
    let (program, pipe) = line.split_once(" | sudo tee ").expect("piped to sudo tee");
    assert!(
        pipe.starts_with("-a /etc/greetd/celestina-greeter.kdl"),
        "{pipe}"
    );
    let ran = Command::new("/bin/sh")
        .arg("-c")
        .arg(program)
        .output()
        .expect("run the awk line");
    assert!(ran.status.success(), "{ran:?}");
    String::from_utf8(ran.stdout).expect("utf-8")
}

/// The `awk` line the script prints copies the `output` blocks of a niri
/// config, nested braces included, and nothing else; the one block with a
/// `mode` gets `focus-at-startup`.
#[test]
fn the_printed_awk_line_copies_only_the_output_blocks() {
    let printed = run_awk_line(
        "awk",
        "// the author's config\n\
         input {\n    keyboard { xkb { layout \"es\" } }\n}\n\
         output \"HDMI-A-1\" {\n    mode \"1920x1080@74.97\"\n    scale 1\n    // a comment with a brace {\n    hot-corners {\n        off\n    }\n    position x=0 y=120\n}\n\
         layout {\n    gaps 8\n}\n\
         /-output \"OLD\" {\n    mode \"7680x4320\"\n}\n\
         output \"DP-1\" { scale 1.5; }\n\
         binds {\n    Mod+T { spawn \"kitty\"; }\n}\n\
         output \"DP-2\"\n{\n    scale 1\n}\n",
    );
    assert_eq!(
        printed,
        "output \"HDMI-A-1\" { focus-at-startup;\n    mode \"1920x1080@74.97\"\n    scale 1\n    // a comment with a brace {\n    hot-corners {\n        off\n    }\n    position x=0 y=120\n}\n\
         output \"DP-1\" { scale 1.5; }\n\
         output \"DP-2\"\n{\n    scale 1\n}\n"
    );
}

/// `focus-at-startup` goes to the output the greeter puts its card on: the
/// most pixels of its `mode` (the greeter counts logical size times the
/// square of the scale, the same number), ties to the name that sorts first;
/// none when a block already says it.
#[test]
fn the_printed_awk_line_focuses_the_largest_output() {
    // The author's layout: DP-1 is 4K at scale 1.5, the others 1080p.
    let author = "output \"HDMI-A-1\" {\n    mode \"1920x1080@74.973\"\n    scale 1\n}\n\
                  output \"DP-1\" {\n    mode \"3840x2160@165.058\"\n    scale 1.5\n}\n\
                  output \"DP-2\" {\n    mode \"1920x1080@119.982\"\n    scale 1\n}\n";
    assert_eq!(
        run_awk_line("awk-author", author),
        author.replace(
            "output \"DP-1\" {\n",
            "output \"DP-1\" { focus-at-startup;\n"
        )
    );
    // A tie goes to the name that sorts first, whatever the order; a
    // one-line block and a brace on its own line take it as well.
    let tie = "output \"DP-2\" { mode \"2560x1440\"; }\n\
               output \"DP-1\"\n{\n    mode \"2560x1440@60\"\n}\n";
    assert_eq!(
        run_awk_line("awk-tie", tie),
        "output \"DP-2\" { mode \"2560x1440\"; }\n\
         output \"DP-1\"\n{ focus-at-startup;\n    mode \"2560x1440@60\"\n}\n"
    );
    let one_line =
        "output \"DP-3\" { mode \"800x600\"; }\noutput \"DP-4\" { mode \"1024x768\"; scale 1; }\n";
    assert_eq!(
        run_awk_line("awk-one-line", one_line),
        "output \"DP-3\" { mode \"800x600\"; }\noutput \"DP-4\" { focus-at-startup; mode \"1024x768\"; scale 1; }\n"
    );
    // A custom mode counts too.
    let custom = "output \"A\" { mode \"1920x1080\"; }\noutput \"B\" { mode custom=true \"3840x2160@60\"; }\n";
    assert_eq!(
        run_awk_line("awk-custom", custom),
        custom.replace("\"B\" {", "\"B\" { focus-at-startup;")
    );
    // The config already chose: it is copied as it is.
    let chosen = "output \"DP-1\" {\n    mode \"3840x2160\"\n}\n\
                  output \"HDMI-A-1\" {\n    mode \"1920x1080\"\n    focus-at-startup\n}\n";
    assert_eq!(run_awk_line("awk-chosen", chosen), chosen);
    // No mode anywhere: nothing measured, nothing added.
    let unmeasured = "output \"DP-1\" {\n    scale 2\n}\n";
    assert_eq!(run_awk_line("awk-unmeasured", unmeasured), unmeasured);
}

// --- The rehearsal (greeter design section 7 and section 6 item 10) ---
//
// `scripts/greeter-rehearsal.sh` runs on the author's live machine, types keys
// and presses the power-off capsule twice. Nothing here runs it: these read
// its text, and each pins one of the rules that keep the run inside its nest
// and away from the real greetd, the real logind and every process it did not
// start.

const REHEARSAL: &str = "scripts/greeter-rehearsal.sh";
const FAKE_GREETD: &str = "crates/celestina-greeter/examples/fake_greetd.rs";
const FAKE_LOGIND: &str = "crates/celestina-greeter/examples/fake_logind.rs";

fn project(relative: &str) -> String {
    read(&manifest().join(relative))
}

/// The rehearsal's lines that are not comments, indentation kept.
fn rehearsal_code() -> Vec<String> {
    project(REHEARSAL)
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .map(str::to_owned)
        .collect()
}

/// The lines between `name() {` and the `}` that closes it at the same
/// indentation, trimmed.
fn body(code: &[String], name: &str) -> Vec<String> {
    let head = format!("{name}() {{");
    let start = code
        .iter()
        .position(|line| line.trim_start().starts_with(&head))
        .unwrap_or_else(|| panic!("no function {name}"));
    let indent = code[start].len() - code[start].trim_start().len();
    let close = format!("{}}}", " ".repeat(indent));
    let length = code[start + 1..]
        .iter()
        .position(|line| *line == close)
        .unwrap_or_else(|| panic!("{name} is not closed"));
    code[start + 1..start + 1 + length]
        .iter()
        .map(|line| line.trim().to_owned())
        .collect()
}

/// The index of the one line of `code` that contains `needle`.
fn only_line(code: &[String], needle: &str) -> usize {
    let found: Vec<usize> = code
        .iter()
        .enumerate()
        .filter(|(_, line)| line.contains(needle))
        .map(|(index, _)| index)
        .collect();
    assert_eq!(found.len(), 1, "lines with {needle:?}: {found:?}");
    found[0]
}

/// A fake's source without its test module and without its comment lines.
fn fake_code(relative: &str) -> String {
    let text = project(relative);
    let production = text.split("#[cfg(test)]").next().unwrap_or_default();
    production
        .lines()
        .filter(|line| !line.trim_start().starts_with("//"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Design section 7 ("never the real greetd"): the socket is a path inside
/// the run directory, whatever the caller exported is dropped first, and the
/// text names no greetd runtime path, nothing under the system's
/// configuration directory and no virtual terminal.
#[test]
fn the_rehearsal_never_names_the_real_greetd_socket_or_etc() {
    let text = project(REHEARSAL);
    for forbidden in [
        "/run/greetd",
        "/etc",
        "/dev/tty",
        "chvt",
        "openvt",
        "XDG_VTNR",
    ] {
        assert!(!text.contains(forbidden), "the rehearsal names {forbidden}");
    }
    let code = rehearsal_code();
    // Dropped before anything else can read it, in every mode of the script.
    let unset = only_line(&code, "unset GREETD_SOCK DBUS_SYSTEM_BUS_ADDRESS");
    let inside = only_line(&code, "if [ \"${GREETER_REHEARSAL_INSIDE:-}\" = 1 ]; then");
    assert!(unset < inside, "the unset comes after the nest's branch");
    for (index, line) in code.iter().enumerate() {
        if index != unset && line.contains("GREETD_SOCK") {
            assert!(
                index > unset,
                "GREETD_SOCK is named before it is unset: {line}"
            );
            assert!(!line.trim_start().starts_with("export"), "{line}");
        }
        if line.contains("GREETD_SOCK=") {
            assert!(
                line.contains("GREETD_SOCK='$work/greetd.sock'"),
                "a socket outside the run directory: {line}"
            );
        }
    }
    // The run directory is a fresh private one.
    only_line(
        &code,
        "work=$(mktemp -d \"${TMPDIR:-/tmp}/celestina-greeter-rehearsal.XXXXXX\")",
    );
    only_line(&code, "umask 077");
    // The fakes name neither, and the fake greetd removes nothing to listen.
    for fake in [FAKE_GREETD, FAKE_LOGIND] {
        let source = project(fake);
        assert!(!source.contains("/run/greetd"), "{fake}");
        assert!(!source.contains("/etc"), "{fake}");
    }
    assert!(!fake_code(FAKE_GREETD).contains("remove_"));
}

/// Safety rule 1: the greeter reaches logind through the system bus, so it is
/// started only with `DBUS_SYSTEM_BUS_ADDRESS` set, on its own command line,
/// to the private bus, whose address was checked to lie in the run directory.
#[test]
fn the_rehearsal_starts_the_greeter_only_with_an_explicit_private_system_bus() {
    let text = project(REHEARSAL);
    for forbidden in [
        "/run/dbus/system_bus_socket",
        "unix:path=/run/dbus",
        "systemctl",
        "loginctl",
        "sudo",
    ] {
        assert!(!text.contains(forbidden), "the rehearsal names {forbidden}");
    }
    let code = rehearsal_code();

    // The one line that starts the greeter: a clean environment, the private
    // bus, then the binary.
    let launch = code[only_line(&code, "'$greeter'")].trim();
    assert!(launch.starts_with("launch=\"env -i "), "{launch}");
    let bus = launch
        .find("DBUS_SYSTEM_BUS_ADDRESS='$bus_address'")
        .expect("the private bus on the greeter's command line");
    assert!(bus < launch.find("'$greeter'").expect("the binary"));
    // Nothing else runs the binary: every other mention tests it, reports it
    // or checks its path.
    for line in &code {
        let trimmed = line.trim();
        if trimmed.contains("\"$greeter\"") || trimmed.contains("$greeter ") {
            assert!(
                [
                    "[ ",
                    "plain_path ",
                    "stale=$(find ",
                    "echo \"greeter-rehearsal: "
                ]
                .iter()
                .any(|start| trimmed.starts_with(start)),
                "a line that may run the greeter: {trimmed}"
            );
        }
    }

    // The variable appears three times: dropped, given to the fake logind,
    // given to the greeter. It is never exported, so nothing inherits it.
    let named: Vec<&str> = code
        .iter()
        .map(|line| line.trim())
        .filter(|line| line.contains("DBUS_SYSTEM_BUS_ADDRESS"))
        .collect();
    assert_eq!(named.len(), 3, "{named:?}");
    assert_eq!(named[0], "unset GREETD_SOCK DBUS_SYSTEM_BUS_ADDRESS");
    assert!(
        named[1].starts_with(
            "env DBUS_SYSTEM_BUS_ADDRESS=\"$bus_address\" \"$fake_logind\" \"$work/logind.report\""
        ),
        "{}",
        named[1]
    );
    assert_eq!(named[2], launch);

    // The address is the daemon's own answer, and it must be the socket this
    // run told it to listen on before anything is started against it.
    only_line(&code, "<listen>unix:path=$work/system-bus</listen>");
    let pinned = only_line(&code, "\"unix:path=$work/system-bus\"*) ;;");
    assert!(
        code[pinned + 1].contains("*) refuse "),
        "{}",
        code[pinned + 1]
    );
    let fake = only_line(
        &code,
        "env DBUS_SYSTEM_BUS_ADDRESS=\"$bus_address\" \"$fake_logind\"",
    );
    let first_nest = only_line(&code, "run_nest login ");
    assert!(pinned < fake && fake < first_nest);

    // The fake logind has no default bus either.
    let logind = fake_code(FAKE_LOGIND);
    assert!(logind.contains("Builder::address(address)"));
    for forbidden in ["Builder::system", "Connection::system", "::session("] {
        assert!(!logind.contains(forbidden), "the fake logind: {forbidden}");
    }
    assert!(logind.contains("return ExitCode::from(2);"));
}

/// Safety rule 1, the proof: no key is typed before the fake logind's report
/// shows this greeter's three probes, waited for 20 s; the helpers that type
/// refuse without the marker only that check writes.
#[test]
fn the_rehearsal_aborts_unless_the_fake_logind_saw_the_greeter() {
    let code = rehearsal_code();
    let proof = body(&code, "require_fake_logind");
    for probe in ["CanSuspend", "CanReboot", "CanPowerOff"] {
        assert!(
            proof
                .iter()
                .any(|line| line.contains(&format!("grep -qx {probe}"))),
            "the proof does not ask for {probe}"
        );
    }
    // 200 steps of 100 ms.
    assert!(proof.contains(&"while [ \"$i\" -lt 200 ]; do".to_owned()));
    assert!(proof.contains(&"sleep 0.1".to_owned()));
    assert_eq!(proof.last().map(String::as_str), Some("return 1"));
    // Only the proof writes the marker.
    let marker = only_line(&code, "> \"$ctl/logind-seen\"");
    assert!(proof.contains(&code[marker].trim().to_owned()));

    // Both helpers that type ask for the marker first, and they are the only
    // lines of the script that run the typing tool.
    let latch = "[ -e \"$ctl/logind-seen\" ] || { say \"REFUSED: a key before the fake logind saw the greeter\"; return 1; }";
    let mut typing = Vec::new();
    for helper in ["keys", "type_secret"] {
        let lines = body(&code, helper);
        assert_eq!(lines.first().map(String::as_str), Some(latch), "{helper}");
        assert_eq!(lines.len(), 2, "{helper}: {lines:?}");
        typing.push(lines[1].clone());
    }
    let runs: Vec<String> = code
        .iter()
        .map(|line| line.trim().to_owned())
        .filter(|line| line.contains(" wtype "))
        .filter(|line| !line.starts_with("for tool in "))
        .collect();
    assert_eq!(runs, typing);

    // Each nest's probe starts with the proof and stops there without it.
    for (phase, step) in [("phase_login", "G-1"), ("phase_fatal", "G-7")] {
        let lines = body(&code, phase);
        assert_eq!(
            lines.first().map(String::as_str),
            Some("require_fake_logind \\"),
            "{phase}"
        );
        assert!(
            lines[1].starts_with(&format!("|| {{ fail {step} ")) && lines[1].ends_with("return; }"),
            "{}",
            lines[1]
        );
    }
    // The second nest types nothing at all.
    let fatal = body(&code, "step_g7");
    assert!(!fatal
        .iter()
        .any(|line| line.starts_with("keys ") || line.starts_with("type_secret ")));

    // A failed step fails the run, after the teardown every exit goes through.
    only_line(&code, "passed G-1 G-2 G-3 G-4 G-5 G-6 G-7 || failed=yes");
    only_line(&code, "trap teardown EXIT");
}

/// Safety rule 4: every process is stopped by a pid its launcher recorded,
/// never by name, and the compositor is only asked anything through the
/// nest's own socket.
#[test]
fn the_rehearsal_stops_processes_by_pid_only() {
    let code = rehearsal_code();
    let mut kills = 0;
    for line in &code {
        for word in ["pkill", "killall", "pgrep", "killproc", "xargs", "fuser"] {
            assert!(
                !line.contains(word),
                "the rehearsal finds or kills by name: {line}"
            );
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        for (at, word) in words.iter().enumerate() {
            if *word != "kill" {
                continue;
            }
            kills += 1;
            let target = words[at + 1..]
                .iter()
                .find(|argument| !argument.starts_with('-'))
                .copied()
                .unwrap_or_default();
            assert!(
                target.starts_with("\"$") && target.ends_with('"') && !target.contains('('),
                "kill with a target that is not a recorded pid: {line}"
            );
        }
    }
    assert!(kills >= 3, "{kills} kill commands");

    // A pid is checked to still be the program it was recorded as.
    let stop = body(&code, "stop_pid");
    assert_eq!(
        stop.first().map(String::as_str),
        Some("is_program \"$1\" \"$2\" || return 0")
    );

    // Everything is torn down on any exit.
    only_line(&code, "trap teardown EXIT");
    let teardown = body(&code, "teardown");
    for step in [
        "stop_nest",
        "stop_fakes",
        "stop_bus",
        "rm -rf \"$work/secrets\"",
        "nest_lock_release",
    ] {
        assert!(
            teardown.contains(&step.to_owned()),
            "the teardown lacks {step}"
        );
    }

    // The compositor's IPC: one line, in the helper that refuses an empty
    // socket and the host's.
    let ipc = body(&code, "nest_niri");
    let call = "env NIRI_SOCKET=\"$niri_socket\" \"$niri_binary\" msg \"$@\"";
    assert_eq!(code[only_line(&code, " msg ")].trim(), call);
    assert_eq!(ipc.last().map(String::as_str), Some(call));
    let refusal = ipc
        .iter()
        .position(|line| line.starts_with("''|\"$host_socket\")") && line.ends_with("return 1 ;;"))
        .expect("the helper refuses an empty and the host's socket");
    assert!(refusal < ipc.len() - 1);
    for line in &code {
        assert!(!line.contains("niri msg"), "{line}");
        // And it never starts a compositor itself.
        assert!(!line.contains("\"$niri_binary\" -"), "{line}");
        assert!(
            !line.contains("niri --session") && !line.contains("niri -c"),
            "{line}"
        );
    }
}

/// Safety rule 3: keys and captures go to the nest's display through one
/// helper that refuses the caller's display and an empty one, and a password
/// reaches the typing tool on its standard input and is never printed.
#[test]
fn the_rehearsal_types_only_into_the_nest() {
    let code = rehearsal_code();
    for line in &code {
        let trimmed = line.trim();
        if trimmed.contains("wtype") || trimmed.contains("grim") {
            assert!(
                trimmed.starts_with("for tool in ")
                    || trimmed.starts_with("nest_client \"$nest_display\" wtype ")
                    || trimmed.starts_with("nest_client \"$nest_display\" grim "),
                "a key or a capture outside the helper: {trimmed}"
            );
        }
        assert!(
            !trimmed.contains("set -x") && !trimmed.contains("sh -x"),
            "{trimmed}"
        );
    }
    // The helper: the display is its first argument, refused when it is the
    // host's or empty, checked to be this run's nest, and the only display
    // the client gets.
    let client = body(&code, "nest_client");
    assert_eq!(
        client.first().map(String::as_str),
        Some("client_display=$1")
    );
    let refusal = client
        .iter()
        .position(|line| line.starts_with("''|\"$host_display\")") && line.ends_with("return 1 ;;"))
        .expect("the helper refuses an empty and the host's display");
    let checked = client
        .iter()
        .position(|line| line == "guard \"$client_display\" || return 1")
        .expect("the helper checks the display is the nest's");
    let run = "env -i WAYLAND_DISPLAY=\"$client_display\" XDG_RUNTIME_DIR=\"$XDG_RUNTIME_DIR\" PATH=/usr/bin \"$@\"";
    assert_eq!(client.last().map(String::as_str), Some(run));
    assert!(refusal < checked && checked < client.len() - 1);
    // The check itself: the listener is the niri started with this run's
    // generated configuration.
    let guard = body(&code, "guard");
    assert!(guard.iter().any(|line| line.contains("\"$nest/run.kdl\"")));
    assert!(guard
        .iter()
        .any(|line| line.starts_with("''|\"$host_display\")")));
    // The nest's display is what the nest's niri gave this process.
    only_line(&code, "nest_display=${WAYLAND_DISPLAY:-}");

    // The passwords: standard input, never an argument, never shown.
    let typed = body(&code, "type_secret");
    assert_eq!(
        typed.last().map(String::as_str),
        Some("nest_client \"$nest_display\" wtype -d 15 - < \"$1\" 2>> \"$steps_log\"")
    );
    for line in &code {
        if line.contains("secrets/") {
            for shows in ["cat ", "echo ", "printf ", "say ", "tee "] {
                assert!(
                    !line.contains(shows),
                    "a line that may show a password: {line}"
                );
            }
        }
    }
    // They are random, and searched for in what is kept before they go.
    only_line(
        &code,
        "LC_ALL=C tr -dc 'A-Za-z0-9' < /dev/urandom | head -c \"$2\" > \"$1\"",
    );
    let leaked = only_line(&code, "if leaked; then");
    assert!(code[leaked + 1].contains("failed=yes"));
}

/// Safety rule 5: the nest is the lock rehearsal's kind, under the host-wide
/// nest lock, on a bus of its own, with the host's hardware switched off and
/// the host compositor's IPC untouched.
#[test]
fn the_rehearsal_runs_its_nest_as_the_lock_rehearsal_does() {
    let code = rehearsal_code();
    let sourced = only_line(&code, ". \"$here/nest-run.sh\"");
    let locked = only_line(&code, "nest_lock_acquire \"greeter-rehearsal.sh\"");
    let run_dir = only_line(&code, "work=$(mktemp -d ");
    assert!(sourced < locked && locked < run_dir, "the lock comes first");
    let nest = only_line(&code, "dev-session.sh");
    assert_eq!(
        code[nest].trim(),
        "exec timeout \"$2\" \"$here/dev-session.sh\" --own-bus --monitor none --scale \"$scale\" \\"
    );
    assert_eq!(
        code[nest + 1].trim(),
        "--binary \"$self\" --probe \"$self\" --once \"$nest/run\" -- --nest-hold \\"
    );
    let runner = body(&code, "run_nest");
    for needed in [
        "nest_check",
        "CELESTINA_DDC=0",
        "CELESTINA_BACKLIGHT=0",
        "CELESTINA_NEST_CONFIG=$nest/profile.kdl",
        "nest_register \"$nest_launcher\"",
        "nest_unregister \"$nest_launcher\"",
    ] {
        assert!(
            runner.contains(&needed.to_owned()),
            "run_nest lacks {needed}"
        );
    }
    assert!(runner
        .iter()
        .any(|line| line.ends_with("CELESTINA_NEST_CONFIG CELESTINA_DDC CELESTINA_BACKLIGHT")));
    for line in &code {
        if line.contains("--monitor") {
            assert!(line.contains("--monitor none"), "{line}");
        }
    }
    // The nest's profile is the kiosk profile with its start line replaced.
    only_line(
        &code,
        "profile_source=$project/contrib/greetd/celestina-greeter.kdl",
    );
    let profile = body(&code, "write_profile");
    assert!(profile.contains(&"grep -v '^spawn-at-startup ' \"$profile_source\"".to_owned()));
    assert!(profile.contains(
        &"printf 'spawn-at-startup \"/bin/sh\" \"-c\" \"%s\"\\n' \"$launch\"".to_owned()
    ));
}

/// Safety rule 6 and design section 6 item 10: nothing of the rehearsal can
/// authenticate anyone or start a program on a request, and the fakes carry
/// the marks the artifact check looks for.
#[test]
fn the_rehearsal_and_its_fakes_cannot_authenticate_anyone() {
    for line in rehearsal_code() {
        assert!(!line.to_lowercase().contains("pam"), "{line}");
    }
    for fake in [FAKE_GREETD, FAKE_LOGIND] {
        let source = fake_code(fake);
        assert!(!source.to_lowercase().contains("pam"), "{fake}");
        assert!(!source.contains("Command"), "{fake} starts a program");
        assert!(source.contains("#![forbid(unsafe_code)]"), "{fake}");
    }
    assert!(fake_code(FAKE_GREETD).contains(
        "\"usage: fake_greetd SOCKET PASSWORD_FILE REPORT [START_DELAY_MS [ACCEPT_DELAY_MS]]\""
    ));
    assert!(fake_code(FAKE_LOGIND)
        .contains("\"usage: DBUS_SYSTEM_BUS_ADDRESS=ADDRESS fake_logind REPORT\""));
    // The shell's own example `fake_logind` (the lock's) must not be
    // overwritten in the shared examples directory: the greeter's two have
    // names of their own.
    assert!(manifest().join("examples/fake_logind.rs").is_file());
    let cargo = project("crates/celestina-greeter/Cargo.toml");
    for (name, path) in [
        ("greeter_fake_greetd", "examples/fake_greetd.rs"),
        ("greeter_fake_logind", "examples/fake_logind.rs"),
    ] {
        assert!(
            cargo.contains(&format!(
                "[[example]]\nname = \"{name}\"\npath = \"{path}\"\ntest = true\n"
            )),
            "{name}"
        );
        only_line(&rehearsal_code(), &format!("$bin_dir/examples/{name}"));
    }
}

/// The plan's seven steps: each has one `ok`, a capture named after it, and
/// the script is a POSIX one that parses.
#[test]
fn the_rehearsal_has_seven_steps_each_with_a_capture() {
    let path = manifest().join(REHEARSAL);
    let text = read(&path);
    assert!(text.starts_with("#!/bin/sh\n"));
    assert!(
        fs::metadata(&path).expect("stat").permissions().mode() & 0o111 != 0,
        "dev-session.sh runs the script as the nest's binary and probe"
    );
    let parsed = Command::new("/bin/sh")
        .arg("-n")
        .arg(&path)
        .output()
        .expect("run sh -n");
    assert!(parsed.status.success(), "{parsed:?}");
    let code = rehearsal_code();
    for line in &code {
        assert!(!line.contains("eval ") && !line.contains('`'), "{line}");
    }
    for n in 1..=7 {
        let step = body(&code, &format!("step_g{n}"));
        assert_eq!(
            step.iter()
                .filter(|line| **line == format!("ok G-{n}"))
                .count(),
            1,
            "step_g{n}"
        );
        assert_eq!(
            step.last().map(String::as_str),
            Some(format!("ok G-{n}").as_str())
        );
        assert!(
            step.iter()
                .any(|line| line.starts_with(&format!("shot G-{n} || "))),
            "step_g{n} has no capture"
        );
    }
    only_line(&code, "printf '%s ok\\n' \"$1\" >> \"$results\"");
    only_line(
        &code,
        "printf '%s FAIL: %s\\n' \"$1\" \"$2\" >> \"$results\"",
    );
    // The power-off capsule: nothing recorded after one Enter, exactly one
    // `PowerOff false` after two.
    let power = body(&code, "step_g5");
    let armed = power
        .iter()
        .position(|line| line.starts_with("shot G-5-armed "))
        .expect("the armed capture");
    assert!(power[armed + 1].starts_with("[ -z \"$(actions)\" ] || { fail G-5 "));
    assert!(power
        .iter()
        .any(|line| line.starts_with("[ \"$(actions)\" = \"PowerOff false,\" ] || { fail G-5 ")));
    // The session greetd is asked to start, and the greeter's exit status.
    let login = body(&code, "step_g6");
    assert!(login
        .iter()
        .any(|line| line.contains("start_session [\\\"'niri-session'\\\"],\"")));
    assert!(login
        .iter()
        .any(|line| line.starts_with("[ \"$status\" = 0 ] || { fail G-6 ")));
}

// ---------------------------------------------------------------------------
// The production entries (CEL-I-020, design §7)
// ---------------------------------------------------------------------------

/// The lines of a script that are not comments.
fn script_code(relative: &str) -> Vec<String> {
    read(&manifest().join(relative))
        .lines()
        .filter(|line| !line.trim_start().starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[test]
fn the_production_build_names_the_greeter() {
    let build = script_code("scripts/build-production.sh");
    let greeter: Vec<&String> = build
        .iter()
        .filter(|l| l.contains("celestina-greeter"))
        .collect();
    assert_eq!(greeter.len(), 1, "{greeter:?}");
    assert!(
        greeter[0].contains("cargo build --release --locked -p celestina-greeter"),
        "{}",
        greeter[0]
    );
    // Neither the shell's line nor the lock pair's invocation carries it, and
    // the rehearsal's examples are not built by the production build.
    for line in build.iter().filter(|l| l.contains("cargo build")) {
        if !line.contains("-p celestina-greeter") {
            assert!(!line.contains("celestina-greeter"), "{line}");
        }
        if line.contains("celestina-lock") || line.contains("--bin celestina") {
            assert!(!line.contains("celestina-greeter"), "{line}");
        }
        assert!(!line.contains("--example"), "{line}");
    }
}

#[test]
fn the_verification_checks_the_greeter_artifact() {
    let verify = script_code("scripts/verify-production.sh").join("\n");
    let tests = verify
        .find("test --workspace --locked)")
        .expect("the workspace tests run in the test target");
    let rebuild = verify
        .find("cargo build --release --locked -p celestina-greeter")
        .expect("the greeter is built again with the production command");
    let check = verify
        .rfind("check_greeter_artifact \"$project_root/target/release\"")
        .expect("the greeter check runs");
    assert!(tests < rebuild && rebuild < check);
    let function = verify
        .split("check_greeter_artifact() {")
        .nth(1)
        .expect("the check is defined")
        .split("\n}\n")
        .next()
        .expect("its body");
    for mark in [
        "fake_greetd",
        "fake_logind",
        "greeter-rehearsal",
        "libpam",
        "ldd",
    ] {
        assert!(function.contains(mark), "the check lost {mark}");
    }
    assert!(function.contains("-x \"$greeter\""), "executable bit");
    // The check only reads: it runs none of the greeter.
    assert!(
        !function
            .lines()
            .any(|l| l.trim_start().starts_with("\"$greeter\"")),
        "{function}"
    );
    // The examples are built for the rehearsal only, never in verification.
    assert!(!verify.contains("--example fake-greetd"), "{verify}");
    assert!(!verify.contains("--example fake-logind"), "{verify}");
}

#[test]
fn the_deploy_installs_the_greeter_under_the_prefix_only() {
    let deploy = script_code("scripts/deploy-production.sh");
    let line = deploy
        .iter()
        .find(|l| l.contains("celestina-greeter"))
        .expect("deploy installs the greeter");
    assert!(
        line.contains(
            "production_install_file \"$project_root/target/release/celestina-greeter\" \"$prefix/bin/celestina-greeter\" 0755"
        ),
        "{line}"
    );
    for line in &deploy {
        for system in ["/usr/local", "/etc", "/var/lib", "sudo"] {
            assert!(!line.contains(system), "deploy writes {system}: {line}");
        }
    }
    let status = script_code("scripts/status-production.sh").join("\n");
    assert!(
        status.contains("celestina/target/release/celestina-greeter=$prefix/bin/celestina-greeter")
    );
}
