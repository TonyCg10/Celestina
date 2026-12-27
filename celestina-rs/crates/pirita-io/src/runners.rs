//! Runners and components on disk: who uses them, installing a release,
//! updating (with a copy of the prefixes first), copying Steam's and deleting.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use celestina_core::CancellationToken;
use pirita_core::{
    catalogue::{self, find_runner, Kind, Release, RunnerSource, Source},
    resolve, store, BaseSettings, BottleFile, Program, RunnerId, Setting,
};

use crate::{
    bottles_sync::{runner_running, wine_running},
    copy::clone_tree,
    download::{self, DownloadError},
    extract::{self, ExtractError},
    library::{unique_dir, Library, RunnerInfo},
    manage::{MANIFEST, PREFIX},
    paths::Dirs,
    tools,
    winetricks::{self, WinetricksError},
};

/// The marker that says who put a runner or component in its folder.
pub const SOURCE_FILE: &str = "source";

/// The most a checksum listing may weigh.
const MAX_LISTING_BYTES: u64 = 256 * 1024;

/// The cap of an archive whose release states no size (4 GiB).
const MAX_UNSIZED_BYTES: u64 = 4 << 30;

/// Why a runner was not deleted.
#[derive(Debug, thiserror::Error)]
pub enum DeleteError {
    /// Wine still runs on a prefix that uses it, or from its folder.
    #[error("a program that uses the runner is running")]
    Running,
    #[error("{0}")]
    Other(String),
}

impl From<String> for DeleteError {
    fn from(text: String) -> Self {
        DeleteError::Other(text)
    }
}

/// Programs and bottles by the runner they resolve to.
pub fn usage_of(library: &Library) -> BTreeMap<RunnerId, usize> {
    let entries: Vec<(&Program, &BaseSettings)> = library
        .entries
        .iter()
        .flat_map(|e| {
            e.file
                .programs
                .iter()
                .map(move |p| (p, &e.file.bottle.base))
        })
        .collect();
    let mut counts = catalogue::usage(&entries);
    // A bottle's own runner counts even when no program resolves to it.
    for entry in &library.entries {
        let base = &entry.file.bottle.base;
        let used = entry
            .file
            .programs
            .iter()
            .any(|p| resolve(base, &p.settings).runner == base.runner);
        if !used {
            *counts.entry(base.runner.clone()).or_insert(0) += 1;
        }
    }
    counts
}

/// How many bottles and programs use the installed component `item`: by the
/// DXVK or VKD3D version they resolve to, or by having nvapi or LatencyFlex on.
pub fn component_usage(library: &Library, item: &Installed) -> usize {
    let wants = |settings: &BaseSettings| match item.kind {
        Kind::Dxvk => settings.dxvk.as_ref().is_some_and(|v| v.0 == item.tag),
        Kind::Vkd3d => settings.vkd3d.as_ref().is_some_and(|v| v.0 == item.tag),
        Kind::Nvapi => settings.nvapi,
        Kind::LatencyFlex => settings.latencyflex,
        Kind::Winetricks | Kind::Runner(_) => false,
    };
    library
        .entries
        .iter()
        .map(|entry| {
            let base = &entry.file.bottle.base;
            let programs = entry
                .file
                .programs
                .iter()
                .filter(|p| wants(&resolve(base, &p.settings)))
                .count();
            programs + usize::from(wants(base))
        })
        .sum()
}

/// A component (or winetricks) that is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub kind: Kind,
    pub tag: String,
    pub origin: String,
}

/// Steam's and the system's runners are never changed or deleted.
pub fn removable(runner: &RunnerInfo) -> bool {
    !matches!(runner.source, RunnerSource::Steam | RunnerSource::System)
}

/// Whether `runner` may be deleted as it is: nothing uses it and its source is not read-only.
pub fn can_delete(runner: &RunnerInfo, usage: &BTreeMap<RunnerId, usize>) -> bool {
    removable(runner) && usage.get(&runner.id).copied().unwrap_or(0) == 0
}

/// Moves every program that uses `runner` to `to`, after copying their
/// prefixes, then deletes the runner. A failure deletes nothing.
///
/// # Errors
///
/// The text of the first failure.
pub fn replace_and_delete(
    dirs: &Dirs,
    library: &Library,
    runner: &RunnerInfo,
    to: &RunnerId,
    stamp: &str,
    cancel: &CancellationToken,
) -> Result<(), DeleteError> {
    if !removable(runner) || runner.dir.parent() != Some(dirs.runners.as_path()) || &runner.id == to
    {
        return Err(format!("{} cannot be replaced", runner.id.0).into());
    }
    let folders = affected(library, &runner.id);
    idle(&folders)?;
    update_runner(dirs, &folders, &runner.id, to, stamp, cancel)?;
    // What the disk says now decides, not what the window read before.
    let (fresh, problems) = Library::load_with_home(dirs, None);
    if !problems.is_empty() {
        return Err(problems.join("; ").into());
    }
    // A game may have started while the prefixes were copied.
    idle(&folders)?;
    delete_runner(dirs, runner, &usage_of(&fresh))
}

/// The installed runner a manifest means by `id`.
pub fn find<'a>(runners: &'a [RunnerInfo], id: &RunnerId) -> Option<&'a RunnerInfo> {
    find_runner(runners, id, |r| (&r.id, r.source))
}

/// Refuses when Wine runs on the prefix of one of `folders`: the runner it is
/// using must not vanish under it.
fn idle(folders: &[PathBuf]) -> Result<(), DeleteError> {
    let running = folders
        .iter()
        .any(|dir| wine_running(Path::new("/proc"), &dir.join(PREFIX)));
    if running {
        Err(DeleteError::Running)
    } else {
        Ok(())
    }
}

/// Whether Pirita already holds a folder named as `runner`'s.
pub fn copied(dirs: &Dirs, runner: &RunnerInfo) -> bool {
    runner
        .dir
        .file_name()
        .is_some_and(|name| dirs.runners.join(name).exists())
}

/// Copies Steam's `runner` into Pirita's folder, where it can be updated and
/// deleted. Blocking: a worker runs it.
///
/// # Errors
///
/// The runner is not Steam's, or the copy failed.
pub fn copy_steam(
    dirs: &Dirs,
    runner: &RunnerInfo,
    cancel: &CancellationToken,
) -> Result<PathBuf, String> {
    if runner.source != RunnerSource::Steam {
        return Err(format!("{} is not Steam's", runner.id.0));
    }
    let name = runner
        .dir
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "the runner folder has no name".to_owned())?;
    fs::create_dir_all(&dirs.runners).map_err(|e| e.to_string())?;
    let dst = unique_dir(&dirs.runners, name);
    clone_tree(&runner.dir, &dst, cancel).map_err(|e| e.to_string())?;
    // Steam's folder may carry its own marker; this copy is Pirita's.
    let marker = dst.join(SOURCE_FILE);
    let _ = fs::remove_file(&marker);
    fs::write(&marker, "Pirita\n").map_err(|e| e.to_string())?;
    Ok(dst)
}

/// Deletes `runner`'s folder, which must be a direct child of `dirs.runners`.
///
/// # Errors
///
/// The runner is in use, read-only, outside Pirita's folder, or the delete failed.
pub fn delete_runner(
    dirs: &Dirs,
    runner: &RunnerInfo,
    usage: &BTreeMap<RunnerId, usize>,
) -> Result<(), DeleteError> {
    if !can_delete(runner, usage) {
        return Err(format!("{} is in use or read-only", runner.id.0).into());
    }
    if runner.dir.parent() != Some(dirs.runners.as_path()) {
        return Err(format!("{} is not in Pirita's runners folder", runner.dir.display()).into());
    }
    // Asked of the runner itself: a game may still run it after its manifest
    // moved to another.
    if runner_running(Path::new("/proc"), &runner.dir) {
        return Err(DeleteError::Running);
    }
    fs::remove_dir_all(&runner.dir).map_err(|e| e.to_string().into())
}

/// `YYYYMMDD-HHMMSS` in UTC.
pub fn utc_stamp(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    // Civil-from-days (Howard Hinnant), epoch 1970-01-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

/// The folders (bottle or loose) whose base or a program's own setting names `from`.
pub fn affected(library: &Library, from: &RunnerId) -> Vec<PathBuf> {
    library
        .entries
        .iter()
        .filter(|e| {
            &e.file.bottle.base.runner == from
                || e.file
                    .programs
                    .iter()
                    .any(|p| matches!(&p.settings.runner, Setting::Own(r) if r == from))
        })
        .map(|e| e.dir.clone())
        .collect()
}

/// Points `file`'s base and the programs' own choices at `to` instead of `from`.
pub fn switch_file(file: &mut BottleFile, from: &RunnerId, to: &RunnerId) {
    if &file.bottle.base.runner == from {
        file.bottle.base.runner = to.clone();
    }
    for program in &mut file.programs {
        if matches!(&program.settings.runner, Setting::Own(r) if r == from) {
            program.settings.runner = Setting::Own(to.clone());
        }
    }
}

/// Copies every affected prefix to `copias/<parent>-<name>-<stamp>`, and only when all
/// copies are made switches the manifests. A failed copy removes the copies
/// made and changes no manifest.
///
/// # Errors
///
/// The text of the first failure.
pub fn update_runner(
    dirs: &Dirs,
    folders: &[PathBuf],
    from: &RunnerId,
    to: &RunnerId,
    stamp: &str,
    cancel: &CancellationToken,
) -> Result<usize, String> {
    let mut made: Vec<PathBuf> = Vec::new();
    let copied = (|| {
        fs::create_dir_all(&dirs.copies).map_err(|e| e.to_string())?;
        for dir in folders {
            let src = dir.join(PREFIX);
            if !src.is_dir() {
                continue;
            }
            let part = |p: Option<&std::ffi::OsStr>| {
                p.map_or_else(String::new, |n| n.to_string_lossy().into_owned())
            };
            // The parent tells a bottle from a loose folder of the same name.
            let name = format!(
                "{}-{}-{stamp}",
                part(dir.parent().and_then(|p| p.file_name())),
                part(dir.file_name())
            );
            let mut dst = dirs.copies.join(&name);
            let mut n = 1;
            while dst.exists() {
                n += 1;
                dst = dirs.copies.join(format!("{name}-{n}"));
            }
            // `dst` did not exist a line ago, so cleanup only removes what we made.
            made.push(dst.clone());
            clone_tree(&src, &dst, cancel).map_err(|e| e.to_string())?;
        }
        Ok::<(), String>(())
    })();
    if let Err(error) = copied {
        for dst in made {
            let _ = fs::remove_dir_all(dst);
        }
        return Err(error);
    }
    let mut switched = 0;
    for dir in folders {
        let path = dir.join(MANIFEST);
        let mut file = store::load(&path).map_err(|e| e.to_string())?;
        switch_file(&mut file, from, to);
        store::save(&path, &file).map_err(|e| e.to_string())?;
        switched += 1;
    }
    Ok(switched)
}

/// Where a release of `source` is installed: `runners/<tag>`,
/// `components/<kind>/<tag>`, or winetricks' file in `tools/`.
pub fn install_dir(dirs: &Dirs, source: &Source, tag: &str) -> Option<PathBuf> {
    let plain = !tag.is_empty() && !tag.starts_with('.') && !tag.contains(['/', '\\']);
    if !plain {
        return None;
    }
    match source.kind {
        Kind::Runner(_) => Some(dirs.runners.join(tag)),
        Kind::Winetricks => Some(dirs.tools.join(format!("winetricks-{tag}"))),
        other => Some(dirs.components.join(kind_dir(other)?).join(tag)),
    }
}

/// The folder name of a component kind under `components/`.
pub fn kind_dir(kind: Kind) -> Option<&'static str> {
    match kind {
        Kind::Dxvk => Some("dxvk"),
        Kind::Vkd3d => Some("vkd3d"),
        Kind::Nvapi => Some("nvapi"),
        Kind::LatencyFlex => Some("latencyflex"),
        Kind::Runner(_) | Kind::Winetricks => None,
    }
}

/// What stops a download.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    Cancelled,
    /// The digest does not match the listing: nothing was installed.
    Checksum,
    Other(String),
}

fn classify(error: &DownloadError) -> Failure {
    match error {
        DownloadError::Checksum { .. } => Failure::Checksum,
        DownloadError::Child(crate::child::ChildError::Cancelled) => Failure::Cancelled,
        other => Failure::Other(other.to_string()),
    }
}

fn from_extract(error: ExtractError) -> Failure {
    match &error {
        ExtractError::Download(inner) => classify(inner),
        _ => Failure::Other(error.to_string()),
    }
}

fn from_winetricks(error: WinetricksError) -> Failure {
    match &error {
        WinetricksError::Download(inner) => classify(inner),
        _ => Failure::Other(error.to_string()),
    }
}

/// The URL's last segment, when it can name a file inside `downloads`.
fn file_name_of(url: &str) -> Option<&str> {
    let name = url.rsplit('/').next()?;
    let plain = !name.is_empty() && name != "." && name != ".." && !name.contains('\0');
    plain.then_some(name)
}

/// Downloads `release`, checks it against its listing and installs it. A
/// failure leaves nothing at the destination. Blocking: a worker runs it.
///
/// # Errors
///
/// [`Failure`].
pub fn install_release(
    dirs: &Dirs,
    host: &tools::Tools,
    source: &Source,
    release: &Release,
    progress: &mut dyn FnMut(u64),
    cancel: &CancellationToken,
) -> Result<(), Failure> {
    let (Some(curl), Some(tar)) = (&host.curl, &host.tar) else {
        return Err(Failure::Other("curl or tar is missing".to_owned()));
    };
    let Some(dest) = install_dir(dirs, source, &release.tag) else {
        return Err(Failure::Other(format!("bad release name {}", release.tag)));
    };
    if source.kind == Kind::Winetricks {
        return winetricks::install(curl, tar, &dirs.tools, release, cancel)
            .map(|_| ())
            .map_err(from_winetricks);
    }
    let io = |e: std::io::Error| Failure::Other(e.to_string());
    let downloads = dirs.tools.join("downloads");
    fs::create_dir_all(&downloads).map_err(io)?;
    let name = file_name_of(&release.asset_url)
        .ok_or_else(|| Failure::Other("the asset URL names no file".to_owned()))?;
    let archive = downloads.join(name);
    let cap = if release.size == 0 {
        MAX_UNSIZED_BYTES
    } else {
        release.size.saturating_add(download::SLACK)
    };
    let result = (|| {
        download::fetch(curl, &release.asset_url, &archive, cap, progress, cancel)
            .map_err(|e| classify(&e))?;
        let listing = match (&source.checksum, &release.checksum_url) {
            (Some(_), Some(url)) => {
                let path = downloads.join(format!("{name}.sum"));
                let fetched =
                    download::fetch(curl, url, &path, MAX_LISTING_BYTES, &mut |_| {}, cancel)
                        .map_err(|e| classify(&e));
                let text = fetched.and_then(|_| fs::read_to_string(&path).map_err(io));
                let _ = fs::remove_file(&path);
                Some(text?)
            }
            (Some(_), None) => {
                return Err(Failure::Other("no checksum for this release".to_owned()))
            }
            (None, _) => None,
        };
        let digest =
            match &listing {
                Some(text) => Some(download::sum_for(text, name).ok_or_else(|| {
                    Failure::Other("the checksum list has no such file".to_owned())
                })?),
                None => None,
            };
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        let expected = digest.as_deref().map(|hex| (hex, source.checksum_kind));
        extract::install(tar, &archive, expected, &dest).map_err(from_extract)?;
        fs::write(dest.join(SOURCE_FILE), "Pirita\n").map_err(io)
    })();
    let _ = fs::remove_file(&archive);
    result
}
