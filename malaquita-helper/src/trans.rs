//! Transactions: the seam over libalpm (`Transactions`), the one path every
//! operation takes (begin, add, prepare, protected check, commit, release),
//! the repository operations, and the policy for libalpm's questions.

use std::collections::BTreeSet;
use std::fmt;
use std::path::Path;

use malaquita_proto::{Name, Outcome, QuestionKind};

use crate::console::Console;
use crate::{copy, protected};

/// What can go wrong inside libalpm, typed by what the window must do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransError {
    /// `db.lck` is held: another pacman runs.
    Locked,
    /// Targets absent from the sync databases.
    Missing(Vec<String>),
    /// A package or database download failed.
    Retrieve(String),
    /// Files in conflict; the files were reported to the console.
    FileConflicts,
    /// Dependencies that cannot be met.
    Unsatisfied(String),
    Failed(String),
}

impl fmt::Display for TransError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Locked => write!(f, "the package database is locked"),
            Self::Missing(names) => write!(f, "not in the sync databases: {}", names.join(" ")),
            Self::Retrieve(message) => write!(f, "download failed: {message}"),
            Self::FileConflicts => write!(f, "conflicting files"),
            Self::Unsatisfied(message) | Self::Failed(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for TransError {}

/// The libalpm transaction flags the operations use.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Flags {
    /// `-s`: also remove dependencies nothing else needs.
    pub recurse: bool,
    /// `-u`: skip targets other packages still need.
    pub unneeded: bool,
    /// `-n`: do not keep `.pacsave` files.
    pub no_save: bool,
    /// `--asdeps`.
    pub all_deps: bool,
    /// `--needed`.
    pub needed: bool,
}

/// The resolved transaction after prepare: package names to add and to
/// remove, as libalpm will apply them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Plan {
    pub add: Vec<String>,
    pub remove: Vec<String>,
}

impl Plan {
    fn is_empty(&self) -> bool {
        self.add.is_empty() && self.remove.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reason {
    Explicit,
    Dependency,
}

/// libalpm behind a trait, so tests never open `/var/lib/pacman`. One
/// transaction at a time: `begin` … `release`.
pub trait Transactions {
    /// Refreshes every sync database. Only `upgrade` calls it.
    fn refresh(&mut self) -> Result<(), TransError>;
    /// Takes the lock and starts a transaction.
    fn begin(&mut self, flags: Flags) -> Result<(), TransError>;
    /// Adds the full system upgrade (`-u`).
    fn add_sysupgrade(&mut self) -> Result<(), TransError>;
    /// Adds a repository package by exact name; [`TransError::Missing`] if
    /// no sync database has it.
    fn add_sync(&mut self, name: &Name) -> Result<(), TransError>;
    /// Adds a package file. Only ever a root-owned staged copy.
    fn add_file(&mut self, path: &Path) -> Result<(), TransError>;
    /// Adds an installed package to remove.
    fn add_remove(&mut self, name: &Name) -> Result<(), TransError>;
    /// Resolves the transaction; questions are asked here.
    fn prepare(&mut self) -> Result<Plan, TransError>;
    fn commit(&mut self) -> Result<(), TransError>;
    /// Ends the transaction and frees the lock; harmless without one.
    fn release(&mut self);
    /// What `pacman -Qdtq` lists now.
    fn orphans(&self) -> Vec<Name>;
    /// Installed packages whose sync version is newer and not ignored.
    fn outdated(&self) -> Vec<String>;
    /// The installed packages listing `path` among their files (a
    /// directory ends with `/`).
    fn owners_of(&self, path: &str) -> Vec<String>;
    fn set_reason(&mut self, name: &Name, reason: Reason) -> Result<(), TransError>;
}

/// What one run of the helper needs besides libalpm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Context {
    pub protected: BTreeSet<String>,
}

impl Context {
    /// The protected set with HoldPkg and the running kernel's package: the
    /// owner of its `vmlinuz`, or every owner of its module directory when no
    /// package ships the image there.
    pub fn new(
        trans: &dyn Transactions,
        console: &Console,
        hold_pkgs: &[String],
        release: &str,
    ) -> Self {
        let owners = protected::kernel_modules_dir(release).map_or_else(Vec::new, |dir| {
            let image = trans.owners_of(&format!("{dir}vmlinuz"));
            if image.is_empty() {
                trans.owners_of(&dir)
            } else {
                image
            }
        });
        if owners.is_empty() {
            console.log(copy::KERNEL_OWNER_UNKNOWN);
        }
        Self {
            protected: protected::set(hold_pkgs, &owners),
        }
    }
}

/// How a missing target or a failed download reads: for an install from the
/// current databases it means they are stale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Staleness {
    NeedsUpgrade,
    Failure,
}

fn outcome_of(error: TransError, stale: Staleness, console: &Console) -> Outcome {
    if console.cancelled() {
        return Outcome::Cancelled;
    }
    match error {
        TransError::Locked => Outcome::Locked,
        TransError::Missing(_) | TransError::Retrieve(_) if stale == Staleness::NeedsUpgrade => {
            Outcome::NeedsUpgrade
        }
        TransError::FileConflicts => Outcome::Conflict {
            files: console.take_conflicts(),
        },
        other => Outcome::Failed {
            message: other.to_string(),
        },
    }
}

/// The one path of every transaction. `build` adds the targets; the
/// resolved removal list is checked against the protected set before
/// anything is committed. Returns the plan that was committed, if any.
pub fn transact(
    trans: &mut dyn Transactions,
    console: &Console,
    ctx: &Context,
    flags: Flags,
    stale: Staleness,
    build: &mut dyn FnMut(&mut dyn Transactions) -> Result<(), TransError>,
) -> (Outcome, Option<Plan>) {
    if console.cancelled() {
        return (Outcome::Cancelled, None);
    }
    if let Err(error) = trans.begin(flags) {
        return (outcome_of(error, stale, console), None);
    }
    let prepared = build(trans).and_then(|()| {
        if console.cancelled() {
            return Err(TransError::Failed(String::new()));
        }
        trans.prepare()
    });
    let plan = match prepared {
        Ok(plan) => plan,
        Err(error) => {
            trans.release();
            return (outcome_of(error, stale, console), None);
        }
    };
    if console.cancelled() {
        trans.release();
        return (Outcome::Cancelled, None);
    }
    let hits = protected::hits(&plan.remove, &ctx.protected);
    if !hits.is_empty() {
        trans.release();
        return (Outcome::Protected { names: hits }, None);
    }
    if plan.is_empty() {
        trans.release();
        console.log(copy::NOTHING_TO_DO);
        return (Outcome::Done, Some(plan));
    }
    console.begin_commit();
    let committed = trans.commit();
    trans.release();
    match committed {
        Ok(()) => (Outcome::Done, Some(plan)),
        Err(error) => (outcome_of(error, stale, console), None),
    }
}

fn add_all(
    names: &[Name],
    add: fn(&mut dyn Transactions, &Name) -> Result<(), TransError>,
) -> impl FnMut(&mut dyn Transactions) -> Result<(), TransError> + '_ {
    move |trans| names.iter().try_for_each(|name| add(trans, name))
}

/// `-Syu [names]`: the only operation that refreshes, in the same run as the
/// full upgrade.
pub fn upgrade(
    trans: &mut dyn Transactions,
    console: &Console,
    ctx: &Context,
    install: &[Name],
) -> Outcome {
    if console.cancelled() {
        return Outcome::Cancelled;
    }
    if let Err(error) = trans.refresh() {
        return outcome_of(error, Staleness::Failure, console);
    }
    let mut build = |trans: &mut dyn Transactions| {
        trans.add_sysupgrade()?;
        install.iter().try_for_each(|name| trans.add_sync(name))
    };
    transact(
        trans,
        console,
        ctx,
        Flags::default(),
        Staleness::Failure,
        &mut build,
    )
    .0
}

/// Refuses an install that would be a partial upgrade: the sync databases
/// were refreshed (by `pacman -Sy` or an upgrade that stopped) but the
/// system was not upgraded with them.
pub fn behind_databases(trans: &dyn Transactions, console: &Console) -> bool {
    let outdated = trans.outdated();
    if outdated.is_empty() {
        return false;
    }
    console.log(copy::PARTIAL_UPGRADE);
    true
}

/// `-S names` from the current databases, no refresh.
pub fn install(
    trans: &mut dyn Transactions,
    console: &Console,
    ctx: &Context,
    names: &[Name],
) -> Outcome {
    if behind_databases(trans, console) {
        return Outcome::NeedsUpgrade;
    }
    let mut build = add_all(names, |trans, name| trans.add_sync(name));
    transact(
        trans,
        console,
        ctx,
        Flags::default(),
        Staleness::NeedsUpgrade,
        &mut build,
    )
    .0
}

/// `-R names`, or `-Rs names` with `recurse`.
pub fn remove(
    trans: &mut dyn Transactions,
    console: &Console,
    ctx: &Context,
    names: &[Name],
    recurse: bool,
) -> Outcome {
    let mut build = add_all(names, |trans, name| trans.add_remove(name));
    let flags = Flags {
        recurse,
        ..Flags::default()
    };
    transact(trans, console, ctx, flags, Staleness::Failure, &mut build).0
}

/// `-Rns $(pacman -Qdtq)`, the orphans as they are now.
pub fn remove_orphans(trans: &mut dyn Transactions, console: &Console, ctx: &Context) -> Outcome {
    let orphans = trans.orphans();
    if orphans.is_empty() {
        console.log(copy::NO_ORPHANS);
        return Outcome::Done;
    }
    let mut build = add_all(&orphans, |trans, name| trans.add_remove(name));
    let flags = Flags {
        recurse: true,
        no_save: true,
        ..Flags::default()
    };
    transact(trans, console, ctx, flags, Staleness::Failure, &mut build).0
}

/// One of libalpm's questions, in the helper's own terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    InstallIgnored {
        package: String,
    },
    Replace {
        old: String,
        new: String,
    },
    Conflict {
        package: String,
        conflicting: String,
    },
    Corrupted {
        file: String,
    },
    /// Packages with unresolvable dependencies: skip them from the upgrade?
    SkipUnresolvable {
        packages: Vec<String>,
    },
    Provider {
        depend: String,
        providers: Vec<String>,
    },
    ImportKey {
        uid: String,
        fingerprint: String,
    },
}

/// What libalpm gets back.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Yes,
    No,
    Index(i32),
}

/// Asks the window, except for key imports, which are always refused and
/// logged. With no valid answer every yes/no is "no" and a provider is the
/// first; before the commit the console also cancels the operation.
pub fn decide(console: &Console, asked: Asked) -> Reply {
    let yes_no = |kind, subjects: Vec<String>| match console.ask(kind, subjects, Vec::new()) {
        Some(1) => Reply::Yes,
        _ => Reply::No,
    };
    match asked {
        Asked::ImportKey { uid, fingerprint } => {
            console.log(&format!(
                "{} ({uid}, {fingerprint})",
                copy::IMPORT_KEY_REFUSED
            ));
            Reply::No
        }
        Asked::InstallIgnored { package } => yes_no(QuestionKind::InstallIgnored, vec![package]),
        Asked::Replace { old, new } => yes_no(QuestionKind::ReplacePackage, vec![old, new]),
        Asked::Conflict {
            package,
            conflicting,
        } => yes_no(QuestionKind::ConflictRemoval, vec![package, conflicting]),
        Asked::Corrupted { file } => yes_no(QuestionKind::CorruptedPackage, vec![file]),
        Asked::SkipUnresolvable { packages } => yes_no(QuestionKind::RemoveHeld, packages),
        Asked::Provider { depend, providers } => {
            let choice = console.ask(QuestionKind::Provider, vec![depend], providers);
            Reply::Index(
                choice
                    .and_then(|index| i32::try_from(index).ok())
                    .unwrap_or(0),
            )
        }
    }
}
