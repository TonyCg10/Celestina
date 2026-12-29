//! The watcher's before and after scripts of one launch, with the check that
//! an isolated game cannot change them.

use std::path::{Path, PathBuf};

use pirita_core::program::Program;
use pirita_core::settings::Effective;
use pirita_core::ScriptFault;

use pirita_io::paths::Dirs;
use pirita_io::script::{self, AtLimit, Call, Outcome, LIMIT};

pub(super) struct Scripts {
    program: String,
    folder: PathBuf,
    env: Vec<(String, String)>,
    before: Option<PathBuf>,
    after: Option<PathBuf>,
    /// `None` without scripts. Kept for an unisolated program too: an
    /// isolated game could change its script.
    guard: Option<Guard>,
}

struct Guard {
    dirs: Dirs,
    home: PathBuf,
    /// What the games could write when this one started: its sandbox keeps
    /// those folders however the settings change while it runs.
    places: Vec<PathBuf>,
    /// The after script was already refused at the start.
    after_refused: bool,
}

impl Guard {
    fn places(&self) -> Vec<PathBuf> {
        let runtime = celestina_core::xdg::runtime_dir().ok();
        let mut places = script::writable_places(&self.dirs, &self.home, runtime.as_deref());
        places.extend_from_slice(&self.places);
        places
    }
}

impl Scripts {
    /// Read at the start of a launch, with the after script's first check.
    pub(super) fn new(
        dirs: &Dirs,
        home: &Path,
        program: &Program,
        effective: &Effective,
    ) -> Scripts {
        let before = effective.pre_script.clone();
        let after = effective.post_script.clone();
        let guard = (before.is_some() || after.is_some()).then(|| {
            let mut guard = Guard {
                dirs: dirs.clone(),
                home: home.to_owned(),
                places: Vec::new(),
                after_refused: false,
            };
            guard.places = guard.places();
            guard.after_refused = after
                .as_deref()
                .is_some_and(|after| script::writable_by_game(after, &guard.places));
            guard
        });
        Scripts {
            program: program.name.clone(),
            folder: program.exe.parent().unwrap_or(Path::new("/")).to_owned(),
            env: pirita_io::host_env(),
            before,
            after,
            guard,
        }
    }

    /// Runs the before script; a failure or a cancel keeps the game shut.
    pub(super) fn before(&self, cancelled: &mut dyn FnMut() -> bool) -> Outcome {
        self.before.as_deref().map_or(Outcome::Done, |path| {
            self.run(path, AtLimit::Kill, cancelled)
        })
    }

    /// Runs the after script; what went wrong, for the notice. One still
    /// running after the wait is left to finish.
    pub(super) fn after(&self) -> Option<ScriptFault> {
        let path = self.after.as_deref()?;
        if self.guard.as_ref().is_some_and(|guard| guard.after_refused) {
            return Some(ScriptFault::Writable);
        }
        match self.run(path, AtLimit::Leave, &mut || false) {
            Outcome::Failed(fault) => Some(fault),
            Outcome::Done | Outcome::Cancelled | Outcome::StillRunning => None,
        }
    }

    fn run(&self, path: &Path, at_limit: AtLimit, cancelled: &mut dyn FnMut() -> bool) -> Outcome {
        let checked = match &self.guard {
            Some(guard) => script::checked(path, &guard.places()),
            None => Some(path.to_owned()),
        };
        let Some(real) = checked else {
            eprintln!(
                "pirita: script {} refused: the game could change it",
                path.display()
            );
            return Outcome::Failed(ScriptFault::Writable);
        };
        let call = Call {
            script: &real,
            program: &self.program,
            folder: &self.folder,
            env: &self.env,
        };
        script::run(call, LIMIT, at_limit, cancelled)
    }
}
