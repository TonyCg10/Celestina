//! What the zsh hook (`contrib/zsh/celestina-live.zsh`) lets out of the shell:
//! its label function over a table of lines, and the words an interactive
//! shell really hands to `celestina`.

use std::{
    fs,
    io::Write as _,
    os::unix::fs::PermissionsExt as _,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{Duration, Instant},
};

fn hook() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("contrib/zsh/celestina-live.zsh")
}

fn has_zsh() -> bool {
    let found = Command::new("zsh").args(["-f", "-c", "true"]).status();
    let found = found.is_ok_and(|status| status.success());
    if !found {
        eprintln!("skipped: there is no zsh on this machine");
    }
    found
}

/// The label of `line`; `None` when nothing is told.
fn label(line: &str) -> Option<String> {
    let out = Command::new("zsh")
        .args([
            "-f",
            "-c",
            "source \"$1\"; _celestina_live_label \"$2\" && print -rn -- \"$REPLY\"",
            "zsh",
        ])
        .arg(hook())
        .arg(line)
        .output()
        .expect("zsh runs");
    assert!(out.stderr.is_empty(), "{line:?}: {out:?}");
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

#[test]
fn the_label_keeps_no_argument_that_could_be_a_secret() {
    if !has_zsh() {
        return;
    }
    let table: &[(&str, Option<&str>)] = &[
        ("cargo build --release", Some("cargo build --release")),
        ("TOKEN=x curl -H secret https://host", Some("curl")),
        ("mysql -psecret", Some("mysql")),
        ("git clone https://user:secret@host/r", Some("git clone")),
        (
            "A='one secret' B=$(pass show secret) make all",
            Some("make all"),
        ),
        ("keys=(one secret) make", None),
        ("sudo pacman -Syu secret", Some("pacman")),
        ("sudo -p secret make", Some("sudo")),
        (
            "env TOKEN=secret nohup /opt/x/tool --key=secret",
            Some("tool"),
        ),
        ("docker --password secret login", Some("docker --password")),
        ("docker login -p secret", Some("docker login")),
        ("cargo +nightly test -- --secret", Some("cargo test")),
        (
            "cargo run --token=secret --locked",
            Some("cargo run --locked"),
        ),
        ("npm publish; export KEY=secret", Some("npm publish")),
        ("npm ci && secret --secret", Some("npm ci")),
        ("make>secret.log", Some("make")),
        ("go test # --secret", Some("go test")),
        ("make\nsecret", Some("make")),
        ("\\make check", Some("make check")),
        (" cargo build", None),
        ("", None),
        ("https://host/reset/secret", None),
        ("user:secret@host", None),
        ("$(pass show secret) x", None),
        ("'secret words' x", None),
        ("(cd secret && make)", None),
        ("vim secret.txt", None),
        ("sudo vim secret.txt", None),
        ("TOKEN=secret", None),
        ("exec zsh", None),
        ("zsh", None),
        ("bash secret.sh", None),
        ("sudo su", None),
        ("cargo +nightly build", Some("cargo build")),
        ("git +x secret", Some("git")),
    ];
    for (line, want) in table {
        assert_eq!(label(line).as_deref(), *want, "{line:?}");
    }
    let long = format!("cargo build{}", " --locked".repeat(20));
    assert!(label(&long).is_some_and(|label| label.len() <= 64));
}

#[test]
fn an_interactive_shell_hands_over_only_labels() {
    if !has_zsh() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("celestina-zsh-hook-{}", std::process::id()));
    fs::create_dir_all(&dir).expect("a directory");
    let said = dir.join("said");
    let stat = dir.join("stat");
    let fake = dir.join("celestina");
    // One write per call: two of them run at once.
    let script = "#!/bin/sh\nIFS='|'\nprintf '%s|\\n' \"$*\" >>\"$SAID\"\n";
    fs::write(&fake, script).expect("a script");
    fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).expect("executable");
    let path = format!(
        "{}:{}",
        dir.display(),
        std::env::var("PATH").unwrap_or_default()
    );

    // A session of its own has no controlling terminal: with one, `zsh -i`
    // takes the foreground from whoever runs the tests and reads the terminal
    // instead of the pipe.
    let mut shell = Command::new("setsid")
        .args(["--wait", "zsh", "-f", "-i"])
        .env("PATH", path)
        .env("SAID", &said)
        .env("STAT", &stat)
        .env("HISTFILE", "/dev/null")
        .env("WAYLAND_DISPLAY", "wayland-test")
        .env_remove("SSH_CONNECTION")
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("zsh runs");
    let script = format!(
        "print -r -- \"$(</proc/$$/stat)\" >\"$STAT\"\nbig() {{ return 300 }}\nsource '{}'\nTOKEN=secret true -psecret\n true secret\nsecretword123\nfalse\nbig\nexit\n",
        hook().display()
    );
    shell
        .stdin
        .take()
        .expect("a pipe")
        .write_all(script.as_bytes())
        .expect("written");
    shell.wait().expect("zsh ends");

    // The hook does not wait for what it runs.
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut text = String::new();
    while Instant::now() < deadline && text.lines().count() < 7 {
        std::thread::sleep(Duration::from_millis(50));
        text = fs::read_to_string(&said).unwrap_or_default();
    }
    let stat = fs::read_to_string(&stat).unwrap_or_default();
    fs::remove_dir_all(&dir).ok();

    // `pid (zsh) state ppid pgrp session …`
    let fields: Vec<&str> = stat.split_whitespace().collect();
    assert_eq!(
        fields.first(),
        fields.get(5),
        "the shell leads no session: {stat}"
    );
    assert!(!stat.is_empty(), "the shell reported nothing");

    assert!(!text.contains("secret"), "{text}");
    let mut starts: Vec<&str> = text
        .lines()
        .filter(|line| line.starts_with("live|command-start|"))
        .filter_map(|line| line.trim_end_matches('|').rsplit('|').next())
        .collect();
    starts.sort_unstable();
    // `exit` has no end: the shell that dies takes it away.
    assert_eq!(starts, ["big", "exit", "false", "true"], "{text}");
    let failed = text
        .lines()
        .any(|line| line.starts_with("live|command-end|") && line.ends_with("|1|"));
    assert!(failed, "{text}");
    let clamped = text
        .lines()
        .any(|line| line.starts_with("live|command-end|") && line.ends_with("|255|"));
    assert!(clamped, "{text}");
}
