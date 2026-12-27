//! The folders an application leaves behind: what the window reads to list them (installed
//! software, Calisto's inventory, the disk) and the pages over it.

pub mod quit;
pub mod real;
pub mod section;
pub mod view;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

use calisto_client::{footprint::FootprintItem, Area, AreaState};
use malaquita_core::leftovers::{App, Found, World};

use crate::source::Source;

/// What is installed, without the `AppImage`s, which Calisto knows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Software {
    pub apps: Vec<App>,
    pub packages_known: bool,
    pub flatpaks_known: bool,
}

/// Whether the inventory is being written.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Observing {
    #[default]
    Yes,
    /// Calisto answers but records nothing now.
    Quiet,
    /// Calisto does not answer and nothing was kept: names only.
    Down,
    /// Calisto does not answer: the last inventory kept is used.
    Kept,
}

/// Everything a list is computed from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gathered {
    pub world: World,
    pub inventory: Vec<FootprintItem>,
    /// Since when Calisto records.
    pub since: Option<String>,
    pub observing: Observing,
}

/// One row with its checkbox.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub found: Found,
    pub marked: bool,
}

/// Puts back what the person had chosen, by folder.
pub fn keep_choices(rows: &mut [Listed], choices: &BTreeMap<PathBuf, bool>) {
    for row in rows {
        if let Some(chosen) = choices.get(&row.found.path) {
            row.marked = *chosen && row.found.evidence.selectable();
        }
    }
}

/// Drops the choices about folders that are not listed any more.
pub fn forget_unlisted(choices: &mut BTreeMap<PathBuf, bool>, rows: &[Listed]) {
    choices.retain(|path, _| rows.iter().any(|row| row.found.path == *path));
}

/// The rows as they come marked.
pub fn listed(found: Vec<Found>) -> Vec<Listed> {
    found
        .into_iter()
        .map(|found| Listed {
            marked: found.marked,
            found,
        })
        .collect()
}

/// The marked folders.
pub fn marked(rows: &[Listed]) -> Vec<PathBuf> {
    rows.iter()
        .filter(|row| row.marked && row.found.evidence.selectable())
        .map(|row| row.found.path.clone())
        .collect()
}

/// The bytes of the marked folders.
pub fn marked_bytes(rows: &[Listed]) -> u64 {
    rows.iter()
        .filter(|row| row.marked && row.found.evidence.selectable())
        .filter_map(|row| row.found.bytes)
        .sum()
}

/// Calisto's `AppImage` names (installed) and, when both areas are read, every box name.
fn calisto_apps(calisto: &dyn calisto_client::Source) -> (Vec<App>, Option<BTreeSet<String>>) {
    let apps = crate::appimage::installed(calisto)
        .into_iter()
        .map(|item| App::appimage(&item.key, &item.name))
        .collect();
    let read = [Area::Appimages, Area::Profiles]
        .into_iter()
        .all(|area| calisto.area(area).state == AreaState::Ready);
    let boxes = read.then(|| {
        calisto
            .appimages()
            .into_iter()
            .map(|a| a.key)
            .chain(calisto.profiles().into_iter().map(|p| p.key))
            .collect()
    });
    (apps, boxes)
}

/// Reads the machine and the inventory; blocks. What Calisto answers is kept for when it does
/// not.
pub fn gather(source: &dyn Source, calisto: &dyn calisto_client::Source) -> Gathered {
    let software = source.software();
    let (images, boxes) = calisto_apps(calisto);
    let mut apps = software.apps;
    apps.extend(images);
    let (inventory, since, observing) = match calisto.footprint() {
        Ok(footprint) => {
            source.keep(&|state| state.footprint = footprint.clone());
            let observing = if footprint.observing {
                Observing::Yes
            } else {
                Observing::Quiet
            };
            (footprint.items, footprint.since, observing)
        }
        Err(error) => {
            eprintln!("malaquita: no inventory from Calisto: {error}");
            let kept = source.kept().footprint;
            let observing = if kept.items.is_empty() {
                Observing::Down
            } else {
                Observing::Kept
            };
            (kept.items, kept.since, observing)
        }
    };
    Gathered {
        world: World {
            home: source.home(),
            apps,
            packages_known: software.packages_known,
            flatpaks_known: software.flatpaks_known,
            boxes,
            commands: source.commands(),
            desktop_dirs: source.desktop_dirs(),
            leaving: BTreeSet::new(),
        },
        inventory,
        since,
        observing,
    }
}

/// Takes back every handed file of the `AppImage` profile `name`; a failure is kept so it can
/// be tried again.
pub fn withdraw(source: &dyn Source, calisto: &dyn calisto_client::Source, name: &str) -> bool {
    use calisto_client::{Action, ResultStatus};
    let action = Action::HandedWithdraw {
        name: name.to_owned(),
        ids: None,
    };
    let done = match calisto.act(std::slice::from_ref(&action), false) {
        Ok(result) => matches!(result.status, ResultStatus::Applied | ResultStatus::Already),
        Err(error) => {
            eprintln!("malaquita: the permissions of {name} were not withdrawn: {error}");
            false
        }
    };
    keep_withdrawal(source, name, !done);
    done
}

/// Notes or forgets that the permissions of `name` are still to be withdrawn.
pub fn keep_withdrawal(source: &dyn Source, name: &str, pending: bool) {
    source.keep(&|state| {
        state.withdrawals.retain(|other| other != name);
        if pending {
            state.withdrawals.push(name.to_owned());
        }
    });
}

/// An `AppImage` of this profile is installed: what it was handed is its own again.
pub fn profile_installed(calisto: &dyn calisto_client::Source, profile: &str) -> bool {
    crate::appimage::installed(calisto)
        .iter()
        .any(|item| item.profile == profile)
}

#[cfg(test)]
pub(crate) mod tests;
