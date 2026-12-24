//! Folder rules: refusals, symlinks, Bottles migration.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use pirita_core::*;

struct Tmp(PathBuf);

impl Tmp {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        // Not under /tmp: that is a system folder the rules refuse.
        let p = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!(
            "pirita-sandbox-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).expect("mkdir");
        Tmp(p.canonicalize().expect("canonicalize"))
    }
    fn dir(&self, rel: &str) -> PathBuf {
        let p = self.0.join(rel);
        std::fs::create_dir_all(&p).expect("mkdir");
        p
    }
}

impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn check(tmp: &Tmp, path: &Path) -> Result<PathBuf, FolderRefusal> {
    let home = tmp.dir("home/u");
    let data = tmp.dir("home/u/.local/share/pirita");
    check_folder(path, &home, &data)
}

#[test]
fn check_folder_refuses_home_and_its_parents() {
    let tmp = Tmp::new();
    let home = tmp.dir("home/u");
    assert_eq!(check(&tmp, Path::new("/")), Err(FolderRefusal::Root));
    assert_eq!(
        check(&tmp, &tmp.0.join("home")),
        Err(FolderRefusal::ParentOfHome)
    );
    assert_eq!(check(&tmp, &home), Err(FolderRefusal::Home));
    assert_eq!(
        check(&tmp, Path::new("relative")),
        Err(FolderRefusal::NotAbsolute)
    );
    assert_eq!(
        check(&tmp, &tmp.0.join("nope")),
        Err(FolderRefusal::Missing)
    );
}

#[test]
fn check_folder_refuses_secrets() {
    let tmp = Tmp::new();
    let ssh = tmp.dir("home/u/.ssh/x");
    let gnupg = tmp.dir("home/u/.gnupg");
    let keyrings = tmp.dir("home/u/.local/share/keyrings");
    assert_eq!(check(&tmp, &ssh), Err(FolderRefusal::Secret(".ssh")));
    assert_eq!(check(&tmp, &gnupg), Err(FolderRefusal::Secret(".gnupg")));
    assert_eq!(
        check(&tmp, &keyrings),
        Err(FolderRefusal::Secret(".local/share/keyrings"))
    );
    // A folder holding a secret folder would show it too.
    let local = tmp.dir("home/u/.local");
    tmp.dir("home/u/.local/share/pirita");
    assert!(check(&tmp, &local).is_err());
}

#[test]
fn check_folder_follows_symlinks() {
    let tmp = Tmp::new();
    let home = tmp.dir("home/u");
    let link = tmp.0.join("link");
    std::os::unix::fs::symlink(&home, &link).expect("symlink");
    assert_eq!(check(&tmp, &link), Err(FolderRefusal::Home));
}

#[test]
fn check_folder_accepts_a_game_folder() {
    let tmp = Tmp::new();
    let games = tmp.dir("mnt/JUEGOS");
    assert_eq!(check(&tmp, &games), Ok(games));
}

#[test]
fn check_folder_refuses_pirita_data() {
    let tmp = Tmp::new();
    let data = tmp.dir("home/u/.local/share/pirita");
    let inside = tmp.dir("home/u/.local/share/pirita/bottles");
    assert_eq!(check(&tmp, &data), Err(FolderRefusal::PiritaData));
    assert_eq!(check(&tmp, &inside), Err(FolderRefusal::PiritaData));
    let share = tmp.dir("home/u/.local/share");
    assert_eq!(check(&tmp, &share), Err(FolderRefusal::PiritaData));
}

#[test]
fn migrated_folders_reads_the_override() {
    let tmp = Tmp::new();
    let a = tmp.dir("wd4t/JUEGOS");
    let b = tmp.dir("t7/JUEGOS");
    let c = tmp.dir("s990/JUEGOS");
    let text = format!(
        "[Context]\nfilesystems={};{};/run/udev:ro;!~/Games/umu;{}\n",
        a.display(),
        b.display(),
        c.display()
    );
    let got = migrated_folders(Some(&text), &[tmp.0.join("exe")]);
    let rw = |p: PathBuf| Folder {
        path: p,
        writable: true,
    };
    assert_eq!(got, vec![rw(a), rw(b), rw(c)]);
}

#[test]
fn migrated_folders_falls_back_to_exe_dirs() {
    let tmp = Tmp::new();
    let exe = tmp.dir("games/x");
    let text = "filesystems=/run/udev:ro;!~/Games/umu\n";
    let want = vec![Folder {
        path: exe.clone(),
        writable: true,
    }];
    assert_eq!(
        migrated_folders(Some(text), &[exe.clone(), exe.clone()]),
        want
    );
    assert_eq!(migrated_folders(None, &[exe]), want);
}

#[test]
fn check_folder_refuses_system_folders_but_not_mounted_disks() {
    let tmp = Tmp::new();
    assert_eq!(
        check(&tmp, Path::new("/tmp")),
        Err(FolderRefusal::System("/tmp"))
    );
    assert_eq!(
        check(&tmp, Path::new("/usr/bin")),
        Err(FolderRefusal::System("/usr"))
    );
    assert_eq!(
        check(&tmp, Path::new("/run")),
        Err(FolderRefusal::System("/run"))
    );
    // `/run/media` itself holds every disk; only one disk under it is allowed.
    if Path::new("/run/media").is_dir() {
        assert_eq!(
            check(&tmp, Path::new("/run/media")),
            Err(FolderRefusal::System("/run"))
        );
    }
}

#[test]
fn check_folder_refuses_a_secret_folder_through_its_link() {
    let tmp = Tmp::new();
    let keys = tmp.dir("elsewhere/keys");
    tmp.dir("home/u");
    std::os::unix::fs::symlink(&keys, tmp.0.join("home/u/.ssh")).expect("symlink");
    assert_eq!(check(&tmp, &keys), Err(FolderRefusal::Secret(".ssh")));
}

#[test]
fn migrated_folders_keep_a_missing_override_folder() {
    let tmp = Tmp::new();
    let gone = tmp.0.join("unplugged/JUEGOS");
    let text = format!("filesystems={}:ro\n", gone.display());
    assert_eq!(
        migrated_folders(Some(&text), &[]),
        vec![Folder {
            path: gone,
            writable: false,
        }]
    );
}

#[test]
fn check_folder_refuses_hidden_home_entries_and_files() {
    let tmp = Tmp::new();
    let hidden = tmp.dir("home/u/.wine-games");
    assert_eq!(check(&tmp, &hidden), Err(FolderRefusal::Hidden));
    let profile = tmp.0.join("home/u/.profile");
    std::fs::write(&profile, "").expect("write");
    assert_eq!(check(&tmp, &profile), Err(FolderRefusal::Hidden));
    let file = tmp.dir("mnt/JUEGOS").join("save.dat");
    std::fs::write(&file, "").expect("write");
    assert_eq!(check(&tmp, &file), Err(FolderRefusal::NotFolder));
    let games = tmp.dir("home/u/Games");
    assert_eq!(check(&tmp, &games), Ok(games));
}
