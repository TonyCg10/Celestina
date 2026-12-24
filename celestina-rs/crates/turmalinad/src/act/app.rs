//! `OpenApp`: the desktop file of an id, started through its `Exec` without
//! a shell (`celestina-core`'s desktop-entry reader and launch argv).

use std::path::PathBuf;

use celestina_core::desktop_entry::{find, launch_argv};
use turmalina_core::DesktopId;

use super::command::Runner;

const SUFFIX: &str = ".desktop";

pub(crate) fn open(runner: &Runner, dirs: &[PathBuf], id: &DesktopId) -> Result<(), String> {
    let id = id.as_str();
    let file = if id.ends_with(SUFFIX) {
        id.to_owned()
    } else {
        format!("{id}{SUFFIX}")
    };
    let entry = find(dirs, &file).ok_or_else(|| format!("{file}: no such application"))?;
    let launch = launch_argv(&entry, &[]).ok_or_else(|| format!("{file}: nothing to run"))?;
    runner.app(&launch.argv, launch.cwd)
}
