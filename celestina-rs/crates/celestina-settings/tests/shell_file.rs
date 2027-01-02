//! Writing `shell.json` as one of two writers: the shell and Cuprita. Each test
//! gets its own scratch directory, so none touches the author's configuration.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use celestina_settings::shell_file::{
    lock_within, update, Kind, LockError, Mode, Place, Settings, UpdateError, MAX_FILE_BYTES,
    MAX_FOLDER_BYTES, MAX_NAME_BYTES, MAX_OUTPUTS,
};
use serde_json::{json, Value};

struct Scratch(PathBuf);

impl Scratch {
    fn new(tag: &str) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let root = std::env::temp_dir().join(format!(
            "celestina-shell-file-{tag}-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("a scratch directory");
        Self(root)
    }

    fn file(&self) -> PathBuf {
        self.0.join("shell.json")
    }

    fn put(&self, text: &str) {
        fs::write(self.file(), text).expect("a seeded file");
    }

    fn json(&self) -> Value {
        read_json(&self.file())
    }

    fn bytes(&self) -> Vec<u8> {
        fs::read(self.file()).expect("the file")
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn read_json(path: &Path) -> Value {
    serde_json::from_slice(&fs::read(path).expect("the file")).expect("JSON")
}

fn folder(path: &str) -> impl Fn(&mut Settings) + '_ {
    move |settings| settings.wallpaper.folder = Some(PathBuf::from(path))
}

#[test]
fn a_second_writer_keeps_the_first_writers_keys() {
    let scratch = Scratch::new("second-writer");
    scratch.put(r#"{"schema_version":1}"#);

    // The shell's view of the file is the defaults; Cuprita writes the folder.
    update(&scratch.file(), &Settings::default(), &folder("/pictures")).expect("first write");
    // The shell, still holding its stale values in force, writes its own key.
    update(&scratch.file(), &Settings::default(), &|settings| {
        settings.do_not_disturb = true;
    })
    .expect("second write");

    let on_disk = scratch.json();
    assert_eq!(on_disk["wallpaper"]["folder"], json!("/pictures"));
    assert_eq!(on_disk["do_not_disturb"], json!(true));
}

#[test]
fn two_writers_on_one_section_keep_both_changes() {
    let scratch = Scratch::new("one-section");
    update(&scratch.file(), &Settings::default(), &folder("/pictures")).expect("folder");
    update(&scratch.file(), &Settings::default(), &|settings| {
        settings.wallpaper.mode = Mode::Fit;
    })
    .expect("mode");

    let on_disk = scratch.json();
    assert_eq!(on_disk["wallpaper"]["folder"], json!("/pictures"));
    assert_eq!(on_disk["wallpaper"]["mode"], json!("fit"));
}

#[test]
fn concurrent_writers_lose_no_key() {
    let scratch = Scratch::new("concurrent");
    let file = Arc::new(scratch.file());
    let start = Arc::new(Barrier::new(3));
    let writers: Vec<_> = (0..3)
        .map(|which| {
            let file = Arc::clone(&file);
            let start = Arc::clone(&start);
            thread::spawn(move || {
                start.wait();
                for round in 0..20 {
                    // A loaded machine can outlast the lock's wait: a timeout is
                    // the writer's cue to try again, never to lose its change.
                    loop {
                        let wrote = update(&file, &Settings::default(), &|settings| match which {
                            0 => settings.do_not_disturb = round % 2 == 0,
                            1 => settings.wallpaper.mode = Mode::Center,
                            _ => settings.session.restore = false,
                        });
                        match wrote {
                            Err(UpdateError::Lock(LockError::Timeout { .. })) => continue,
                            other => {
                                other.expect("a write");
                                break;
                            }
                        }
                    }
                }
            })
        })
        .collect();
    for writer in writers {
        writer.join().expect("a writer finished");
    }

    let on_disk = scratch.json();
    // Round 19 is odd: the last do-not-disturb write said off.
    assert_eq!(on_disk["do_not_disturb"], json!(false));
    assert_eq!(on_disk["wallpaper"]["mode"], json!("center"));
    assert_eq!(on_disk["session"]["restore"], json!(false));
}

#[test]
fn an_unknown_key_survives_a_wallpaper_write() {
    let scratch = Scratch::new("unknown");
    scratch.put(r#"{"schema_version":1,"from_a_later_shell":{"deep":[1,2,3]},"zzz":"last"}"#);

    update(&scratch.file(), &Settings::default(), &folder("/pictures")).expect("write");

    let on_disk = scratch.json();
    assert_eq!(on_disk["from_a_later_shell"], json!({"deep": [1, 2, 3]}));
    assert_eq!(on_disk["zzz"], json!("last"));
    assert_eq!(on_disk["wallpaper"]["folder"], json!("/pictures"));
}

#[test]
fn unknown_keys_survive_a_write() {
    let scratch = Scratch::new("island");
    scratch.put(r#"{"mystery":[1],"island":{"future":2,"card_w":"wide","places":{"tv":"bar"}}}"#);

    let updated = update(&scratch.file(), &Settings::default(), &|settings| {
        settings.island.places.set(Kind::Music, Place::Bar);
    })
    .expect("updates");

    assert_eq!(updated.settings.island.places.get(Kind::Music), Place::Bar);
    assert_eq!(
        scratch.json(),
        json!({
            "mystery": [1],
            "island": {
                "future": 2,
                "card_w": "wide",
                "places": {"tv": "bar", "music": "bar"},
            },
        })
    );
}

#[test]
fn an_island_change_writes_only_the_new_key_it_moved() {
    let scratch = Scratch::new("island-v2");
    scratch.put(r#"{"island":{"card_w":500}}"#);
    update(&scratch.file(), &Settings::default(), &|settings| {
        settings.island.drop_enabled = false;
        settings.island.places.set(Kind::Command, Place::Bar);
    })
    .expect("updates");
    assert_eq!(
        scratch.json(),
        json!({"island": {
            "card_w": 500,
            "drop_enabled": false,
            "places": {"command": "bar"},
        }})
    );
}

#[test]
fn a_key_the_change_did_not_touch_keeps_its_hand_written_form() {
    let scratch = Scratch::new("untouched");
    scratch.put(r#"{"osd":{"timeout_ms":900,"note":"kept"},"bar":"a typo"}"#);

    update(&scratch.file(), &Settings::default(), &folder("/pictures")).expect("write");

    let on_disk = scratch.json();
    assert_eq!(on_disk["osd"]["note"], json!("kept"));
    assert_eq!(on_disk["bar"], json!("a typo"));
}

#[test]
fn a_change_applies_over_the_file_as_it_is_now_not_over_the_fallback() {
    let scratch = Scratch::new("reread");
    scratch.put(r#"{"do_not_disturb":true}"#);

    let stale = Settings::default();
    update(&scratch.file(), &stale, &|settings| {
        settings.wallpaper.mode = Mode::Stretch;
    })
    .expect("write");

    assert_eq!(scratch.json()["do_not_disturb"], json!(true));
}

#[test]
fn a_missing_file_is_written_from_the_fallback() {
    let scratch = Scratch::new("missing");
    let fallback = Settings {
        do_not_disturb: true,
        ..Settings::default()
    };

    let updated = update(&scratch.file(), &fallback, &folder("/pictures")).expect("write");

    let on_disk = scratch.json();
    assert_eq!(on_disk["do_not_disturb"], json!(true));
    assert_eq!(on_disk["wallpaper"]["folder"], json!("/pictures"));
    assert_eq!(
        updated.settings.wallpaper.folder.as_deref(),
        Some(Path::new("/pictures"))
    );
}

#[test]
fn an_empty_file_is_not_overwritten() {
    let scratch = Scratch::new("empty");
    scratch.put("");

    let refused = update(&scratch.file(), &Settings::default(), &folder("/pictures"));

    assert!(matches!(refused, Err(UpdateError::Unreadable { .. })));
    assert!(scratch.bytes().is_empty());
}

#[test]
fn a_file_that_is_not_json_is_not_overwritten() {
    let scratch = Scratch::new("garbage");
    scratch.put("{ this is not json");

    let refused = update(&scratch.file(), &Settings::default(), &folder("/pictures"));

    assert!(matches!(refused, Err(UpdateError::Unreadable { .. })));
    assert_eq!(scratch.bytes(), b"{ this is not json");
}

#[test]
fn a_file_from_a_later_schema_is_not_overwritten() {
    let scratch = Scratch::new("later");
    let text = r#"{"schema_version":99,"x":1}"#;
    scratch.put(text);

    let refused = update(&scratch.file(), &Settings::default(), &folder("/pictures"));

    assert!(matches!(refused, Err(UpdateError::Unreadable { .. })));
    assert_eq!(scratch.bytes(), text.as_bytes());
}

#[test]
fn a_huge_file_is_not_read_whole_and_not_overwritten() {
    let scratch = Scratch::new("huge");
    let padding = "x".repeat(MAX_FILE_BYTES);
    let text = format!(r#"{{"filler":"{padding}"}}"#);
    scratch.put(&text);

    let refused = update(&scratch.file(), &Settings::default(), &folder("/pictures"));

    assert!(matches!(refused, Err(UpdateError::Read(_))));
    assert_eq!(scratch.bytes(), text.as_bytes());
}

#[test]
fn a_write_that_would_make_the_file_too_large_to_read_back_is_refused() {
    let scratch = Scratch::new("too-big-after");
    // Unknown keys fill the file to just under the cap; the folder then tips it.
    let padding = "x".repeat(MAX_FILE_BYTES - 64);
    let text = format!(r#"{{"filler":"{padding}"}}"#);
    scratch.put(&text);

    let refused = update(&scratch.file(), &Settings::default(), &folder("/pictures"));

    assert!(matches!(refused, Err(UpdateError::TooLarge { .. })));
    assert_eq!(scratch.bytes(), text.as_bytes());
}

#[test]
fn a_brightness_write_keeps_the_rest_and_full_brightness_removes_it() {
    let scratch = Scratch::new("brightness");
    fs::write(
        scratch.file(),
        r#"{"later":1,"wallpaper":{"outputs":{"DP-1":"a.png"}}}"#,
    )
    .expect("seed");
    update(&scratch.file(), &Settings::default(), &|settings| {
        settings.wallpaper.set_brightness("DP-1", 70);
    })
    .expect("write");
    let json = scratch.json();
    assert_eq!(json["wallpaper"]["brightness"]["DP-1"], 70);
    assert_eq!(json["wallpaper"]["outputs"]["DP-1"], "a.png");
    assert_eq!(json["later"], 1);

    update(&scratch.file(), &Settings::default(), &|settings| {
        settings.wallpaper.set_brightness("DP-1", 100);
    })
    .expect("write");
    let json = scratch.json();
    assert!(json["wallpaper"].get("brightness").is_none(), "{json}");
    assert_eq!(json["wallpaper"]["outputs"]["DP-1"], "a.png");
}

#[test]
fn the_wallpaper_caps_hold_through_a_write() {
    let scratch = Scratch::new("caps");
    let long = format!("/{}", "a".repeat(MAX_FOLDER_BYTES));
    update(&scratch.file(), &Settings::default(), &|settings| {
        settings.wallpaper.folder = Some(PathBuf::from(&long));
    })
    .expect("write");
    assert!(
        scratch.json()["wallpaper"].get("folder").is_none()
            || scratch.json()["wallpaper"]["folder"].is_null(),
        "a folder over the cap is not kept"
    );

    update(&scratch.file(), &Settings::default(), &|settings| {
        for index in 0..(MAX_OUTPUTS + 8) {
            settings
                .wallpaper
                .outputs
                .insert(format!("OUT-{index:02}"), format!("{index}.png"));
        }
        settings
            .wallpaper
            .outputs
            .insert("../escape".to_owned(), "x.png".to_owned());
        settings
            .wallpaper
            .outputs
            .insert("OUT-hidden".to_owned(), ".hidden.png".to_owned());
        settings
            .wallpaper
            .outputs
            .insert("OUT-long".to_owned(), "n".repeat(MAX_NAME_BYTES + 1));
    })
    .expect("write");

    let outputs = scratch.json()["wallpaper"]["outputs"]
        .as_object()
        .expect("outputs")
        .clone();
    assert!(outputs.len() <= MAX_OUTPUTS, "{} outputs", outputs.len());
    assert!(!outputs.contains_key("../escape"));
    assert!(!outputs.contains_key("OUT-hidden"));
    assert!(!outputs.contains_key("OUT-long"));
}

#[test]
fn a_held_lock_makes_a_second_taker_wait_and_then_fail() {
    let scratch = Scratch::new("held");
    let first = lock_within(&scratch.file(), Duration::from_millis(200)).expect("the first lock");

    let second = lock_within(&scratch.file(), Duration::from_millis(60));
    assert!(matches!(second, Err(LockError::Timeout { .. })));

    drop(first);
    lock_within(&scratch.file(), Duration::from_millis(200)).expect("free again");
}

#[test]
fn a_writer_waits_for_a_held_lock_and_then_writes() {
    let scratch = Scratch::new("waits");
    scratch.put(r#"{"do_not_disturb":true}"#);
    let held = lock_within(&scratch.file(), Duration::from_millis(200)).expect("the lock");
    let file = scratch.file();
    let writer = thread::spawn(move || update(&file, &Settings::default(), &folder("/pictures")));

    thread::sleep(Duration::from_millis(150));
    assert_eq!(
        scratch.json()["wallpaper"].get("folder"),
        None,
        "the writer has not written while the lock is held"
    );
    drop(held);

    writer.join().expect("joined").expect("the write");
    assert_eq!(scratch.json()["wallpaper"]["folder"], json!("/pictures"));
}

#[test]
fn the_lock_file_is_a_private_sibling_and_stays() {
    use std::os::unix::fs::PermissionsExt;

    let scratch = Scratch::new("sibling");
    update(&scratch.file(), &Settings::default(), &folder("/pictures")).expect("write");

    let lock = scratch.0.join("shell.json.lock");
    let mode = fs::metadata(&lock)
        .expect("the lock file stays")
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn a_symlink_planted_as_the_lock_file_is_refused() {
    let scratch = Scratch::new("symlink");
    let target = scratch.0.join("elsewhere");
    fs::write(&target, b"untouched").expect("a target");
    std::os::unix::fs::symlink(&target, scratch.0.join("shell.json.lock")).expect("a symlink");

    let refused = update(&scratch.file(), &Settings::default(), &folder("/pictures"));

    assert!(matches!(
        refused,
        Err(UpdateError::Lock(LockError::Open { .. }))
    ));
    assert_eq!(fs::read(&target).expect("target"), b"untouched");
    assert!(!scratch.file().exists());
}

#[test]
fn a_fifo_planted_as_the_lock_file_is_refused_not_waited_on() {
    let scratch = Scratch::new("fifo");
    let made = std::process::Command::new("mkfifo")
        .arg(scratch.0.join("shell.json.lock"))
        .status()
        .expect("mkfifo runs");
    assert!(made.success());

    let (sender, receiver) = std::sync::mpsc::channel();
    let file = scratch.file();
    thread::spawn(move || {
        let _ = sender.send(update(&file, &Settings::default(), &folder("/pictures")));
    });
    let refused = receiver
        .recv_timeout(Duration::from_secs(1))
        .expect("the write answered instead of hanging on the FIFO");

    assert!(matches!(
        refused,
        Err(UpdateError::Lock(LockError::Open { .. }))
    ));
    assert!(!scratch.file().exists());
}
