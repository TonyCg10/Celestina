//! Importing Bottles' bottles over temporary folders: what is skipped, what is
//! copied and which folders a new bottle shares.

use std::fs;
use std::path::{Path, PathBuf};

use celestina_core::CancellationToken;
use pirita_core::{store, BottleFile, Home, Program, ProgramId};
use pirita_io::import::{import_one, scan, Failure, Mode, Override};
use pirita_io::manage::{MANIFEST, PREFIX};
use pirita_io::paths::Dirs;

struct Scratch(PathBuf);

impl Scratch {
    fn new(label: &str) -> std::io::Result<Self> {
        // Not under /tmp: the folder rules refuse system folders.
        let path = Path::new(env!("CARGO_TARGET_TMPDIR"))
            .join(format!("pirita-import-{label}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path)?;
        Ok(Self(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn program(id: &str, name: &str, home: Home) -> Program {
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

fn fake_home(scratch: &Scratch) -> Result<(PathBuf, PathBuf), Box<dyn std::error::Error>> {
    let home = scratch.0.join("home");
    let root = home.join(".local/share/bottles");
    let bottle = root.join("bottles/Juegos");
    fs::create_dir_all(bottle.join("drive_c"))?;
    fs::create_dir_all(bottle.join("grids"))?;
    fs::write(bottle.join("drive_c/x.txt"), "prefix data")?;
    fs::write(bottle.join("grids/cover.png"), "png")?;
    fs::write(
        bottle.join("bottle.yml"),
        "Name: Juegos\nRunner: soda-9\nDXVK: dxvk-2.4\nWindows: win10\n",
    )?;
    fs::create_dir_all(root.join("runners/soda-9/bin"))?;
    fs::write(root.join("runners/soda-9/bin/wine"), "x")?;
    fs::create_dir_all(root.join("dxvk/dxvk-2.4"))?;
    fs::write(root.join("dxvk/dxvk-2.4/d3d9.dll"), "x")?;
    Ok((home, root))
}

fn pirita_dirs(scratch: &Scratch) -> Dirs {
    Dirs::under(&scratch.0.join("data"), &scratch.0.join("state"))
}

#[test]
fn import_skips_existing_slug() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("import-skip")?;
    let (home, _) = fake_home(&scratch)?;
    let dirs = pirita_dirs(&scratch);
    let root = home.join(".local/share/bottles");
    let first = scan(&root, &dirs.bottles).candidates;
    assert_eq!(first.len(), 1);
    assert!(!first[0].exists);
    let existing = dirs.bottles.join(first[0].slug());
    fs::create_dir_all(&existing)?;
    fs::write(existing.join("keep"), "mine")?;
    let again = scan(&root, &dirs.bottles).candidates;
    assert!(again[0].exists);
    let cancel = CancellationToken::new();
    import_one(
        &dirs,
        &again[0],
        true,
        Mode::Real,
        Override {
            text: None,
            home: Some(Path::new("/home/nobody")),
        },
        &mut |_| {},
        &cancel,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(fs::read_to_string(existing.join("keep"))?, "mine");
    assert!(!existing.join(PREFIX).exists());
    Ok(())
}

#[test]
fn two_bottles_with_one_slug_both_import() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("import-dup")?;
    let (home, root) = fake_home(&scratch)?;
    let second = root.join("bottles/juegos!");
    fs::create_dir_all(second.join("drive_c"))?;
    fs::write(
        second.join("bottle.yml"),
        "Name: juegos!\nRunner: soda-9\nExternal_Programs:\n  g1:\n    name: G\n    executable: g.exe\n    path: C:\\\\g.exe\n",
    )?;
    let broken = root.join("bottles/rota");
    fs::create_dir_all(&broken)?;
    fs::write(broken.join("bottle.yml"), "Name: x\nList: [a, *y]\n")?;
    let dirs = pirita_dirs(&scratch);
    let root = home.join(".local/share/bottles");
    let found = scan(&root, &dirs.bottles);
    let slugs: Vec<&str> = found.candidates.iter().map(|c| c.slug()).collect();
    assert_eq!(slugs.len(), 2, "{slugs:?}");
    assert_ne!(slugs[0], slugs[1]);
    assert_eq!(found.unreadable.len(), 1);
    assert_eq!(found.unreadable[0].name, "rota");
    let programs: usize = found
        .candidates
        .iter()
        .map(|c| c.imported.programs.len())
        .sum();
    assert_eq!(programs, 1);
    for cand in &found.candidates {
        let slug = &cand.imported.bottle.slug;
        assert!(cand
            .imported
            .programs
            .iter()
            .all(|p| p.home == pirita_core::Home::Bottle(slug.clone())));
    }
    Ok(())
}

#[test]
fn import_non_btrfs_asks_before_copy() -> Result<(), Box<dyn std::error::Error>> {
    let scratch = Scratch::new("import-ask")?;
    let (home, _) = fake_home(&scratch)?;
    let dirs = pirita_dirs(&scratch);
    let root = home.join(".local/share/bottles");
    let found = scan(&root, &dirs.bottles).candidates;
    let cand = &found[0];
    let cancel = CancellationToken::new();
    let dest = dirs.bottles.join(cand.slug());
    match import_one(
        &dirs,
        cand,
        true,
        Mode::Reflink,
        Override {
            text: None,
            home: Some(Path::new("/home/nobody")),
        },
        &mut |_| {},
        &cancel,
    ) {
        Err(Failure::NeedsRealCopy(ask)) => {
            assert!(ask.size >= "prefix data".len() as u64);
            assert!(!dest.exists(), "a refused copy leaves no bottle");
            assert!(!dirs
                .bottles
                .join(format!("{}.importing", cand.slug()))
                .exists());
        }
        Ok(()) => assert!(dest.join(PREFIX).join("drive_c/x.txt").is_file()),
        Err(other) => return Err(format!("unexpected {other:?}").into()),
    }
    if !dest.exists() {
        import_one(
            &dirs,
            cand,
            true,
            Mode::Real,
            Override {
                text: None,
                home: Some(Path::new("/home/nobody")),
            },
            &mut |_| {},
            &cancel,
        )
        .map_err(|e| format!("{e:?}"))?;
    }
    assert!(dest.join(PREFIX).join("drive_c/x.txt").is_file());
    assert!(!dest.join(PREFIX).join("grids").exists());
    assert!(!dest.join(PREFIX).join("bottle.yml").exists());
    assert!(dest.join(MANIFEST).is_file());
    let source = fs::read_to_string(dirs.runners.join("soda-9/source"))?;
    assert_eq!(source.trim(), "Bottles");
    assert!(dirs.components.join("dxvk/dxvk-2.4/d3d9.dll").is_file());
    assert!(dirs.components.join("dxvk/dxvk-2.4/source").is_file());
    Ok(())
}

// ---- PIR-2.4: import and first-load migration ----

fn import_with_override(
    label: &str,
    override_text: impl FnOnce(&Path) -> Option<String>,
) -> Result<(BottleFile, Option<String>), Box<dyn std::error::Error>> {
    let scratch = Scratch::new(label)?;
    let (home, _) = fake_home(&scratch)?;
    let override_bytes = override_text(&scratch.0).map(String::into_bytes);
    let dirs = pirita_dirs(&scratch);
    if let Some(bytes) = override_bytes {
        let dir = home.join(".local/share/flatpak/overrides");
        fs::create_dir_all(&dir)?;
        fs::write(dir.join("com.usebottles.bottles"), bytes)?;
    }
    let text = pirita_io::bottles_override::read(&home);
    let root = home.join(".local/share/bottles");
    let mut cand = scan(&root, &dirs.bottles).candidates.remove(0);
    let mut game = program(
        "game",
        "Game",
        Home::Bottle(cand.imported.bottle.slug.clone()),
    );
    game.exe = PathBuf::from("/games/foo/game.exe");
    cand.imported.programs = vec![game];
    import_one(
        &dirs,
        &cand,
        false,
        Mode::Real,
        Override {
            text: text.as_deref(),
            home: Some(&home),
        },
        &mut |_| {},
        &CancellationToken::new(),
    )
    .map_err(|e| format!("{e:?}"))?;
    let file = store::load(&dirs.bottles.join(cand.slug()).join(MANIFEST))?;
    Ok((file, text))
}

#[test]
fn import_takes_folders_from_the_override() -> Result<(), Box<dyn std::error::Error>> {
    let (file, _) = import_with_override("pir24-override", |root| {
        let (games, roms) = (root.join("shared/games"), root.join("shared/roms"));
        fs::create_dir_all(&games).ok()?;
        fs::create_dir_all(&roms).ok()?;
        Some(format!(
            "[Context]\nfilesystems={};{}:ro;xdg-download\n",
            games.display(),
            roms.display()
        ))
    })?;
    let folders = &file.bottle.base.folders;
    assert_eq!(folders.len(), 2, "{folders:?}");
    assert!(folders[0].path.ends_with("shared/games"));
    assert!(folders[0].writable);
    assert!(folders[1].path.ends_with("shared/roms"));
    assert!(!folders[1].writable);
    assert!(file.bottle.folders_from_bottles);
    assert!(file.bottle.base.isolate);
    Ok(())
}

#[test]
fn import_drops_override_folders_the_window_refuses() -> Result<(), Box<dyn std::error::Error>> {
    let (file, _) = import_with_override("pir24-refused", |root| {
        let ssh = root.join("home/.ssh");
        fs::create_dir_all(&ssh).ok()?;
        Some(format!(
            "filesystems=/usr/share:ro;{};{}\n",
            ssh.display(),
            root.join("unplugged").display()
        ))
    })?;
    let folders = &file.bottle.base.folders;
    assert_eq!(folders.len(), 1, "{folders:?}");
    assert!(folders[0].path.ends_with("unplugged"));
    Ok(())
}

#[test]
fn import_falls_back_to_exe_folders_when_the_override_is_all_refused(
) -> Result<(), Box<dyn std::error::Error>> {
    let (file, _) = import_with_override("pir24-allrefused", |_| {
        Some("filesystems=/usr/share\n".into())
    })?;
    let folders = &file.bottle.base.folders;
    assert_eq!(folders.len(), 1, "{folders:?}");
    assert_eq!(folders[0].path, PathBuf::from("/games/foo"));
    assert!(!file.bottle.folders_from_bottles);
    Ok(())
}

#[test]
fn import_without_override_uses_exe_folders() -> Result<(), Box<dyn std::error::Error>> {
    let (file, text) = import_with_override("pir24-noover", |_| None)?;
    assert!(text.is_none());
    let folders = &file.bottle.base.folders;
    assert_eq!(folders.len(), 1, "{folders:?}");
    assert_eq!(folders[0].path, PathBuf::from("/games/foo"));
    assert!(folders[0].writable);
    assert!(!file.bottle.folders_from_bottles);
    assert!(file.bottle.base.isolate);
    Ok(())
}
