//! Library and runner files over temporary folders: making a program loose,
//! updating, replacing and deleting runners.

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU32, Ordering},
};

use celestina_core::CancellationToken;
use pirita_core::{
    catalogue::{Family, RunnerSource},
    store, Bottle, BottleFile, BottleSlug, Home, ListSection, Program, ProgramId, RunnerId,
    Setting, WineVersion,
};
use pirita_io::{
    library::{keep_run_marks, make_loose, unique_dir, Entry, Library, RunnerInfo},
    manage::{MANIFEST, PREFIX},
    paths::Dirs,
    runners::{delete_runner, replace_and_delete, update_runner, usage_of, utc_stamp},
};

pub(crate) struct Scratch(pub(crate) PathBuf);

impl Scratch {
    pub(crate) fn new(label: &str) -> Result<Self, Box<dyn std::error::Error>> {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        // Not under /tmp: the folder rules refuse system folders.
        let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("pirita-library-{label}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn pirita_dirs(scratch: &Scratch) -> Dirs {
    Dirs::under(&scratch.0.join("data"), &scratch.0.join("state"))
}

pub(crate) fn program(id: &str, name: &str, home: Home) -> Program {
    Program {
        id: ProgramId(id.to_owned()),
        name: name.to_owned(),
        exe: PathBuf::from(format!("/games/{name}/{name}.exe")),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home,
        settings: Default::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }
}

pub(crate) fn bottle_file(name: &str, programs: Vec<Program>) -> BottleFile {
    let mut bottle = Bottle::new(name);
    bottle.base.runner = RunnerId("proton-cachyos".to_owned());
    bottle.base.mangohud = true;
    let mut file = BottleFile::new(bottle);
    file.programs = programs;
    file
}

pub(crate) fn entry(dir: &Path, file: BottleFile) -> Entry {
    Entry {
        dir: dir.to_owned(),
        file,
    }
}

fn id(text: &str) -> ProgramId {
    ProgramId(text.to_owned())
}

#[test]
fn make_loose_copies_then_switches() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("loose")?;
    let dirs = Dirs::under(&scratch.0.join("data"), &scratch.0.join("state"));
    let bottle_dir = dirs.bottles.join("juegos");
    fs::create_dir_all(bottle_dir.join(PREFIX).join("drive_c/windows"))?;
    fs::write(
        bottle_dir.join(PREFIX).join("drive_c/windows/a.dll"),
        b"dll",
    )?;
    let mut moved = program(
        "el2",
        "Endless Legend 2",
        Home::Bottle(BottleSlug::from_name("Juegos")),
    );
    moved.settings.mangohud = Setting::Own(false);
    moved.hidden_in = ListSection::ALL.into();
    let stays = program(
        "ck3",
        "Crusader Kings III",
        Home::Bottle(BottleSlug::from_name("Juegos")),
    );
    let mut file = bottle_file("Juegos", vec![moved, stays]);
    file.bottle.last_wine = Some(WineVersion::parse("wine-11.0")?);
    store::save(&bottle_dir.join(MANIFEST), &file)?;
    let source = entry(&bottle_dir, file);

    let chosen = RunnerId("system".into());
    let made = make_loose(
        &dirs,
        &source,
        &id("el2"),
        &chosen,
        &CancellationToken::new(),
    )?;
    // Copied: the prefix is in the new folder and the old one is untouched.
    assert!(made.dir.starts_with(&dirs.loose));
    assert_eq!(
        fs::read(made.dir.join(PREFIX).join("drive_c/windows/a.dll"))?,
        b"dll"
    );
    assert!(bottle_dir
        .join(PREFIX)
        .join("drive_c/windows/a.dll")
        .is_file());
    // Switched: the new manifest holds the program, loose, with the new runner and its own values as base.
    let loose = store::load(&made.dir.join(MANIFEST))?;
    assert!(loose.loose);
    // Hidden in its environment's list; the loose one is another.
    assert_eq!(
        loose.programs[0].hidden_in,
        [ListSection::Library, ListSection::Console].into()
    );
    assert_eq!(loose.programs.len(), 1);
    assert_eq!(loose.programs[0].home, Home::Loose);
    assert_eq!(loose.programs[0].settings, Default::default());
    assert_eq!(loose.bottle.base.runner, RunnerId("system".into()));
    assert!(!loose.bottle.base.mangohud);
    assert_eq!(
        loose.bottle.last_wine.as_ref().map(WineVersion::text),
        Some("wine-11.0")
    );
    // The bottle lost the program and kept the other.
    let left = store::load(&bottle_dir.join(MANIFEST))?;
    assert_eq!(left.programs.len(), 1);
    assert_eq!(left.programs[0].id, id("ck3"));
    assert_eq!(left.bottle.base.runner, RunnerId("proton-cachyos".into()));
    // And the library reads both back.
    let (library, problems) = Library::load(&dirs);
    assert!(problems.is_empty(), "{problems:?}");
    assert_eq!(library.loose_programs().len(), 1);
    assert_eq!(
        library.programs_of(&BottleSlug::from_name("Juegos")).len(),
        1
    );
    // A failed move leaves the bottle as it was.
    let again = make_loose(
        &dirs,
        &source,
        &id("nope"),
        &chosen,
        &CancellationToken::new(),
    );
    assert!(again.is_err());
    assert_eq!(store::load(&bottle_dir.join(MANIFEST))?.programs.len(), 1);
    assert_eq!(
        unique_dir(&dirs.loose, "endless-legend-2")
            .file_name()
            .ok_or("no file name")?,
        "endless-legend-2-2"
    );
    Ok(())
}

#[test]
fn update_copies_prefixes_before_switch() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("update")?;
    let dirs = pirita_dirs(&scratch);
    let dir = dirs.bottles.join("juegos");
    fs::create_dir_all(dir.join(PREFIX))?;
    fs::write(dir.join(PREFIX).join("save.dat"), "data")?;
    let old = RunnerId("proton-1".to_owned());
    let new = RunnerId("proton-2".to_owned());
    let mut file = bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]);
    file.bottle.base.runner = old.clone();
    file.programs[0].settings.runner = Setting::Own(old.clone());
    store::save(&dir.join(MANIFEST), &file)?;
    let cancel = CancellationToken::new();
    let folders = vec![dir.clone()];

    fs::create_dir_all(dirs.copies.parent().ok_or("no parent")?)?;
    fs::write(&dirs.copies, "not a folder")?;
    let blocked = update_runner(&dirs, &folders, &old, &new, "20261220-100000", &cancel);
    assert!(blocked.is_err());
    let kept = store::load(&dir.join(MANIFEST))?;
    assert_eq!(kept.bottle.base.runner, old, "no copy, no switch");
    fs::remove_file(&dirs.copies)?;

    let done = update_runner(&dirs, &folders, &old, &new, "20261220-100000", &cancel)?;
    assert_eq!(done, 1);
    let parent = dirs.bottles.file_name().ok_or("no name")?.to_string_lossy();
    let copy_dir = dirs.copies.join(format!("{parent}-juegos-20261220-100000"));
    assert_eq!(fs::read_to_string(copy_dir.join("save.dat"))?, "data");
    let switched = store::load(&dir.join(MANIFEST))?;
    assert_eq!(switched.bottle.base.runner, new);
    assert_eq!(switched.programs[0].settings.runner, Setting::Own(new));
    assert_eq!(utc_stamp(0), "19700101-000000");
    Ok(())
}

/// A bottle on the installed Pirita runner `proton-1`, with `proton-2` beside it.
fn bottle_on_runner(
    scratch: &Scratch,
) -> Result<(Dirs, PathBuf, RunnerInfo), Box<dyn std::error::Error>> {
    let dirs = pirita_dirs(scratch);
    let dir = dirs.bottles.join("juegos");
    fs::create_dir_all(dir.join(PREFIX))?;
    fs::write(dir.join(PREFIX).join("save.dat"), "data")?;
    let mut file = bottle_file("Juegos", vec![program("p1", "Uno", Home::Loose)]);
    file.bottle.base.runner = RunnerId("proton-1".to_owned());
    store::save(&dir.join(MANIFEST), &file)?;
    let folder = dirs.runners.join("proton-1");
    fs::create_dir_all(folder.join("bin"))?;
    let info = RunnerInfo {
        id: RunnerId("proton-1".to_owned()),
        wine: folder.join("bin/wine"),
        family: Family::Proton,
        dir: folder,
        source: RunnerSource::Pirita,
        tag: None,
    };
    Ok((dirs, dir, info))
}

#[test]
fn deleting_a_used_runner_moves_its_programs_first() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("replace")?;
    let (dirs, dir, info) = bottle_on_runner(&scratch)?;
    let (library, _) = Library::load_with_home(&dirs, None);
    let to = RunnerId("proton-2".to_owned());
    let cancel = CancellationToken::new();
    replace_and_delete(&dirs, &library, &info, &to, "s", &cancel)?;
    assert!(!info.dir.exists(), "the runner is gone");
    assert_eq!(store::load(&dir.join(MANIFEST))?.bottle.base.runner, to);
    assert_eq!(fs::read_dir(&dirs.copies)?.count(), 1);
    Ok(())
}

#[test]
fn a_failed_copy_deletes_nothing() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("replace-blocked")?;
    let (dirs, dir, info) = bottle_on_runner(&scratch)?;
    let (library, _) = Library::load_with_home(&dirs, None);
    fs::create_dir_all(dirs.copies.parent().ok_or("no parent")?)?;
    fs::write(&dirs.copies, "not a folder")?;
    let to = RunnerId("proton-2".to_owned());
    let cancel = CancellationToken::new();
    let done = replace_and_delete(&dirs, &library, &info, &to, "s", &cancel);
    assert!(done.is_err());
    assert!(info.dir.is_dir(), "the runner stays");
    assert_eq!(
        store::load(&dir.join(MANIFEST))?.bottle.base.runner,
        info.id
    );
    Ok(())
}

#[test]
fn update_copies_of_same_named_folders_do_not_collide() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("update-same")?;
    let dirs = pirita_dirs(&scratch);
    let old = RunnerId("proton-1".to_owned());
    let new = RunnerId("proton-2".to_owned());
    let mut folders = Vec::new();
    for root in [&dirs.bottles, &dirs.loose] {
        let dir = root.join("x");
        fs::create_dir_all(dir.join(PREFIX))?;
        fs::write(
            dir.join(PREFIX).join("who"),
            root.to_string_lossy().as_bytes(),
        )?;
        let mut file = bottle_file("X", vec![]);
        file.bottle.base.runner = old.clone();
        store::save(&dir.join(MANIFEST), &file)?;
        folders.push(dir);
    }
    let cancel = CancellationToken::new();
    for _ in 0..2 {
        update_runner(&dirs, &folders, &old, &new, "s", &cancel)?;
    }
    let names: Vec<String> = fs::read_dir(&dirs.copies)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 4, "{names:?}");
    Ok(())
}

#[test]
fn a_bottle_without_programs_protects_its_runner() {
    let runner = RunnerId("soda-10".to_owned());
    let mut file = bottle_file("Vacia", vec![]);
    file.bottle.base.runner = runner.clone();
    let library = Library {
        entries: vec![entry(Path::new("/b"), file)],
    };
    let usage = usage_of(&library);
    assert_eq!(usage.get(&runner), Some(&1));
}

#[test]
fn delete_refused_when_used() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("delete")?;
    let dirs = pirita_dirs(&scratch);
    let folder = dirs.runners.join("soda-10");
    fs::create_dir_all(folder.join("bin"))?;
    let info = |source| RunnerInfo {
        id: RunnerId("soda-10".to_owned()),
        wine: folder.join("bin/wine"),
        family: Family::Wine,
        dir: folder.clone(),
        source,
        tag: None,
    };
    let mut usage = BTreeMap::new();
    usage.insert(RunnerId("soda-10".to_owned()), 2usize);
    let own = info(RunnerSource::Pirita);
    assert!(delete_runner(&dirs, &own, &usage).is_err());
    assert!(folder.is_dir());
    let steam = info(RunnerSource::Steam);
    assert!(delete_runner(&dirs, &steam, &BTreeMap::new()).is_err());
    assert!(folder.is_dir());
    delete_runner(&dirs, &own, &BTreeMap::new())?;
    assert!(!folder.exists());
    Ok(())
}

#[test]
fn make_loose_edits_the_manifest_on_disk_not_the_stale_copy(
) -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("loose-stale")?;
    let dirs = Dirs::under(&scratch.0.join("data"), &scratch.0.join("state"));
    let bottle_dir = dirs.bottles.join("juegos");
    fs::create_dir_all(bottle_dir.join(PREFIX))?;
    let home = Home::Bottle(BottleSlug::from_name("Juegos"));
    let file = bottle_file(
        "Juegos",
        vec![program("a", "Uno", home.clone()), program("b", "Dos", home)],
    );
    store::save(&bottle_dir.join(MANIFEST), &file)?;
    let stale = entry(&bottle_dir, file.clone());
    let mut edited = file;
    edited.bottle.windows = "win7".to_owned();
    store::save(&bottle_dir.join(MANIFEST), &edited)?;
    let made = make_loose(
        &dirs,
        &stale,
        &ProgramId("a".into()),
        &RunnerId("system".into()),
        &CancellationToken::new(),
    )?;
    let disk = store::load(&bottle_dir.join(MANIFEST))?;
    assert_eq!(disk.bottle.windows, "win7");
    assert_eq!(disk.programs.len(), 1);
    assert_eq!(made.source.file, disk);
    Ok(())
}

#[test]
fn a_window_save_keeps_the_marks_a_launch_wrote() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("marks")?;
    let path = scratch.0.join(MANIFEST);
    let mut on_disk = bottle_file("Juegos", vec![]);
    on_disk.bottle.last_wine = Some(WineVersion::parse("wine-11.0")?);
    on_disk
        .bottle
        .applied_registry
        .insert("k".to_owned(), "v".to_owned());
    store::save(&path, &on_disk)?;
    let window_copy = bottle_file("Juegos", vec![]);
    let kept = keep_run_marks(&path, window_copy);
    assert_eq!(kept.bottle.last_wine, on_disk.bottle.last_wine);
    assert_eq!(
        kept.bottle.applied_registry,
        on_disk.bottle.applied_registry
    );
    Ok(())
}
