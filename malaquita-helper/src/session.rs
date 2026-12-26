//! `aur-session`: one password for one AUR operation. Serves paru's sudo
//! calls, already typed as `SessionOp`s, until stdin closes or the session
//! idles out; each answer ends with its own `Event::Result`.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::Duration;

use malaquita_proto::paru::SessionOp;
use malaquita_proto::{Event, Name, Outcome};

use crate::console::{Console, NextOp};
use crate::copy;
use crate::files::{self, Staged};
use crate::trans::{self, Context, Flags, Reason, Staleness, TransError, Transactions};

/// One session's state: who called and what it installed.
pub struct Session<'a> {
    pub ctx: &'a Context,
    pub caller: u32,
    pub staging: &'a Path,
    /// Every package this session installed.
    installed: BTreeSet<String>,
    /// Those it installed as dependencies: the only ones `RemoveMakeDeps`
    /// may take away.
    as_deps: BTreeSet<String>,
}

impl<'a> Session<'a> {
    #[must_use]
    pub fn new(ctx: &'a Context, caller: u32, staging: &'a Path) -> Self {
        Self {
            ctx,
            caller,
            staging,
            installed: BTreeSet::new(),
            as_deps: BTreeSet::new(),
        }
    }

    /// Serves operations until stdin closes or nothing comes for `idle`.
    pub fn serve(&mut self, trans: &mut dyn Transactions, console: &Console, idle: Duration) {
        loop {
            let op = match console.next_op(idle) {
                NextOp::Op(op) => op,
                NextOp::Bad => {
                    console.emit(&Event::Result {
                        outcome: Outcome::Refused,
                    });
                    continue;
                }
                NextOp::Closed => return,
                NextOp::Idle => {
                    console.log(copy::SESSION_IDLE);
                    return;
                }
            };
            console.reset();
            let outcome = self.handle(trans, console, op);
            console.emit(&Event::Result { outcome });
        }
    }

    fn handle(
        &mut self,
        trans: &mut dyn Transactions,
        console: &Console,
        op: SessionOp,
    ) -> Outcome {
        match op {
            SessionOp::Probe => Outcome::Done,
            SessionOp::InstallDeps { names } => {
                if trans::behind_databases(trans, console) {
                    return Outcome::NeedsUpgrade;
                }
                let flags = Flags {
                    all_deps: true,
                    needed: true,
                    ..Flags::default()
                };
                let mut build = |trans: &mut dyn Transactions| {
                    names.iter().try_for_each(|name| trans.add_sync(name))
                };
                let (outcome, plan) = trans::transact(
                    trans,
                    console,
                    self.ctx,
                    flags,
                    Staleness::NeedsUpgrade,
                    &mut build,
                );
                self.record(plan.map(|plan| plan.add), true);
                outcome
            }
            SessionOp::InstallFiles { paths, asdeps } => {
                let staged = match files::stage(&paths, self.caller, self.staging) {
                    Ok(staged) => staged,
                    Err(error) => {
                        console.log(&error.to_string());
                        return Outcome::Refused;
                    }
                };
                self.install_staged(trans, console, &staged, asdeps)
            }
            SessionOp::Mark { names, asdeps } => {
                let reason = if asdeps {
                    Reason::Dependency
                } else {
                    Reason::Explicit
                };
                // The reason lives in the local database: write it under the
                // pacman lock like any other change.
                if let Err(error) = trans.begin(Flags::default()) {
                    return match error {
                        TransError::Locked => Outcome::Locked,
                        other => Outcome::Failed {
                            message: other.to_string(),
                        },
                    };
                }
                let marked = names
                    .iter()
                    .try_for_each(|name| trans.set_reason(name, reason));
                trans.release();
                if let Err(error) = marked {
                    return Outcome::Failed {
                        message: error.to_string(),
                    };
                }
                // Only what this session installed can become one of its
                // make dependencies; a mark on anything else grants no removal.
                for name in names.iter().map(Name::as_str) {
                    if !asdeps {
                        self.as_deps.remove(name);
                    } else if self.installed.contains(name) {
                        self.as_deps.insert(name.to_owned());
                    }
                }
                Outcome::Done
            }
            SessionOp::RemoveMakeDeps { names } => self.remove_make_deps(trans, console, &names),
        }
    }

    fn install_staged(
        &mut self,
        trans: &mut dyn Transactions,
        console: &Console,
        staged: &Staged,
        asdeps: bool,
    ) -> Outcome {
        let copies = staged.paths();
        let flags = Flags {
            all_deps: asdeps,
            ..Flags::default()
        };
        let mut build =
            |trans: &mut dyn Transactions| copies.iter().try_for_each(|path| trans.add_file(path));
        let (outcome, plan) = trans::transact(
            trans,
            console,
            self.ctx,
            flags,
            Staleness::Failure,
            &mut build,
        );
        self.record(plan.map(|plan| plan.add), asdeps);
        outcome
    }

    fn remove_make_deps(
        &mut self,
        trans: &mut dyn Transactions,
        console: &Console,
        names: &[Name],
    ) -> Outcome {
        let foreign: Vec<&str> = names
            .iter()
            .map(Name::as_str)
            .filter(|name| !self.as_deps.contains(*name))
            .collect();
        if !foreign.is_empty() {
            console.log(&format!(
                "{}: {}",
                copy::FOREIGN_MAKEDEPS,
                foreign.join(" ")
            ));
            return Outcome::Refused;
        }
        let flags = Flags {
            recurse: true,
            unneeded: true,
            ..Flags::default()
        };
        let mut build =
            |trans: &mut dyn Transactions| names.iter().try_for_each(|name| trans.add_remove(name));
        let (outcome, plan) = trans::transact(
            trans,
            console,
            self.ctx,
            flags,
            Staleness::Failure,
            &mut build,
        );
        if let Some(plan) = plan {
            for name in &plan.remove {
                self.as_deps.remove(name);
                self.installed.remove(name);
            }
        }
        outcome
    }

    fn record(&mut self, added: Option<Vec<String>>, as_deps: bool) {
        for name in added.unwrap_or_default() {
            if as_deps {
                self.as_deps.insert(name.clone());
            } else {
                self.as_deps.remove(&name);
            }
            self.installed.insert(name);
        }
    }

    /// Names this session installed as dependencies, for tests and logs.
    #[must_use]
    pub fn installed_as_deps(&self) -> &BTreeSet<String> {
        &self.as_deps
    }
}
