//! The watcher of a native Linux program: no runner, prefix, registry or
//! `wineserver`; the rest is [`super::play`], as for a Windows one.

use std::path::{Path, PathBuf};

use pirita_core::launch::{plan_native, NativeCtx};
use pirita_core::program::Program;
use pirita_core::settings::{resolve, BaseSettings};

use pirita_io::controller;
use pirita_io::native::{is_executable, read_head, write_opener, NATIVE_HOME};
use pirita_io::paths::Dirs;
use pirita_io::sandbox::{self, Place, Run, Sandbox, SandboxError};
use pirita_io::tools;
use pirita_io::watch::output;

use super::{centre, gpu, play, scripts, state, token, Play, RunError};

/// The folder of the program's `xdg-open` wrapper.
const OPENERS: &str = "openers";

/// What the watcher knows of the program before preparing it.
pub(super) struct Job<'a> {
    pub dirs: &'a Dirs,
    /// The loose folder holding the manifest and the private home.
    pub home_dir: PathBuf,
    pub program: &'a Program,
    pub base: &'a BaseSettings,
    pub scripts: scripts::Scripts,
}

pub(super) fn watch(job: Job<'_>, marked: &mut Option<state::Marker>) -> Result<(), RunError> {
    let mut program = job.program.clone();
    let effective = resolve(job.base, &program.settings);
    // The sandbox binds real folders: a path through a link would not exist
    // inside it.
    if effective.isolate {
        if let Ok(real) = std::fs::canonicalize(&program.exe) {
            program.exe = real;
        }
    }
    let exe = &program.exe;
    let head =
        read_head(exe).map_err(|error| RunError::Prepare(format!("{}: {error}", exe.display())))?;
    // Said before anything starts: the window offers to give the permission.
    if !is_executable(exe) {
        return Err(RunError::NotExecutable(exe.clone()));
    }
    let host_env = pirita_io::host_env();
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    let private = job.home_dir.join(NATIVE_HOME);
    let openers = write_opener(&job.home_dir.join(OPENERS), &path_var)
        .map_err(|error| eprintln!("pirita: xdg-open wrapper: {error}"))
        .ok()
        .flatten();
    let ctx = NativeCtx {
        home: private.clone(),
        host_env: host_env.clone(),
        gpu: gpu(),
        token: token(),
        tools: tools::check(&path_var).launch(),
        openers,
    };
    let launch = plan_native(job.base, &program, &ctx, &head);
    for warning in &launch.warnings {
        eprintln!("pirita: {warning:?}");
    }
    let host = sandbox::Host::from_env(job.dirs, host_env.clone());
    // As for a Windows game: before its sandbox, kept until the game ends.
    let controller = controller::hold(effective.controller);
    let game_sandbox = if effective.isolate {
        let host = host.as_ref().map_err(|_| SandboxError::NoHost)?;
        game_sandbox(host, job.dirs, &effective, &private, exe, &launch.cwd)?
    } else {
        eprintln!("pirita: {} runs without isolation", job.program.id.0);
        Sandbox::off()
    };
    play(
        Play {
            dirs: job.dirs,
            program: &job.program.id,
            name: job.program.name.clone(),
            detail: crate::copy::CENTRE_NATIVE.to_owned(),
            close: centre::CloseCtx {
                wineserver: None,
                env: Vec::new(),
                dirs: job.dirs.clone(),
                home_dir: job.home_dir.clone(),
                program: job.program.id.clone(),
                sandbox: Sandbox::off(),
            },
            host: host.as_ref().ok(),
            host_env: &host_env,
            effective: &effective,
            tools: &ctx.tools,
            sandbox: game_sandbox,
            launch: &launch,
            token: ctx.token.clone(),
            window: || output::FirstWindow::before().native(),
            controller,
            scripts: job.scripts,
        },
        marked,
    )
}

fn game_sandbox(
    host: &sandbox::Host,
    dirs: &Dirs,
    effective: &pirita_core::Effective,
    private: &Path,
    exe: &Path,
    cwd: &Path,
) -> Result<Sandbox, RunError> {
    std::fs::create_dir_all(private)
        .map_err(|error| RunError::Prepare(format!("{}: {error}", private.display())))?;
    Ok(sandbox::sandbox(
        host,
        dirs,
        effective,
        Place {
            runner: None,
            prefix: private,
            exe: Some(exe),
            cwd,
        },
        Run::Game,
    )?)
}
