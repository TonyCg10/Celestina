//! What the panel runs: a job is an ordered list of steps (the helper, paru under an AUR
//! session, Flatpak, the user's own deletions), built from what the person asked for.

use std::path::PathBuf;

use calisto_client::Action as CalistoAction;
use malaquita_core::{
    cleanup::{CleanRow, RowId},
    flatpak::{Installation, Ref},
    run::{flatpak as flatpak_run, paru::ParuMode},
    search::Origin,
};
use malaquita_proto::{Name, Request};
use thiserror::Error;

use crate::{
    copy,
    source::{Operate, OperateKind},
};

/// One thing a job runs; each ends in an `Outcome`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// One operation of the root helper (one password).
    Helper(Request),
    /// An AUR session (one password) and paru as the user; `shown` names the packages in the
    /// authentication dialog.
    Aur { mode: ParuMode, shown: Vec<Name> },
    /// `flatpak <args>` as the user.
    Flatpak { args: Vec<String> },
    /// The runtimes the dry run listed, per installation.
    FlatpakRemove(Vec<(Installation, Ref)>),
    /// The user-owned cleanup rows: paru clones and `~/.cache` directories.
    CleanUser(Vec<CleanRow>),
    /// One `AppImage` job of Calisto.
    Appimage(CalistoAction),
    /// Takes back the files handed to the `AppImage` profile; a failure does not stop the job.
    Withdraw(String),
    /// A withdrawal that failed, again; not for an `AppImage` installed anew.
    Rewithdraw(String),
    /// Moves marked folders to the Trash, each checked again. `gone` names the `AppImage`
    /// that was removed, which Calisto's area may still list.
    Trash {
        paths: Vec<PathBuf>,
        gone: Option<String>,
        /// The packages the job removed before.
        leaving: Vec<String>,
    },
}

impl Step {
    /// Whether the step asks for the helper (and so for the packaged helper to be there).
    pub fn needs_helper(&self) -> bool {
        matches!(self, Step::Helper(_) | Step::Aur { .. })
    }

    /// The word the panel puts on a step of a job with several.
    pub fn label(&self) -> &'static str {
        match self {
            Step::Helper(_) => copy::job::SYSTEM,
            Step::Aur { .. } => copy::job::AUR,
            Step::Flatpak { .. } | Step::FlatpakRemove(_) => copy::job::FLATPAK,
            Step::CleanUser(_) => copy::job::USER_FILES,
            Step::Appimage(_) => copy::appimage::LABEL,
            Step::Withdraw(_) | Step::Rewithdraw(_) => copy::leftovers::STEP_WITHDRAW,
            Step::Trash { .. } => copy::leftovers::STEP_TRASH,
        }
    }
}

/// An ordered list of steps with the words the panel shows for it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Job {
    pub title: String,
    pub subtitle: String,
    pub steps: Vec<Step>,
    /// The repository packages an install asked for: what «Actualizar todo e instalar» takes
    /// when the helper says the databases lack them.
    pub install_names: Vec<Name>,
    /// The updates this job applies include a package that asks for a reboot.
    pub reboot: bool,
}

/// Why a request did not become a job.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum JobError {
    #[error("{0:?} is not a name the helper accepts")]
    BadName(String),
    #[error("{0:?} is not a Flatpak reference")]
    BadReference(String),
    #[error("no repository package is known for {0:?}")]
    NoPackage(String),
    #[error("removing a package goes through its removal plan")]
    NeedsPlan,
}

/// A word that is safe as a Flatpak command argument: a remote's or a ref's characters only.
pub fn safe_word(word: &str) -> bool {
    !word.is_empty()
        && !word.starts_with('-')
        && word.len() <= 255
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '/'))
}

/// The installation a Flatpak origin names.
pub fn installation_of(name: &str) -> Option<Installation> {
    match name {
        "user" => Some(Installation::User),
        "system" => Some(Installation::System),
        other => Installation::named(other),
    }
}

/// Validates package names for the helper.
///
/// # Errors
/// [`JobError::BadName`] for the first that is not accepted.
pub fn names_of<S: AsRef<str>>(names: &[S]) -> Result<Vec<Name>, JobError> {
    names
        .iter()
        .map(|name| {
            Name::parse(name.as_ref()).map_err(|_| JobError::BadName(name.as_ref().to_owned()))
        })
        .collect()
}

fn plain(title: String, subtitle: &str, steps: Vec<Step>) -> Job {
    Job {
        title,
        subtitle: subtitle.to_owned(),
        steps,
        install_names: Vec::new(),
        reboot: false,
    }
}

fn flatpak_job(
    verb: &str,
    title: String,
    remote: &str,
    installation: &str,
    reference: &str,
) -> Result<Job, JobError> {
    let inst = installation_of(installation)
        .filter(|_| safe_word(installation))
        .ok_or_else(|| JobError::BadReference(installation.to_owned()))?;
    if !safe_word(reference) || (!remote.is_empty() && !safe_word(remote)) {
        return Err(JobError::BadReference(reference.to_owned()));
    }
    let remote = (!remote.is_empty() && verb == "install").then_some(remote);
    let args = flatpak_run::argv(verb, &inst, remote, reference);
    Ok(plain(
        title,
        copy::origin::FLATHUB,
        vec![Step::Flatpak { args }],
    ))
}

impl Job {
    /// Whether any step needs the packaged helper.
    pub fn needs_helper(&self) -> bool {
        self.steps.iter().any(Step::needs_helper)
    }

    /// What a card's button asks for. `package` is the repository package of the application
    /// (or the package name itself).
    ///
    /// # Errors
    /// [`JobError`] when a name or reference is not safe, or a removal that needs its plan.
    pub fn from_operate(op: &Operate, package: Option<&str>) -> Result<Job, JobError> {
        match (&op.origin, op.kind) {
            (
                Origin::Flathub {
                    remote,
                    installation,
                    reference,
                },
                kind,
            ) => {
                let (verb, title) = match kind {
                    OperateKind::Install => ("install", copy::job::installing(&op.name)),
                    OperateKind::Remove => ("uninstall", copy::job::removing(&op.name)),
                    OperateKind::Update => ("update", copy::job::updating(&op.name)),
                };
                flatpak_job(verb, title, remote, installation, reference)
            }
            (Origin::Repo { repo }, OperateKind::Install) => {
                let package = package.ok_or_else(|| JobError::NoPackage(op.id.clone()))?;
                let names = names_of(&[package])?;
                let mut job = plain(
                    copy::job::installing(&op.name),
                    &copy::origin::repo(repo),
                    vec![Step::Helper(Request::Install(names.clone()))],
                );
                job.install_names = names;
                Ok(job)
            }
            (Origin::Repo { .. }, OperateKind::Update) => Ok(Job::upgrade_system(false)),
            (Origin::Aur, OperateKind::Install | OperateKind::Update) => {
                let names = names_of(&[op.id.as_str()])?;
                Ok(plain(
                    if op.kind == OperateKind::Install {
                        copy::job::installing(&op.name)
                    } else {
                        copy::job::updating(&op.name)
                    },
                    copy::origin::AUR,
                    vec![Step::Aur {
                        mode: ParuMode::Install(names.clone()),
                        shown: names,
                    }],
                ))
            }
            (Origin::Repo { .. } | Origin::Aur, OperateKind::Remove) => Err(JobError::NeedsPlan),
        }
    }

    /// One `AppImage` action of Calisto, shown as `title`.
    pub fn appimage(title: String, action: CalistoAction) -> Job {
        plain(title, copy::appimage::LABEL, vec![Step::Appimage(action)])
    }

    /// Folders of applications already removed, to the Trash.
    pub fn trash(paths: Vec<PathBuf>) -> Job {
        plain(
            copy::leftovers::job_trash(),
            "",
            vec![Step::Trash {
                paths,
                gone: None,
                leaving: Vec::new(),
            }],
        )
    }

    /// The permissions of a removed `AppImage` again, after they could not be withdrawn.
    pub fn withdraw(name: &str, profile: &str) -> Job {
        plain(
            copy::leftovers::job_withdraw(),
            name,
            vec![Step::Rewithdraw(profile.to_owned())],
        )
    }

    /// The system upgrade: the one operation that refreshes the databases.
    pub fn upgrade_system(reboot: bool) -> Job {
        let mut job = plain(
            copy::job::UPDATING_SYSTEM.to_owned(),
            copy::job::SYSTEM,
            vec![Step::Helper(Request::Upgrade {
                install: Vec::new(),
            })],
        );
        job.reboot = reboot;
        job
    }

    /// The upgrade with `names` installed in the same transaction.
    pub fn upgrade_and_install(names: Vec<Name>) -> Job {
        let list: Vec<&str> = names.iter().map(Name::as_str).collect();
        plain(
            copy::job::upgrading_and_installing(&list),
            copy::job::SYSTEM,
            vec![Step::Helper(Request::Upgrade { install: names })],
        )
    }

    /// Every AUR update, `shown` being their names for the password dialog.
    pub fn update_aur(shown: Vec<Name>) -> Job {
        plain(
            copy::job::UPDATING_AUR.to_owned(),
            copy::job::AUR,
            vec![Step::Aur {
                mode: ParuMode::UpdateAll,
                shown,
            }],
        )
    }

    /// Every Flatpak update.
    pub fn update_flatpak() -> Job {
        plain(
            copy::job::UPDATING_FLATPAK.to_owned(),
            copy::job::FLATPAK,
            vec![Step::Flatpak {
                args: flatpak_update_all(),
            }],
        )
    }

    /// The system first (one password), then the AUR with its own session (a second one),
    /// then Flatpak.
    pub fn update_all(aur: Vec<Name>, flatpak: bool, reboot: bool) -> Job {
        let mut steps = vec![Step::Helper(Request::Upgrade {
            install: Vec::new(),
        })];
        if !aur.is_empty() {
            steps.push(Step::Aur {
                mode: ParuMode::UpdateAll,
                shown: aur,
            });
        }
        if flatpak {
            steps.push(Step::Flatpak {
                args: flatpak_update_all(),
            });
        }
        let mut job = plain(copy::job::UPDATING_ALL.to_owned(), "", steps);
        job.reboot = reboot;
        job
    }

    /// Updates these `AppImage` programs, one after the other.
    pub fn appimage_updates(actions: Vec<calisto_client::Action>) -> Job {
        let steps = actions.into_iter().map(Step::Appimage).collect();
        plain(copy::updates::APPIMAGE_JOB.to_owned(), "", steps)
    }

    /// Removes `names` and the dependencies nothing else uses (`pacman -Rs`).
    ///
    /// # Errors
    /// [`JobError::BadName`].
    pub fn remove(title_name: &str, subtitle: &str, names: &[String]) -> Result<Job, JobError> {
        Ok(plain(
            copy::job::removing(title_name),
            subtitle,
            vec![Step::Helper(Request::RemoveDeps(names_of(names)?))],
        ))
    }

    /// The chosen cleanup rows: the helper's one by one in order, then Flatpak, then the
    /// user's own deletions.
    pub fn clean(rows: &[CleanRow], runtimes: &[(Installation, Ref)]) -> Job {
        let mut steps = Vec::new();
        for row in rows {
            if row.chosen_size() == 0 && row.chosen().is_empty() {
                continue;
            }
            match row.id {
                RowId::PacmanCache => steps.push(Step::Helper(Request::CleanCache)),
                RowId::Orphans => steps.push(Step::Helper(Request::RemoveOrphans)),
                RowId::Journal => steps.push(Step::Helper(Request::VacuumJournal)),
                RowId::FlatpakRuntimes | RowId::ParuCache | RowId::UserCache => {}
            }
        }
        if rows
            .iter()
            .any(|r| r.id == RowId::FlatpakRuntimes && !r.chosen().is_empty())
            && !runtimes.is_empty()
        {
            steps.push(Step::FlatpakRemove(runtimes.to_vec()));
        }
        let user: Vec<CleanRow> = rows
            .iter()
            .filter(|r| r.id.is_user_owned() && !r.chosen().is_empty())
            .cloned()
            .collect();
        if !user.is_empty() {
            steps.push(Step::CleanUser(user));
        }
        plain(copy::job::CLEANING.to_owned(), "", steps)
    }
}

fn flatpak_update_all() -> Vec<String> {
    ["update", "--noninteractive", "-y"]
        .map(str::to_owned)
        .to_vec()
}

/// The refs of an unused-runtime removal, for the log line.
pub fn refs_line(refs: &[(Installation, Ref)]) -> String {
    refs.iter()
        .map(|(_, r)| r.to_arg())
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(kind: OperateKind, origin: Origin) -> Operate {
        Operate {
            kind,
            id: "firefox".into(),
            name: "Firefox".into(),
            origin,
            package: false,
        }
    }

    #[test]
    fn a_repository_install_is_one_helper_step_that_remembers_its_names() {
        let job = Job::from_operate(
            &op(
                OperateKind::Install,
                Origin::Repo {
                    repo: "extra".into(),
                },
            ),
            Some("firefox"),
        )
        .expect("job");
        assert_eq!(job.steps.len(), 1);
        assert!(job.needs_helper());
        assert_eq!(job.install_names, names_of(&["firefox"]).expect("names"));
        assert!(matches!(&job.steps[0], Step::Helper(Request::Install(n)) if n.len() == 1));
    }

    #[test]
    fn update_all_is_the_system_then_the_aur_then_flatpak() {
        let job = Job::update_all(names_of(&["xdg-ninja"]).expect("n"), true, false);
        assert!(matches!(
            job.steps[0],
            Step::Helper(Request::Upgrade { .. })
        ));
        assert!(matches!(
            job.steps[1],
            Step::Aur {
                mode: ParuMode::UpdateAll,
                ..
            }
        ));
        assert!(matches!(job.steps[2], Step::Flatpak { .. }));
        let none = Job::update_all(Vec::new(), false, false);
        assert_eq!(none.steps.len(), 1);
    }

    #[test]
    fn unsafe_words_never_reach_flatpak() {
        let bad = Origin::Flathub {
            remote: "flathub".into(),
            installation: "system".into(),
            reference: "--user".into(),
        };
        assert!(matches!(
            Job::from_operate(&op(OperateKind::Install, bad), None),
            Err(JobError::BadReference(_))
        ));
        assert!(names_of(&["Bad Name"]).is_err());
    }

    #[test]
    fn a_package_removal_needs_its_plan() {
        let err = Job::from_operate(&op(OperateKind::Remove, Origin::Aur), None);
        assert_eq!(err, Err(JobError::NeedsPlan));
    }
}
