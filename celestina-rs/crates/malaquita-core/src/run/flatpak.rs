//! Running `flatpak` as the user: install, uninstall, update and the
//! no-change dry run for unused runtimes.

use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::AtomicBool;

use crate::flatpak::{dry_run_argv, Installation, DRY_RUN_ANSWER};

/// `flatpak install|uninstall|update` arguments without a prompt; `-y` only
/// together with `--noninteractive`.
#[must_use]
pub fn argv(
    verb: &str,
    installation: &Installation,
    remote: Option<&str>,
    reference: &str,
) -> Vec<String> {
    let mut args = vec![
        verb.to_owned(),
        "--noninteractive".to_owned(),
        "-y".to_owned(),
        installation.flag(),
    ];
    args.extend(remote.map(str::to_owned));
    args.push(reference.to_owned());
    args
}

/// Runs one operation, handing each output line to `on_line`; returns the
/// exit code.
///
/// # Errors
/// `flatpak` could not be spawned.
pub fn run(
    program: &Path,
    args: &[String],
    cancel: &AtomicBool,
    on_line: impl FnMut(String),
) -> io::Result<Option<i32>> {
    super::run_lines(Command::new(program).args(args), cancel, on_line)
}

/// `flatpak uninstall --unused` without `-y`: the prompt is answered `n`, so
/// it lists what it would remove and never proceeds. Returns its stdout.
///
/// # Errors
/// `flatpak` could not be spawned.
pub fn unused_dry_run(program: &Path, installation: &Installation) -> io::Result<String> {
    let mut child = Command::new(program)
        .args(&dry_run_argv(installation)[1..])
        .env("LC_ALL", "C")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        // Closing the pipe right after "n" also answers any further prompt.
        let _ = stdin.write_all(DRY_RUN_ANSWER.repeat(3).as_bytes());
    }
    let output = child.wait_with_output()?;
    Ok(String::from_utf8_lossy(&output.stdout[..output.stdout.len().min(256 * 1024)]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::run::testing::{dir, script};

    #[test]
    fn install_is_never_interactive() {
        let _guard = crate::run::testing::lock();
        let args = argv(
            "install",
            &Installation::User,
            Some("flathub"),
            "org.mozilla.firefox",
        );
        assert_eq!(
            args,
            [
                "install",
                "--noninteractive",
                "-y",
                "--user",
                "flathub",
                "org.mozilla.firefox"
            ]
        );
    }

    #[test]
    fn the_dry_run_never_passes_yes_and_answers_no() {
        let _guard = crate::run::testing::lock();
        let d = dir("flatpak");
        let fake = script(
            &d,
            "flatpak",
            "case \"$*\" in *-y*|*noninteractive*) echo PROCEEDED; exit 9;; esac\nprintf 'list\\nProceed? [Y/n]: '; read a; echo \"answer=$a\"",
        );
        let out = unused_dry_run(&fake, &Installation::System).expect("run");
        assert!(out.contains("answer=n"), "{out}");
        assert!(!out.contains("PROCEEDED"));
        let _ = std::fs::remove_dir_all(d);
    }
}
