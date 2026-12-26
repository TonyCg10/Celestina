//! The real `Transactions` over libalpm: callbacks turned into console
//! events and questions, libalpm errors into `TransError`. Only the author's
//! machine runs this path; tests use a fake.

use std::cell::RefCell;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use alpm::{
    Alpm, AnyDownloadEvent, AnyQuestion, CommitData, DownloadEvent, DownloadResult,
    Event as AlpmEvent, LogLevel, PackageReason, PrepareData, Progress, Question, TransFlag,
};
use malaquita_proto::{Name, Stage};
use pacmanconf::Config;

use crate::config::{self, ConfigError};
use crate::console::Console;
use crate::trans::{decide, Asked, Flags, Plan, Reason, Reply, TransError, Transactions};

/// How often a running download reports its bytes.
const DOWNLOAD_TICK: Duration = Duration::from_millis(250);

/// libalpm's debug line for a file conflict: the only safe way to learn the
/// files, because alpm 5.0.2 types the commit error's list as package
/// conflicts and reading it would misread memory.
const CONFLICT_PREFIX: &str = "found file conflict ";

/// Shared by the download, event and progress callbacks.
#[derive(Default)]
struct Meter {
    files_total: u32,
    files_done: u32,
    last_tick: Option<Instant>,
    last_step: Option<(Stage, u32, String)>,
}

pub struct AlpmTransactions {
    handle: Alpm,
}

impl AlpmTransactions {
    /// Opens the handle with the full configuration and wires the callbacks
    /// to `console`.
    ///
    /// # Errors
    /// [`ConfigError`] when the handle cannot be opened or configured.
    pub fn open(config: &Config, console: &Rc<Console>) -> Result<Self, ConfigError> {
        let handle = config::open(config)?;
        wire(&handle, console);
        Ok(Self { handle })
    }
}

fn wire(handle: &Alpm, console: &Rc<Console>) {
    let meter = Rc::new(RefCell::new(Meter::default()));
    handle.set_log_cb(Rc::clone(console), |level, message, console| {
        if level.intersects(LogLevel::ERROR | LogLevel::WARNING) {
            console.log(message);
        } else if let Some(rest) = message.strip_prefix(CONFLICT_PREFIX) {
            if let Some((file, _)) = rest.split_once(", packages ") {
                console.note_conflict(file);
            }
        }
    });
    handle.set_dl_cb(
        (Rc::clone(console), Rc::clone(&meter)),
        |file, event, (console, meter)| {
            on_download(console, &mut meter.borrow_mut(), file, &event);
        },
    );
    handle.set_event_cb(
        (Rc::clone(console), Rc::clone(&meter)),
        |event, (console, meter)| match event.event() {
            AlpmEvent::PkgRetrieveStart(retrieve) => {
                let mut meter = meter.borrow_mut();
                meter.files_total = u32::try_from(retrieve.num()).unwrap_or(u32::MAX);
                meter.files_done = 0;
            }
            AlpmEvent::HookRunStart(hook) => {
                let position = u32::try_from(hook.position()).unwrap_or(u32::MAX);
                let total = u32::try_from(hook.total()).unwrap_or(u32::MAX);
                console.progress(Stage::Hooks, hook.name(), position, total, 0);
            }
            AlpmEvent::ScriptletInfo(info) => console.log(info.line()),
            AlpmEvent::DatabaseMissing(missing) => {
                console.log(&format!("database {} is missing", missing.dbname()));
            }
            AlpmEvent::PacnewCreated(pacnew) => {
                console.log(&format!("installed {}.pacnew", pacnew.file()))
            }
            AlpmEvent::PacsaveCreated(pacsave) => {
                console.log(&format!("saved {}.pacsave", pacsave.file()))
            }
            _ => {}
        },
    );
    handle.set_progress_cb(
        (Rc::clone(console), meter),
        |kind, package, percent, total, current, (console, meter)| {
            let stage = match kind {
                Progress::AddStart
                | Progress::UpgradeStart
                | Progress::DowngradeStart
                | Progress::ReinstallStart => Stage::Install,
                Progress::RemoveStart => Stage::Remove,
                _ => Stage::Verify,
            };
            let done = u32::try_from(current).unwrap_or(u32::MAX);
            let step = (stage, done, package.to_owned());
            let mut meter = meter.borrow_mut();
            // One line per package step and its end, not one per percent.
            if meter.last_step.as_ref() != Some(&step) || percent >= 100 {
                meter.last_step = Some(step);
                console.progress(
                    stage,
                    package,
                    done,
                    u32::try_from(total).unwrap_or(u32::MAX),
                    0,
                );
            }
        },
    );
    handle.set_question_cb(Rc::clone(console), |question, console| {
        answer(console, question)
    });
}

fn on_download(console: &Console, meter: &mut Meter, file: &str, event: &AnyDownloadEvent<'_>) {
    let stage = if file.ends_with(".db") || file.ends_with(".files") || file.ends_with(".db.sig") {
        Stage::Refresh
    } else {
        Stage::Download
    };
    match event.event() {
        DownloadEvent::Progress(progress) => {
            let now = Instant::now();
            if meter
                .last_tick
                .is_some_and(|last| now.duration_since(last) < DOWNLOAD_TICK)
            {
                return;
            }
            meter.last_tick = Some(now);
            let bytes = u64::try_from(progress.downloaded).unwrap_or(0);
            console.progress(stage, file, meter.files_done, meter.files_total, bytes);
        }
        DownloadEvent::Completed(completed) => {
            if completed.result == DownloadResult::Failed {
                console.log(&format!("failed to download {file}"));
                return;
            }
            meter.files_done = meter.files_done.saturating_add(1);
            let bytes = u64::try_from(completed.total).unwrap_or(0);
            console.progress(stage, file, meter.files_done, meter.files_total, bytes);
        }
        DownloadEvent::Init(_) | DownloadEvent::Retry(_) => {}
    }
}

fn answer(console: &Console, question: AnyQuestion<'_>) {
    let asked = match question.question() {
        Question::InstallIgnorepkg(q) => Asked::InstallIgnored {
            package: q.pkg().name().to_owned(),
        },
        Question::Replace(q) => Asked::Replace {
            old: q.oldpkg().name().to_owned(),
            new: q.newpkg().name().to_owned(),
        },
        Question::Conflict(q) => Asked::Conflict {
            package: q.conflict().package1().name().to_owned(),
            conflicting: q.conflict().package2().name().to_owned(),
        },
        Question::Corrupted(q) => Asked::Corrupted {
            file: q.filepath().to_owned(),
        },
        Question::RemovePkgs(q) => Asked::SkipUnresolvable {
            packages: q.packages().iter().map(|p| p.name().to_owned()).collect(),
        },
        Question::SelectProvider(q) => Asked::Provider {
            depend: q.depend().to_string(),
            providers: q.providers().iter().map(|p| p.name().to_owned()).collect(),
        },
        Question::ImportKey(q) => Asked::ImportKey {
            uid: q.uid().to_owned(),
            fingerprint: q.fingerprint().to_owned(),
        },
    };
    let reply = decide(console, asked);
    let yes = reply == Reply::Yes;
    match question.question() {
        Question::InstallIgnorepkg(mut q) => q.set_install(yes),
        Question::Replace(q) => q.set_replace(yes),
        Question::Conflict(mut q) => q.set_remove(yes),
        Question::Corrupted(mut q) => q.set_remove(yes),
        Question::RemovePkgs(mut q) => q.set_skip(yes),
        Question::SelectProvider(mut q) => q.set_index(match reply {
            Reply::Index(index) => index,
            Reply::Yes | Reply::No => 0,
        }),
        Question::ImportKey(mut q) => q.set_import(false),
    }
    // No `set_answer`: it writes the union's first field, which for a
    // provider question is its index and would undo `set_index`.
}

fn from_alpm(error: alpm::Error) -> TransError {
    match error {
        alpm::Error::HandleLock => TransError::Locked,
        alpm::Error::Retrieve
        | alpm::Error::RetrievePrepare
        | alpm::Error::Libcurl
        | alpm::Error::ExternalDownload => TransError::Retrieve(error.to_string()),
        alpm::Error::FileConflicts => TransError::FileConflicts,
        alpm::Error::UnsatisfiedDeps => TransError::Unsatisfied(error.to_string()),
        other => TransError::Failed(other.to_string()),
    }
}

impl Transactions for AlpmTransactions {
    fn refresh(&mut self) -> Result<(), TransError> {
        self.handle
            .syncdbs_mut()
            .update(false)
            .map(|_| ())
            .map_err(from_alpm)
    }

    fn begin(&mut self, flags: Flags) -> Result<(), TransError> {
        let mut alpm_flags = TransFlag::NONE;
        for (on, flag) in [
            (flags.recurse, TransFlag::RECURSE),
            (flags.unneeded, TransFlag::UNNEEDED),
            (flags.no_save, TransFlag::NO_SAVE),
            (flags.all_deps, TransFlag::ALL_DEPS),
            (flags.needed, TransFlag::NEEDED),
        ] {
            if on {
                alpm_flags |= flag;
            }
        }
        self.handle.trans_init(alpm_flags).map_err(from_alpm)
    }

    fn add_sysupgrade(&mut self) -> Result<(), TransError> {
        self.handle.sync_sysupgrade(false).map_err(from_alpm)
    }

    fn add_sync(&mut self, name: &Name) -> Result<(), TransError> {
        let package = self
            .handle
            .syncdbs()
            .iter()
            .find_map(|db| db.pkg(name.as_str()).ok())
            .ok_or_else(|| TransError::Missing(vec![name.to_string()]))?;
        self.handle
            .trans_add_pkg(package)
            .map_err(|error| from_alpm(error.error))
    }

    fn add_file(&mut self, path: &Path) -> Result<(), TransError> {
        let level = self.handle.local_file_siglevel();
        let package = self
            .handle
            .pkg_load(path.as_os_str().as_bytes(), true, level)
            .map_err(from_alpm)?;
        self.handle
            .trans_add_pkg(package)
            .map_err(|error| from_alpm(error.error))
    }

    fn add_remove(&mut self, name: &Name) -> Result<(), TransError> {
        let package = self
            .handle
            .localdb()
            .pkg(name.as_str())
            .map_err(|_| TransError::Failed(format!("{name} is not installed")))?;
        self.handle.trans_remove_pkg(package).map_err(from_alpm)
    }

    fn prepare(&mut self) -> Result<Plan, TransError> {
        if let Err(error) = self.handle.trans_prepare() {
            let detail = match error.data() {
                Some(PrepareData::UnsatisfiedDeps(missing)) => missing
                    .iter()
                    .map(|m| format!("{} requires {}", m.target(), m.depend()))
                    .collect::<Vec<_>>()
                    .join(", "),
                Some(PrepareData::ConflictingDeps(conflicts)) => conflicts
                    .iter()
                    .map(|c| {
                        format!(
                            "{} conflicts with {}",
                            c.package1().name(),
                            c.package2().name()
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                Some(PrepareData::PkgInvalidArch(packages)) => packages
                    .iter()
                    .map(|p| format!("{} has an invalid architecture", p.name()))
                    .collect::<Vec<_>>()
                    .join(", "),
                None => String::new(),
            };
            let kind = from_alpm(error.error());
            return Err(match kind {
                TransError::Unsatisfied(message) | TransError::Failed(message)
                    if !detail.is_empty() =>
                {
                    TransError::Failed(format!("{message}: {detail}"))
                }
                other => other,
            });
        }
        let names = |list: alpm::AlpmList<&alpm::Package>| {
            list.iter().map(|p| p.name().to_owned()).collect()
        };
        Ok(Plan {
            add: names(self.handle.trans_add()),
            remove: names(self.handle.trans_remove()),
        })
    }

    fn commit(&mut self) -> Result<(), TransError> {
        let Err(error) = self.handle.trans_commit() else {
            return Ok(());
        };
        let kind = error.error();
        // FileConflict data is deliberately not read (see CONFLICT_PREFIX).
        let detail = match (kind, error.data()) {
            (alpm::Error::FileConflicts, _) | (_, None) => String::new(),
            (_, Some(CommitData::PkgInvalid(files))) => files.iter().collect::<Vec<_>>().join(", "),
            (_, Some(CommitData::FileConflict(_))) => String::new(),
        };
        Err(match from_alpm(kind) {
            TransError::Failed(message) if !detail.is_empty() => {
                TransError::Failed(format!("{message}: {detail}"))
            }
            other => other,
        })
    }

    fn release(&mut self) {
        let _ = self.handle.trans_release();
    }

    fn orphans(&self) -> Vec<Name> {
        self.handle
            .localdb()
            .pkgs()
            .iter()
            .filter(|p| p.reason() == PackageReason::Depend)
            .filter(|p| p.required_by().is_empty() && p.optional_for().is_empty())
            .filter_map(|p| Name::parse(p.name()).ok())
            .collect()
    }

    fn outdated(&self) -> Vec<String> {
        let syncdbs = self.handle.syncdbs();
        self.handle
            .localdb()
            .pkgs()
            .iter()
            .filter(|local| {
                local
                    .sync_new_version(syncdbs)
                    .is_some_and(|newer| !newer.should_ignore())
            })
            .map(|local| local.name().to_owned())
            .collect()
    }

    fn owners_of(&self, path: &str) -> Vec<String> {
        self.handle
            .localdb()
            .pkgs()
            .iter()
            .filter(|p| p.files().contains(path).is_some())
            .map(|p| p.name().to_owned())
            .collect()
    }

    fn set_reason(&mut self, name: &Name, reason: Reason) -> Result<(), TransError> {
        let package = self
            .handle
            .localdb()
            .pkg(name.as_str())
            .map_err(|_| TransError::Failed(format!("{name} is not installed")))?;
        let reason = match reason {
            Reason::Explicit => PackageReason::Explicit,
            Reason::Dependency => PackageReason::Depend,
        };
        package.set_reason(reason).map_err(from_alpm)
    }
}
