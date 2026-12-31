//! Bottle file load and save: TOML, schema 1, unknown keys kept, bounded read, atomic write.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::{Deserialize, Serialize};

use crate::{
    bottle::Bottle,
    program::{ListSection, Program},
};

/// The only schema this build reads and writes.
pub const SCHEMA: u32 = 1;
/// Largest bottle file read or written.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;

/// One bottle's file. A loose program is a file with `loose = true`, its
/// settings in `bottle.base` and a single program whose home is `Loose`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BottleFile {
    pub schema: u32,
    #[serde(default)]
    pub loose: bool,
    pub bottle: Bottle,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub programs: Vec<Program>,
    /// Keys this build does not know, written back untouched.
    #[serde(flatten)]
    pub rest: toml::value::Table,
    /// The loaded file had no `bottle.base.isolate`: a bottle from before isolation.
    #[serde(skip)]
    pub isolation_unset: bool,
}

impl BottleFile {
    pub fn new(bottle: Bottle) -> Self {
        Self {
            schema: SCHEMA,
            loose: false,
            bottle,
            programs: Vec::new(),
            rest: toml::value::Table::new(),
            isolation_unset: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("cannot access {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{path} is larger than {cap} bytes")]
    TooLarge { path: PathBuf, cap: u64 },
    #[error("{path} is not valid UTF-8")]
    NotUtf8 { path: PathBuf },
    #[error("cannot read bottle file {path}: {source}")]
    Decode {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("cannot encode bottle file: {0}")]
    Encode(#[source] toml::ser::Error),
    #[error("unsupported bottle file schema {found:?} (this build reads {SCHEMA})")]
    UnsupportedSchema { found: Option<i64> },
}

fn io(path: &Path) -> impl FnOnce(std::io::Error) -> StoreError + '_ {
    move |source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Reads at most [`MAX_FILE_BYTES`]; a different schema is an error, not a guess.
pub fn load(path: &Path) -> Result<BottleFile, StoreError> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(MAX_FILE_BYTES + 1).read_to_end(&mut bytes))
        .map_err(io(path))?;
    if bytes.len() as u64 > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge {
            path: path.to_path_buf(),
            cap: MAX_FILE_BYTES,
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| StoreError::NotUtf8 {
        path: path.to_path_buf(),
    })?;
    let decode = |source| StoreError::Decode {
        path: path.to_path_buf(),
        source,
    };
    let mut value: toml::Value = toml::from_str(&text).map_err(decode)?;
    let found = value.get("schema").and_then(toml::Value::as_integer);
    if found != Some(i64::from(SCHEMA)) {
        return Err(StoreError::UnsupportedSchema { found });
    }
    let isolation_unset = value
        .get("bottle")
        .and_then(|b| b.get("base"))
        .and_then(|b| b.get("isolate"))
        .is_none();
    split_launchers(&mut value);
    hide_everywhere(&mut value);
    let mut file: BottleFile = value.try_into().map_err(decode)?;
    file.isolation_unset = isolation_unset;
    Ok(file)
}

/// Older imports filed a game's launcher under the game, as `secondary`.
/// Each one becomes a program of its own, right after it, with the game's
/// settings and none of its arguments or art.
fn split_launchers(value: &mut toml::Value) {
    let Some(programs) = value
        .get_mut("programs")
        .and_then(toml::Value::as_array_mut)
    else {
        return;
    };
    for mut game in std::mem::take(programs) {
        let launchers = game.as_table_mut().and_then(|t| t.remove("secondary"));
        let table = game.as_table().cloned();
        programs.push(game);
        let (Some(table), Some(toml::Value::Array(launchers))) = (table, launchers) else {
            continue;
        };
        let id = table.get("id").and_then(toml::Value::as_str).unwrap_or("");
        for (n, launcher) in launchers.iter().enumerate() {
            let (Some(name), Some(exe)) = (launcher.get("name"), launcher.get("exe")) else {
                continue;
            };
            let mut own = table.clone();
            for key in ["cwd", "args", "cover", "cover_origin", "icon", "broken"] {
                own.remove(key);
            }
            own.insert("id".into(), format!("{id}-{}", n + 1).into());
            own.insert("name".into(), name.clone());
            own.insert("exe".into(), exe.clone());
            programs.push(toml::Value::Table(own));
        }
    }
}

/// A program hidden before each section hid on its own, `hidden = true`, is
/// hidden in all of them.
fn hide_everywhere(value: &mut toml::Value) {
    let Some(programs) = value
        .get_mut("programs")
        .and_then(toml::Value::as_array_mut)
    else {
        return;
    };
    for program in programs.iter_mut().filter_map(toml::Value::as_table_mut) {
        let old = program.remove("hidden");
        if old.and_then(|v| v.as_bool()) == Some(true) && !program.contains_key("hidden_in") {
            let all = ListSection::ALL
                .iter()
                .filter_map(|s| toml::Value::try_from(s).ok())
                .collect();
            program.insert("hidden_in".to_owned(), toml::Value::Array(all));
        }
    }
}

/// Writes to a temp file beside `path`, syncs it, then renames over `path`.
pub fn save(path: &Path, file: &BottleFile) -> Result<(), StoreError> {
    if file.schema != SCHEMA {
        return Err(StoreError::UnsupportedSchema {
            found: Some(i64::from(file.schema)),
        });
    }
    // Through `Value` so tables always come after scalars, which toml 0.5 requires.
    let value = toml::Value::try_from(file).map_err(StoreError::Encode)?;
    let text = toml::to_string(&value).map_err(StoreError::Encode)?;
    if text.len() as u64 > MAX_FILE_BYTES {
        return Err(StoreError::TooLarge {
            path: path.to_path_buf(),
            cap: MAX_FILE_BYTES,
        });
    }
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    // One name per call: two threads saving the same file must not share a temp.
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_file_name(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(text.as_bytes())?;
            f.sync_all()
        });
    if let Err(source) = written {
        let _ = fs::remove_file(&tmp);
        return Err(StoreError::Io { path: tmp, source });
    }
    fs::rename(&tmp, path).map_err(|source| {
        let _ = fs::remove_file(&tmp);
        StoreError::Io {
            path: path.to_path_buf(),
            source,
        }
    })
}
