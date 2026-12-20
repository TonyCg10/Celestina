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
