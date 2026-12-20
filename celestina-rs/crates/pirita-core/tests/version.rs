//! Wine version parsing and downgrade check.

use pirita_core::{downgrade, ProgramId, WineVersion};

fn mm(text: &str) -> (u32, u32) {
    let v = WineVersion::parse(text).expect(text);
    (v.major(), v.minor())
}

#[test]
fn parses_real_version_strings() {
    assert_eq!(mm("wine-10.0-20260425 (CachyOS)"), (10, 0));
    assert_eq!(mm("wine-9.22"), (9, 22));
    assert_eq!(mm("wine-11.0-rc2 (Staging)"), (11, 0));
    assert_eq!(mm("wine-10.0 (Proton)"), (10, 0));
}

#[test]
fn text_without_version_fails() {
    assert!(WineVersion::parse("wine").is_err());
    assert!(WineVersion::parse("").is_err());
    assert!(WineVersion::parse("rc2").is_err());
}

#[test]
fn older_runner_warns() {
    let p = |t| WineVersion::parse(t).expect(t);
    assert!(downgrade(&p("wine-11.0"), &p("wine-10.0")));
    assert!(!downgrade(&p("wine-11.0"), &p("wine-11.0")));
    assert!(!downgrade(&p("wine-10.0"), &p("wine-10.1")));
    assert!(downgrade(&p("wine-9.22"), &p("wine-9.2")));
}

#[test]
fn program_id_constructor_is_public() {
    assert_eq!(ProgramId("x".into()).0, "x");
}
