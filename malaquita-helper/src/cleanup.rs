//! The two cleanups that need root: the package cache (keep the two newest
//! versions of each package, drop partial downloads) and the journal vacuum
//! with its fixed argv.

use std::ffi::OsStr;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use malaquita_proto::cache::{self, CacheFile};
use malaquita_proto::Outcome;
use rustix::fs::{AtFlags, Dir, FileType, Mode, OFlags, ResolveFlags, CWD};

use crate::console::Console;
use crate::trans::{Flags, TransError, Transactions};

/// Versions of each package the cache keeps.
pub const KEEP: usize = 2;

/// The journal vacuum, exactly.
pub const JOURNALCTL: &str = "/usr/bin/journalctl";
pub const JOURNALCTL_ARGS: [&str; 1] = ["--vacuum-size=200M"];

/// Lines of journalctl's output passed on as log events.
const MAX_OUTPUT_LINES: usize = 50;

/// What one cache directory gave back.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Cleaned {
    pub files: u64,
    pub bytes: u64,
    pub failed: u64,
}

/// Cleans every CacheDir while holding libalpm's lock, so no pacman is
/// downloading into it meanwhile.
pub fn clean_cache(trans: &mut dyn Transactions, console: &Console, dirs: &[PathBuf]) -> Outcome {
    if let Err(error) = trans.begin(Flags::default()) {
        return match error {
            TransError::Locked => Outcome::Locked,
            other => Outcome::Failed {
                message: other.to_string(),
            },
        };
    }
    let mut total = Cleaned::default();
    let mut failure = None;
    for dir in dirs {
        match clean_dir(dir) {
            Ok(cleaned) => {
                total.files += cleaned.files;
                total.bytes += cleaned.bytes;
                total.failed += cleaned.failed;
            }
            Err(error) => failure = Some(format!("cannot clean {}: {error}", dir.display())),
        }
    }
    trans.release();
    console.log(&format!(
        "removed {} cached files, {} bytes",
        total.files, total.bytes
    ));
    if total.failed > 0 {
        console.log(&format!(
            "{} cached files could not be removed",
            total.failed
        ));
    }
    match failure {
        Some(message) => Outcome::Failed { message },
        None => Outcome::Done,
    }
}

/// Removes what [`cache::plan_remove`] picks among the regular files directly
/// in `dir`. The directory is opened without following symlinks; entries are
/// examined with `AT_SYMLINK_NOFOLLOW` and unlinked by name relative to it,
/// so a symlink is never followed and nothing outside it is touched.
///
/// # Errors
/// When the directory cannot be opened or read.
pub fn clean_dir(dir: &Path) -> io::Result<Cleaned> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    let fd = rustix::fs::openat2(CWD, dir, flags, Mode::empty(), ResolveFlags::NO_SYMLINKS)?;
    let mut files = Vec::new();
    for entry in Dir::read_from(&fd)? {
        let entry = entry?;
        let name = OsStr::from_bytes(entry.file_name().to_bytes());
        if name == "." || name == ".." {
            continue;
        }
        let Ok(stat) = rustix::fs::statat(&fd, name, AtFlags::SYMLINK_NOFOLLOW) else {
            continue;
        };
        if FileType::from_raw_mode(stat.st_mode) != FileType::RegularFile {
            continue;
        }
        let size = u64::try_from(stat.st_size).unwrap_or(0);
        files.extend(CacheFile::classify(PathBuf::from(name), size));
    }
    let mut cleaned = Cleaned::default();
    for file in cache::plan_remove(&files, KEEP) {
        match rustix::fs::unlinkat(&fd, &file.path, AtFlags::empty()) {
            Ok(()) => {
                cleaned.files += 1;
                cleaned.bytes += file.size;
            }
            Err(_) => cleaned.failed += 1,
        }
    }
    Ok(cleaned)
}

/// Runs a program with a fixed argv; the seam for tests.
pub type Runner<'a> = dyn FnMut(&str, &[&str]) -> io::Result<Output> + 'a;

/// The real runner: absolute program, empty environment, no stdin.
///
/// # Errors
/// When the program cannot be started.
pub fn run_fixed(program: &str, args: &[&str]) -> io::Result<Output> {
    Command::new(program)
        .args(args)
        .env_clear()
        .stdin(Stdio::null())
        .output()
}

/// `journalctl --vacuum-size=200M`; its report goes to the log.
pub fn vacuum_journal(console: &Console, run: &mut Runner<'_>) -> Outcome {
    match run(JOURNALCTL, &JOURNALCTL_ARGS) {
        Ok(output) => {
            let text = [output.stderr.as_slice(), output.stdout.as_slice()].concat();
            String::from_utf8_lossy(&text)
                .lines()
                .take(MAX_OUTPUT_LINES)
                .for_each(|line| console.log(line));
            if output.status.success() {
                Outcome::Done
            } else {
                Outcome::Failed {
                    message: format!("journalctl ended with {}", output.status),
                }
            }
        }
        Err(error) => Outcome::Failed {
            message: format!("cannot run {JOURNALCTL}: {error}"),
        },
    }
}
