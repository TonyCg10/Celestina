//! Settings inheritance and resolution tests.

use pirita_core::*;

fn base() -> BaseSettings {
    BaseSettings {
        runner: RunnerId("wine-10.0".into()),
        dxvk: Some(Version("dxvk-3.1.1".into())),
        ..BaseSettings::default()
    }
}

#[test]
fn program_inherits_runner() {
    let eff = resolve(&base(), &ProgramSettings::default());
    assert_eq!(eff.runner, RunnerId("wine-10.0".into()));
    assert_eq!(eff.dxvk, Some(Version("dxvk-3.1.1".into())));
}

#[test]
fn program_own_runner_wins() {
    let own = ProgramSettings {
        runner: Setting::Own(RunnerId("proton-9".into())),
        ..Default::default()
    };
    assert_eq!(resolve(&base(), &own).runner, RunnerId("proton-9".into()));
}

#[test]
fn own_none_turns_option_off() {
    let own = ProgramSettings {
        dxvk: Setting::Own(None),
        ..Default::default()
    };
    assert_eq!(resolve(&base(), &own).dxvk, None);
}

#[test]
fn env_merges_program_wins_by_key() {
    let mut b = base();
    b.env.insert("A".into(), "base".into());
    b.env.insert("B".into(), "base".into());
    let mut own = ProgramSettings::default();
    own.env.insert("B".into(), "prog".into());
    own.env.insert("C".into(), "prog".into());
    let eff = resolve(&b, &own);
    assert_eq!(eff.env["A"], "base");
    assert_eq!(eff.env["B"], "prog");
    assert_eq!(eff.env["C"], "prog");
}

#[test]
fn reset_returns_to_inherit() {
    let mut own = ProgramSettings {
        wayland: Setting::Own(true),
        ..Default::default()
    };
    assert!(own.is_own(Field::Wayland));
    own.reset(Field::Wayland);
    assert!(!own.is_own(Field::Wayland));
    assert!(!resolve(&base(), &own).wayland);
}

#[test]
fn fresh_program_owns_nothing() {
    let own = ProgramSettings::default();
    assert!(Field::ALL.iter().all(|f| !own.is_own(*f)));
}

#[test]
fn sharpness_is_clamped() {
    let own = ProgramSettings {
        fsr_sharpness: Setting::Own(200),
        ..Default::default()
    };
    assert_eq!(resolve(&base(), &own).fsr_sharpness, 20);
}

fn folder(path: &str, writable: bool) -> Folder {
    Folder {
        path: path.into(),
        writable,
    }
}

#[test]
fn isolation_defaults_on() {
    let d = BaseSettings::default();
    assert!(d.isolate && d.network && d.folders.is_empty());
    let parsed: BaseSettings = toml::from_str("wayland = true").expect("parse");
    assert!(parsed.isolate && parsed.network);
}

#[test]
fn program_folders_add_to_bottle() {
    let mut b = base();
    b.folders = vec![folder("/a", true)];
    let own = ProgramSettings {
        folders: vec![folder("/b", false)],
        ..Default::default()
    };
    assert_eq!(
        resolve(&b, &own).folders,
        vec![folder("/a", true), folder("/b", false)]
    );
}

#[test]
fn program_mode_wins_for_same_path() {
    let mut b = base();
    b.folders = vec![folder("/a", true), folder("/c", true)];
    let own = ProgramSettings {
        folders: vec![folder("/a", false)],
        ..Default::default()
    };
    assert_eq!(
        resolve(&b, &own).folders,
        vec![folder("/a", false), folder("/c", true)]
    );
}

#[test]
fn isolate_inherits_and_own_wins() {
    let mut b = base();
    b.network = false;
    let inherit = resolve(&b, &ProgramSettings::default());
    assert!(inherit.isolate && !inherit.network);
    let own = ProgramSettings {
        isolate: Setting::Own(false),
        network: Setting::Own(true),
        ..Default::default()
    };
    let eff = resolve(&b, &own);
    assert!(!eff.isolate && eff.network);
    assert!(own.is_own(Field::Isolate) && own.is_own(Field::Network));
}

#[test]
fn an_entry_without_a_name_is_refused() {
    use pirita_core::{parse_entry, EntryError};
    let table = std::collections::BTreeMap::new();
    assert_eq!(parse_entry(&table, "=1"), Err(EntryError::NoName));
    assert_eq!(parse_entry(&table, "  =1"), Err(EntryError::NoName));
    assert_eq!(parse_entry(&table, "DXVK_HUD"), Err(EntryError::NoEquals));
    assert_eq!(parse_entry(&table, "A=\0"), Err(EntryError::BadCharacter));
    assert_eq!(
        parse_entry(&table, &format!("A={}", "x".repeat(4096))),
        Err(EntryError::TooLong)
    );
    assert_eq!(
        parse_entry(&table, "A=b=c"),
        Ok(("A".to_owned(), "b=c".to_owned()))
    );
    let full: std::collections::BTreeMap<String, String> =
        (0..64).map(|n| (format!("V{n}"), String::new())).collect();
    assert_eq!(parse_entry(&full, "NEW=1"), Err(EntryError::TooMany));
    assert!(parse_entry(&full, "V0=1").is_ok());
}

#[test]
fn the_controller_mode_is_inherited_and_old_files_load_unchanged() {
    let old: ProgramSettings = toml::from_str("").expect("an empty table");
    assert!(!old.is_own(Field::Controller));
    let mut base = BaseSettings {
        controller: ControllerMode::Xbox,
        ..BaseSettings::default()
    };
    assert_eq!(resolve(&base, &old).controller, ControllerMode::Xbox);
    let own: ProgramSettings = toml::from_str("controller = \"dualsense\"").expect("a mode");
    assert_eq!(resolve(&base, &own).controller, ControllerMode::DualSense);
    base = toml::from_str("").expect("an empty table");
    assert_eq!(base.controller, ControllerMode::Turmalina);
}

#[test]
fn scripts_are_inherited_owned_or_removed() {
    let base = BaseSettings {
        pre_script: Some("/s/base.sh".into()),
        post_script: Some("/s/after.sh".into()),
        ..BaseSettings::default()
    };
    let mut own = ProgramSettings::default();
    assert_eq!(resolve(&base, &own).pre_script, base.pre_script);
    own.pre_script = Setting::Own(None);
    own.post_script = Setting::Own(Some("/s/own.sh".into()));
    let effective = resolve(&base, &own);
    assert_eq!(effective.pre_script, None);
    assert_eq!(effective.post_script, Some("/s/own.sh".into()));
    own.reset(Field::PreScript);
    assert_eq!(resolve(&base, &own).pre_script, base.pre_script);
}

#[test]
fn bottles_names_count_as_installed() {
    let mut bottle = pirita_core::Bottle::new("Juegos");
    bottle.dependencies = ["d3dx9", "vcredist2010", "d3dx11", "arial32"]
        .map(|name| pirita_core::Dependency {
            name: name.to_owned(),
            source: pirita_core::DependencySource::Bottles,
        })
        .into();
    for verb in ["d3dx9", "vcrun2010", "d3dx11_43", "corefonts"] {
        assert!(pirita_core::bottle::is_installed(&bottle, verb), "{verb}");
    }
    assert!(!pirita_core::bottle::is_installed(&bottle, "vcrun2022"));
}

#[test]
fn the_output_is_inherited_overridden_and_turned_back_to_focused() {
    let mut bottle = base();
    bottle.output = Some("DP-1".into());
    let mut own = ProgramSettings::default();
    assert_eq!(resolve(&bottle, &own).output.as_deref(), Some("DP-1"));
    own.output = Setting::Own(Some("HDMI-A-1".into()));
    assert_eq!(resolve(&bottle, &own).output.as_deref(), Some("HDMI-A-1"));
    own.output = Setting::Own(None);
    assert_eq!(resolve(&bottle, &own).output, None);
    own.reset(Field::Output);
    assert_eq!(resolve(&bottle, &own).output.as_deref(), Some("DP-1"));
}

#[test]
fn a_name_no_connector_can_have_is_no_output() {
    let mut bottle = base();
    for name in ["", "DP 1", "DP-1\n", &"x".repeat(65)] {
        bottle.output = Some(name.to_owned());
        assert_eq!(resolve(&bottle, &ProgramSettings::default()).output, None);
    }
}

#[test]
fn settings_saved_without_an_output_still_load() -> Result<(), Box<dyn std::error::Error>> {
    let base: BaseSettings = toml::from_str("wayland = true")?;
    assert_eq!(base.output, None);
    let own: ProgramSettings = toml::from_str("")?;
    assert!(own.output.is_inherit());
    // "El enfocado" as a program's own choice is not the same as inheriting.
    let focused = ProgramSettings {
        output: Setting::Own(None),
        ..ProgramSettings::default()
    };
    let text = toml::to_string(&focused)?;
    assert_eq!(toml::from_str::<ProgramSettings>(&text)?, focused);
    Ok(())
}
