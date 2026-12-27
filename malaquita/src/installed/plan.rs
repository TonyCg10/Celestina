//! What removing a package takes with it: the packages that need it and the dependencies
//! nothing else uses, worked out from the local database before anything is asked of root.

use std::collections::HashSet;

use malaquita_core::alpm_read::{InstallReason, PackageDb};

use crate::{
    dialogs::RemoveConfirm,
    jobs::{Job, JobError},
};

/// The most packages a removal may pull in; a bound for a hostile or broken database.
const MAX_PLAN: usize = 500;

/// `libpulse>=16` is `libpulse`.
fn bare(dependency: &str) -> &str {
    dependency
        .split(['<', '>', '='])
        .next()
        .unwrap_or(dependency)
        .trim()
}

/// The removal of `name`, or `None` when it is not installed.
///
/// # Errors
/// [`JobError`] when a name is not one the helper accepts.
pub fn removal_plan(
    db: &dyn PackageDb,
    name: &str,
    subtitle: &str,
) -> Result<Option<RemoveConfirm>, JobError> {
    let Some(target) = db.info(name).filter(|info| info.installed) else {
        return Ok(None);
    };
    let mut gone: Vec<String> = vec![target.name.clone()];
    let mut seen: HashSet<String> = gone.iter().cloned().collect();
    let mut dependents: Vec<(String, u64)> = Vec::new();
    let mut at = 0;
    while at < gone.len() && gone.len() < MAX_PLAN {
        let Some(info) = db.info(&gone[at]) else {
            at += 1;
            continue;
        };
        for needer in &info.required_by {
            let Some(other) = db.info(needer).filter(|i| i.installed) else {
                continue;
            };
            if seen.insert(other.name.clone()) {
                dependents.push((other.name.clone(), other.installed_size));
                gone.push(other.name);
            }
        }
        at += 1;
    }
    let mut deps: Vec<(String, u64)> = Vec::new();
    loop {
        let mut grew = false;
        let current: Vec<String> = gone.clone();
        for member in &current {
            let Some(info) = db.info(member) else {
                continue;
            };
            for dependency in &info.depends {
                let Some(candidate) = db.info(bare(dependency)).filter(|i| i.installed) else {
                    continue;
                };
                if seen.contains(&candidate.name)
                    || candidate.reason != Some(InstallReason::Dependency)
                    || gone.len() >= MAX_PLAN
                {
                    continue;
                }
                if candidate.required_by.iter().all(|r| seen.contains(r)) {
                    seen.insert(candidate.name.clone());
                    deps.push((candidate.name.clone(), candidate.installed_size));
                    gone.push(candidate.name);
                    grew = true;
                }
            }
        }
        if !grew {
            break;
        }
    }
    let freed = target.installed_size
        + dependents.iter().map(|(_, s)| s).sum::<u64>()
        + deps.iter().map(|(_, s)| s).sum::<u64>();
    // The helper's `-Rs` finds the dependencies itself; the list here is what it shows.
    let asked: Vec<String> = std::iter::once(target.name.clone())
        .chain(dependents.iter().map(|(n, _)| n.clone()))
        .collect();
    Ok(Some(RemoveConfirm {
        id: target.name.clone(),
        name: target.name.clone(),
        flatpak: false,
        dependents,
        deps,
        freed,
        job: Job::remove(&target.name, subtitle, &asked)?,
    }))
}

#[cfg(test)]
mod tests {
    use malaquita_core::alpm_read::PkgInfo;

    use super::*;

    struct Db(Vec<PkgInfo>);
    impl PackageDb for Db {
        fn search(&self, _: &str) -> Vec<PkgInfo> {
            Vec::new()
        }
        fn info(&self, name: &str) -> Option<PkgInfo> {
            self.0.iter().find(|p| p.name == name).cloned()
        }
        fn installed(&self) -> Vec<PkgInfo> {
            self.0.clone()
        }
    }

    fn pkg(
        name: &str,
        size: u64,
        reason: InstallReason,
        depends: &[&str],
        required_by: &[&str],
    ) -> PkgInfo {
        PkgInfo {
            name: name.to_owned(),
            installed: true,
            installed_size: size,
            reason: Some(reason),
            depends: depends.iter().map(|d| (*d).to_owned()).collect(),
            required_by: required_by.iter().map(|d| (*d).to_owned()).collect(),
            ..PkgInfo::default()
        }
    }

    #[test]
    fn dependents_and_unused_dependencies_are_listed_with_the_freed_size() {
        use InstallReason::{Dependency, Explicit};
        let db = Db(vec![
            pkg("libfoo", 100, Dependency, &["libbar>=2"], &["app", "tool"]),
            pkg("app", 10, Explicit, &["libfoo"], &[]),
            pkg("tool", 20, Explicit, &["libfoo"], &[]),
            pkg("libbar", 5, Dependency, &[], &["libfoo"]),
            pkg("shared", 7, Dependency, &[], &["libfoo", "other"]),
        ]);
        let plan = removal_plan(&db, "libfoo", "Extra")
            .expect("job")
            .expect("installed");
        let dependents: Vec<&str> = plan.dependents.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(dependents, ["app", "tool"]);
        let deps: Vec<&str> = plan.deps.iter().map(|(n, _)| n.as_str()).collect();
        assert_eq!(deps, ["libbar"]);
        assert_eq!(plan.freed, 100 + 10 + 20 + 5);
        assert!(removal_plan(&db, "ghost", "").expect("ok").is_none());
    }
}
