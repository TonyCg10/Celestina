//! Wine's own tools for a prefix (winecfg, regedit, the uninstaller), run
//! inside the bottle's sandbox.

use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

use celestina_core::CancellationToken;
use pirita_core::launch::RunnerLayout;

use super::child::{self, ChildError, Limits};
use super::sandbox::{Sandbox, SandboxError};

/// A tool stays open as long as the person wants; this only bounds a hung one.
const TOOL_TIMEOUT: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Winecfg,
    Regedit,
    Uninstaller,
}

impl Tool {
    pub const ALL: [Tool; 3] = [Tool::Winecfg, Tool::Regedit, Tool::Uninstaller];

    /// The name Wine knows it by.
    pub fn program(self) -> &'static str {
        match self {
            Tool::Winecfg => "winecfg",
            Tool::Regedit => "regedit",
            Tool::Uninstaller => "uninstaller",
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ToolError {
    #[error(transparent)]
    Sandbox(#[from] SandboxError),
    #[error(transparent)]
    Child(#[from] ChildError),
    #[error("the tool failed: {0}")]
    Failed(String),
}

/// The command that opens `tool` on `prefix`; `env` is the prefix's
/// (`prefix_env`).
///
/// # Errors
///
/// [`SandboxError`].
pub fn command(
    sandbox: &Sandbox,
    runner: &RunnerLayout,
    prefix: &Path,
    tool: Tool,
    env: &[(String, String)],
) -> Result<Command, SandboxError> {
    let inner: [OsString; 2] = [runner.wine.clone().into(), tool.program().into()];
    sandbox.command(&[], &inner, env, prefix)
}

/// Opens `tool` and waits until it is closed or `cancel` is asked.
///
/// # Errors
///
/// [`ToolError`].
pub fn run(
    sandbox: &Sandbox,
    runner: &RunnerLayout,
    prefix: &Path,
    tool: Tool,
    env: &[(String, String)],
    cancel: &CancellationToken,
) -> Result<(), ToolError> {
    let command = command(sandbox, runner, prefix, tool, env)?;
    let limits = Limits {
        timeout: TOOL_TIMEOUT,
        max_output: 64 * 1024,
    };
    let output = child::run(command, limits, Some(cancel), &mut || true)?;
    if output.status.success() {
        Ok(())
    } else {
        Err(ToolError::Failed(output.stderr_tail()))
    }
}
