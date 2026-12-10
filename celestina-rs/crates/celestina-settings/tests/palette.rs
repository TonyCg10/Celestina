//! The palette's location and its public save and load, on a temporary state
//! home. The environment is process-wide, so the tests take one lock.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

use celestina_settings::palette::{load, path, save, Palette};

static ENVIRONMENT: Mutex<()> = Mutex::new(());

struct Home {
    root: PathBuf,
    _lock: MutexGuard<'static, ()>,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
}

impl Home {
    fn new(tag: &str) -> Self {
        let lock = ENVIRONMENT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let root = std::env::temp_dir().join(format!(
            "celestina-settings-palette-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("a scratch home");
        let saved = ["XDG_STATE_HOME", "HOME"]
            .into_iter()
            .map(|name| (name, std::env::var_os(name)))
            .collect();
        Self {
            root,
            _lock: lock,
            saved,
        }
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        for (name, value) in &self.saved {
            match value {
                Some(value) => std::env::set_var(name, value),
                None => std::env::remove_var(name),
            }
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn the_path_is_under_the_state_home() {
    let home = Home::new("state");
    std::env::set_var("XDG_STATE_HOME", &home.root);
    assert_eq!(path(), home.root.join("celestina").join("palette.toml"));
}

#[test]
fn without_a_state_home_the_path_falls_back_to_home_local_state() {
    let home = Home::new("fallback");
    std::env::remove_var("XDG_STATE_HOME");
    std::env::set_var("HOME", &home.root);
    assert_eq!(
        path(),
        home.root
            .join(".local")
            .join("state")
            .join("celestina")
            .join("palette.toml")
    );
}

#[test]
fn save_and_load_round_trip_through_the_state_home() {
    let home = Home::new("round-trip");
    std::env::set_var("XDG_STATE_HOME", &home.root);
    assert_eq!(load(), Palette::default());
    let outputs = [("DP-1".to_owned(), [1, 2, 3])].into();
    let value = Palette::with_default(outputs);
    save(&value).expect("saved");
    assert_eq!(load(), value);
    save(&Palette::default()).expect("removed");
    assert_eq!(load(), Palette::default());
}
