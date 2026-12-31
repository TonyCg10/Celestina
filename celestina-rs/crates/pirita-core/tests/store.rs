//! Bottle file store tests: round trip, unknown keys, caps, schema.

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

use pirita_core::*;

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static N: AtomicU32 = AtomicU32::new(0);
        let p = std::env::temp_dir().join(format!(
            "pirita-core-test-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&p).expect("mkdir");
        Dir(p)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn sample() -> BottleFile {
    let mut bottle = Bottle::new("Juegos DW");
    bottle.base.runner = RunnerId("wine-10.0".into());
    bottle.base.dxvk = Some(Version("dxvk-3.1.1".into()));
    bottle.base.virtual_desktop = Some((1920, 1080));
    bottle.base.env.insert("DXVK_HUD".into(), "fps".into());
    bottle.base.gamescope.on = true;
    bottle.base.pre_script = Some("/s/mount.sh".into());
    bottle.base.post_script = Some("/s/umount.sh".into());
    bottle.base.gamescope.game = (1280, 720);
    bottle.last_wine = Some(WineVersion::parse("wine-10.0-20260425 (CachyOS)").expect("v"));
    bottle.dependencies.push(Dependency {
        name: "vcredist2019".into(),
        source: DependencySource::Winetricks,
    });
    let mut file = BottleFile::new(bottle);
    let mut settings = ProgramSettings {
        wayland: Setting::Own(true),
        pre_script: Setting::Own(None),
        post_script: Setting::Own(Some("/s/own.sh".into())),
        dxvk: Setting::Own(None),
        virtual_desktop: Setting::Own(Some((800, 600))),
        ..ProgramSettings::default()
    };
    settings.env.insert("X".into(), "1".into());
    file.programs.push(Program {
        id: ProgramId("0b0e".into()),
        name: "Game".into(),
        exe: "/g/game.exe".into(),
        cwd: None,
        args: "-windowed".into(),
        cover: None,
        cover_origin: None,
        icon: None,
        home: Home::Bottle(file.bottle.slug.clone()),
        settings,
        broken: false,
        native: false,
        hidden_in: Default::default(),
    });
    file.programs.push(Program {
        id: ProgramId("1c1f".into()),
        name: "Loose".into(),
        exe: "/l/l.exe".into(),
        cwd: Some("/l".into()),
        args: String::new(),
        cover: Some("/l/c.png".into()),
        cover_origin: Some(CoverOrigin::SteamGridDb { grid: 7 }),
        icon: None,
        home: Home::Loose,
        settings: ProgramSettings::default(),
        broken: true,
        native: false,
        hidden_in: Default::default(),
    });
    file
}

#[test]
fn round_trip() {
    let d = Dir::new();
    let f = sample();
    save(&d.file("b.toml"), &f).expect("save");
    assert_eq!(load(&d.file("b.toml")).expect("load"), f);
}

#[test]
fn toml_round_trip_keeps_unknown_keys() {
    let d = Dir::new();
    let mut f = sample();
    f.rest
        .insert("future_flag".into(), toml::Value::Boolean(true));
    let mut table = toml::value::Table::new();
    table.insert("k".into(), toml::Value::String("v".into()));
    f.rest
        .insert("future_table".into(), toml::Value::Table(table));
    save(&d.file("b.toml"), &f).expect("save");
    let back = load(&d.file("b.toml")).expect("load");
    assert_eq!(back.rest, f.rest);
    save(&d.file("c.toml"), &back).expect("save again");
    assert_eq!(load(&d.file("c.toml")).expect("load"), f);
}

#[test]
fn loose_program_file() {
    let d = Dir::new();
    let mut f = sample();
    f.loose = true;
    f.programs.clear();
    save(&d.file("l.toml"), &f).expect("save");
    assert!(load(&d.file("l.toml")).expect("load").loose);
}

#[test]
fn store_refuses_over_1_mib() {
    let d = Dir::new();
    let p = d.file("big.toml");
    let mut text = String::from("schema = 1\n# ");
    text.push_str(&"x".repeat(MAX_FILE_BYTES as usize));
    std::fs::write(&p, text).expect("write");
    assert!(matches!(load(&p), Err(StoreError::TooLarge { .. })));
}

#[test]
fn unknown_schema_is_typed_error() {
    let d = Dir::new();
    let p = d.file("s.toml");
    std::fs::write(&p, "schema = 2\n").expect("write");
    assert!(matches!(
        load(&p),
        Err(StoreError::UnsupportedSchema { found: Some(2) })
    ));
    std::fs::write(&p, "x = 1\n").expect("write");
    assert!(matches!(
        load(&p),
        Err(StoreError::UnsupportedSchema { found: None })
    ));
}

#[test]
fn missing_file_is_io_error_and_bad_slug_is_decode_error() {
    let d = Dir::new();
    assert!(matches!(
        load(&d.file("none.toml")),
        Err(StoreError::Io { .. })
    ));
    let p = d.file("bad.toml");
    std::fs::write(&p, "schema = 1\n[bottle]\nslug = \"../x\"\nname = \"n\"\n").expect("write");
    assert!(matches!(load(&p), Err(StoreError::Decode { .. })));
}

#[test]
fn save_leaves_no_temp_file() {
    let d = Dir::new();
    save(&d.file("b.toml"), &sample()).expect("save");
    let names: Vec<_> = std::fs::read_dir(&d.0)
        .expect("ls")
        .map(|e| e.expect("e").file_name())
        .collect();
    assert_eq!(names, vec![std::ffi::OsString::from("b.toml")]);
}

#[test]
fn inherit_is_absent_key() {
    let d = Dir::new();
    save(&d.file("b.toml"), &sample()).expect("save");
    let text = std::fs::read_to_string(d.file("b.toml")).expect("read");
    assert!(text.contains("wayland = true"));
    let prog = text.split("[[programs]]").nth(1).expect("program table");
    assert!(!prog.contains("runner"));
    assert!(prog.contains("dxvk = []"));
}

#[test]
fn working_dir_defaults_to_exe_folder() {
    let f = sample();
    assert_eq!(f.programs[0].working_dir(), PathBuf::from("/g"));
    assert_eq!(f.programs[1].working_dir(), PathBuf::from("/l"));
}

#[test]
fn concurrent_saves_of_one_file_never_mix() -> Result<(), Box<dyn std::error::Error>> {
    let d = Dir::new();
    let path = d.file("b.toml");
    let file = sample();
    save(&path, &file)?;
    let threads: Vec<_> = (0..2)
        .map(|_| {
            let (path, file) = (path.clone(), file.clone());
            std::thread::spawn(move || -> Result<(), StoreError> {
                for _ in 0..50 {
                    save(&path, &file)?;
                    load(&path)?;
                }
                Ok(())
            })
        })
        .collect();
    for t in threads {
        t.join().map_err(|_| "thread panicked")??;
    }
    assert_eq!(load(&path)?, file);
    Ok(())
}

#[test]
fn missing_isolate_key_marks_unset() {
    let dir = Dir::new();
    let path = dir.file("old.toml");
    std::fs::write(&path, "schema = 1\n[bottle]\nslug = \"b\"\nname = \"B\"\n").expect("write");
    let file = load(&path).expect("load");
    assert!(file.isolation_unset);
    assert!(file.bottle.base.isolate);
    let with_base = dir.file("base.toml");
    std::fs::write(
        &with_base,
        "schema = 1\n[bottle]\nslug = \"b\"\nname = \"B\"\n[bottle.base]\nwayland = true\n",
    )
    .expect("write");
    assert!(load(&with_base).expect("load").isolation_unset);
}

#[test]
fn saved_file_is_not_unset() {
    let dir = Dir::new();
    let path = dir.file("new.toml");
    save(&path, &BottleFile::new(Bottle::new("B"))).expect("save");
    assert!(!load(&path).expect("load").isolation_unset);
}

#[test]
fn old_catalogue_loads_without_cover_origin() {
    let d = Dir::new();
    let mut f = sample();
    f.programs.truncate(1);
    save(&d.file("o.toml"), &f).expect("save");
    let text = std::fs::read_to_string(d.file("o.toml")).expect("read");
    assert!(!text.contains("cover_origin"));
    let back = load(&d.file("o.toml")).expect("load");
    assert_eq!(back.programs[0].cover_origin, None);
    assert_eq!(back, f);
}

#[test]
fn cover_origin_round_trips() {
    for origin in [
        CoverOrigin::Imported,
        CoverOrigin::SteamGridDb { grid: 7 },
        CoverOrigin::Chosen,
    ] {
        let d = Dir::new();
        let mut f = sample();
        f.programs[0].cover_origin = Some(origin);
        save(&d.file("c.toml"), &f).expect("save");
        assert_eq!(load(&d.file("c.toml")).expect("load"), f);
    }
}

#[test]
fn a_launcher_filed_under_its_game_loads_as_a_program() {
    let d = Dir::new();
    let mut f = sample();
    f.programs.truncate(1);
    save(&d.file("b.toml"), &f).expect("save");
    let mut text = std::fs::read_to_string(d.file("b.toml")).expect("read");
    text.push_str(
        "\n[[programs.secondary]]\nname = \"Game Launcher\"\nexe = \"/g/l/dowser.exe\"\n",
    );
    std::fs::write(d.file("b.toml"), text).expect("write");
    let loaded = load(&d.file("b.toml")).expect("load");
    let [game, launcher] = loaded.programs.as_slice() else {
        panic!("two programs: {:?}", loaded.programs);
    };
    assert_eq!(game.id.0, "0b0e");
    assert_eq!(launcher.id.0, "0b0e-1");
    assert_eq!(launcher.name, "Game Launcher");
    assert_eq!(launcher.working_dir(), std::path::PathBuf::from("/g/l"));
    assert!(
        launcher.args.is_empty(),
        "the game's arguments stay the game's"
    );
    assert_eq!(launcher.settings, game.settings);
    assert_eq!(launcher.home, game.home);
}

#[test]
fn a_manifest_from_before_native_programs_loads_as_a_windows_one() {
    let program: Program =
        toml::from_str("id = \"0b0e\"\nname = \"Game\"\nexe = \"/g/game.exe\"\nhome = \"loose\"\n")
            .expect("program");
    assert!(!program.native);
}

#[test]
fn hidden_sections_are_saved_and_the_old_flag_hides_everywhere() {
    let d = Dir::new();
    let path = d.file("b.toml");
    let mut file = sample();
    file.programs[0].hidden_in = [ListSection::Library, ListSection::Console].into();
    save(&path, &file).expect("save");
    let text = fs::read_to_string(&path).expect("read");
    assert!(
        text.contains(r#"hidden_in = ["library", "console"]"#),
        "{text}"
    );
    assert_eq!(load(&path).expect("load"), file);
    for (old, expected) in [("true", ListSection::ALL.to_vec()), ("false", Vec::new())] {
        file.programs[0].hidden_in.clear();
        save(&path, &file).expect("save");
        let text = fs::read_to_string(&path).expect("read").replacen(
            "[[programs]]",
            &format!("[[programs]]\nhidden = {old}"),
            1,
        );
        fs::write(&path, text).expect("write");
        let loaded = load(&path).expect("load");
        let hidden: Vec<ListSection> = loaded.programs[0].hidden_in.iter().copied().collect();
        assert_eq!(hidden, expected, "hidden = {old}");
        // Saved again, it keeps them.
        save(&path, &loaded).expect("save");
        assert_eq!(load(&path).expect("load"), loaded);
    }
}
