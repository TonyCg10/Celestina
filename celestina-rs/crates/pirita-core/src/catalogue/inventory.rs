//! Installed runners on disk, which programs use them, and update offers.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::Read,
    path::{Path, PathBuf},
};

use crate::{
    program::Program,
    runner::RunnerId,
    settings::{resolve, BaseSettings},
    ProgramId,
};

use super::{Family, Release};

/// Entries read from one root folder; the rest are ignored.
pub const MAX_ENTRIES_PER_ROOT: usize = 256;
/// Bytes read from a runner's `source` marker.
const MARKER_BYTES: u64 = 64;
/// Bytes read from a runner's `version` file.
const VERSION_BYTES: u64 = 256;
/// Wine binary locations inside a runner folder, in order of preference.
const WINE_PATHS: [&str; 3] = ["files/bin/wine", "dist/bin/wine", "bin/wine"];

/// Who put a runner on disk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunnerSource {
    Pirita,
    Bottles,
    Steam,
    System,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runner {
    pub id: RunnerId,
    pub family: Family,
    pub dir: PathBuf,
    pub wine: PathBuf,
    pub source: RunnerSource,
    /// The release tag: the second word of the folder's `version` file. A
    /// Bottles copy is named differently from the release it holds.
    pub tag: Option<String>,
}

impl Runner {
    /// Steam's and the system's runners are never changed or deleted by Pirita.
    pub fn read_only(&self) -> bool {
        matches!(self.source, RunnerSource::Steam | RunnerSource::System)
    }
}

/// Folders to scan. Passed in so tests never touch the real home.
#[derive(Clone, Debug, Default)]
pub struct Roots {
    pub pirita_runners: PathBuf,
    pub steam_dirs: Vec<PathBuf>,
    pub path_dirs: Vec<PathBuf>,
}

/// Lists installed runners. Read-only, bounded directory reads, but still blocking IO:
/// call it from a worker, never the UI thread.
pub fn detect(roots: &Roots) -> Vec<Runner> {
    let mut out = scan_root(&roots.pirita_runners, None);
    for dir in &roots.steam_dirs {
        out.extend(scan_root(dir, Some(RunnerSource::Steam)));
    }
    if let Some(runner) = system_wine(&roots.path_dirs) {
        out.push(runner);
    }
    unique_ids(&mut out);
    out
}

const STEAM_SUFFIX: &str = " (Steam)";

/// Two runners never share an id: a later one (Steam's, after Pirita's own)
/// gets ` (Steam)`, as often as it takes.
fn unique_ids(runners: &mut [Runner]) {
    let mut taken: BTreeSet<RunnerId> = BTreeSet::new();
    for runner in runners {
        while taken.contains(&runner.id) {
            runner.id.0.push_str(STEAM_SUFFIX);
        }
        taken.insert(runner.id.clone());
    }
}

/// The runner of `runners` that `wanted` names. A Steam runner is called with
/// ` (Steam)` only while another holds its name, so a manifest written then
/// still finds it once that other one is gone.
pub fn find_runner<'a, T>(
    runners: &'a [T],
    wanted: &RunnerId,
    of: impl Fn(&T) -> (&RunnerId, RunnerSource),
) -> Option<&'a T> {
    let exact = runners.iter().find(|r| of(r).0 == wanted);
    exact.or_else(|| {
        let mut base = wanted.0.as_str();
        while let Some(shorter) = base.strip_suffix(STEAM_SUFFIX) {
            base = shorter;
        }
        runners.iter().find(|r| {
            let (id, source) = of(r);
            base != wanted.0 && source == RunnerSource::Steam && id.0 == base
        })
    })
}

fn scan_root(root: &Path, forced: Option<RunnerSource>) -> Vec<Runner> {
    let Ok(read) = fs::read_dir(root) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = read
        .filter_map(Result::ok)
        .take(MAX_ENTRIES_PER_ROOT)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    dirs.sort();
    dirs.into_iter()
        .filter_map(|dir| runner_in(dir, forced))
        .collect()
}

fn runner_in(dir: PathBuf, forced: Option<RunnerSource>) -> Option<Runner> {
    let name = dir.file_name()?.to_str()?.to_owned();
    let wine = WINE_PATHS
        .iter()
        .map(|rel| dir.join(rel))
        .find(|p| p.is_file())?;
    let proton = dir.join("toolmanifest.vdf").is_file()
        || dir.join("files").is_dir()
        || dir.join("dist").is_dir();
    let source = forced.unwrap_or_else(|| {
        if marker_says_bottles(&dir.join("source")) {
            RunnerSource::Bottles
        } else {
            RunnerSource::Pirita
        }
    });
    let tag = version_tag(&dir.join("version"));
    Some(Runner {
        tag,
        id: RunnerId(name),
        family: if proton { Family::Proton } else { Family::Wine },
        dir,
        wine,
        source,
    })
}

fn version_tag(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    let mut text = String::new();
    file.take(VERSION_BYTES).read_to_string(&mut text).ok()?;
    text.split_whitespace().nth(1).map(str::to_owned)
}

fn marker_says_bottles(path: &Path) -> bool {
    let Ok(file) = fs::File::open(path) else {
        return false;
    };
    let mut text = String::new();
    file.take(MARKER_BYTES).read_to_string(&mut text).is_ok() && text.trim() == "Bottles"
}

fn system_wine(path_dirs: &[PathBuf]) -> Option<Runner> {
    path_dirs.iter().find_map(|dir| {
        let wine = dir.join("wine");
        wine.is_file().then(|| Runner {
            id: RunnerId("system".to_owned()),
            family: Family::Wine,
            dir: dir.clone(),
            wine,
            source: RunnerSource::System,
            tag: None,
        })
    })
}

/// Programs per effective runner. Each entry is a program with the base settings it inherits
/// from: its bottle's, or, for a loose program, its own private prefix's.
pub fn usage(entries: &[(&Program, &BaseSettings)]) -> BTreeMap<RunnerId, usize> {
    let mut counts = BTreeMap::new();
    for (program, base) in entries.iter().filter(|(program, _)| !program.native) {
        *counts
            .entry(resolve(base, &program.settings).runner)
            .or_insert(0) += 1;
    }
    counts
}

/// Runners nobody uses that Pirita may delete.
pub fn unused(installed: &[Runner], usage: &BTreeMap<RunnerId, usize>) -> Vec<RunnerId> {
    installed
        .iter()
        .filter(|r| !r.read_only() && usage.get(&r.id).copied().unwrap_or(0) == 0)
        .map(|r| r.id.clone())
        .collect()
}

/// A newer release of a runner's source, with the programs that would change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub from: RunnerId,
    /// Tag of the newest release.
    pub to: String,
    pub programs: Vec<ProgramId>,
}

/// `releases` are one source's, newest first. The installed runner is recognised by its id or its
/// `version` tag being a release tag; if it is not in the list (too old, renamed) nothing is offered.
pub fn update_offer(
    installed: &Runner,
    releases: &[Release],
    entries: &[(&Program, &BaseSettings)],
) -> Option<Offer> {
    let at = releases
        .iter()
        .position(|r| r.tag == installed.id.0 || Some(&r.tag) == installed.tag.as_ref())?;
    if at == 0 {
        return None;
    }
    let programs = entries
        .iter()
        .filter(|(p, base)| !p.native && resolve(base, &p.settings).runner == installed.id)
        .map(|(p, _)| p.id.clone())
        .collect();
    Some(Offer {
        from: installed.id.clone(),
        to: releases[0].tag.clone(),
        programs,
    })
}
