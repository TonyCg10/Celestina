//! The fallback copies of the forked niri (`cuprita_core::boot`): choosing,
//! pinning, deleting and reading the state, over a scratch directory.

use std::fs;
use std::os::unix::fs::{symlink, MetadataExt};
use std::path::{Path, PathBuf};

use cuprita_core::boot::{CopyId, Error, Fallback, Paths, Probe, Problem, Running, Service, Store};

/// Versions come from the file's own text (`<commit>`; `broken` does not load).
#[derive(Default)]
struct Fake {
    service: Option<Service>,
    journal: Vec<String>,
    no_journal: bool,
}

impl Probe for Fake {
    fn service(&self) -> Option<Service> {
        self.service.clone()
    }

    fn version(&self, copy: &Path) -> Result<String, Problem> {
        match fs::read_to_string(copy).expect("a copy").as_str() {
            "broken" => Err(Problem::MissingLibrary("libx.so.3".to_owned())),
            commit => Ok(format!("v26.04-1-g{commit}")),
        }
    }

    fn modified(&self, _path: &Path) -> String {
        "2026-12-31T15:33".to_owned()
    }

    fn journal(&self) -> Option<Vec<String>> {
        (!self.no_journal).then(|| self.journal.clone())
    }
}

struct Bench {
    dir: PathBuf,
}

impl Bench {
    fn new(test: &str, copies: &[(&str, &str)]) -> Bench {
        let dir = std::env::temp_dir().join(format!("cuprita-boot-{test}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("lib")).expect("lib");
        for (name, text) in copies {
            fs::write(dir.join("lib").join(name), text).expect("copy");
        }
        Bench { dir }
    }

    fn paths(&self) -> Paths {
        Paths {
            lib: self.dir.join("lib"),
            state: self.dir.join("state"),
            dropin: self.dir.join("override.conf"),
            entry: self.dir.join("rescate.desktop"),
            hook: self.dir.join("95.hook"),
        }
    }

    fn store(&self, probe: Fake) -> Store<Fake> {
        Store::new(self.paths(), probe)
    }

    fn file(&self, name: &str) -> PathBuf {
        self.dir.join("lib").join(name)
    }

    fn text(&self, name: &str) -> String {
        fs::read_to_string(self.file(name)).unwrap_or_default()
    }

    /// The identity `name` has now.
    fn id(&self, name: &str) -> CopyId {
        let meta = fs::symlink_metadata(self.file(name)).ok();
        meta.map_or_else(CopyId::default, |meta| CopyId {
            device: meta.dev(),
            inode: meta.ino(),
            changed: meta.modified().ok(),
        })
    }

    fn pinned(&self) -> bool {
        self.dir.join("state/respaldo-fijo").exists()
    }
}

#[test]
fn choosing_keeps_the_outgoing_previous_and_pins() {
    let bench = Bench::new(
        "choose",
        &[
            ("niri", "new"),
            ("niri.prev", "good"),
            ("niri.pre-a", "old"),
        ],
    );
    let mut store = bench.store(Fake::default());
    store
        .use_as_backup("niri.pre-a", bench.id("niri.pre-a"))
        .expect("chosen");
    assert_eq!(bench.text("niri.prev"), "old");
    assert_eq!(bench.text("niri.pre-good-20261231"), "good");
    assert_eq!(bench.text("niri.pre-a"), "old");
    assert!(bench.pinned());
}

#[test]
fn an_outgoing_previous_already_listed_is_not_copied_again() {
    let bench = Bench::new("listed", &[("niri", "new"), ("niri.pre-a", "good")]);
    fs::hard_link(bench.file("niri.pre-a"), bench.file("niri.prev")).expect("link");
    let mut store = bench.store(Fake::default());
    store
        .use_as_backup("niri", bench.id("niri"))
        .expect("saved");
    assert!(!bench.file("niri.pre-good-20261231").exists());
    assert_eq!(bench.text("niri.prev"), "new");
}

#[test]
fn a_taken_archive_name_gets_a_suffix() {
    let bench = Bench::new(
        "suffix",
        &[
            ("niri", "new"),
            ("niri.prev", "good"),
            ("niri.pre-good-20261231", "other"),
        ],
    );
    let mut store = bench.store(Fake::default());
    store
        .use_as_backup("niri", bench.id("niri"))
        .expect("saved");
    assert_eq!(bench.text("niri.pre-good-20261231"), "other");
    assert_eq!(bench.text("niri.pre-good-20261231-2"), "good");
}

#[test]
fn choosing_the_same_file_only_pins() {
    let bench = Bench::new("same", &[("niri", "new")]);
    fs::hard_link(bench.file("niri"), bench.file("niri.prev")).expect("link");
    let mut store = bench.store(Fake::default());
    store
        .use_as_backup("niri", bench.id("niri"))
        .expect("pinned");
    assert!(bench.pinned());
    assert_eq!(fs::read_dir(bench.paths().lib).expect("lib").count(), 2);
    assert!(store.snapshot().same);
}

#[test]
fn a_broken_or_foreign_copy_is_refused() {
    let bench = Bench::new("refused", &[("niri", "new"), ("niri.pre-b", "broken")]);
    let mut store = bench.store(Fake::default());
    assert!(matches!(
        store.use_as_backup("niri.pre-b", bench.id("niri.pre-b")),
        Err(Error::Broken)
    ));
    for name in ["niri.prev", "../niri", "niri.pre-x/../niri", "other"] {
        assert!(
            matches!(store.use_as_backup(name, bench.id(name)), Err(Error::Name)),
            "{name}"
        );
    }
    assert!(!bench.file("niri.prev").exists());
    assert!(!bench.pinned());
}

#[test]
fn delete_takes_only_old_copies() {
    let bench = Bench::new(
        "delete",
        &[
            ("niri", "new"),
            ("niri.prev", "good"),
            ("niri.pre-a", "old"),
        ],
    );
    symlink(bench.file("niri"), bench.file("niri.pre-link")).expect("symlink");
    let mut store = bench.store(Fake::default());
    for name in ["niri", "niri.prev", "niri.pre-link", "niri.pre-a/../niri"] {
        assert!(store.delete(name, bench.id(name)).is_err(), "{name}");
    }
    store
        .delete("niri.pre-a", bench.id("niri.pre-a"))
        .expect("deleted");
    assert!(!bench.file("niri.pre-a").exists());
    assert_eq!(bench.text("niri"), "new");
}

#[test]
fn unpin_removes_the_flag_and_is_quiet_without_one() {
    let bench = Bench::new("unpin", &[("niri", "new")]);
    let mut store = bench.store(Fake::default());
    store
        .use_as_backup("niri", bench.id("niri"))
        .expect("pinned");
    store.unpin().expect("unpinned");
    store.unpin().expect("nothing to unpin");
    assert!(!bench.pinned());
}

#[test]
fn the_snapshot_lists_old_copies_and_shared_inodes() {
    let bench = Bench::new("list", &[("niri", "new"), ("niri.pre-a", "old")]);
    fs::hard_link(bench.file("niri.pre-a"), bench.file("niri.prev")).expect("link");
    let snapshot = bench.store(Fake::default()).snapshot();
    assert_eq!(snapshot.current.expect("current").size, 3);
    assert_eq!(snapshot.old.len(), 1);
    assert!(snapshot.old[0].shared);
    assert_eq!(
        bench.file("niri.pre-a").metadata().expect("meta").nlink(),
        2
    );
    assert!(!snapshot.same && !snapshot.pinned && !snapshot.entry && !snapshot.hook);
    assert_eq!(snapshot.fallback, Fallback::NotInstalled);
}

#[test]
fn an_installed_supervisor_is_next_login_until_it_runs() {
    let bench = Bench::new("state", &[("celestina-niri-session", "old script")]);
    fs::write(
        bench.paths().dropin,
        "ExecStart=%h/.local/lib/celestina/celestina-niri-session\n",
    )
    .expect("dropin");
    let service = |supervised, running| Fake {
        service: Some(Service {
            since: "2026-12-27T23:46".to_owned(),
            supervised,
            running,
        }),
        ..Fake::default()
    };
    let before = bench.store(service(false, None)).snapshot();
    assert_eq!(
        before.fallback,
        Fallback::NextLogin {
            since: "2026-12-27T23:46".to_owned()
        }
    );
    assert!(!before.pin_honoured);
    fs::write(bench.file("celestina-niri-session"), "respaldo-fijo").expect("new script");
    let after = bench
        .store(service(true, Some(Running::Previous)))
        .snapshot();
    assert_eq!(
        after.fallback,
        Fallback::Active {
            since: "2026-12-27T23:46".to_owned(),
            running: Running::Previous
        }
    );
    assert!(after.pin_honoured);
}

#[test]
fn the_last_failure_comes_from_the_journal() {
    let bench = Bench::new("journal", &[]);
    let line = |at: &str, text: &str| format!("{at}-0500 host niri[1]: {text}");
    let probe = Fake {
        journal: vec![
            line(
                "2026-12-30T10:00:00",
                "celestina-session: previous niri (code 9 after 1s)",
            ),
            line(
                "2026-12-31T18:02:11",
                "thread 'main' panicked at src/tty.rs:5:",
            ),
            line(
                "2026-12-31T18:02:11",
                "celestina-session: previous niri (code 101 after 3s)",
            ),
            line(
                "2026-12-31T19:00:00",
                "celestina-session: rescue niri (requested)",
            ),
        ],
        ..Fake::default()
    };
    let failure = bench.store(probe).snapshot().failure.expect("failure");
    assert_eq!(failure.at, "2026-12-31T18:02");
    assert_eq!((failure.code, failure.seconds), (101, 3));
    assert_eq!(
        failure.error.as_deref(),
        Some("thread 'main' panicked at src/tty.rs:5:")
    );
}

#[test]
fn a_file_replaced_since_it_was_read_is_left_alone() {
    let bench = Bench::new("changed", &[("niri", "new"), ("niri.pre-a", "old")]);
    let seen = (bench.id("niri"), bench.id("niri.pre-a"));
    for (name, text) in [("niri", "newer"), ("niri.pre-a", "remade")] {
        fs::write(bench.file("tmp"), text).expect("file");
        fs::rename(bench.file("tmp"), bench.file(name)).expect("rename");
    }
    let mut store = bench.store(Fake::default());
    assert!(matches!(
        store.use_as_backup("niri", seen.0),
        Err(Error::Changed)
    ));
    assert!(matches!(
        store.delete("niri.pre-a", seen.1),
        Err(Error::Changed)
    ));
    assert_eq!(bench.text("niri.pre-a"), "remade");
    assert!(!bench.file("niri.prev").exists() && !bench.pinned());
}

#[test]
fn a_swap_that_fails_leaves_no_pin() {
    let bench = Bench::new("failed-swap", &[("niri", "new")]);
    fs::create_dir(bench.file("niri.prev")).expect("a folder in the way");
    let mut store = bench.store(Fake::default());
    assert!(store.use_as_backup("niri", bench.id("niri")).is_err());
    assert!(!bench.pinned());
}

#[test]
fn a_rescue_after_both_failed_keeps_the_first_failure_and_its_error() {
    let bench = Bench::new("episode", &[]);
    let line = |text: &str| format!("2026-12-31T18:02:11-0500 host niri[1]: {text}");
    let probe = Fake {
        journal: vec![
            line("thread 'main' panicked at src/tty.rs:5:"),
            line("celestina-session: previous niri (code 101 after 3s)"),
            line("celestina-session: rescue niri (code 101 after 3s previous code 1 after 2s)"),
        ],
        ..Fake::default()
    };
    let failure = bench.store(probe).snapshot().failure.expect("failure");
    assert_eq!((failure.code, failure.seconds), (101, 3));
    assert!(failure.error.is_some());
    let unread = Fake {
        no_journal: true,
        ..Fake::default()
    };
    assert!(bench.store(unread).snapshot().failure_unread);
}

#[test]
fn the_same_failure_of_the_asked_previous_is_dated_by_the_last_one() {
    let bench = Bench::new("asked-twice", &[]);
    let line = |at: &str, text: &str| format!("{at}-0500 host niri[1]: {text}");
    let asked = "celestina-session: rescue niri (asked-previous previous code 1 after 2s)";
    let probe = Fake {
        journal: vec![
            line("2026-12-20T09:00:00", "thread 'main' panicked at a.rs:1:"),
            line("2026-12-20T09:00:00", asked),
            line("2026-12-25T11:00:00", "thread 'main' panicked at b.rs:1:"),
            line("2026-12-31T18:02:11", asked),
        ],
        ..Fake::default()
    };
    let failure = bench.store(probe).snapshot().failure.expect("failure");
    assert!(failure.at.starts_with("2026-12-31"));
    // The panic six days before is another run's.
    assert_eq!(failure.error, None);
}
