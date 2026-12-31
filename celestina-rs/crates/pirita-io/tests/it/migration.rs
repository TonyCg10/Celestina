//! The first load of a manifest from before isolation, and the bound on the
//! Bottles override it reads.

use std::fs;

use pirita_core::{store, Bottle, BottleFile, BottleSlug, Home};
use pirita_io::library::Library;
use pirita_io::manage::MANIFEST;

use crate::library::{pirita_dirs, program, Scratch};

#[test]
fn override_over_cap_ignored() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("pir24-cap")?;
    let dir = scratch.0.join("home/.local/share/flatpak/overrides");
    fs::create_dir_all(&dir)?;
    let file = dir.join("com.usebottles.bottles");
    let mut big = b"filesystems=/mnt/games\n".to_vec();
    big.resize(64 * 1024 + 1, b'#');
    fs::write(&file, &big)?;
    assert_eq!(
        pirita_io::bottles_override::read(&scratch.0.join("home")),
        None
    );
    big.truncate(64 * 1024);
    fs::write(&file, &big)?;
    assert!(pirita_io::bottles_override::read(&scratch.0.join("home")).is_some());
    fs::write(&file, [0xff, 0xfe, b'x'])?;
    assert_eq!(
        pirita_io::bottles_override::read(&scratch.0.join("home")),
        None
    );
    fs::remove_file(&file)?;
    assert_eq!(
        pirita_io::bottles_override::read(&scratch.0.join("home")),
        None
    );
    Ok(())
}

#[test]
fn old_manifest_migrates_once() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("pir24-old")?;
    let dirs = pirita_dirs(&scratch);
    let home = scratch.0.join("home");
    let overrides = home.join(".local/share/flatpak/overrides");
    fs::create_dir_all(&overrides)?;
    let games = scratch.0.join("shared/games");
    fs::create_dir_all(&games)?;
    fs::write(
        overrides.join("com.usebottles.bottles"),
        format!("filesystems={};xdg-download\n", games.display()),
    )?;
    let slug = BottleSlug::from_name("Old");
    let dir = dirs.bottles.join("old");
    fs::create_dir_all(&dir)?;
    let mut file = BottleFile::new(Bottle::new("Old"));
    file.programs = vec![program("p", "P", Home::Bottle(slug))];
    store::save(&dir.join(MANIFEST), &file)?;
    // An old manifest: no isolation keys at all.
    let text = fs::read_to_string(dir.join(MANIFEST))?;
    let old: String = text
        .lines()
        .filter(|l| {
            let t = l.trim_start();
            !(t.starts_with("isolate") || t.starts_with("network") || t.starts_with("folders"))
        })
        .map(|l| format!("{l}\n"))
        .collect();
    assert!(!old.contains("isolate"), "{old}");
    fs::write(dir.join(MANIFEST), &old)?;
    assert!(store::load(&dir.join(MANIFEST))?.isolation_unset);

    let (first, problems) = Library::load_with_home(&dirs, Some(&home));
    assert!(problems.is_empty(), "{problems:?}");
    let base = &first.entries[0].file.bottle.base;
    assert!(base.isolate && base.network);
    assert_eq!(base.folders.len(), 1);
    assert_eq!(base.folders[0].path, games);
    assert!(first.entries[0].file.bottle.folders_from_bottles);
    let saved = fs::read(dir.join(MANIFEST))?;
    let stamp = fs::metadata(dir.join(MANIFEST))?.modified()?;
    assert!(!store::load(&dir.join(MANIFEST))?.isolation_unset);

    // A different override now must not matter: the file is migrated.
    fs::remove_file(overrides.join("com.usebottles.bottles"))?;
    let (second, _) = Library::load_with_home(&dirs, Some(&home));
    assert_eq!(fs::read(dir.join(MANIFEST))?, saved);
    assert_eq!(fs::metadata(dir.join(MANIFEST))?.modified()?, stamp);
    assert_eq!(second.entries[0].file.bottle.base.folders, base.folders);
    Ok(())
}
