//! Downloads (threat model 5.6): the file each one is written to, reserved
//! with `O_EXCL | O_NOFOLLOW` so nothing is overwritten; the exec bit
//! stripped when it ends; rows of the panel; when a download must ask.
//! The functions that touch the disk block: call them from a worker.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::{self, Read},
    os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt},
    path::{Path, PathBuf},
};

use berilo_core::download::{classify, folder_refused, numbered, safe_name, Class};
use berilo_engine::{DownloadId, DownloadState, ViewId};

pub mod capture;
pub mod live;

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

/// The folder a person set, on top of the standard one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Folder {
    /// The folder of their own; `None` uses the standard one.
    pub chosen: Option<PathBuf>,
    /// The profile's name, when each profile has a folder of its own.
    pub per_profile: Option<String>,
}

impl Folder {
    /// The folder to write into, made when missing, and whether the chosen
    /// one could not be used (gone, or refused by threat model 5.6, which a
    /// link into a refused folder is too).
    pub fn resolve(
        &self,
        standard: &Path,
        home: &Path,
        data: &Path,
    ) -> io::Result<(PathBuf, bool)> {
        let usable = self.chosen.as_ref().filter(|dir| {
            dir.canonicalize()
                .is_ok_and(|real| real.is_dir() && !folder_refused(&real, home, data))
                && !folder_refused(dir, home, data)
        });
        let fell_back = self.chosen.is_some() && usable.is_none();
        let mut dir = usable.cloned().unwrap_or_else(|| standard.to_path_buf());
        fs::create_dir_all(&dir)?;
        if let Some(profile) = &self.per_profile {
            dir.push(safe_name(profile));
            match fs::DirBuilder::new().mode(0o700).create(&dir) {
                Err(err) if err.kind() != io::ErrorKind::AlreadyExists => return Err(err),
                _ => {}
            }
            // Never follow a link someone left under the profile's name.
            if !fs::symlink_metadata(&dir)?.is_dir() {
                return Err(io::Error::new(io::ErrorKind::NotADirectory, "not a folder"));
            }
        }
        Ok((dir, fell_back))
    }
}

/// Writes a printed page into `dir` under `title`, with the downloads' name
/// rules; nothing is overwritten.
pub fn save_pdf(dir: &Path, title: &str, pdf: &[u8]) -> io::Result<PathBuf> {
    let title = title.replace(['/', '\\'], " ");
    let name = match safe_name(&title) {
        name if title.trim().is_empty() => format!("{name}.pdf"),
        mut name => {
            name.push_str(".pdf");
            name
        }
    };
    let path = reserve(dir, &name)?;
    let written = OpenOptions::new()
        .write(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(&path)
        .and_then(|mut file| io::Write::write_all(&mut file, pdf));
    if let Err(error) = written {
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

/// What a finished file is, from its name, its MIME type and its first bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Finished {
    pub class: Class,
    /// Its content starts as a PDF and its name says so: the name is what
    /// picks the program that opens it.
    pub pdf: bool,
}

/// A download ended at `path`: strips every exec bit and says what it is.
/// Never follows a link.
pub fn finish(path: &Path, mime: &str) -> io::Result<Finished> {
    let mut file = OpenOptions::new()
        .read(true)
        .custom_flags(rustix::fs::OFlags::NOFOLLOW.bits() as i32)
        .open(path)?;
    let mut head = Vec::with_capacity(HEAD_BYTES);
    (&mut file).take(HEAD_BYTES as u64).read_to_end(&mut head)?;
    let mode = file.metadata()?.permissions().mode() & KEPT_MODE;
    file.set_permissions(fs::Permissions::from_mode(mode))?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    Ok(Finished {
        class: classify(name, mime, &head),
        pdf: head.starts_with(b"%PDF-") && name.to_ascii_lowercase().ends_with(".pdf"),
    })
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
    /// From a listed host, let through because the person chose a warning.
    pub dangerous: bool,
    /// Started by the person: real input in its tab came just before it.
    pub gesture: bool,
}

impl Row {
    pub fn actions(&self) -> Vec<Action> {
        match (&self.state, self.class) {
            (DownloadState::Running, _) => vec![Action::Cancel],
            (DownloadState::Done(_), Some(Class::Executable)) => vec![Action::ShowInFolder],
            (DownloadState::Done(_), Some(_)) if self.dangerous => vec![Action::ShowInFolder],
            (DownloadState::Done(_), Some(_)) => vec![Action::Open, Action::ShowInFolder],
            _ => Vec::new(),
        }
    }
}

/// What a tab's second download without new input gets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Many {
    #[default]
    Ask,
    Block,
    Allow,
}

/// What happens to a download that starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gate {
    /// `gesture`: the first since real input in its tab.
    Go {
        gesture: bool,
    },
    Ask,
    Refuse,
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
    pub many: Many,
    /// Opens a PDF the person started once it is whole.
    pub open_pdfs: bool,
}

impl Downloads {
    /// Real input reached `view`.
    pub fn input(&mut self, view: ViewId) {
        self.started_since_input.insert(view, false);
    }

    /// What a download from `view` gets, counting it: one already started
    /// since its last input is the second.
    pub fn gate(&mut self, view: ViewId) -> Gate {
        match self.started_since_input.insert(view, true) {
            Some(true) if self.many == Many::Block => Gate::Refuse,
            Some(true) if self.many == Many::Ask => Gate::Ask,
            _ if self.ask_always => Gate::Ask,
            before => Gate::Go {
                gesture: before == Some(false),
            },
        }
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

    /// [`finish`]'s answer for the row of `path`; `true` when the file opens
    /// now: a PDF the person started, from no listed host.
    pub fn classified(&mut self, path: &Path, finished: Finished) -> bool {
        let Some(row) = self.rows.iter_mut().find(|r| r.path == path) else {
            return false;
        };
        row.class = Some(finished.class);
        self.open_pdfs
            && finished.pdf
            && finished.class != Class::Executable
            && !row.dangerous
            && row.gesture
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
        assert_eq!(
            finish(&path, "application/x-sh")?,
            Finished {
                class: Class::Executable,
                pdf: false
            }
        );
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

    fn row(class: Option<Class>) -> Row {
        Row {
            id: DownloadId(1),
            view: ViewId(1),
            name: "x".to_owned(),
            path: PathBuf::from("/tmp/x"),
            mime: String::new(),
            received: 1,
            total: Some(1),
            state: DownloadState::Done(PathBuf::from("/tmp/x")),
            class,
            dangerous: false,
            gesture: true,
        }
    }

    #[test]
    fn a_row_offers_to_open_only_what_is_safe() {
        let actions = |row: Row| row.actions();
        assert_eq!(
            actions(row(Some(Class::Executable))),
            [Action::ShowInFolder]
        );
        assert_eq!(
            actions(row(Some(Class::Document))),
            [Action::Open, Action::ShowInFolder]
        );
        assert_eq!(
            actions(Row {
                dangerous: true,
                ..row(Some(Class::Document))
            }),
            [Action::ShowInFolder]
        );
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
    fn a_finished_file_opens_only_when_set_and_a_safe_pdf_the_person_started() {
        let pdf = Finished {
            class: Class::Document,
            pdf: true,
        };
        let opens = |open_pdfs, row: Row, finished| {
            let mut downloads = Downloads {
                open_pdfs,
                ..Downloads::default()
            };
            downloads.start(row);
            downloads.classified(Path::new("/tmp/x"), finished)
        };
        assert!(opens(true, row(None), pdf));
        assert!(!opens(false, row(None), pdf), "off by default");
        let other = Finished { pdf: false, ..pdf };
        assert!(!opens(true, row(None), other));
        let program = Finished {
            class: Class::Executable,
            ..pdf
        };
        assert!(!opens(true, row(None), program));
        let dangerous = Row {
            dangerous: true,
            ..row(None)
        };
        assert!(!opens(true, dangerous, pdf));
        let alone = Row {
            gesture: false,
            ..row(None)
        };
        assert!(!opens(true, alone, pdf));
    }

    #[test]
    fn a_pdf_is_told_by_its_content_and_name() -> Result<(), Box<dyn std::error::Error>> {
        let dir = scratch("pdf")?;
        for (name, body, want) in [
            ("a.pdf", "%PDF-1.7\n", true),
            ("b.PDF", "%PDF-1.7\n", true),
            ("c.pdf", "<html>%PDF-", false),
            ("d.html", "%PDF-1.7\n<script>", false),
        ] {
            let path = reserve(&dir, name)?;
            fs::write(&path, body)?;
            assert_eq!(finish(&path, "application/pdf")?.pdf, want, "{name}");
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_second_download_without_input_follows_the_setting() {
        let view = ViewId(3);
        let second = |many| {
            let mut downloads = Downloads {
                many,
                ..Downloads::default()
            };
            assert_eq!(downloads.gate(view), Gate::Go { gesture: false });
            let second = downloads.gate(view);
            downloads.input(view);
            assert_eq!(downloads.gate(view), Gate::Go { gesture: true });
            second
        };
        assert_eq!(second(Many::Ask), Gate::Ask);
        assert_eq!(second(Many::Block), Gate::Refuse);
        assert_eq!(second(Many::Allow), Gate::Go { gesture: false });
    }

    #[test]
    fn ask_always_asks_the_first_download_too() {
        for many in [Many::Ask, Many::Block, Many::Allow] {
            let mut downloads = Downloads {
                ask_always: true,
                many,
                ..Downloads::default()
            };
            let view = ViewId(3);
            downloads.input(view);
            assert_eq!(downloads.gate(view), Gate::Ask);
        }
    }
}

#[cfg(test)]
mod folder_tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("berilo-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let _ = fs::create_dir_all(dir.join("home"));
        dir.join("home")
    }

    #[test]
    fn a_chosen_folder_is_used_and_a_gone_or_refused_one_falls_back() {
        let home = root("folder");
        let (standard, data) = (home.join("Descargas"), home.join("data"));
        let chosen = home.join("mine");
        let _ = fs::create_dir_all(&chosen);
        let _ = fs::create_dir_all(home.join(".config"));
        let _ = std::os::unix::fs::symlink(home.join(".config"), home.join("link"));
        let at = |chosen: &Path| {
            Folder {
                chosen: Some(chosen.to_path_buf()),
                per_profile: None,
            }
            .resolve(&standard, &home, &data)
            .ok()
        };
        assert_eq!(at(&chosen), Some((chosen.clone(), false)));
        for bad in [home.join("gone"), home.join(".config"), home.join("link")] {
            assert_eq!(at(&bad), Some((standard.clone(), true)), "{bad:?}");
        }
        let per = Folder {
            chosen: None,
            per_profile: Some("../Trabajo".into()),
        };
        let (dir, _) = per.resolve(&standard, &home, &data).unwrap_or_default();
        assert_eq!(dir, standard.join("Trabajo"));
        assert_eq!(
            fs::metadata(&dir)
                .map(|m| m.permissions().mode() & 0o777)
                .ok(),
            Some(0o700)
        );
    }

    #[test]
    fn a_printed_page_never_overwrites() {
        let dir = root("print");
        let first = save_pdf(&dir, "a/b: notes", b"one").unwrap_or_default();
        let second = save_pdf(&dir, "a/b: notes", b"two").unwrap_or_default();
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).ok().as_deref(), Some(&b"one"[..]));
        assert_eq!(first.extension().and_then(|e| e.to_str()), Some("pdf"));
    }
}
