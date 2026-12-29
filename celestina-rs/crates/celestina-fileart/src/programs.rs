//! Linux programs (ELF and shell scripts) to the icon of the installed
//! `.desktop` entry whose `Exec=` runs them.

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use celestina_core::{atomic_file, desktop_entry, CancellationToken};

use crate::ArtError;

const MAX_ENTRIES: usize = 4096;

/// Canonical program path to `Icon=` value.
pub(crate) struct Index(HashMap<PathBuf, String>);

impl Index {
    /// `dirs` are `applications` folders, the user's first; `path` is `$PATH`.
    pub(crate) fn scan(dirs: &[PathBuf], path: &[PathBuf]) -> Index {
        // `None`: entries that run it disagree.
        let mut programs: HashMap<PathBuf, Option<String>> = HashMap::new();
        let scan = desktop_entry::scan(dirs, &CancellationToken::default(), MAX_ENTRIES);
        for entry in scan.map(|scan| scan.entries).unwrap_or_default() {
            if entry.hidden || entry.icon.is_empty() {
                continue;
            }
            let Some(argv) = desktop_entry::exec_argv(&entry) else {
                continue;
            };
            if let Some(program) = program_of(&argv, path) {
                programs
                    .entry(program)
                    .and_modify(|icon| {
                        icon.take_if(|icon| *icon != entry.icon);
                    })
                    .or_insert(Some(entry.icon));
            }
        }
        let agreed = programs
            .into_iter()
            .filter_map(|(program, icon)| Some((program, icon?)));
        Index(agreed.collect())
    }

    pub(crate) fn icon_of(&self, file: &Path) -> Option<&str> {
        let file = file.canonicalize().ok()?;
        self.0.get(&file).map(String::as_str)
    }
}

/// The installed entries, read once per process.
pub(crate) fn user_index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let path: Vec<PathBuf> = std::env::var_os("PATH")
            .map(|value| std::env::split_paths(&value).collect())
            .unwrap_or_default();
        Index::scan(&desktop_entry::application_search_dirs(), &path)
    })
}

/// The file an `Exec=` line runs, past `env` with its assignments and past a
/// shell given a script. A line with arguments of its own (`steam URL`,
/// `flatpak run ID`, `wine game.exe`) starts something else through the
/// program and names nothing.
fn program_of(argv: &[String], path: &[PathBuf]) -> Option<PathBuf> {
    let mut words = argv.iter().map(String::as_str);
    let mut word = words.next()?;
    let name = |word: &str| {
        Path::new(word)
            .file_name()
            .and_then(OsStr::to_str)
            .map(str::to_owned)
    };
    if name(word).as_deref() == Some("env") {
        word = words.find(|word| !word.contains('=') && !word.starts_with('-'))?;
    }
    if matches!(name(word).as_deref(), Some("sh" | "bash")) {
        word = words.next().filter(|script| !script.starts_with('-'))?;
    }
    if words.next().is_some() {
        return None;
    }
    let program = Path::new(word);
    let found = if program.is_absolute() {
        program.to_path_buf()
    } else if word.contains('/') {
        return None;
    } else {
        path.iter()
            .map(|dir| dir.join(word))
            .find(|candidate| candidate.is_file())?
    };
    found.canonicalize().ok()
}

/// Whether the content is an ELF file or a script, or the name says script.
pub(crate) fn is_program(path: &Path) -> Result<bool, ArtError> {
    let file = atomic_file::open_regular(path).map_err(ArtError::File)?;
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("sh"))
    {
        return Ok(true);
    }
    let mut magic = Vec::with_capacity(4);
    file.take(4).read_to_end(&mut magic)?;
    Ok(magic == b"\x7fELF" || magic.starts_with(b"#!"))
}
