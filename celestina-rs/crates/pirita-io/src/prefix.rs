//! Makes a new Wine prefix and puts a launch's DLLs and Proton files into
//! one, as Bottles does before every start.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use pirita_core::launch::{
    new_prefix_steps, prefix_env, DllInstall, FileSync, LaunchPlan, RunnerLayout, Step,
};

use super::child::{self, ChildError, Limits};
use super::sandbox::{Sandbox, SandboxError};

/// Each `wineboot`, and the wait for the files the first one writes late.
pub const STEP_TIMEOUT: Duration = Duration::from_secs(120);

#[derive(Debug, thiserror::Error)]
pub enum PrefixError {
    #[error("{path} already exists")]
    Exists { path: PathBuf },
    #[error(transparent)]
    Child(#[from] ChildError),
    #[error(transparent)]
    Sandbox(#[from] SandboxError),
    #[error("wineboot failed: {0}")]
    Failed(String),
    #[error("the new prefix never wrote {path}")]
    Incomplete { path: PathBuf },
    #[error("{path}: {source}")]
    Io { path: PathBuf, source: io::Error },
}

fn io_error(path: &Path) -> impl FnOnce(io::Error) -> PrefixError + '_ {
    move |source| PrefixError::Io {
        path: path.to_owned(),
        source,
    }
}

/// Creates the prefix `dir` with `runner`, each Wine step in `sandbox`. A
/// failure removes `dir`.
pub fn create(
    sandbox: &Sandbox,
    runner: &RunnerLayout,
    host_env: &[(String, String)],
    dir: &Path,
) -> Result<(), PrefixError> {
    if fs::symlink_metadata(dir).is_ok() {
        return Err(PrefixError::Exists {
            path: dir.to_owned(),
        });
    }
    fs::create_dir_all(dir).map_err(io_error(dir))?;
    let result = run_steps(sandbox, runner, host_env, dir);
    if result.is_err() {
        let _ = fs::remove_dir_all(dir);
    }
    result
}

fn run_steps(
    sandbox: &Sandbox,
    runner: &RunnerLayout,
    host_env: &[(String, String)],
    dir: &Path,
) -> Result<(), PrefixError> {
    let base = prefix_env(host_env, runner, dir).into_vec();
    for step in new_prefix_steps(runner, dir) {
        match step {
            Step::Run { argv, env } => {
                if argv.is_empty() {
                    continue;
                }
                let env: Vec<(String, String)> = base.iter().chain(&env).cloned().collect();
                let command = sandbox.command(&[], &argv, &env, dir)?;
                let limits = Limits {
                    timeout: STEP_TIMEOUT,
                    max_output: 64 * 1024,
                };
                let output = child::run(command, limits, None, &mut || true)?;
                if !output.status.success() {
                    return Err(PrefixError::Failed(output.stderr_tail()));
                }
            }
            Step::WaitFor { paths } => wait_for(&paths)?,
            Step::UnlinkHome { names } => unlink_home(dir, names)?,
        }
    }
    Ok(())
}

fn wait_for(paths: &[PathBuf]) -> Result<(), PrefixError> {
    let start = Instant::now();
    while let Some(missing) = paths.iter().find(|path| !path.exists()) {
        if start.elapsed() >= STEP_TIMEOUT {
            return Err(PrefixError::Incomplete {
                path: missing.clone(),
            });
        }
        thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Wine links `drive_c/users/<user>/<name>` to the person's own folders; a
/// game writing there would write into their home.
fn unlink_home(dir: &Path, names: &[&str]) -> Result<(), PrefixError> {
    let users = dir.join("drive_c/users");
    let Ok(entries) = fs::read_dir(&users) else {
        return Ok(());
    };
    for user in entries.flatten() {
        if user.file_name() == "Public" || !user.file_type().is_ok_and(|kind| kind.is_dir()) {
            continue;
        }
        for name in names {
            let path = user.path().join(name);
            if fs::symlink_metadata(&path).is_ok_and(|data| data.file_type().is_symlink()) {
                fs::remove_file(&path).map_err(io_error(&path))?;
                fs::create_dir(&path).map_err(io_error(&path))?;
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InstallReport {
    pub copied: usize,
    pub linked: usize,
}

/// Copies the plan's DLLs (keeping the first replaced one as `.bck`) and
/// Proton's prefix files. What is already in place is left alone; a DLL the
/// component does not ship is skipped.
pub fn apply_installs(plan: &LaunchPlan) -> Result<InstallReport, PrefixError> {
    let mut report = InstallReport::default();
    for install in &plan.dll_installs {
        if install_dll(install)? {
            report.copied += 1;
        }
    }
    for sync in &plan.proton_sync {
        match sync {
            FileSync::Copy { from, to } => {
                if !from.is_file() || same_size_and_time(from, to) {
                    continue;
                }
                replace_with_copy(from, to, None)?;
                report.copied += 1;
            }
            FileSync::LinkAll {
                from_dir,
                exts,
                to_dir,
            } => report.linked += link_all(from_dir, exts, to_dir)?,
        }
    }
    Ok(report)
}

fn install_dll(install: &DllInstall) -> Result<bool, PrefixError> {
    if !install.from.is_file() || same_bytes(&install.from, &install.to)? {
        return Ok(false);
    }
    let backup = (install.to.is_file() && fs::symlink_metadata(&install.backup).is_err())
        .then_some(install.backup.as_path());
    replace_with_copy(&install.from, &install.to, backup)?;
    Ok(true)
}

/// Copies `from` beside `to`, moves the old `to` to `backup` when given, then
/// renames the copy into place.
fn replace_with_copy(from: &Path, to: &Path, backup: Option<&Path>) -> Result<(), PrefixError> {
    if let Some(parent) = to.parent() {
        fs::create_dir_all(parent).map_err(io_error(parent))?;
    }
    let mut temporary = to.as_os_str().to_owned();
    temporary.push(".pirita-new");
    let temporary = PathBuf::from(temporary);
    // Written through our own handle: a read-only source (a runner's
    // `default_pfx`) would make `fs::copy`'s file read-only too.
    let copied = (|| {
        let mut source = File::open(from)?;
        let mut target = File::create(&temporary)?;
        io::copy(&mut source, &mut target)?;
        let data = source.metadata()?;
        // The source's mode (an executable stays one), plus owner write so a
        // later run can replace it.
        let mode = std::os::unix::fs::PermissionsExt::mode(&data.permissions()) | 0o200;
        target.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(mode))?;
        target.set_modified(data.modified()?)
    })()
    .map_err(io_error(&temporary));
    let placed = copied.and_then(|()| {
        if let Some(backup) = backup {
            fs::rename(to, backup).map_err(io_error(backup))?;
        }
        fs::rename(&temporary, to).map_err(|error| {
            // The prefix keeps its file: the backup goes back in place.
            if let Some(backup) = backup {
                let _ = fs::rename(backup, to);
            }
            io_error(to)(error)
        })
    });
    if placed.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    placed
}

fn same_size_and_time(from: &Path, to: &Path) -> bool {
    match (fs::metadata(from), fs::metadata(to)) {
        (Ok(a), Ok(b)) => {
            a.len() == b.len()
                && a.modified().ok().is_some()
                && a.modified().ok() == b.modified().ok()
        }
        _ => false,
    }
}

fn same_bytes(a: &Path, b: &Path) -> Result<bool, PrefixError> {
    let (Ok(data_a), Ok(data_b)) = (fs::metadata(a), fs::metadata(b)) else {
        return Ok(false);
    };
    if data_a.len() != data_b.len() {
        return Ok(false);
    }
    let mut file_a = File::open(a).map_err(io_error(a))?;
    let mut file_b = File::open(b).map_err(io_error(b))?;
    let (mut buf_a, mut buf_b) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let read = file_a.read(&mut buf_a).map_err(io_error(a))?;
        if read == 0 {
            return Ok(true);
        }
        file_b.read_exact(&mut buf_b[..read]).map_err(io_error(b))?;
        if buf_a[..read] != buf_b[..read] {
            return Ok(false);
        }
    }
}

fn link_all(from_dir: &Path, exts: &[&str], to_dir: &Path) -> Result<usize, PrefixError> {
    let Ok(entries) = fs::read_dir(from_dir) else {
        return Ok(0);
    };
    fs::create_dir_all(to_dir).map_err(io_error(to_dir))?;
    let mut linked = 0;
    for entry in entries.flatten() {
        let source = entry.path();
        let wanted = source
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| exts.contains(&ext));
        if !wanted || !source.is_file() {
            continue;
        }
        let target = to_dir.join(entry.file_name());
        match fs::symlink_metadata(&target) {
            Ok(data) if !data.file_type().is_symlink() => continue,
            Ok(_) if fs::read_link(&target).is_ok_and(|current| current == source) => continue,
            Ok(_) => fs::remove_file(&target).map_err(io_error(&target))?,
            Err(_) => {}
        }
        std::os::unix::fs::symlink(&source, &target).map_err(io_error(&target))?;
        linked += 1;
    }
    Ok(linked)
}
