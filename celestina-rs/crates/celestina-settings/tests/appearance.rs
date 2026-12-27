//! The appearance file through the public API, each test in its own
//! configuration home. The environment is process-wide, so the tests take one
//! lock while they point `XDG_CONFIG_HOME` somewhere.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use celestina_settings::{
    load, load_stored, load_stored_strict, path, save, Appearance, Density, Roundness,
    SettingsError, TextScale,
};

static ENVIRONMENT: Mutex<()> = Mutex::new(());

struct Home {
    root: PathBuf,
    _lock: MutexGuard<'static, ()>,
}

impl Home {
    fn new(tag: &str) -> Self {
        let lock = ENVIRONMENT
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let root =
            std::env::temp_dir().join(format!("celestina-settings-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).expect("a scratch home");
        std::env::set_var("XDG_CONFIG_HOME", &root);
        std::env::remove_var("CELESTINA_REDUCED_MOTION");
        Self { root, _lock: lock }
    }

    fn file(&self) -> PathBuf {
        self.root.join("celestina").join("appearance.toml")
    }

    fn write(&self, text: &str) {
        std::fs::create_dir_all(self.root.join("celestina")).expect("the directory");
        std::fs::write(self.file(), text).expect("the file");
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        std::env::remove_var("CELESTINA_REDUCED_MOTION");
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("the file")
}

#[test]
fn the_path_is_under_the_config_home() {
    let home = Home::new("path");
    assert_eq!(path(), home.file());
}

#[test]
fn a_missing_file_answers_the_defaults() {
    let _home = Home::new("missing");
    assert_eq!(
        load(),
        Appearance {
            reduced_motion: false,
            text_scale: TextScale::Normal,
            ..Appearance::default()
        }
    );
}

#[test]
fn both_keys_round_trip() {
    let home = Home::new("round-trip");
    for value in [
        Appearance {
            reduced_motion: true,
            text_scale: TextScale::Larger,
            ..Appearance::default()
        },
        Appearance {
            reduced_motion: false,
            text_scale: TextScale::Compact,
            ..Appearance::default()
        },
        Appearance {
            reduced_motion: true,
            text_scale: TextScale::Large,
            ..Appearance::default()
        },
    ] {
        save(&value).expect("saved");
        assert_eq!(load(), value);
    }
    assert_eq!(
        read(&home.file()),
        "reduced_motion = true\ntext_scale = \"large\"\ndensity = \"normal\"\nroundness = \"current\"\n"
    );
}

#[test]
fn an_unknown_key_and_a_comment_survive_a_save() {
    let home = Home::new("unknown");
    home.write("# chosen in Cuprita\naccent = \"teal\"\ntext_scale = \"compact\"\n");
    save(&Appearance {
        reduced_motion: true,
        text_scale: TextScale::Large,
        ..Appearance::default()
    })
    .expect("saved");
    assert_eq!(
        read(&home.file()),
        "# chosen in Cuprita\naccent = \"teal\"\ntext_scale = \"large\"\nreduced_motion = true\ndensity = \"normal\"\nroundness = \"current\"\n"
    );
}

#[test]
fn a_malformed_file_answers_the_defaults_and_is_left_alone() {
    let home = Home::new("malformed");
    let text = "reduced_motion = maybe\ntext_scale = \"huge\"\n";
    home.write(text);
    assert_eq!(load(), Appearance::default());
    assert_eq!(read(&home.file()), text);
}

#[test]
fn the_environment_forces_reduced_motion() {
    let home = Home::new("environment");
    home.write("reduced_motion = false\ntext_scale = \"larger\"\n");
    std::env::set_var("CELESTINA_REDUCED_MOTION", "1");
    assert!(celestina_settings::env_forces_reduced_motion());
    assert_eq!(
        load(),
        Appearance {
            reduced_motion: true,
            text_scale: TextScale::Larger,
            ..Appearance::default()
        }
    );
}

#[test]
fn the_stored_values_ignore_the_environment() {
    let home = Home::new("stored");
    home.write("reduced_motion = false\ntext_scale = \"large\"\n");
    std::env::set_var("CELESTINA_REDUCED_MOTION", "1");
    assert_eq!(
        load_stored(),
        Appearance {
            reduced_motion: false,
            text_scale: TextScale::Large,
            ..Appearance::default()
        }
    );
    assert!(load().reduced_motion);
}

#[test]
fn a_read_modify_save_under_the_override_keeps_the_stored_motion() {
    let home = Home::new("stored-save");
    home.write("reduced_motion = false\ntext_scale = \"normal\"\n");
    std::env::set_var("CELESTINA_REDUCED_MOTION", "1");
    let mut value = load_stored();
    value.text_scale = TextScale::Larger;
    save(&value).expect("saved");
    assert_eq!(
        read(&home.file()),
        "reduced_motion = false\ntext_scale = \"larger\"\ndensity = \"normal\"\nroundness = \"current\"\n"
    );
}

#[test]
fn a_missing_file_stores_the_defaults() {
    let _home = Home::new("stored-missing");
    std::env::set_var("CELESTINA_REDUCED_MOTION", "1");
    assert_eq!(load_stored(), Appearance::default());
}

#[test]
fn the_factor_table() {
    assert_eq!(TextScale::Compact.factor(), 0.9);
    assert_eq!(TextScale::Normal.factor(), 1.0);
    assert_eq!(TextScale::Large.factor(), 1.15);
    assert_eq!(TextScale::Larger.factor(), 1.3);
    assert_eq!(TextScale::default(), TextScale::Normal);
}

#[test]
fn an_old_wallpaper_tint_key_is_ignored_and_survives_a_save() {
    let home = Home::new("tint");
    home.write("wallpaper_tint = false\n");
    assert_eq!(load(), Appearance::default());
    save(&Appearance::default()).expect("saved");
    assert_eq!(
        read(&home.file()),
        "wallpaper_tint = false\nreduced_motion = false\ntext_scale = \"normal\"\ndensity = \"normal\"\nroundness = \"current\"\n"
    );
}

#[test]
fn the_strict_load_reads_a_good_or_missing_file_and_names_a_damaged_one() {
    let home = Home::new("strict");
    // Missing: the defaults.
    assert_eq!(load_stored_strict().ok(), Some(Appearance::default()));
    home.write("reduced_motion = true\ntext_scale = \"large\"\n");
    assert_eq!(
        load_stored_strict().ok(),
        Some(Appearance {
            reduced_motion: true,
            text_scale: TextScale::Large,
            ..Appearance::default()
        })
    );
    // Damaged: an error that says where, where `load_stored` says nothing.
    home.write("reduced_motion = true\ntext_scale = = \"large\n");
    assert!(matches!(
        load_stored_strict(),
        Err(SettingsError::Malformed { line: 2, .. })
    ));
    assert_eq!(load_stored(), Appearance::default());
    home.write("reduced_motion = true\nreduced_motion = false\n");
    assert!(matches!(
        load_stored_strict(),
        Err(SettingsError::Malformed { .. })
    ));
    std::fs::create_dir_all(home.root.join("celestina")).expect("dir");
    std::fs::write(home.file(), b"\xff\xfe").expect("bytes");
    assert!(matches!(
        load_stored_strict(),
        Err(SettingsError::NotText { .. })
    ));
}

#[test]
fn density_and_roundness_round_trip() {
    let home = Home::new("shape");
    for density in Density::ALL {
        for roundness in Roundness::ALL {
            let value = Appearance {
                density,
                roundness,
                ..Appearance::default()
            };
            save(&value).expect("saved");
            assert_eq!(load(), value);
        }
    }
    assert!(read(&home.file()).contains("density = \"roomy\"\nroundness = \"current\"\n"));
}

#[test]
fn an_unknown_density_keeps_the_text_scale() {
    let home = Home::new("unknown-density");
    home.write("text_scale = \"large\"\ndensity = \"airy\"\nroundness = 3\n");
    assert_eq!(
        load_stored_strict().expect("readable"),
        Appearance {
            text_scale: TextScale::Large,
            ..Appearance::default()
        }
    );
}
