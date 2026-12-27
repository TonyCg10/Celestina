//! "Traer de Bottles" over temporary folders: what is copied, what stays and
//! what is never touched.

use std::fs::{self, File};
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use celestina_core::CancellationToken;
use pirita_io::bottles_sync::{apply, list, wine_running, SyncReport};

struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("pirita-sync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("src/drive_c/users/steamuser")).expect("source");
        fs::create_dir_all(dir.join("dst/drive_c/users/steamuser")).expect("destination");
        Self(dir)
    }

    fn src(&self, rel: &str) -> PathBuf {
        self.0.join("src/drive_c/users").join(rel)
    }

    fn dst(&self, rel: &str) -> PathBuf {
        self.0.join("dst/drive_c/users").join(rel)
    }

    fn backup(&self) -> PathBuf {
        self.0.join("copias/juegos")
    }

    fn run(&self) -> SyncReport {
        let cancel = CancellationToken::new();
        apply(&self.src(""), &self.dst(""), &self.backup(), &cancel).expect("sync")
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes `text` with a time `age` seconds in the past.
fn write(path: &Path, text: &str, age: u64) {
    fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    fs::write(path, text).expect("file");
    let file = File::options().write(true).open(path).expect("open");
    file.set_modified(SystemTime::now() - Duration::from_secs(age))
        .expect("time");
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).expect("file")
}

#[test]
fn newer_saves_are_copied() {
    let t = Temp::new("newer");
    write(&t.src("steamuser/save"), "new", 10);
    write(&t.dst("steamuser/save"), "old", 100);
    write(&t.src("Public/Docs/fresh"), "fresh", 10);
    write(&t.src("other/skipped"), "x", 10);
    let report = t.run();
    assert_eq!((report.copied, report.kept_newer), (2, 0));
    assert_eq!(read(&t.dst("steamuser/save")), "new");
    assert_eq!(read(&t.dst("Public/Docs/fresh")), "fresh");
    assert!(!t.dst("other").exists());
    assert_eq!(read(&t.backup().join("steamuser/save")), "old");
}

#[test]
fn a_newer_pirita_file_is_kept() {
    let t = Temp::new("kept");
    write(&t.src("steamuser/save"), "theirs", 100);
    write(&t.dst("steamuser/save"), "mine", 10);
    let report = t.run();
    assert_eq!((report.copied, report.kept_newer), (0, 1));
    assert_eq!(read(&t.dst("steamuser/save")), "mine");
}

#[test]
fn a_link_is_never_followed() {
    let t = Temp::new("link");
    let outside = t.0.join("outside");
    write(&outside.join("precious"), "precious", 100);
    // In the destination: a folder link and a file link that newer files aim at.
    write(&t.src("steamuser/Documents/precious"), "overwrite", 0);
    symlink(&outside, t.dst("steamuser/Documents")).expect("link");
    write(&t.src("steamuser/file"), "overwrite", 0);
    symlink(outside.join("precious"), t.dst("steamuser/file")).expect("link");
    // In the source: a link is copied as a link, not as what it points at.
    symlink(&outside, t.src("steamuser/Music")).expect("link");
    t.run();
    assert_eq!(read(&outside.join("precious")), "precious");
    assert_eq!(fs::read_dir(&outside).expect("outside").count(), 1);
    assert_eq!(
        fs::read_link(t.dst("steamuser/Music")).expect("link"),
        outside
    );
}

#[test]
fn nothing_is_deleted() {
    let t = Temp::new("delete");
    write(&t.dst("steamuser/only-here"), "mine", 10);
    write(&t.src("steamuser/theirs"), "theirs", 10);
    t.run();
    assert_eq!(read(&t.dst("steamuser/only-here")), "mine");
}

#[test]
fn a_users_folder_that_is_a_link_is_refused() {
    let t = Temp::new("linked-users");
    let elsewhere = t.0.join("elsewhere");
    fs::create_dir_all(&elsewhere).expect("dir");
    let users = t.0.join("dst/drive_c/users");
    fs::remove_dir_all(&users).expect("remove");
    symlink(&elsewhere, &users).expect("link");
    let cancel = CancellationToken::new();
    assert!(apply(&t.src(""), &users, &t.backup(), &cancel).is_err());
    assert_eq!(fs::read_dir(&elsewhere).expect("elsewhere").count(), 0);
}

#[test]
fn a_prefix_with_wine_in_it_is_seen() {
    let t = Temp::new("running");
    let prefix = t.0.join("src");
    let proc_root = t.0.join("proc");
    fs::create_dir_all(proc_root.join("42")).expect("proc");
    assert!(!wine_running(&proc_root, &prefix));
    let environ = format!("HOME=/x\0WINEPREFIX={}\0", prefix.display());
    fs::write(proc_root.join("42/environ"), environ).expect("environ");
    assert!(wine_running(&proc_root, &prefix));
    assert!(wine_running(&t.0.join("missing"), &prefix));
}

#[test]
fn bottles_are_listed_with_their_programs() {
    let t = Temp::new("list");
    let dir = t.0.join("bottles/Gaming");
    write(
        &dir.join("bottle.yml"),
        "Name: Gaming\nExternal_Programs:\n  abc:\n    name: Game\n    executable: g.exe\n    path: /g/g.exe\n",
        0,
    );
    let found = list(&t.0);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Gaming");
    assert_eq!(found[0].programs.len(), 1);
}

#[test]
fn a_runner_in_use_is_seen_by_its_wine() -> Result<(), Box<dyn std::error::Error>> {
    let runner = std::env::temp_dir().join(format!("pirita-runner-{}", std::process::id()));
    let proc = std::path::Path::new("/proc");
    assert!(!pirita_io::bottles_sync::runner_running(proc, &runner));
    let mut game = std::process::Command::new("sleep")
        .arg("30")
        .env("WINE", runner.join("files/bin/wine"))
        .spawn()?;
    let seen = pirita_io::bottles_sync::runner_running(proc, &runner);
    game.kill()?;
    game.wait()?;
    assert!(seen);
    Ok(())
}
