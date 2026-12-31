//! Environment management over temporary folders: what may be deleted, what a
//! copy changes and which folder a new bottle takes.

use std::fs;
use std::path::PathBuf;

use celestina_core::CancellationToken;
use pirita_core::{store, Bottle, BottleFile, Home, Program, ProgramId, ProgramSettings};
use pirita_io::manage::{self, ManageError, MANIFEST, PREFIX};
use pirita_io::paths::Dirs;

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pirita-manage-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("temp dir");
        Self(dir)
    }

    fn dirs(&self) -> Dirs {
        Dirs::under(&self.0.join("data"), &self.0.join("state"))
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The bottle `juegos` with one program inside its prefix.
fn juegos(dirs: &Dirs) -> PathBuf {
    let dir = dirs.bottles.join("juegos");
    fs::create_dir_all(dir.join(PREFIX).join("drive_c")).expect("prefix");
    fs::write(dir.join(PREFIX).join("drive_c/game.exe"), "exe").expect("game");
    let mut file = BottleFile::new(Bottle::new("Juegos"));
    file.programs = vec![Program {
        id: ProgramId("p1".to_owned()),
        name: "Uno".to_owned(),
        exe: dir.join(PREFIX).join("drive_c/game.exe"),
        cwd: None,
        args: String::new(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: Home::Bottle(file.bottle.slug.clone()),
        settings: ProgramSettings::default(),
        broken: false,
        native: false,
        hidden_in: Default::default(),
    }];
    store::save(&dir.join(MANIFEST), &file).expect("manifest");
    dir
}

#[test]
fn delete_refuses_a_running_game() {
    let t = Temp::new("running");
    let dirs = t.dirs();
    let dir = juegos(&dirs);
    let live = [ProgramId("p1".to_owned())];
    assert!(matches!(
        manage::delete(&dirs, &dir, &live),
        Err(ManageError::Running(_))
    ));
    let cancel = CancellationToken::new();
    let mut id = || ProgramId("p2".to_owned());
    assert!(matches!(
        manage::duplicate(&dirs, &dir, "Otro", &live, &mut id, &cancel),
        Err(ManageError::Running(_))
    ));
    assert!(dir.join(PREFIX).is_dir());
    assert!(!dirs.bottles.join("otro").exists());
    manage::delete(&dirs, &dir, &[]).expect("stopped");
    assert!(!dir.exists());
}

#[test]
fn delete_refuses_a_folder_outside() {
    let t = Temp::new("outside");
    let dirs = t.dirs();
    juegos(&dirs);
    let outside = t.0.join("elsewhere");
    fs::create_dir_all(&outside).expect("dir");
    store::save(&outside.join(MANIFEST), &BottleFile::new(Bottle::new("x"))).expect("manifest");
    let link = dirs.bottles.join("link");
    std::os::unix::fs::symlink(&outside, &link).expect("link");
    let deep = dirs.bottles.join("juegos").join(PREFIX);
    for dir in [
        &outside,
        &link,
        &deep,
        &dirs.bottles,
        &dirs.bottles.join("juegos/.."),
    ] {
        assert!(
            matches!(
                manage::delete(&dirs, dir, &[]),
                Err(ManageError::Outside { .. })
            ),
            "{}",
            dir.display()
        );
    }
    assert!(outside.join(MANIFEST).is_file());
    assert!(deep.is_dir());
}

#[test]
fn duplicate_has_new_ids() {
    let t = Temp::new("duplicate");
    let dirs = t.dirs();
    let dir = juegos(&dirs);
    let home = t.0.join("home");
    fs::create_dir_all(&home).expect("home");
    fs::write(home.join("save"), "mine").expect("save");
    std::os::unix::fs::symlink(&home, dir.join(PREFIX).join("drive_c/link")).expect("link");
    let cancel = CancellationToken::new();
    let mut id = || ProgramId("p2".to_owned());
    let copy = manage::duplicate(&dirs, &dir, "Juegos copia", &[], &mut id, &cancel).expect("copy");
    let file = store::load(&copy.join(MANIFEST)).expect("manifest");
    assert_eq!(file.bottle.slug.as_str(), "juegos-copia");
    assert_eq!(file.programs[0].id.0, "p2");
    assert_eq!(
        file.programs[0].home,
        Home::Bottle(file.bottle.slug.clone())
    );
    assert_eq!(
        file.programs[0].exe,
        copy.join(PREFIX).join("drive_c/game.exe")
    );
    let link = copy.join(PREFIX).join("drive_c/link");
    assert!(fs::symlink_metadata(&link)
        .expect("link")
        .file_type()
        .is_symlink());
    manage::delete(&dirs, &copy, &[]).expect("delete");
    assert_eq!(fs::read_to_string(home.join("save")).expect("save"), "mine");
}

#[test]
fn a_taken_slug_gets_its_own_folder() {
    let t = Temp::new("slug");
    let dirs = t.dirs();
    let dir = juegos(&dirs);
    let cancel = CancellationToken::new();
    let mut id = || ProgramId("p2".to_owned());
    let copy = manage::duplicate(&dirs, &dir, "  JUEGOS!", &[], &mut id, &cancel).expect("copy");
    assert_eq!(copy, dirs.bottles.join("juegos-2"));
    assert_eq!(
        store::load(&dir.join(MANIFEST)).expect("first").programs[0]
            .id
            .0,
        "p1"
    );
}

#[test]
fn retiring_a_loose_program_keeps_its_files() {
    let t = Temp::new("retire");
    let dirs = t.dirs();
    let dir = dirs.loose.join("uno");
    fs::create_dir_all(dir.join(PREFIX)).expect("prefix");
    store::save(&dir.join(MANIFEST), &BottleFile::new(Bottle::new("Uno"))).expect("manifest");
    manage::retire(&dirs, &dir, &[]).expect("retire");
    assert!(dir.join(PREFIX).is_dir());
    assert!(!dir.join(MANIFEST).exists());
}

#[test]
fn delete_refuses_a_prefix_wine_still_uses() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("wine");
    let dirs = temp.dirs();
    let dir = juegos(&dirs);
    let mut game = std::process::Command::new("sleep")
        .arg("30")
        .env("WINEPREFIX", dir.join(PREFIX))
        .spawn()?;
    let refused = manage::delete(&dirs, &dir, &[]);
    game.kill()?;
    game.wait()?;
    assert!(
        matches!(refused, Err(ManageError::WineRunning)),
        "{refused:?}"
    );
    assert!(dir.is_dir());
    Ok(())
}

#[test]
fn a_copy_keeps_the_dates_of_the_saves() -> Result<(), Box<dyn std::error::Error>> {
    let temp = Temp::new("dates");
    let dirs = temp.dirs();
    let dir = juegos(&dirs);
    let save = dir.join(PREFIX).join("drive_c/game.exe");
    let then = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    fs::File::options()
        .write(true)
        .open(&save)?
        .set_modified(then)?;
    let mut ids = || ProgramId("copied".to_owned());
    let copy = manage::duplicate(
        &dirs,
        &dir,
        "Copia",
        &[],
        &mut ids,
        &CancellationToken::new(),
    )?;
    let copied = copy.join(PREFIX).join("drive_c/game.exe");
    assert_eq!(fs::metadata(copied)?.modified()?, then);
    Ok(())
}
