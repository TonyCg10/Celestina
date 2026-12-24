//! Downloads (threat model 5.6): the file each one is written to, reserved
//! with `O_EXCL | O_NOFOLLOW` so nothing is overwritten; the exec bit
//! stripped when it ends; rows of the panel; when a download must ask.
//! The functions that touch the disk block: call them from a worker.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{self, Read},
    os::unix::fs::{OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use berilo_core::download::{classify, numbered, safe_name, Class};
use berilo_engine::{DownloadId, DownloadState, ViewId};

/// Collisions tried before giving up on a name.
const MAX_ATTEMPTS: u32 = 1000;
/// Bytes read to recognise an executable by its content.
const HEAD_BYTES: usize = 64;
/// Mode bits a finished download keeps: never an exec bit.
const KEPT_MODE: u32 = 0o644;

/// Creates an empty file for `suggested` in `dir` and returns its path: the
/// safe name, or its first free numbered form. Never follows a link and
/// never opens an existing file.
pub fn reserve(dir: &Path, suggested: &str) -> io::Result<PathBuf> {
    let name = safe_name(suggested);
    for n in 0..MAX_ATTEMPTS {
        let candidate = dir.join(if n == 0 {
            name.clone()
        } else {
            numbered(&name, n)
        });
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
            .mode(KEPT_MODE)
            .open(&candidate)
        {
            Ok(_) => return Ok(candidate),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(io::Error::new(io::ErrorKind::AlreadyExists, "no free name"))
}

/// A download ended at `path`: strips every exec bit and returns its class
/// (from the name, the MIME type and the first bytes). Never follows a link.
pub fn finish(path: &Path, mime: &str) -> io::Result<Class> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    let mut head = Vec::with_capacity(HEAD_BYTES);
    (&mut file).take(HEAD_BYTES as u64).read_to_end(&mut head)?;
    let mode = file.metadata()?.permissions().mode() & KEPT_MODE;
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    Ok(classify(name, mime, &head))
}

/// What a row offers. Nothing ever opens by itself; an executable only shows
/// its folder.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open,
    ShowInFolder,
    Cancel,
}

/// One row of the downloads panel.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub id: DownloadId,
    pub view: ViewId,
    pub name: String,
    pub path: PathBuf,
    pub mime: String,
    pub received: u64,
    pub total: Option<u64>,
    pub state: DownloadState,
    /// Known once it ended.
    pub class: Option<Class>,
}

impl Row {
    pub fn actions(&self) -> Vec<Action> {
        match (&self.state, self.class) {
            (DownloadState::Running, _) => vec![Action::Cancel],
            (DownloadState::Done(_), Some(Class::Executable)) => vec![Action::ShowInFolder],
            (DownloadState::Done(_), Some(_)) => vec![Action::Open, Action::ShowInFolder],
            _ => Vec::new(),
        }
    }
}

/// The downloads of a window, newest last, and the input rule for a second
/// download from one tab.
#[derive(Debug, Default)]
pub struct Downloads {
    pub rows: Vec<Row>,
    /// Per view: whether a download started since its last real input.
    started_since_input: HashMap<ViewId, bool>,
    /// Ajustes > Descargas > "Preguntar cada vez": every download asks.
    pub ask_always: bool,
}

impl Downloads {
    /// Real input reached `view`.
    pub fn input(&mut self, view: ViewId) {
        self.started_since_input.insert(view, false);
    }

    /// Whether a download from `view` must ask first: one already started
    /// since its last input. Counts this one.
    pub fn must_ask(&mut self, view: ViewId) -> bool {
        let started = self.started_since_input.entry(view).or_insert(false);
        let ask = *started || self.ask_always;
        *started = true;
        ask
    }

    pub fn start(&mut self, row: Row) {
        self.rows.push(row);
    }

    /// The engine reported progress or an end; returns the row's path and
    /// MIME type when it ended whole, for [`finish`] on a worker.
    pub fn update(
        &mut self,
        id: DownloadId,
        received: u64,
        total: Option<u64>,
        state: DownloadState,
    ) -> Option<(PathBuf, String)> {
        let row = self.rows.iter_mut().find(|r| r.id == id)?;
        row.received = received;
        row.total = total;
        let done = matches!(state, DownloadState::Done(_));
        row.state = state;
        done.then(|| (row.path.clone(), row.mime.clone()))
    }

    /// [`finish`]'s answer for the row of `path`.
    pub fn classified(&mut self, path: &Path, class: Class) {
        if let Some(row) = self.rows.iter_mut().find(|r| r.path == path) {
            row.class = Some(class);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("berilo-dl-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn executable_saved_without_exec_bit() -> Result<(), Box<dyn std::error::Error>> {
        let dir = scratch("exec")?;
        let path = reserve(&dir, "install.sh")?;
        fs::write(&path, "#!/bin/sh\necho x\n")?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
        assert_eq!(finish(&path, "application/x-sh")?, Class::Executable);
        let mode = fs::metadata(&path)?.permissions().mode() & 0o777;
        assert_eq!(mode & 0o111, 0, "mode {mode:o}");
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn reserve_never_overwrites_nor_follows_links() -> Result<(), Box<dyn std::error::Error>> {
        let dir = scratch("reserve")?;
        fs::write(dir.join("a.pdf"), "mine")?;
        std::os::unix::fs::symlink("/etc/passwd", dir.join("a (1).pdf"))?;
        let path = reserve(&dir, "../a.pdf")?;
        assert_eq!(path, dir.join("a (2).pdf"));
        assert_eq!(fs::read_to_string(dir.join("a.pdf"))?, "mine");
        let linked = dir.join("link.sh");
        std::os::unix::fs::symlink("/etc/hostname", &linked)?;
        assert!(
            finish(&linked, "").is_err(),
            "finish must not follow a link"
        );
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn download_never_opens() {
        let row = |class| Row {
            id: DownloadId(1),
            view: ViewId(1),
            name: "x".to_owned(),
            path: PathBuf::from("/tmp/x"),
            mime: String::new(),
            received: 1,
            total: Some(1),
            state: DownloadState::Done(PathBuf::from("/tmp/x")),
            class,
        };
        assert_eq!(
            row(Some(Class::Executable)).actions(),
            vec![Action::ShowInFolder]
        );
        assert_eq!(
            row(Some(Class::Document)).actions(),
            vec![Action::Open, Action::ShowInFolder]
        );
        // Finishing reports a class and leaves opening to a click: the
        // module has no path that opens a file.
        let mut downloads = Downloads::default();
        downloads.start(row(None));
        assert_eq!(
            downloads.update(
                DownloadId(1),
                1,
                Some(1),
                DownloadState::Done(PathBuf::from("/tmp/x"))
            ),
            Some((PathBuf::from("/tmp/x"), String::new()))
        );
    }

    #[test]
    fn second_download_without_input_asks() {
        let mut downloads = Downloads::default();
        let view = ViewId(3);
        assert!(!downloads.must_ask(view));
        assert!(downloads.must_ask(view));
        downloads.input(view);
        assert!(!downloads.must_ask(view));
    }

    #[test]
    fn ask_always_asks_the_first_download_too() {
        let mut downloads = Downloads {
            ask_always: true,
            ..Downloads::default()
        };
        let view = ViewId(3);
        downloads.input(view);
        assert!(downloads.must_ask(view));
    }
}
