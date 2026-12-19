//! Desktop hand-offs: a file to its default handler (`xdg-open`), an
//! application started on paths, and the desktop's terminal in a folder.
//! Everything is spawned detached; a program that cannot start is a message.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::copy;

/// Hands `path` to the desktop's default handler. The launcher is reaped on a
/// throwaway thread; the opened application outlives Siderita.
pub fn open_with_default(path: &Path) -> Result<(), String> {
    spawn_opener("xdg-open", std::slice::from_ref(&path))
}

/// Starts `program PATH`, detached from Siderita's stdio.
pub fn spawn_detached(program: &str, path: &Path) -> Result<(), String> {
    spawn_opener(program, std::slice::from_ref(&path))
}

/// Starts `program` with every path as an argument: the fallback of an «Abrir
/// en» entry when no instance runs, so the new one opens them all itself.
pub fn spawn_detached_all(program: &str, paths: &[PathBuf]) -> Result<(), String> {
    spawn_opener(program, paths)
}

fn spawn_opener<P: AsRef<Path>>(program: &str, paths: &[P]) -> Result<(), String> {
    let child = Command::new(program)
        .args(paths.iter().map(|path| path.as_ref().as_os_str()))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();

    match child {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
            });
            Ok(())
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            Err(copy::missing_launcher(program))
        }
        Err(error) => Err(copy::open_failed(&error.to_string())),
    }
}

/// The terminals tried after `$TERMINAL`, in order.
const TERMINALS: [&str; 8] = [
    "foot",
    "alacritty",
    "kitty",
    "wezterm",
    "gnome-terminal",
    "konsole",
    "xfce4-terminal",
    "xterm",
];

/// Launches an external terminal with its working directory set to `dir`:
/// `$TERMINAL` first, then the common emulators; Siderita embeds none.
pub fn open_terminal_in(dir: &Path) -> Result<(), String> {
    let mut candidates: Vec<String> = Vec::new();
    if let Some(terminal) = std::env::var_os("TERMINAL") {
        candidates.push(terminal.to_string_lossy().into_owned());
    }
    candidates.extend(TERMINALS.iter().map(|name| (*name).to_owned()));

    for program in &candidates {
        let child = Command::new(program)
            .current_dir(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn();
        match child {
            Ok(mut child) => {
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                return Ok(());
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(copy::terminal_failed(&error.to_string())),
        }
    }

    Err(copy::NO_TERMINAL.to_owned())
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    #[test]
    fn spawn_opener_reports_a_missing_launcher() {
        let error = super::spawn_opener(
            "siderita-no-such-launcher-xyz",
            &[Path::new("/tmp/whatever")],
        )
        .err()
        .unwrap_or_default();
        assert!(
            error.contains("siderita-no-such-launcher-xyz"),
            "message should name the missing launcher: {error}"
        );
    }

    #[test]
    fn spawn_opener_launches_an_existing_program() {
        // `true` ignores its argument and exits 0: proves the spawn path and
        // the reaping without needing `xdg-open`.
        assert!(super::spawn_opener("true", &[Path::new("/tmp/whatever")]).is_ok());
    }
}
