//! What adding a program makes: its id and record, and a loose program's new
//! prefix and manifest.

use std::{
    fs::{self, File},
    io::Read,
    path::{Path, PathBuf},
};

use pirita_core::{BottleFile, BottleSlug, Home, Program, ProgramId, ProgramSettings};

use crate::library::{runner_layout, unique_dir, Entry, RunnerInfo, StateError};
use crate::manage::{MANIFEST, PREFIX};
use crate::{paths::Dirs, prefix, sandbox};

/// A random UUID from the kernel; falls back to the clock and the process id.
pub fn new_program_id() -> ProgramId {
    let mut text = String::new();
    if let Ok(file) = File::open("/proc/sys/kernel/random/uuid") {
        let _ = file.take(64).read_to_string(&mut text);
    }
    let text = text.trim();
    if text.len() == 36 {
        return ProgramId(text.to_owned());
    }
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    ProgramId(format!("{nanos:032x}-{}", std::process::id()))
}

/// A program for `exe` named after its file, at home in `home`.
pub fn new_program(id: ProgramId, name: &str, exe: PathBuf, home: Home) -> Program {
    Program {
        id,
        name: name.to_owned(),
        exe,
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home,
        settings: ProgramSettings::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

/// The name of a program from its executable's file: `"Factorio"` from `factorio.exe`.
pub fn name_of(exe: &Path) -> String {
    exe.file_stem()
        .map_or_else(String::new, |stem| stem.to_string_lossy().into_owned())
}

/// Makes a loose program's folder: a fresh prefix with `runner`, nothing else,
/// and the manifest that holds `program`. A failure removes the folder.
///
/// # Errors
///
/// [`StateError`] for a prefix that cannot be made or a manifest that cannot be saved.
pub fn create_loose(
    dirs: &Dirs,
    program: &Program,
    runner: &RunnerInfo,
    host_env: &[(String, String)],
) -> Result<Entry, StateError> {
    let slug = BottleSlug::from_name(&program.name);
    fs::create_dir_all(&dirs.loose).map_err(|source| StateError::Io {
        path: dirs.loose.clone(),
        source,
    })?;
    let dir = unique_dir(&dirs.loose, slug.as_str());
    fs::create_dir(&dir).map_err(|source| StateError::Io {
        path: dir.clone(),
        source,
    })?;
    let layout = runner_layout(runner);
    let prefix_dir = dir.join(PREFIX);
    let effective = pirita_core::resolve(&pirita_core::BaseSettings::default(), &program.settings);
    let place = sandbox::Place {
        runner: Some(&layout.dist),
        prefix: &prefix_dir,
        exe: None,
        cwd: &prefix_dir,
    };
    let made = sandbox::from_env(
        dirs,
        host_env.to_vec(),
        &effective,
        place,
        sandbox::Run::Tool,
    )
    .map_err(|error| StateError::Prefix(error.to_string()))
    .and_then(|sandbox| {
        prefix::create(&sandbox, &layout, host_env, &prefix_dir)
            .map_err(|error| StateError::Prefix(error.to_string()))
    })
    .and_then(|()| {
        let mut bottle = pirita_core::Bottle::new(&program.name);
        bottle.base.runner = runner.id.clone();
        let mut file = BottleFile::new(bottle);
        file.loose = true;
        let mut moved = program.clone();
        moved.home = Home::Loose;
        file.programs = vec![moved];
        pirita_core::save(&dir.join(MANIFEST), &file)?;
        Ok(Entry {
            dir: dir.clone(),
            file,
        })
    });
    if made.is_err() {
        let _ = fs::remove_dir_all(&dir);
    }
    made
}
