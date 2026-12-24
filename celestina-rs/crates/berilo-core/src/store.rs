//! Session file load and save: JSON, schema 1, unknown keys kept, bounded read, atomic write.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::session::{Session, SCHEMA};

/// Largest session, profile, permission, bookmark or download file read or written (threat model 8.2).
pub const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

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
    #[error("cannot read {path}: {source}")]
    Decode {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("cannot encode: {0}")]
    Encode(#[source] serde_json::Error),
    #[error("cannot read {path}: {source}")]
    DecodeToml {
        path: PathBuf,
        #[source]
        source: toml::de::Error,
    },
    #[error("cannot encode: {0}")]
    EncodeToml(#[source] toml::ser::Error),
    #[error("{path} holds more than {cap} entries")]
    TooMany { path: PathBuf, cap: usize },
    #[error("unsupported session schema {found} (this build reads {SCHEMA})")]
    UnsupportedSchema { found: u32 },
}

/// Reads at most `cap` bytes of `path`; a longer file is an error, not a prefix.
pub(crate) fn read_bounded(path: &Path, cap: u64) -> Result<Vec<u8>, StoreError> {
    let mut bytes = Vec::new();
    File::open(path)
        .and_then(|f| f.take(cap + 1).read_to_end(&mut bytes))
        .map_err(|source| StoreError::Io {
            path: path.to_path_buf(),
            source,
        })?;
    if bytes.len() as u64 > cap {
        return Err(StoreError::TooLarge {
            path: path.to_path_buf(),
            cap,
        });
    }
    Ok(bytes)
}

/// Reads at most [`MAX_FILE_BYTES`] and parses into the typed session; a
/// different schema is an error, not a guess.
pub fn load_session(path: &Path) -> Result<Session, StoreError> {
    let bytes = read_bounded(path, MAX_FILE_BYTES)?;
    let session: Session = serde_json::from_slice(&bytes).map_err(|source| StoreError::Decode {
        path: path.to_path_buf(),
        source,
    })?;
    if session.schema != SCHEMA {
        return Err(StoreError::UnsupportedSchema {
            found: session.schema,
        });
    }
    Ok(session)
}

/// Writes to a 0600 temp file beside `path`, syncs it, then renames over `path`.
pub fn save_session(path: &Path, session: &Session) -> Result<(), StoreError> {
    if session.schema != SCHEMA {
        return Err(StoreError::UnsupportedSchema {
            found: session.schema,
        });
    }
    let bytes = serde_json::to_vec_pretty(session).map_err(StoreError::Encode)?;
    write_atomic(path, &bytes, MAX_FILE_BYTES)
}

/// Atomic 0600 replace of `path` with `bytes`, refused above `cap`.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8], cap: u64) -> Result<(), StoreError> {
    if bytes.len() as u64 > cap {
        return Err(StoreError::TooLarge {
            path: path.to_path_buf(),
            cap,
        });
    }
    write_private(path, bytes).map_err(|source| StoreError::Io {
        path: path.to_path_buf(),
        source,
    })
}

/// Replaces `path` with `bytes`: its folder made 0700 if missing, a 0600
/// temp file beside it (one name per call, so two threads never share one),
/// synced, then renamed over `path`. Blocks; the temp file never stays.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(dir)?;
    }
    let name = path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let tmp = path.with_file_name(format!(
        ".{name}.tmp-{}-{}",
        std::process::id(),
        SEQ.fetch_add(1, Ordering::Relaxed)
    ));
    let written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&tmp)
        .and_then(|mut f| {
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| fs::rename(&tmp, path));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);

    impl Dir {
        fn new(tag: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("berilo-core-{tag}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).expect("test dir");
            Self(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn session_roundtrip_keeps_unknown_keys() {
        let dir = Dir::new("roundtrip");
        let path = dir.0.join("sesion.json");
        let text = r#"{"schema":1,"future":{"a":[1,2]},
            "windows":[{"profile":"p","sidebar":"compact","w_extra":true}],
            "profiles":[{"id":"p","name":"P","p_extra":"x","settings":{"s_extra":3},
              "pinned":[{"id":9,"url":"https://a.example/","t_extra":null}],
              "spaces":[{"id":1,"name":"s","sp_extra":1.5,
                "tabs":[{"id":2,"url":"https://b.example/","state":"sleeping","t_extra":[]}]}]}]}"#;
        fs::write(&path, text).expect("write");
        let session = load_session(&path).expect("load");
        let out = dir.0.join("out.json");
        save_session(&out, &session).expect("save");
        let want: serde_json::Value = serde_json::from_str(text).expect("json");
        let got: serde_json::Value =
            serde_json::from_slice(&fs::read(&out).expect("read")).expect("json");
        assert_eq!(got["future"], want["future"]);
        assert_eq!(got["windows"][0]["w_extra"], true);
        assert_eq!(got["profiles"][0]["p_extra"], "x");
        assert_eq!(got["profiles"][0]["settings"]["s_extra"], 3);
        assert_eq!(
            got["profiles"][0]["pinned"][0]["t_extra"],
            serde_json::Value::Null
        );
        assert_eq!(got["profiles"][0]["spaces"][0]["sp_extra"], 1.5);
        assert_eq!(
            got["profiles"][0]["spaces"][0]["tabs"][0]["state"],
            "sleeping"
        );
        assert_eq!(load_session(&out).expect("reload"), session);
    }

    #[test]
    fn oversized_session_refused() {
        let dir = Dir::new("oversized");
        let path = dir.0.join("sesion.json");
        let mut text = String::from(r#"{"schema":1,"pad":""#);
        text.push_str(&"x".repeat(MAX_FILE_BYTES as usize));
        text.push_str(r#""}"#);
        fs::write(&path, text).expect("write");
        assert!(matches!(
            load_session(&path),
            Err(StoreError::TooLarge { .. })
        ));
    }

    #[test]
    fn other_schema_refused() {
        let dir = Dir::new("schema");
        let path = dir.0.join("sesion.json");
        fs::write(&path, r#"{"schema":2}"#).expect("write");
        assert!(matches!(
            load_session(&path),
            Err(StoreError::UnsupportedSchema { found: 2 })
        ));
    }
}
